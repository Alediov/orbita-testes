//! Uma versão das apostas: a banca, as apostas abertas (esperando o placar) e os números do `extra`.

use super::regras::{
    BET365, GRATIS_FAIXA, GRATIS_VALOR, Mk, Placar, devolve, ev_gratis, ganhou, kelly, nome_sel, odd_txt, pct_sinal,
    reais, reais_sinal, tipo_da_selecao, valor,
};
use super::{ANULAR_DIAS, nome_da_liga};
use crate::conta::{Curva, Eventos};
use crate::num::{arred, maior, menor, primeiro_maior, soma};
use crate::tempo::{DIA, dia_mes, dia_num, ms_do_dia, segunda_feira};
use crate::texto::pct_br;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Da banca inicial: a aposta fixa e a dos palpites do Theo.
pub const APOSTA_FIXA: f64 = 0.01;
pub const APOSTA_THEO: f64 = 0.02;
pub const KELLY_FRACAO: f64 = 0.25;
pub const KELLY_MAX: f64 = 0.02;
const FAIXAS: [(f64, &str); 4] = [(1.5, "até 1,49"), (2.0, "1,50 a 1,99"), (3.0, "2,00 a 2,99"), (1e9, "3,00 ou mais")];
/// A confiança do Theo no palpite: o nome e quantas vezes o valor normal.
pub const CONFIANCA: [(&str, &str, f64); 3] =
    [("alta", "Muito seguro (R$ 30)", 1.5), ("normal", "Normal (R$ 20)", 1.0), ("baixa", "Hesitando (R$ 10)", 0.5)];
/// Quem leu o palpite na transcrição: a Íris extrai, o Claude confere (31/12/2026).
pub const LEITURA: [(&str, &str); 3] = [("duas", "As duas leram"), ("claude", "Só Claude"), ("iris", "Só Íris")];

/// Como uma versão que segue os palpites do Theo decide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modo {
    /// na odd da hora em que o palpite apareceu
    NaHora,
    /// quando a odd chega à justa da Pinnacle mais isto
    Gatilho(f64),
    /// o controle: o favorito do 1X2 nos mesmos jogos
    Favorito,
    /// quando a odd chega à justa do histórico mais isto
    Historico(f64),
    /// só se o histórico concorda
    Convergencia,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Regra {
    Valor { limiar: f64, faixa: (f64, f64), kelly: bool, melhor: bool },
    Gratis,
    SempreACasa,
    Theo { modo: Modo, confianca: bool },
}

#[derive(Debug)]
pub struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    pub grupo: &'static str,
    pub risco: &'static str,
    pub regra: Regra,
    pub frase: &'static str,
}

impl Versao {
    pub fn do_theo(&self) -> bool {
        matches!(self.regra, Regra::Theo { .. })
    }

    pub fn melhor_casa(&self) -> bool {
        matches!(self.regra, Regra::Valor { melhor: true, .. })
    }

    pub fn so_ao_vivo(&self) -> bool {
        self.do_theo() || self.melhor_casa()
    }
}

/// Os preços de um mercado de um jogo: a odd da casa, a chance justa e a do fechamento.
#[derive(Clone, Debug)]
pub struct Mercado {
    pub odds: Vec<Option<f64>>,
    pub justa: Vec<f64>,
    pub fechamento: Option<Vec<f64>>,
    /// de onde saiu a justa, e a melhor odd entre as casas comuns (as planilhas, para o banco da Evolução)
    pub da_justa: Vec<f64>,
    pub melhor: Option<Vec<f64>>,
    /// o instante dos preços (só ao vivo)
    pub em: i64,
}

#[derive(Clone, Debug)]
pub struct Jogo {
    pub id: String,
    pub liga: String,
    pub casa: String,
    pub fora: String,
    pub inicio: i64,
    pub placar: Placar,
    pub resultado: Option<Mercado>,
    pub gols: Option<Mercado>,
    /// as casas de onde vieram os preços
    pub comum: Option<String>,
    pub da_justa: Option<&'static str>,
    pub do_fechamento: Option<&'static str>,
}

