//! O que aconteceu com cada token 24 h (e 7 dias) depois do lançamento, e as contagens do observatório.

use super::curva::{K_CURVA, OFERTA, P_GRAD, TOKENS_VIRTUAIS};
use super::regras::{Lancado, MIN, Vela, preco_em};
use crate::num::{arred, maior};
use crate::tempo::HORA;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const CRIADOR_GRANDE: f64 = 0.10;
/// Os 10 maiores donos (fora a curva) com isto ou mais.
const CONCENTRADO: f64 = 0.25;
/// Compras no bloco da criação que já fazem um bundle.
pub const BUNDLE_MIN: i64 = 2;
/// A comparação com e sem um sinal só aparece com isto de cada lado.
const MIN_SINAL: usize = 20;
const PONTOS: [(&str, &str); 5] = [("5m", "5 min"), ("1h", "1 h"), ("6h", "6 h"), ("24h", "24 h"), ("7d", "7 dias")];
/// Os três primeiros, que saem das velas de minuto.
const NAS_VELAS: [i64; 3] = [5 * MIN, HORA, 6 * HORA];

/// Os sinais da hora do lançamento (None = a fonte falhou).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sinais {
    /// a parte dos 10 maiores donos
    #[serde(skip_serializing_if = "Option::is_none")]
    pub con: Option<f64>,
    /// compras no bloco da criação e no 1º minuto
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bd: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub c1m: Option<i64>,
    /// tem site ou redes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rd: Option<bool>,
    /// quantos o criador já tinha lançado, e quantos morreram
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cr_n: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cr_m: Option<i64>,
    /// a carteira do criador é nova
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nv: Option<bool>,
    /// (só no resumo) o criador comprou muito, e o RugCheck
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cg: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rc: Option<String>,
}

/// O criador já tinha vendido tudo quando se olhou?
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Vendeu {
    Nao(bool),
    /// os minutos de vida do token
    Com(f64),
}

/// O medidor de golpe de um token.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Golpe {
    /// caiu mais de 90% em minutos
    pub q: Option<bool>,
    pub rc: Option<bool>,
    pub cs: Option<Vendeu>,
    pub chk: Option<f64>,
    pub cs24: Option<bool>,
    /// a liquidez foi retirada
    pub lq: Option<bool>,
}

/// Depois da graduação: os minutos até ela e os múltiplos do preço dela.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Formado {
    pub min: f64,
    pub c: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Visto {
    pub t: i64,
    pub m: String,
    /// a máxima ÷ o lançamento, em 24 h e na semana
    pub x: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xs: Option<f64>,
    pub x24: Option<f64>,
    pub g: bool,
    /// caiu mais de 90% em minutos, e em que minuto
    pub gp: bool,
    pub qm: Option<f64>,
    pub mo: bool,
    /// ninguém negociou
    pub sv: bool,
    pub rc: Option<String>,
    /// quanto da oferta o criador comprou
    pub cr: f64,
    /// as velas não vieram
    pub vf: bool,
    /// não se sabe o que aconteceu
    pub sd: bool,
    pub c: Option<Vec<Option<f64>>>,
    /// sumiu na 1ª hora
    pub s1h: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sg: Option<Sinais>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gl: Option<Golpe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gr: Option<Formado>,
}

/// "9tXL…nm8h"
pub fn curto(endereco: &str) -> String {
    let n = endereco.chars().count();
    if n <= 10 {
        return endereco.into();
    }
    let (comeco, fim): (String, String) = (endereco.chars().take(4).collect(), endereco.chars().skip(n - 4).collect());
    format!("{comeco}…{fim}")
}

pub fn eh_alto(rc: &Option<String>) -> Option<bool> {
    rc.as_ref().map(|x| x == "alto")
}

pub fn eh_grande(cr: f64) -> bool {
    cr >= CRIADOR_GRANDE
}

fn fora_de_escala(maxima: f64, x24: f64) -> bool {
    maxima > 100.0 && maxima > 30.0 * x24
}

