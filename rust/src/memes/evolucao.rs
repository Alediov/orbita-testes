//! A Evolução das Memecoins (docs/regras/memes_evolucao.md): a espécie "caçada", apostar US$ 10 em cada lançamento que
//! passa nos filtros, refeita por um banco compacto dos tokens analisados.

use super::curva::{Custos, Lugar, entrar, sair};
use super::regras::{APOSTA, ESPERA, Lancado, MIN, Vela, preco_em};
use super::sinais::Token;
use super::textos::{AVISOS_EVOLUCAO, Entra, FRASE_EVOLUCAO};
use super::visto::{BUNDLE_MIN, vela_em_outra_moeda};
use crate::conta::{CAPITAL, Cdi, Resumo, cdi_ano_da_serie};
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Estado, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, arred_int, maior};
use crate::tempo::{Dia, dia_num};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const VERSAO: i64 = 1;
/// Minutos: a entrada só na 1ª hora do token.
const JANELA: i64 = 60;
/// Minutos de velas guardados de cada token.
const VELAS_MIN: i64 = 120;
/// No laboratório, menos apostas que isso = sem nota.
const MIN_APOSTAS: i64 = 20;
const MIN_DIAS_LAB: i64 = 14;
/// Minutos: segura até as 24 h.
const TEMPO_24H: i64 = 1440;
const ESPECIE: &str = include_str!("especie.json");

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estados {
    cacada: DaCacada,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct DaCacada {
    evolucao: Option<Estado>,
}

/// Um token no banco, em 15 números. Os preços são múltiplos do lançamento, e −1 é "não se sabe": quando, o preço do
/// lançamento (SOL), o de depois do bundle, o minuto da graduação, o SOL em US$, o custo de rede, o preço e a liquidez
/// (US$) em 24 h, o RugCheck, a parte do criador e dos 10 maiores, o bundle, tem redes, carteira nova e as velas das 2
/// primeiras horas (o minuto, abre, máxima, mínima, fecha…).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Registro(
    i64,
    f64,
    f64,
    i64,
    f64,
    f64,
    f64,
    i64,
    Option<String>,
    f64,
    f64,
    i64,
    i64,
    i64,
    #[serde(serialize_with = "enxutos")] Vec<f64>,
);

/// Os inteiros sem o ".0": são muitos.
fn enxutos<S: Serializer>(xs: &[f64], s: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    #[serde(untagged)]
    enum N {
        I(i64),
        F(f64),
    }
    s.collect_seq(xs.iter().map(|x| if x.fract() == 0.0 && x.abs() < 1e15 { N::I(*x as i64) } else { N::F(*x) }))
}

/// `n` algarismos que contam.
fn algarismos(x: f64, n: usize) -> f64 {
    format!("{x:.*e}", n - 1).parse().unwrap_or(x)
}

impl Registro {
    pub fn novo(tok: &Token, l: &Lancado, velas: &[Vela], sol: f64, rede: f64) -> Self {
        let sg = tok.sg.clone().unwrap_or_default();
        let sim_ou_nao = |x: Option<bool>| x.map_or(-1, i64::from);
        let minuto = |t: i64| (t - l.t).div_euclid(MIN);
        let no_comeco = velas.iter().filter(|v| (0..=VELAS_MIN).contains(&minuto(v.t)));
        let vela = |v: &Vela| {
            let p = [v.abre, v.maxima, v.minima, v.fecha].map(|x| algarismos(x / l.p0, 6));
            [minuto(v.t) as f64, p[0], p[1], p[2], p[3]]
        };
        Registro(
            l.t,
            algarismos(l.p0, 6),
            algarismos(l.depois_do_bundle.unwrap_or(l.p0) / l.p0, 4),
            l.graduacao.map_or(-1, minuto),
            algarismos(sol, 5),
            algarismos(rede, 4),
            l.p24.map_or(-1.0, |p| algarismos(p / l.p0, 6)),
            arred_int(l.liquidez.unwrap_or(0.0)),
            tok.rc.clone(),
            algarismos(tok.cr, 3),
            sg.con.map_or(-1.0, |x| algarismos(x, 3)),
            sg.bd.unwrap_or(-1),
            sim_ou_nao(sg.rd),
            sim_ou_nao(sg.nv),
            no_comeco.flat_map(vela).collect(),
        )
    }

    /// As velas eram de um par em outra moeda (até 22/12/2026)?
    pub fn em_outra_moeda(&self) -> bool {
        vela_em_outra_moeda(self.14.chunks_exact(5).map(|v| v[2]).reduce(maior), self.6)
    }
}