impl Jogo {
    pub fn mercados(&self) -> impl Iterator<Item = (Mk, &Mercado)> {
        [(Mk::Resultado, &self.resultado), (Mk::Ou, &self.gols)].into_iter().filter_map(|(k, m)| Some((k, m.as_ref()?)))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aposta {
    pub j: String,
    pub jogo: String,
    pub l: String,
    /// o início do jogo
    pub i: i64,
    pub mk: Mk,
    /// a seleção
    pub s: usize,
    pub sel: String,
    pub o: f64,
    pub p: f64,
    pub v: f64,
    pub st: f64,
    /// a casa
    pub c: String,
    pub g: bool,
    pub clv: Option<f64>,
    /// a odd que o Theo citou, o palpite, a hora do preço, o preço aproximado, a confiança e a chance do histórico
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aprox: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conf: Option<String>,
    /// quem leu o palpite
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ph: Option<f64>,
}

/// Onde a aposta é feita.
pub struct Partida<'a> {
    pub id: &'a str,
    pub liga: &'a str,
    pub casa: &'a str,
    pub fora: &'a str,
    pub inicio: i64,
}

impl Aposta {
    /// `fechamento`: a chance justa da seleção na hora do jogo.
    pub fn nova(
        j: &Partida<'_>,
        (mk, s): (Mk, usize),
        (odd, p): (f64, f64),
        fechamento: Option<f64>,
        st: f64,
        onde: &str,
    ) -> Self {
        Aposta {
            j: j.id.into(),
            jogo: format!("{} × {}", j.casa, j.fora),
            l: j.liga.into(),
            i: j.inicio,
            mk,
            s,
            sel: nome_sel(j.casa, j.fora, mk, s),
            o: arred(odd, 3),
            p: arred(p, 5),
            v: arred(valor(odd, p), 5),
            st,
            c: onde.into(),
            g: false,
            clv: fechamento.map(|pf| arred(valor(odd, pf), 5)),
            oc: None,
            pk: None,
            t: None,
            aprox: None,
            conf: None,
            leit: None,
            ph: None,
        }
    }

    pub fn no_jogo(j: &Jogo, mk: Mk, m: &Mercado, s: usize, st: f64) -> Self {
        let onde = Partida { id: &j.id, liga: &j.liga, casa: &j.casa, fora: &j.fora, inicio: j.inicio };
        let odd = m.odds[s].unwrap_or(0.0);
        let fechamento = m.fechamento.as_ref().map(|f| f[s]);
        Self::nova(&onde, (mk, s), (odd, m.justa[s]), fechamento, st, j.comum.as_deref().unwrap_or(BET365))
    }

    fn com_a_liga(&self) -> String {
        format!("{} ({})", self.jogo, nome_da_liga(&self.l))
    }

    /// O evento da aposta que acabou.
    pub fn texto(&self, res: f64, placar: Placar) -> String {
        let jogo = format!(
            "{}: {} a {} na {}; justa {}",
            self.com_a_liga(),
            self.sel,
            odd_txt(self.o),
            self.c,
            odd_txt(1.0 / self.p)
        );
        let base = if self.g {
            let e = ev_gratis(self.st, self.o, self.p);
            format!(
                "Aposta grátis da semana — {jogo}; vale em média {} ({} dos {}).",
                reais(e),
                pct_br(e / self.st, 0),
                reais(self.st)
            )
        } else {
            format!("{jogo}; valor de {}.", pct_sinal(self.v))
        };
        let fim = match res {
            r if r > 0.0 => format!("Ganhou: {}", reais_sinal(r)),
            _ if self.g => "Não deu (a aposta grátis não custa nada)".into(),
            r => format!("Perdeu: {}", reais_sinal(r)),
        };
        format!("{base} {fim} ({} × {}).", placar[0], placar[1])
    }