impl Visto {
    /// O resumo de um token. `faltou`: tinha par, mas as velas não vieram (conta como negociado e não morto).
    pub fn novo(mint: &str, tok: &Lancado, (rc, cr): (&Option<String>, f64), velas: &[Vela], faltou: bool) -> Self {
        let (p0, t0) = (tok.p0, tok.t);
        let maxima = velas.iter().map(|v| v.maxima).fold(maior(tok.p24.unwrap_or(0.0), p0), maior);
        let p24 = tok.p24.unwrap_or_else(|| velas.last().map_or(p0, |v| v.fecha));
        let queda = velas.iter().enumerate().take_while(|(_, v)| v.t <= t0 + HORA).find(|(i, v)| {
            let pico = velas[i.saturating_sub(5)..=*i].iter().map(|x| x.maxima).fold(0.0, maior);
            v.minima <= 0.1 * pico && pico > p0 * 1.05
        });
        let negociou = faltou || velas.iter().any(|v| v.t >= t0 + MIN);
        let g = tok.graduacao.is_some() || maxima >= P_GRAD;
        let vezes = |p: f64| arred(p / p0, 4);
        let mut c = vec![None; 5];
        let mut s1h = None;
        if !faltou {
            if negociou {
                c = NAS_VELAS.iter().map(|d| Some(vezes(preco_em(velas, t0 + d, p0)))).collect();
                c.extend([Some(vezes(p24)), None]);
            } else {
                c = vec![Some(0.0), Some(0.0), Some(0.0), Some(0.0), None];
            }
            let depois = velas.iter().any(|v| v.t >= t0 + HORA);
            s1h = Some(!negociou || (!g && (!depois || c[1].is_some_and(|x| x < 0.1))));
        }
        let x = arred(maxima / p0, 3);
        Visto {
            t: t0,
            m: curto(mint),
            x,
            xs: Some(x),
            x24: negociou.then(|| vezes(p24)),
            g,
            gp: queda.is_some(),
            qm: queda.map(|(_, v)| arred((v.t - t0).max(0) as f64 / MIN as f64, 1)),
            mo: !negociou || (p24 < 0.1 * p0 && !g),
            sv: !negociou,
            rc: rc.clone(),
            cr: arred(cr, 4),
            vf: faltou,
            c: Some(c),
            s1h,
            ..Default::default()
        }
    }

    /// Não se sabe o que aconteceu com ele: nem morto, nem vivo, nem sem negócios.
    pub fn sem_dados(self) -> Self {
        Visto { x24: None, mo: false, sv: false, x: 1.0, xs: Some(1.0), c: None, s1h: None, sd: true, ..self }
    }

    /// Os múltiplos depois da graduação, até onde as velas alcançam.
    pub fn depois_de(&self, tg: i64, velas: &[Vela]) -> Option<Formado> {
        let pg = preco_em(velas, tg, P_GRAD);
        if pg <= 0.0 {
            return None;
        }
        let ate = velas.last()?.t;
        let ponto = |d: &i64| (tg + d <= ate).then(|| arred(preco_em(velas, tg + d, pg) / pg, 4));
        let mut c = vec![Some(1.0)];
        c.extend(NAS_VELAS.iter().map(ponto));
        c.push(None);
        Some(Formado { min: arred((tg - self.t).max(0) as f64 / MIN as f64, 1), c })
    }

    /// O preço em 7 dias ÷ o do lançamento.
    pub fn em_7_dias(&mut self, x: f64) {
        if let Some(c) = &mut self.c {
            c[4] = Some(x);
        }
    }

    fn sinal(&self) -> Option<&Sinais> {
        self.sg.as_ref().filter(|_| !self.sd && !self.vf)
    }

    fn o_golpe(&self) -> Golpe {
        self.gl.clone().unwrap_or_else(|| Golpe { q: Some(self.gp), rc: eh_alto(&self.rc), ..Default::default() })
    }

    pub fn eh_golpe(&self) -> bool {
        let g = self.o_golpe();
        GOLPES.iter().any(|x| (x.2)(&g) == Some(true))
    }

    fn maxima(&self) -> f64 {
        maior(self.x, self.xs.unwrap_or(0.0))
    }

    /// 22/12/2026: as velas em outra moeda e as graduações falsas de antes (o porquê está no memes.py). Devolve o que
    /// mudou: (a escala, a graduação).
    pub fn corrigir(&mut self) -> (bool, bool) {
        if self.sd || self.vf {
            return (false, false);
        }
        if self.x24.is_some_and(|x24| fora_de_escala(self.x, x24)) {
            *self = Visto { gr: None, gl: None, g: false, gp: false, ..std::mem::take(self) }.sem_dados();
            return (true, false);
        }
        let tinha = TOKENS_VIRTUAIS - self.cr * OFERTA;
        let p0 = K_CURVA / (tinha * tinha);
        if !self.g || self.x * p0 >= 0.8 * P_GRAD {
            return (false, false);
        }
        (self.g, self.gr) = (false, None);
        self.mo = self.sv || self.x24.unwrap_or(0.0) < 0.1;
        if let Some(c) = &self.c {
            self.s1h = Some(self.sv || c[1].is_some_and(|x| x < 0.1));
        }
        if let Some(gl) = &mut self.gl {
            gl.lq = Some(false);
        }
        (false, true)
    }