/// Um registro aberto, com os preços em SOL por token.
struct Aberto<'a> {
    r: &'a Registro,
    dia: Dia,
    lancado: Lancado,
    velas: Vec<Vela>,
}

impl<'a> Aberto<'a> {
    fn novo(r: &'a Registro) -> Self {
        let (t, p0) = (r.0, r.1);
        let vela = |v: &[f64]| Vela {
            t: t + v[0] as i64 * MIN,
            abre: v[1] * p0,
            maxima: v[2] * p0,
            minima: v[3] * p0,
            fecha: v[4] * p0,
        };
        let lancado = Lancado {
            t,
            p0,
            depois_do_bundle: Some(r.2 * p0),
            graduacao: (r.3 >= 0).then_some(t + r.3 * MIN),
            p24: (r.6 >= 0.0).then_some(r.6 * p0),
            liquidez: (r.7 != 0).then_some(r.7 as f64),
        };
        Aberto { r, dia: dia_num(t), lancado, velas: r.14.chunks_exact(5).map(vela).collect() }
    }

    fn sol(&self) -> f64 {
        self.r.4
    }

    fn rede(&self) -> f64 {
        self.r.5
    }
}

/// Os genes de uma versão, lidos. Num filtro ligado, o token sem o sinal anotado fica de fora.
struct Regra {
    entra: Entra,
    rugcheck: bool,
    /// a parte máxima do criador e dos 10 maiores (1 = sem filtro)
    criador: f64,
    donos: f64,
    sem_bundle: bool,
    com_redes: bool,
    criador_velho: bool,
    /// multiplicador e fração da entrada (0 = sem)
    alvo: f64,
    stop: f64,
    tempo: i64,
}

impl Regra {
    fn nova(g: &Genes) -> Self {
        let num = |k: &str| g.get(k).and_then(numero).unwrap_or(0.0);
        let sim = |k: &str| num(k) != 0.0;
        Regra {
            entra: match g.get("entra").and_then(Value::as_str) {
                Some("min5") => Entra::Min5,
                Some("momento") => Entra::Momento,
                _ => Entra::Min1,
            },
            rugcheck: sim("rc"),
            criador: num("criador"),
            donos: num("donos"),
            sem_bundle: sim("bundle"),
            com_redes: sim("redes"),
            criador_velho: sim("velha"),
            alvo: num("alvo"),
            stop: num("stop"),
            tempo: num("tempo") as i64,
        }
    }

    fn passa(&self, r: &Registro) -> bool {
        let Registro(.., rc, criador, donos, bundle, redes, nova, _) = r;
        !(self.rugcheck && rc.as_deref() != Some("ok")
            || self.criador < 1.0 && *criador > self.criador
            || self.donos < 1.0 && !(0.0..=self.donos).contains(donos)
            || self.sem_bundle && !(0..BUNDLE_MIN).contains(bundle)
            || self.com_redes && *redes != 1
            || self.criador_velho && *nova != 0)
    }

    /// O resultado (US$) de uma aposta de US$ 10, ou None se a regra não entrou.
    fn apostar(&self, x: &Aberto) -> Option<f64> {
        let (tok, velas, sol, rede) = (&x.lancado, &x.velas, x.sol(), x.rede());
        // depois da 1ª hora, faltam velas para saber
        let (em, pe) = tok.entrada(self.entra, velas).filter(|e| e.0 <= tok.t + JANELA * MIN && e.1 > 0.0)?;
        let lugar = |t: i64| Lugar::em(t, tok.graduacao);
        let mut custos = Custos::default();
        let gasto = APOSTA / sol;
        let q = entrar(gasto, pe, lugar(em), rede, &mut custos);
        let segura = self.tempo == TEMPO_24H;
        let fim = em + if segura { JANELA } else { self.tempo } * MIN;
        // dentro de uma vela, a pior hipótese: o stop antes do alvo
        let saiu = velas.iter().filter(|v| v.t > em && v.t <= fim).find_map(|v| {
            if self.stop != 0.0 && v.minima <= pe * self.stop {
                Some((v.t, pe * self.stop))
            } else {
                (self.alvo != 0.0 && v.maxima >= pe * self.alvo).then_some((v.t, pe * self.alvo))
            }
        });
        let recebido = match saiu {
            None if segura => {
                let t = em + ESPERA;
                let p = tok.p24.unwrap_or_else(|| preco_em(velas, t, pe));
                tok.sair_em_24h(q, p, (t, sol), rede, &mut custos)
            }
            _ => {
                let (t, p) = saiu.unwrap_or_else(|| (fim, preco_em(velas, fim, pe)));
                sair(q, p, lugar(t), rede, &mut custos)
            }
        };
        Some((recebido - gasto) * sol)
    }

