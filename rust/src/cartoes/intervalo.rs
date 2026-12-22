//! As contas do intervalo: R$ 20 por aposta em cada método, na odd que a casa pagava na hora (o robô do intervalo a
//! guardou), liquidada pelo que a ESPN conta do jogo.

use super::lances::rx;
use super::resumo::{mediana, wilson};
use super::{GUARDA_DIAS, nome_da_liga};
use crate::apostas::nomes::mesmo_time;
use crate::intervalo::{Captura, Foto};
use crate::num::{arred, primeiro_maior, soma};
use crate::tempo::{DIA, HORA};
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

const VALOR: f64 = 20.0;
/// Jogos de antes para a mediana dos chutes valer.
const MIN_MEDIANA: usize = 10;
const CONTAS: [(&str, &str, &str); 8] = [
    ("cartL", "Mais cartões que a linha da casa", "0 cartão no 1º tempo"),
    ("cart15", "Mais de 1,5 cartão no 2º tempo", "0 cartão no 1º tempo"),
    ("cart25", "Mais de 2,5 cartões no 2º tempo", "0 cartão no 1º tempo"),
    ("escL", "Mais escanteios que a linha da casa", "todos os jogos"),
    ("esc35", "Mais de 3,5 escanteios no 2º tempo", "todos os jogos"),
    ("gol2t", "Gol no 2º tempo", "0×0 no intervalo"),
    ("gol2tP", "Gol no 2º tempo", "0×0 e mais chutes no 1º que a mediana"),
    ("fim75", "Gol depois dos 75'", "empatado perto dos 75'"),
];

static CARTOES: LazyLock<Regex> = LazyLock::new(|| rx("(?i)card"));
static ESCANTEIOS: LazyLock<Regex> = LazyLock::new(|| rx("(?i)corner"));
static GOLS: LazyLock<Regex> = LazyLock::new(|| rx("(?i)over/under line|match goals|^over/under$|goals over/under"));
/// Os mercados que não são do jogo inteiro.
static FORA: LazyLock<Regex> = LazyLock::new(|| {
    rx("(?i)home|away|team|1st half|first half|2nd half|second half|asian|handicap|european|race|which|extra|3 ?way")
});

impl Foto {
    /// As odds de "mais de" nos mercados do jogo inteiro cujo nome bate com `rx`: (linha, odd).
    fn mais_de(&self, rx: &'static Regex) -> impl Iterator<Item = (f64, f64)> {
        let dele = move |x: &(&String, _)| rx.is_match(x.0) && !FORA.is_match(x.0);
        let linhas = self.m.iter().filter(dele).flat_map(|x| x.1);
        linhas.filter(|x| x.0 == "over").filter_map(|x| Some((x.1?, x.2.filter(|o| *o != 0.0)?)))
    }

    fn odd(&self, rx: &'static Regex, linha: f64) -> Option<f64> {
        self.mais_de(rx).find(|x| (x.0 - linha).abs() < 1e-6).map(|x| x.1)
    }

    /// A linha principal da casa: a de odd mais perto de 2 entre as que não devolvem (x,5).
    fn principal(&self, rx: &'static Regex) -> Option<(f64, f64)> {
        let inteiras = self.mais_de(rx).filter(|x| (x.0.rem_euclid(1.0) - 0.5).abs() <= 1e-6);
        primeiro_maior(inteiras, |x| -(x.1 - 2.0).abs())
    }
}

/// O que o robô do intervalo publica (`intervalo.json`).
#[derive(Default)]
pub struct Robo {
    agora: Value,
    capturas: IndexMap<String, Captura>,
}