    pub fn item(&self) -> Value {
        json!({"mint": self.m, "lancado": self.t, "maxX": self.x, "x24": self.x24, "graduou": self.g, "golpe": self.gp,
               "morreu": self.mo, "rugcheck": self.rc, "criadorGrande": eh_grande(self.cr), "semDados": self.sd,
               "curva": self.c, "golpeAlgum": (!self.sd).then(|| self.eh_golpe())})
    }
}

/// O mesmo conserto num registro do banco da Evolução.
pub fn vela_em_outra_moeda(maxima: Option<f64>, x24: f64) -> bool {
    x24 >= 0.0 && maxima.is_some_and(|m| fora_de_escala(m, x24))
}

// ---------------------------------------------------------------------------------------------------- as contas
/// O intervalo de 95% de Wilson para `k` em `n`.
fn wilson(k: usize, n: usize) -> Option<[f64; 2]> {
    if n == 0 {
        return None;
    }
    let (n, z) = (n as f64, 1.96);
    let p = k as f64 / n;
    let den = 1.0 + z * z / n;
    let centro = (p + z * z / (2.0 * n)) / den;
    let meia = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / den;
    Some([arred(maior(0.0, centro - meia), 4), arred(crate::num::menor(1.0, centro + meia), 4)])
}

fn parte(k: usize, n: usize) -> Option<f64> {
    (n > 0).then(|| arred(k as f64 / n as f64, 4))
}

/// O do meio (o de cima, se são pares).
pub fn do_meio(xs: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut xs: Vec<f64> = xs.into_iter().collect();
    xs.sort_by(f64::total_cmp);
    xs.get(xs.len() / 2).copied()
}

/// Um ponto de uma curva típica: a mediana e os quartis.
fn ponto((id, nome): (&str, &str), mut xs: Vec<f64>) -> Value {
    xs.sort_by(f64::total_cmp);
    let quartil = |f: f64| {
        let i = f * (xs.len() as f64 - 1.0);
        let (a, b) = (*xs.get(i.floor() as usize)?, *xs.get(i.ceil() as usize)?);
        Some(arred(a + (b - a) * (i - i.floor()), 4))
    };
    json!({"id": id, "nome": nome, "n": xs.len(), "q1": quartil(0.25), "mediana": quartil(0.5), "q3": quartil(0.75)})
}

fn taxa(id: &str, nome: &str, k: usize, n: usize, dica: &str) -> Value {
    json!({"id": id, "nome": nome, "k": k, "n": n, "p": parte(k, n), "ic": wilson(k, n), "dica": dica})
}

pub fn contagens(lista: &[&Visto]) -> Value {
    if lista.is_empty() {
        return json!({"tokens": 0});
    }
    let quantos = |f: &dyn Fn(&Visto) -> bool| lista.iter().filter(|x| f(x)).count();
    json!({
        "tokens": lista.len(), "dobraram": quantos(&|x| x.x >= 2.0), "dezVezes": quantos(&|x| x.maxima() >= 10.0),
        "graduaram": quantos(&|x| x.g), "golpes": quantos(&|x| x.gp), "morreram": quantos(&|x| x.mo),
        "semNegocios": quantos(&|x| x.sv), "rugcheckAlto": quantos(&|x| eh_alto(&x.rc) == Some(true)),
        "rugcheckSem": quantos(&|x| x.rc.is_none()), "criadorGrande": quantos(&|x| eh_grande(x.cr)),
        "medianaX24": do_meio(lista.iter().filter_map(|x| x.x24)), "semVelas": quantos(&|x| x.vf && !x.sd),
        "semDados": quantos(&|x| x.sd), "vivos24h": quantos(&|x| x.x24.is_some_and(|v| v >= 1.0) && !x.mo),
    })
}

/// As contas do observatório sobre todos os tokens guardados.
pub struct Observatorio<'a> {
    /// os que se sabe o que aconteceu
    pub vistos: Vec<&'a Visto>,
}

impl<'a> Observatorio<'a> {
    pub fn novo(tokens: &'a [Visto]) -> Self {
        Observatorio { vistos: tokens.iter().filter(|x| !x.sd).collect() }
    }