    fn descrever(&self) -> String {
        let br = |x: f64| format!("{}", algarismos(x, 6)).replace('.', ",");
        let pc = |x: f64| br(x * 100.0) + "%";
        let entra = match self.entra {
            Entra::Min5 => "5º minuto",
            Entra::Momento => "aos 60 SOL",
            _ => "1º minuto",
        };
        let sim_ou_nao = [
            (self.rugcheck, "RugCheck"),
            (self.sem_bundle, "sem bundle"),
            (self.com_redes, "com redes"),
            (self.criador_velho, "criador antigo"),
        ];
        let mut filtros: Vec<String> = sim_ou_nao.iter().filter(|x| x.0).map(|x| x.1.into()).collect();
        filtros.extend((self.criador < 1.0).then(|| format!("criador ≤ {}", pc(self.criador))));
        filtros.extend((self.donos < 1.0).then(|| format!("10 maiores ≤ {}", pc(self.donos))));
        let mut sai = vec![];
        sai.extend((self.alvo != 0.0).then(|| format!("{}×", br(self.alvo))));
        sai.extend((self.stop != 0.0).then(|| format!("−{}", pc(1.0 - self.stop))));
        sai.push(if self.tempo == TEMPO_24H { "24 h".into() } else { format!("{} min", self.tempo) });
        let separa = if filtros.is_empty() { "" } else { " + " };
        format!("{entra}{separa}{} · sai em {}", filtros.join(", "), sai.join(" / "))
    }
}

struct Banco<'a> {
    /// do mais antigo para o mais novo
    tokens: Vec<Aberto<'a>>,
    min_apostas: i64,
}

impl Dados for Banco<'_> {
    fn tem_dados(&self) -> bool {
        !self.tokens.is_empty()
    }

    fn primeiro(&self) -> Option<Dia> {
        self.tokens.first().map(|x| x.dia)
    }

    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let regra = Regra::nova(genes);
        let ate_hoje = &self.tokens[..self.tokens.partition_point(|x| x.dia <= hoje)];
        let (mut saldo, mut pico, mut queda) = (CAPITAL, CAPITAL, 0.0);
        let (mut por_dia, mut ops, mut acertos, mut custos) = (BTreeMap::from([(inicio, CAPITAL)]), 0, 0, 0.0);
        for x in ate_hoje.iter().filter(|x| x.dia >= inicio && regra.passa(x.r)) {
            let Some(ganho) = regra.apostar(x) else { continue };
            if saldo < APOSTA {
                break; // sem dinheiro para apostar
            }
            saldo += ganho;
            ops += 1;
            acertos += i64::from(ganho > 0.0);
            custos += 2.0 * x.rede() * x.sol();
            por_dia.insert(x.dia, saldo);
            pico = maior(pico, saldo);
            queda = maior(queda, if pico > 0.0 { 1.0 - saldo / pico } else { 0.0 });
        }
        // o último dia com amostra
        if let Some(ultimo) = ate_hoje.last().map(|x| x.dia).filter(|d| por_dia.keys().all(|k| k < d)) {
            por_dia.insert(ultimo, saldo);
        }
        let extras = json!({"membros": [], "resolvidas": ops, "acertos": acertos, "custos": arred(custos, 2)});
        ContaRefeita {
            serie: por_dia.into_iter().map(|(d, v)| (d, arred(v, 2))).collect(),
            retorno: arred(saldo / CAPITAL - 1.0, 5),
            pior_queda: arred(queda, 4),
            ops,
            montou: ops >= self.min_apostas,
            extras: extras.as_object().cloned().unwrap_or_default(),
        }
    }
}