impl Robo {
    /// Sem resposta (o robô ainda não rodou), fica vazio.
    pub fn ler(r: Option<Value>) -> Self {
        let r = r.unwrap_or_default();
        let capturas = r["cap"].as_object().into_iter().flatten();
        let ler = |(k, x): (&String, &Value)| Some((k.clone(), Captura::deserialize(x).ok()?));
        Robo { agora: r["agora"].clone(), capturas: capturas.filter_map(ler).collect() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Aposta {
    /// a conta e a odd
    c: String,
    o: f64,
    /// ganhou?
    g: bool,
    ms: i64,
    jogo: String,
    liga: String,
    t: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    /// "jogo:conta" → a aposta
    ap: IndexMap<String, Aposta>,
}

impl super::Estado {
    /// Faz e liquida as apostas do intervalo nos jogos que a ESPN já contou: no máximo uma por jogo e conta.
    pub fn apostar_no_intervalo(&mut self, robo: &Robo) {
        let mut chutes: Vec<(i64, i64)> =
            self.jogos.values().filter_map(|j| Some((j.inicio, j.gols.as_ref()?[5]?))).collect();
        chutes.sort_unstable();
        for (k, cap) in &robo.capturas {
            let e_ele = |j: &&super::Jogo| {
                (j.inicio - cap.ms).abs() <= 3 * HORA && mesmo_time(&j.casa, &cap.c) && mesmo_time(&j.fora, &cap.f)
            };
            let Some(j) = self.jogos.values().find(e_ele) else { continue };
            let ap = &mut self.intervalo.ap;
            let mut apostar = |c: &str, odd: Option<f64>, g: bool, t: Option<i64>| {
                let chave = format!("{k}:{c}");
                let Some(o) = odd.filter(|o| *o > 1.0 && !ap.contains_key(&chave)) else { return };
                let jogo = format!("{} × {}", j.casa, j.fora);
                let a = Aposta { c: c.into(), o: arred(o, 3), g, ms: j.inicio, jogo, liga: j.liga.clone(), t };
                ap.insert(chave, a);
            };
            if let Some(ht) = &cap.ht {
                let no_2o = j.no_2o() as f64;
                if j.no_1o() == 0 {
                    if let Some((linha, o)) = ht.principal(&CARTOES) {
                        apostar("cartL", Some(o), no_2o > linha, ht.t);
                    }
                    apostar("cart15", ht.odd(&CARTOES, 1.5), no_2o > 1.5, ht.t);
                    apostar("cart25", ht.odd(&CARTOES, 2.5), no_2o > 2.5, ht.t);
                }
                let [e1, e2, _, _, total, ..] = j.narracao.unwrap_or_default();
                if let (Some(total), Some((linha, o))) = (total, ht.principal(&ESCANTEIOS)) {
                    apostar("escL", Some(o), total as f64 > linha, ht.t);
                }
                if let (Some(e1), Some(e2)) = (e1, e2) {
                    apostar("esc35", ht.odd(&ESCANTEIOS, e1 as f64 + 3.5), e2 as f64 > 3.5, ht.t);
                }
                if let Some([Some(0), Some(g2), .., no_1o]) = j.gols
                    && ht.gols == [Some(0), Some(0)]
                {
                    let o = ht.odd(&GOLS, 0.5);
                    apostar("gol2t", o, g2 > 0, ht.t);
                    let antes: Vec<f64> = chutes.iter().filter(|c| c.0 < j.inicio).map(|c| c.1 as f64).collect();
                    let tipico = mediana(&antes).filter(|_| antes.len() >= MIN_MEDIANA);
                    if tipico.zip(no_1o).is_some_and(|(m, c)| c as f64 > m) {
                        apostar("gol2tP", o, g2 > 0, ht.t);
                    }
                }
            }
            if let (Some(m75), Some([Some(g1), Some(g2), ..])) = (&cap.m75, j.gols)
                && let [Some(a), Some(b)] = m75.gols[..]
                && a == b
            {
                apostar("fim75", m75.odd(&GOLS, (a + b) as f64 + 0.5), g1 + g2 > a + b, m75.t);
            }
        }
        let corte = self.intervalo.ap.values().map(|a| a.ms).max().unwrap_or(0) - GUARDA_DIAS * DIA;
        self.intervalo.ap.retain(|_, a| a.ms >= corte);
    }

    /// O bloco `intervalo`.
    pub(super) fn resumo_do_intervalo(&self, robo: &Robo) -> Value {
        let conta = |(id, nome, quando): (&str, &str, &str)| {
            let mut xs: Vec<&Aposta> = self.intervalo.ap.values().filter(|a| a.c == id).collect();
            xs.sort_by_key(|a| a.ms);
            let (n, k) = (xs.len() as f64, xs.iter().filter(|a| a.g).count());
            let lucro = soma(xs.iter().map(|a| if a.g { VALOR * (a.o - 1.0) } else { -VALOR }));
            let por_aposta = |x: f64, casas| (n > 0.0).then(|| arred(x / n, casas));
            let (lo, hi) = wilson(k, xs.len()).unzip();
            let ultima = |a: &&Aposta| json!({"jogo": a.jogo, "liga": nome_da_liga(&a.liga), "inicio": a.ms, "odd": a.o, "ganhou": a.g});
            json!({"id": id, "nome": nome, "quando": quando, "apostas": xs.len(), "ganhas": k,
                "acerto": por_aposta(k as f64, 4), "lo": lo.map(|x| arred(x, 4)), "hi": hi.map(|x| arred(x, 4)),
                "empate": por_aposta(soma(xs.iter().map(|a| 1.0 / a.o)), 4),
                "oddMedia": por_aposta(soma(xs.iter().map(|a| a.o)), 3), "lucro": arred(lucro, 2),
                "apostado": arred(VALOR * n, 2), "roi": (n > 0.0).then(|| arred(lucro / (VALOR * n), 4)),
                "ultimas": xs.iter().rev().take(6).map(ultima).collect::<Vec<_>>()})
        };
        let mut mercados: IndexMap<&str, i64> = IndexMap::new();
        for nome in robo.capturas.values().filter_map(|c| c.ht.as_ref()).flat_map(|h| h.m.keys()) {
            *mercados.entry(nome).or_default() += 1;
        }
        let mut mercados: Vec<_> = mercados.into_iter().collect();
        mercados.sort_by_key(|x| -x.1);
        mercados.truncate(12);
        json!({"valor": VALOR, "robo": robo.agora,
            "capturas": robo.capturas.values().filter(|c| c.ht.is_some()).count(),
            "m75": robo.capturas.values().filter(|c| c.m75.is_some()).count(),
            "mercados": mercados, "contas": CONTAS.map(conta)})
    }
}