    fn com_velas(&self) -> impl Iterator<Item = &'a Visto> + Clone {
        self.vistos.iter().copied().filter(|x| !x.vf)
    }

    /// "De cada 100 lançamentos", com o tamanho da amostra e o intervalo de 95%.
    pub fn taxas(&self) -> Vec<Value> {
        let n = self.vistos.len();
        let quantos = |f: &dyn Fn(&Visto) -> bool| self.vistos.iter().filter(|x| f(x)).count();
        let com_curva = self.com_velas().filter(|x| x.c.is_some());
        let sumiram: Vec<bool> = com_curva.clone().filter_map(|x| x.s1h).collect();
        let em_7_dias: Vec<f64> = com_curva.filter_map(|x| x.c.as_ref()?[4]).collect();
        let valem = |xs: &mut dyn Iterator<Item = f64>| xs.filter(|x| *x >= 0.5).count();
        vec![
            taxa(
                "somem1h",
                "Somem na 1ª hora",
                sumiram.iter().filter(|x| **x).count(),
                sumiram.len(),
                "sem negócios depois de 1 h ou valendo menos de 10% do lançamento",
            ),
            taxa(
                "dobram",
                "Chegam a dobrar",
                quantos(&|x| x.x >= 2.0),
                n,
                "o preço chegou a 2× o do lançamento em algum momento",
            ),
            taxa(
                "vale24",
                "Valem 50% ou mais em 24 h",
                valem(&mut self.com_velas().filter_map(|x| x.x24)),
                self.com_velas().count(),
                "o preço de 24 h depois é pelo menos metade do lançamento (sem negócios conta como não)",
            ),
            taxa(
                "vale7d",
                "Valem 50% ou mais em 7 dias",
                valem(&mut em_7_dias.iter().copied()),
                em_7_dias.len(),
                "só os que já passaram dos 7 dias; mortos em 24 h contam como mortos",
            ),
            taxa(
                "dez",
                "Chegam a 10×",
                quantos(&|x| x.maxima() >= 10.0),
                n,
                "a máxima chegou a 10× o lançamento (até 7 dias)",
            ),
            taxa("graduam", "Se formam", quantos(&|x| x.g), n, "a curva encheu e o token foi para a PumpSwap"),
        ]
    }

    /// A mediana e os quartis do preço ÷ o do lançamento em cada ponto.
    pub fn curva(&self) -> Vec<Value> {
        let no_ponto = |(i, nomes): (usize, &(&str, &str))| {
            let xs: Vec<f64> = self.vistos.iter().filter_map(|x| x.c.as_ref()?[i]).collect();
            let acima = parte(xs.iter().filter(|x| **x >= 1.0).count(), xs.len());
            let mut out = ponto(*nomes, xs);
            out["acima"] = json!(acima);
            out
        };
        PONTOS.iter().enumerate().map(no_ponto).collect()
    }

    /// Com cada sinal × sem ele: quantos valiam metade ou mais em 24 h e quantos dobraram.
    pub fn sinais(&self) -> Value {
        let base: Vec<(&Visto, &Sinais)> = self.vistos.iter().filter_map(|x| Some((*x, x.sinal()?))).collect();
        let lado = |xs: &[&Visto]| {
            let n = xs.len();
            let vivos = xs.iter().filter(|x| x.x24.unwrap_or(0.0) >= 0.5).count();
            let dobraram = xs.iter().filter(|x| x.x >= 2.0).count();
            json!({"n": n, "sobreviveram": parte(vivos, n), "icSobreviveram": wilson(vivos, n),
                   "dobraram": parte(dobraram, n), "icDobraram": wilson(dobraram, n)})
        };
        let linha = |(id, nome, f): &Pergunta<Sinais>| {
            let (mut com, mut sem, mut nada) = (vec![], vec![], 0);
            for (x, s) in &base {
                match f(s) {
                    None => nada += 1,
                    Some(true) => com.push(*x),
                    Some(false) => sem.push(*x),
                }
            }
            json!({"id": id, "nome": nome, "com": lado(&com), "sem": lado(&sem), "semDados": nada,
                   "ok": com.len() >= MIN_SINAL && sem.len() >= MIN_SINAL})
        };
        json!({"minimo": MIN_SINAL, "tokens": base.len(), "linhas": SINAIS.iter().map(linha).collect::<Vec<_>>()})
    }

    pub fn graduacao(&self, regras: &[Value]) -> Value {
        let formados: Vec<&Visto> = self.vistos.iter().copied().filter(|x| x.g).collect();
        let depois = || formados.iter().filter_map(|x| x.gr.as_ref());
        let nomes = std::iter::once(("0", "Na graduação")).chain(PONTOS.into_iter().take(4));
        let curva: Vec<Value> =
            nomes.enumerate().map(|(i, nomes)| ponto(nomes, depois().filter_map(|g| g.c[i]).collect())).collect();
        let (n, k) = (self.vistos.len(), formados.len());
        let dela = |r: &&Value| r["id"] == "graduacao" || r["id"] == "grad1h";
        json!({"n": n, "graduaram": k, "taxa": parte(k, n), "ic": wilson(k, n),
               "minutosMediana": do_meio(depois().map(|g| g.min)), "curva": curva,
               "regras": regras.iter().filter(dela).collect::<Vec<_>>()})
    }

    pub fn golpe(&self, regras: &[Value]) -> Value {
        let golpes: Vec<(&Visto, Golpe)> = self.com_velas().map(|x| (x, x.o_golpe())).collect();
        let linha = |(id, nome, f): &Pergunta<Golpe>| {
            // quem não comprou nada não tem o que vender
            let serve = |x: &&(&Visto, Golpe)| !id.starts_with("criador") || x.0.cr != 0.0;
            let v: Vec<bool> = golpes.iter().filter(serve).filter_map(|x| f(&x.1)).collect();
            taxa(id, nome, v.iter().filter(|x| **x).count(), v.len(), "")
        };
        let mut linhas: Vec<Value> = GOLPES.iter().map(linha).collect();
        let qualquer = golpes.iter().filter(|x| x.0.eh_golpe()).count();
        linhas.push(taxa("qualquer", "Qualquer um destes", qualquer, golpes.len(), ""));
        let minutos = |g: &Golpe| if let Some(Vendeu::Com(m)) = g.cs { Some(m) } else { None };
        let da_regra = |r: &Value| {
            let (n, k) = (r["apostas"].as_i64().unwrap_or(0), r["emGolpe"].as_i64().unwrap_or(0));
            json!({"id": r["id"], "nome": r["nome"], "apostas": n, "emGolpe": k, "fracao": parte(k as usize, n as usize),
                   "resultado": r["resultadoGolpe"]})
        };
        json!({"linhas": linhas, "minutosQueda": do_meio(golpes.iter().filter(|x| x.0.gp).filter_map(|x| x.0.qm)),
               "minutosCriador": do_meio(golpes.iter().filter_map(|x| minutos(&x.1))),
               "idadeChecagem": do_meio(golpes.iter().filter_map(|x| x.1.chk)),
               "regras": regras.iter().map(da_regra).collect::<Vec<_>>()})
    }

    /// Os tokens mais novos primeiro.
    pub fn itens(tokens: &[Visto], quantos: usize) -> Vec<Value> {
        let mut xs: Vec<&Visto> = tokens.iter().collect();
        xs.sort_by_key(|x| -x.t);
        xs.into_iter().take(quantos).map(Visto::item).collect()
    }
}