/// O laboratório e a liga da Caçada. Null enquanto não há tokens no banco.
pub fn avancar(
    estados: &mut Estados,
    registros: &[Registro],
    (agora, exemplo): (i64, bool),
    cdi: &Cdi,
    log: &mut Vec<String>,
) -> Value {
    let mut banco = Banco {
        tokens: registros.iter().map(Aberto::novo).collect(),
        min_apostas: if exemplo { 3 } else { MIN_APOSTAS },
    };
    banco.tokens.sort_by_key(|x| x.lancado.t);
    if !banco.tem_dados() {
        return Value::Null;
    }
    let genes_json: Value = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let esp: Especie = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let semente = |mudancas: &[(&'static str, Value)]| esp.com(&[&[("rc", json!(false))], mudancas].concat());
    let df = Definicao {
        versao: VERSAO,
        especie: &esp,
        genes_json: &genes_json["genes"],
        nome_controle: "1º minuto + RugCheck",
        da_liga: "das caçadas",
        rotulo: "memecoins",
        controle: esp.com(&[]),
        sementes: vec![
            ("min1", semente(&[])),
            ("min5", semente(&[("entra", json!("min5"))])),
            ("momento", semente(&[("entra", json!("momento"))])),
            ("segura", semente(&[("alvo", json!(0)), ("stop", json!(0)), ("tempo", json!(TEMPO_24H))])),
        ],
        descrever: &|g| Regra::nova(g).descrever(),
    };
    let p = if exemplo {
        Parametros::de_exemplo()
    } else {
        Parametros { min_dias_lab: MIN_DIAS_LAB, ..Parametros::reais() }
    };
    let ano = cdi_ano_da_serie(cdi, super::CDI_PADRAO);
    let estado = &mut estados.cacada.evolucao;
    let mut ev = Evolucao::nova(estado.take(), &df, agora, p);
    ev.rodar(&banco, &mut |x| log.push(x));
    let metricas = |r: Resumo| r.com_metricas(cdi, ano);
    let mut out = ev.resumo(&banco, ("memes", "Memecoins"), FRASE_EVOLUCAO, &AVISOS_EVOLUCAO, &metricas);
    *estado = Some(ev.estado());
    out["regras"]["tokens"] = json!(banco.tokens.len());
    out["regras"]["aposta"] = json!(APOSTA);
    out
}

#[cfg(test)]
mod testes {
    use super::super::regras::testes::{P0, T0, velas};
    use super::super::visto::Sinais;
    use super::*;

    fn registro(rc: &str, bd: Option<i64>, multiplos: &[f64]) -> Registro {
        let sg = Some(Sinais { bd, ..Default::default() });
        let tok = Token { rc: Some(rc.into()), cr: 0.0312, sg, ..Default::default() };
        let l = Lancado { t: T0, p0: P0, p24: Some(P0 * 0.5), ..Default::default() };
        Registro::novo(&tok, &l, &velas(multiplos.iter().copied()), 100.0, 0.001)
    }

    #[test]
    fn os_filtros_e_a_saida() {
        let esp: Especie = serde_json::from_str(ESPECIE).unwrap();
        let sobe: Vec<f64> = (0..40).map(|i| 1.0 + 0.1 * f64::from(i)).collect();
        let banco = [registro("ok", Some(0), &sobe), registro("alto", None, &sobe), registro("ok", Some(3), &[1.0; 9])];
        assert!(serde_json::to_string(&banco[2]).unwrap().contains("[1,1,1,1,1,2,1")); // sem ".0"
        let dados = Banco { tokens: banco.iter().map(Aberto::novo).collect(), min_apostas: 1 };
        let d = dia_num(T0);
        let ops = |m: &[(&str, Value)]| dados.simular(&esp.com(m), d - 1, d).ops;
        assert_eq!((ops(&[]), ops(&[("rc", json!(false))]), ops(&[("bundle", json!(true))])), (2, 3, 1));
        assert_eq!((ops(&[("criador", json!(0.02))]), ops(&[("redes", json!(true))])), (0, 0));
        assert_eq!(ops(&[("entra", json!("momento"))]), 1);
        let r = dados.simular(&esp.com(&[]), d - 1, d);
        assert!(r.serie.len() == 2 && r.extras["acertos"] == 1);
        assert_eq!(dados.simular(&esp.com(&[]), d - 9, d - 1).serie, [(d - 9, 1000.0)]);
    }

    #[test]
    fn o_texto_das_regras() {
        let esp: Especie = serde_json::from_str(ESPECIE).unwrap();
        let texto = |m: &[(&str, Value)]| Regra::nova(&esp.com(m)).descrever();
        assert_eq!(texto(&[]), "1º minuto + RugCheck · sai em 2× / −50% / 30 min");
        let m = [
            ("rc", json!(false)),
            ("criador", json!(0.05)),
            ("alvo", json!(1.5)),
            ("stop", json!(0)),
            ("tempo", json!(1440)),
        ];
        assert_eq!(texto(&m), "1º minuto + criador ≤ 5% · sai em 1,5× / 24 h");
    }
}