    /// O evento da aposta num palpite do Theo.
    pub fn texto_do_theo(&self, versao: &str, res: f64, placar: Placar) -> String {
        let citada = self.oc.map_or(String::new(), |o| format!(" (odd citada no vídeo: {})", odd_txt(o)));
        let fim = if devolve(self.mk, placar) {
            "Devolvida (empate)"
        } else if res > 0.0 {
            "Ganhou"
        } else {
            "Perdeu"
        };
        format!(
            "{versao} — {}: {} a {} na {}{citada}. {fim}: {} ({} × {}).",
            self.com_a_liga(),
            self.sel,
            odd_txt(self.o),
            self.c,
            reais_sinal(res),
            placar[0],
            placar[1]
        )
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Contadores {
    n: f64,
    ganhas: f64,
    apostado: f64,
    pub resultado: f64,
    odd_s: f64,
    clv_s: f64,
    clv_n: f64,
    clv_pos: f64,
    /// a sequência de derrotas de agora e a pior
    seq: f64,
    pior: f64,
    anuladas: f64,
    /// a soma de 1 ÷ odd
    inv_s: f64,
    inv_n: f64,
    devolvidas: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Semana {
    ini: i64,
    n: i64,
    res: f64,
    clv_s: f64,
    clv_n: i64,
    clv_pos: i64,
}

/// [apostas, ganhas, apostado, resultado, soma de 1/odd, soma do CLV, apostas com CLV]
type Recorte = [f64; 7];

/// Uma conta como fica no estado.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Estado {
    pub curva: Curva,
    pub caixa: f64,
    #[serde(default)]
    pub abertas: Vec<Aposta>,
    #[serde(default)]
    pub acc: Contadores,
    #[serde(default)]
    semana: Option<Semana>,
    #[serde(default)]
    casas: IndexMap<String, i64>,
    #[serde(default)]
    rec: IndexMap<String, IndexMap<String, Recorte>>,
    #[serde(default)]
    rec_desde: Option<i64>,
}

pub struct Conta {
    pub v: &'static Versao,
    pub e: Estado,
}

/// O começo (ms) da semana de Brasília, na segunda-feira.
pub fn semana_de(ms: i64) -> i64 {
    ms_do_dia(segunda_feira(dia_num(ms)))
}

fn media(total: f64, n: f64, casas: usize) -> Option<f64> {
    (n != 0.0).then(|| arred(total / n, casas))
}

impl Conta {
    pub fn nova(v: &'static Versao, inicio: i64, guardada: Option<Estado>) -> Self {
        let vazia = || {
            let curva = Curva::nova(inicio);
            Estado {
                caixa: curva.capital,
                curva,
                abertas: vec![],
                acc: Contadores::default(),
                semana: None,
                casas: IndexMap::new(),
                rec: IndexMap::new(),
                rec_desde: None,
            }
        };
        Conta { v, e: guardada.unwrap_or_else(vazia) }
    }

    pub fn gratis(&self) -> bool {
        self.v.regra == Regra::Gratis
    }

    /// Os recortes começaram depois das primeiras contas: nas que já tinham apostas, contam a partir de `agora`.
    pub fn datar_recortes(&mut self, agora: i64) {
        if self.e.rec_desde.is_none() && self.e.acc.n > 0.0 && self.e.rec.is_empty() {
            self.e.rec_desde = Some(agora);
        }
    }

    pub fn marcar(&mut self, t: i64) {
        let na_mesa = soma(self.e.abertas.iter().filter(|a| !a.g).map(|a| a.st));
        self.e.curva.marcar(t.max(self.e.curva.t), self.e.caixa + na_mesa);
    }

    /// Quanto apostar (0 = não dá). `vezes`: a confiança do Theo.
    pub fn quanto(&self, odd: f64, p: f64, vezes: f64) -> f64 {
        let st = match self.v.regra {
            Regra::Theo { .. } => APOSTA_THEO * self.e.curva.capital * vezes,
            Regra::Valor { kelly: true, .. } => menor(KELLY_FRACAO * kelly(odd, p), KELLY_MAX) * self.e.caixa,
            _ => APOSTA_FIXA * self.e.curva.capital,
        };
        let st = arred(st, 2);
        if st >= 0.01 && st <= self.e.caixa { st } else { 0.0 }
    }

    /// As apostas desta versão no jogo, no máximo uma por mercado (a grátis e as do Theo apostam por fora).
    pub fn decidir(&self, j: &Jogo) -> Vec<Aposta> {
        let apostar = |mk, m: &Mercado, s: usize| {
            let st = self.quanto(m.odds[s]?, m.justa[s], 1.0);
            (st > 0.0).then(|| Aposta::no_jogo(j, mk, m, s, st))
        };
        match self.v.regra {
            Regra::SempreACasa => j.resultado.iter().filter_map(|m| apostar(Mk::Resultado, m, 0)).collect(),
            Regra::Valor { limiar, faixa, .. } => j
                .mercados()
                .filter_map(|(mk, m)| {
                    let com_valor = na_faixa(m, faixa).map(|(s, o, p)| (s, valor(o, p)));
                    let melhor = primeiro_maior(com_valor.filter(|x| x.1 >= limiar - 1e-12), |x| x.1)?;
                    apostar(mk, m, melhor.0)
                })
                .collect(),
            _ => vec![],
        }
    }

    pub fn abrir(&mut self, ap: Aposta) {
        if !ap.g {
            self.e.caixa -= ap.st;
        }
        self.e.abertas.push(ap);
    }

    fn tirar(&mut self, ap: &Aposta) {
        if let Some(k) = self.e.abertas.iter().position(|a| a == ap) {
            self.e.abertas.remove(k);
        }
    }

    fn avisar(&self, ev: Option<&mut Eventos>, t: i64, tipo: &str, texto: String) {
        if let Some(ev) = ev {
            ev.add(t, tipo, texto, Some(self.v.id));
        }
    }

    /// O placar não veio: a aposta volta.
    pub fn anular(&mut self, ap: &Aposta, t: i64, ev: &mut Eventos) {
        self.tirar(ap);
        self.e.acc.anuladas += 1.0;
        let mut texto = format!("{}: sem placar em {ANULAR_DIAS} dias; aposta anulada", ap.jogo);
        if ap.g {
            texto.push('.');
        } else {
            self.e.caixa += ap.st;
            texto += &format!(" e os {} voltaram.", reais(ap.st));
        }
        self.avisar(Some(ev), t, "anulou", texto);
        self.marcar(t);
    }

    /// Fecha a aposta pelo placar. Devolve o resultado em R$.
    pub fn liquidar(&mut self, ap: &Aposta, placar: Placar, t: i64, ev: Option<&mut Eventos>) -> f64 {
        self.tirar(ap);
        if devolve(ap.mk, placar) {
            self.e.caixa += if ap.g { 0.0 } else { ap.st };
            self.e.acc.devolvidas += 1.0;
            let (h, a) = (placar[0], placar[1]);
            let texto = format!("{}: empate ({h} × {a}); {} devolveu os {}.", ap.jogo, ap.sel, reais(ap.st));
            self.avisar(ev, t, "devolveu", texto);
            self.marcar(t);
            return 0.0;
        }
        let venceu = ganhou(ap.mk, ap.s, placar);
        let res = match (venceu, ap.g) {
            (true, _) => ap.st * (ap.o - 1.0),
            (false, true) => 0.0,
            (false, false) => -ap.st,
        };
        self.e.caixa += if ap.g { res } else { ap.st + res };
        let a = &mut self.e.acc;
        a.n += 1.0;
        a.apostado += ap.st;
        a.resultado += res;
        a.odd_s += ap.o;
        a.inv_s += 1.0 / ap.o;
        a.inv_n += 1.0;
        if venceu {
            a.ganhas += 1.0;
            a.seq = 0.0;
        } else {
            a.seq += 1.0;
            a.pior = maior(a.pior, a.seq);
        }
        if let Some(c) = ap.clv {
            a.clv_s += c;
            a.clv_n += 1.0;
            a.clv_pos += f64::from(u8::from(c > 0.0));
        }
        if !ap.g {
            self.recortar(ap, venceu, res);
        }
        *self.e.casas.entry(ap.c.clone()).or_default() += 1;
        self.e.curva.operou(0.0);
        self.e.curva.fechou(res);
        if let Some(ev) = ev {
            self.na_semana(t, ev, ap, res);
        }
        self.marcar(t);
        res
    }

    fn recortar(&mut self, ap: &Aposta, venceu: bool, res: f64) {
        let faixa = FAIXAS.iter().find(|f| ap.o < f.0).map_or("", |f| f.1);
        let mut chaves = vec![
            ("selecao", format!("{}:{}", ap.mk.chave(), ap.s)),
            ("faixa", faixa.to_string()),
            ("liga", ap.l.clone()),
        ];
        chaves.extend(ap.conf.clone().map(|c| ("confianca", c)));
        chaves.extend(ap.leit.clone().map(|c| ("leitura", c)));
        for (tipo, k) in chaves {
            let v = self.e.rec.entry(tipo.into()).or_default().entry(k).or_default();
            let clv = ap.clv.map_or((0.0, 0.0), |c| (c, 1.0));
            let mais = [1.0, f64::from(u8::from(venceu)), ap.st, res, 1.0 / ap.o, clv.0, clv.1];
            v.iter_mut().zip(mais).for_each(|(x, y)| *x += y);
        }
    }

    /// Por seleção, faixa de odd, campeonato e confiança: apostas, acerto, o acerto que empata, retorno e CLV.
    fn recortes(&self) -> Value {
        let da_vez = |tipo: &str, d: &IndexMap<String, Recorte>| -> Value {
            let posicao = |k: &str| match tipo {
                "faixa" => FAIXAS.iter().position(|f| f.1 == k),
                "confianca" => CONFIANCA.iter().position(|c| c.0 == k),
                "leitura" => LEITURA.iter().position(|c| c.0 == k),
                _ => None,
            };
            let nome = |k: &str| match tipo {
                "selecao" => tipo_da_selecao(k).unwrap_or(k).to_string(),
                "liga" => nome_da_liga(k).to_string(),
                "confianca" => CONFIANCA.iter().find(|c| c.0 == k).map_or(k, |c| c.1).to_string(),
                "leitura" => LEITURA.iter().find(|c| c.0 == k).map_or(k, |c| c.1).to_string(),
                _ => k.to_string(),
            };
            let mut linhas: Vec<_> = d.iter().map(|(k, v)| (posicao(k), -v[0] as i64, nome(k), k, v)).collect();
            linhas.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
            linhas
                .iter()
                .map(|(_, _, nome, k, v)| {
                    json!({"k": k, "nome": nome, "n": v[0] as i64, "acerto": media(v[1], v[0], 4),
                        "empate": media(v[4], v[0], 4), "resultado": arred(v[3], 2), "roi": media(v[3], v[2], 4),
                        "clv": media(v[5], v[6], 4)})
                })
                .collect()
        };
        Value::Object(self.e.rec.iter().map(|(tipo, d)| (tipo.clone(), da_vez(tipo, d))).collect())
    }

    fn na_semana(&mut self, t: i64, ev: &mut Eventos, ap: &Aposta, res: f64) {
        self.virar(t, ev);
        let nova = Semana { ini: semana_de(t), n: 0, res: 0.0, clv_s: 0.0, clv_n: 0, clv_pos: 0 };
        let s = self.e.semana.get_or_insert(nova);
        s.n += 1;
        s.res += res;
        if let Some(c) = ap.clv {
            s.clv_s += c;
            s.clv_n += 1;
            s.clv_pos += i64::from(c > 0.0);
        }
    }

    /// Se a semana guardada já acabou, solta o resumo dela.
    pub fn virar(&mut self, agora: i64, ev: &mut Eventos) {
        let Some(s) = self.e.semana.take_if(|s| s.ini != semana_de(agora)) else { return };
        if s.n == 0 || self.gratis() {
            return; // a grátis já tem um evento por semana
        }
        let fim = s.ini + 7 * DIA;
        let mut texto = format!(
            "Semana de {} a {}: {} aposta{}, resultado {}",
            dia_mes(s.ini),
            dia_mes(fim - DIA),
            s.n,
            if s.n == 1 { "" } else { "s" },
            reais_sinal(s.res)
        );
        if s.clv_n > 0 {
            let medio = pct_sinal(s.clv_s / s.clv_n as f64);
            texto += &format!("; CLV médio de {medio} ({} de {} acima do fechamento)", s.clv_pos, s.clv_n);
        }
        self.avisar(Some(ev), fim, "resumo", texto + ".");
    }

    /// `casa_padrao`: a casa comum, se ainda não houve aposta.
    pub fn extra(&self, casa_padrao: Option<&str>) -> Map<String, Value> {
        let a = &self.e.acc;
        let mais_usada = primeiro_maior(self.e.casas.iter(), |x| *x.1 as f64).map(|x| x.0.as_str());
        let casa = mais_usada
            .or(casa_padrao)
            .map(|c| if c.starts_with("Betano") { c.to_string() } else { format!("{c} (no lugar da Betano)") });
        let mut x = super::leitura::objeto(json!({"apostas": a.n as i64, "acerto": media(a.ganhas, a.n, 4),
            "roi": media(a.resultado, a.apostado, 4), "oddMedia": media(a.odd_s, a.n, 3),
            "clvMedio": media(a.clv_s, a.clv_n, 4), "clvPositivo": media(a.clv_pos, a.clv_n, 4),
            "piorSequencia": a.pior as i64, "fonteSoft": casa, "anuladas": a.anuladas as i64,
            "devolvidas": a.devolvidas as i64}));
        if self.gratis() {
            x.insert("ganhoGratis".into(), json!(arred(a.resultado, 2)));
            return x;
        }
        x.insert("acertoEmpate".into(), json!(media(a.inv_s, a.inv_n, 4)));
        if !self.e.rec.is_empty() {
            x.insert("recortes".into(), self.recortes());
            if let Some(desde) = self.e.rec_desde {
                x.insert("recortesDesde".into(), json!(desde));
            }
        }
        x
    }
}

/// As seleções com a odd dentro da faixa: (seleção, odd, chance justa).
fn na_faixa(m: &Mercado, (lo, hi): (f64, f64)) -> impl Iterator<Item = (usize, f64, f64)> {
    let odds = m.odds.iter().zip(&m.justa).enumerate();
    odds.filter_map(move |(s, (o, p))| Some((s, o.filter(|v| *v != 0.0 && *v >= lo && *v <= hi)?, *p)))
}

/// A melhor aposta grátis entre os jogos (o maior valor esperado) e quanto ela vale.
pub fn melhor_gratis<'a>(jogos: impl IntoIterator<Item = &'a Jogo>) -> Option<(f64, Aposta)> {
    let todas = jogos.into_iter().flat_map(|j| j.mercados().map(move |(mk, m)| (j, mk, m)));
    let candidatas = todas.flat_map(|(j, mk, m)| na_faixa(m, GRATIS_FAIXA).map(move |x| (j, mk, m, x)));
    let vale = |x: &(&Jogo, Mk, &Mercado, (usize, f64, f64))| ev_gratis(GRATIS_VALOR, x.3.1, x.3.2);
    let melhor = primeiro_maior(candidatas, vale)?;
    let ap = Aposta::no_jogo(melhor.0, melhor.1, melhor.2, melhor.3.0, GRATIS_VALOR);
    Some((vale(&melhor), Aposta { g: true, ..ap }))
}