/// Um sim ou não de cada token (None = não se sabe), com o id e o nome.
type Pergunta<T> = (&'static str, &'static str, fn(&T) -> Option<bool>);

const SINAIS: [Pergunta<Sinais>; 7] = [
    ("criadorGrande", "Criador comprou 10% ou mais", |s| s.cg),
    ("concentrado", "Os 10 maiores donos com 25% ou mais", |s| s.con.map(|x| x >= CONCENTRADO)),
    ("bundle", "Compras no mesmo bloco do lançamento (bundle)", |s| s.bd.map(|x| x >= BUNDLE_MIN)),
    ("redes", "Tem site ou redes", |s| s.rd),
    ("criadorRepetido", "O criador já lançou outro (visto aqui)", |s| s.cr_n.map(|x| x >= 1)),
    ("carteiraNova", "Carteira do criador nova (menos de 10 transações)", |s| s.nv),
    ("rugcheck", "RugCheck com risco alto", |s| eh_alto(&s.rc)),
];

const GOLPES: [Pergunta<Golpe>; 5] = [
    ("criadorCedo", "O criador vendeu tudo logo no começo", |g| g.cs.map(|x| x != Vendeu::Nao(false))),
    ("criador24h", "O criador vendeu tudo em 24 h", |g| g.cs24),
    ("queda", "Caiu mais de 90% em minutos", |g| g.q),
    ("rugcheck", "RugCheck com risco alto", |g| g.rc),
    ("liquidez", "Liquidez retirada do pool", |g| g.lq),
];

/// Os números dos sinais, para a configuração da forma.
pub fn config_dos_sinais(carteira_nova: usize) -> Value {
    json!({"criadorGrande": CRIADOR_GRANDE, "concentrado": CONCENTRADO, "bundle": BUNDLE_MIN,
           "carteiraNova": carteira_nova, "minimo": MIN_SINAL})
}
