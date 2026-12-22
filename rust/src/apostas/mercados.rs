//! As odds da OddsPapi: o histórico de preços de cada casa num jogo e as contas sobre ele.

use super::conta::{Jogo, Mercado};
use super::leitura::{cheio, instante, num, num_texto, pega, pega_texto};
use super::nomes::norm;
use super::regras::{Mk, Placar, sem_margem, todos};
use crate::num::{arred, soma};
use crate::tempo::HORA;
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A aposta é feita com o preço de 6 h antes, ou o último até 1 h antes.
pub const ANTES_H: i64 = 6;
pub const ULTIMO_H: i64 = 1;
/// Quantos pedaços de uma resposta se olham atrás de uma casa.
const MAX_PEDACOS: usize = 20_000;

/// Os preços publicados de uma seleção, em ordem: (instante, odd).
pub type Historico = Vec<(i64, f64)>;

/// Os mercados inteiros (com preço em todas as seleções) de uma casa num jogo.
#[derive(Clone, Debug, Default)]
pub struct Precos {
    pub resultado: Option<Vec<Historico>>,
    pub gols: Option<Vec<Historico>>,
    pub ambas: Option<Vec<Historico>>,
}

impl Precos {
    pub fn vazio(&self) -> bool {
        self.resultado.is_none() && self.gols.is_none() && self.ambas.is_none()
    }

    pub fn de(&self, mk: Mk) -> Option<&[Historico]> {
        match mk {
            Mk::Resultado => self.resultado.as_deref(),
            Mk::Ou => self.gols.as_deref(),
            Mk::Btts => self.ambas.as_deref(),
            _ => None,
        }
    }
}

/// O último preço publicado até `t`.
pub fn preco_em(hist: &[(i64, f64)], t: i64) -> Option<f64> {
    hist.iter().take_while(|x| x.0 <= t).last().map(|x| x.1)
}

pub fn precos_em(hists: &[Historico], t: i64) -> Vec<Option<f64>> {
    hists.iter().map(|h| preco_em(h, t)).collect()
}

/// `t` e os instantes entre `t` e `ate` em que algum dos preços mudou, em ordem.
pub fn momentos<'a>(hists: impl IntoIterator<Item = &'a Historico>, t: i64, ate: i64) -> BTreeSet<i64> {
    let mudancas = hists.into_iter().flatten().map(|x| x.0).filter(|x| *x > t && *x < ate);
    std::iter::once(t).chain(mudancas).collect()
}

/// A dupla chance e o empate anula pelos preços do 1X2 da casa, a cada mudança em que os três existem.
pub fn sintetico(mk: Mk, hists: &[Historico]) -> Option<Vec<Historico>> {
    let mut out = vec![Historico::new(); if mk == Mk::Dupla { 3 } else { 2 }];
    let instantes: BTreeSet<i64> = hists.iter().flatten().map(|x| x.0).collect();
    for t in instantes {
        let Some(o) = todos(&precos_em(hists, t)) else { continue };
        for (s, h) in out.iter_mut().enumerate() {
            let odd = odd_sintetica(mk, s, &o);
            if odd > 1.0 {
                h.push((t, arred(odd, 4)));
            }
        }
    }
    out.iter().all(|h| !h.is_empty()).then_some(out)
}

fn odd_sintetica(mk: Mk, s: usize, o: &[f64]) -> f64 {
    match mk {
        Mk::Dnb => o[2 * s] * (1.0 - 1.0 / o[1]),
        _ => 1.0 / soma((0..3).filter(|r| mk.cobre(s, *r)).map(|r| 1.0 / o[r])),
    }
}

// ---------------------------------------------------------------------------------------------- a resposta
fn composto(x: &Value) -> bool {
    x.is_object() || x.is_array()
}

/// O pedaço da resposta que é da casa `slug`, em qualquer profundidade.
pub fn no_da_casa<'a>(r: &'a Value, slug: &str) -> Option<&'a Value> {
    let mut pilha = vec![r];
    for _ in 0..MAX_PEDACOS {
        match pilha.pop()? {
            x @ Value::Object(o) => {
                if let Some((_, v)) = o.iter().find(|(k, v)| k.to_lowercase() == slug && composto(v)) {
                    return Some(v);
                }
                let nome = ["bookmaker", "bookmakerSlug", "slug"].iter().map(|k| &x[*k]).find(|v| cheio(v));
                if nome.and_then(Value::as_str).is_some_and(|n| n.to_lowercase() == slug) {
                    return Some(x);
                }
                pilha.extend(o.values().filter(|v| composto(v)));
            }
            Value::Array(l) => pilha.extend(l.iter().filter(|v| composto(v))),
            _ => {}
        }
    }
    None
}

const DE_PRECO: [&str; 4] = ["price", "odds", "decimalOdds", "odd"];
const DE_HORA: [&str; 9] =
    ["createdAt", "changedAt", "updatedAt", "timestamp", "time", "ts", "t", "lastUpdate", "date"];

/// Os preços com hora de qualquer lugar dentro de `x`, em ordem e sem repetir.
fn historico(x: &Value) -> Historico {
    let (mut out, mut pilha) = (Historico::new(), vec![x]);
    while let Some(y) = pilha.pop() {
        match y {
            Value::Object(o) => {
                let preco = DE_PRECO.iter().filter_map(|k| o.get(*k)).find(|v| !composto(v)).and_then(num);
                let hora = DE_HORA.iter().find_map(|k| o.get(*k)).and_then(instante);
                match (preco.filter(|p| *p > 1.0), hora) {
                    (Some(p), Some(t)) => out.push((t, p)),
                    _ => pilha.extend(o.values().filter(|v| composto(v))),
                }
            }
            Value::Array(l) => pilha.extend(l.iter().filter(|v| composto(v))),
            _ => {}
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out.dedup();
    out
}

/// Os itens (id, valor) de um objeto pela chave ou de uma lista pelo campo de id.
fn com_id(d: &Value) -> Vec<(String, &Value)> {
    match d {
        Value::Object(o) => o.iter().filter(|x| composto(x.1)).map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(l) => {
            let id = |i: usize, v: &Value| match pega(v, &["marketId", "outcomeId", "id"]) {
                Some(x) if cheio(x) => super::leitura::em_texto(x),
                _ => i.to_string(),
            };
            l.iter().enumerate().filter(|x| x.1.is_object()).map(|(i, v)| (id(i, v), v)).collect()
        }
        _ => vec![],
    }
}

/// O pedaço da casa onde ficam os mercados.
fn dos_mercados(no: &Value) -> &Value {
    if composto(&no["markets"]) { &no["markets"] } else { no }
}

/// Os ids dos mercados que vieram, para o log.
pub fn ids(no: Option<&Value>) -> Vec<String> {
    no.map_or(vec![], |n| com_id(dos_mercados(n)).into_iter().map(|x| x.0).collect())
}

/// O handicap ou a linha de gols.
fn linha(d: &Value) -> Option<f64> {
    ["handicap", "line", "points", "total", "hdp"].iter().find_map(|k| num(&d[*k]))
}

const DO_RESULTADO: [&str; 10] = [
    "1x2",
    "full time result",
    "fulltime result",
    "match result",
    "match winner",
    "1x2 full time",
    "resultado final",
    "three way",
    "3 way",
    "moneyline 3 way",
];
const DE_AMBAS: [&str; 4] = ["both teams to score", "btts", "both teams score", "ambas marcam"];
const DE_GOLS: [&str; 7] = ["over under", "over/under", "total goals", "totals", "total", "goals over under", "gols"];

/// Os mercados que o papel entende, do pedaço de uma casa. A OddsPapi manda só os ids (101 = 1X2, 1010 = mais/menos de
/// 2,5 gols, 104 = ambas marcam); os nomes servem se ela mudar.
pub fn mercados(no: Option<&Value>) -> Precos {
    let mut out = Precos::default();
    for (id, m) in no.map_or(vec![], |n| com_id(dos_mercados(n))) {
        let saidas = &m["outcomes"];
        if !m.is_object() || !composto(saidas) {
            continue;
        }
        let nome = norm(&pega_texto(m, &["marketName", "name", "market"]));
        let tem = |partes: &[&str]| partes.iter().any(|p| nome.contains(p));
        // cada seleção pelo id dela ou, sem ele, pelo nome
        let ler = |ids: &[&str], pelo_nome: &dyn Fn(&Value, &str) -> Option<usize>| -> Option<Vec<Historico>> {
            let mut h = vec![Historico::new(); ids.len()];
            for (oid, o) in com_id(saidas) {
                let on = norm(&pega_texto(o, &["outcomeName", "name", "label"]));
                if let Some(i) = ids.iter().position(|x| *x == oid).or_else(|| pelo_nome(o, &on)) {
                    h[i] = historico(o);
                }
            }
            h.iter().all(|x| !x.is_empty()).then_some(h)
        };
        if out.resultado.is_none() && (id == "101" || DO_RESULTADO.contains(&nome.as_str())) {
            out.resultado = ler(&["101", "102", "103"], &|_, n| match n {
                "1" | "home" | "casa" => Some(0),
                "x" | "draw" | "empate" => Some(1),
                "2" | "away" | "fora" => Some(2),
                _ => None,
            });
        } else if out.ambas.is_none() && (id == "104" || tem(&DE_AMBAS)) && !tem(&["half", "1st", "2nd"]) {
            out.ambas = ler(&["104", "105"], &|_, n| match n {
                "yes" | "sim" | "y" => Some(0),
                "no" | "nao" | "n" => Some(1),
                _ => None,
            });
        } else if out.gols.is_none() && id == "1010" {
            out.gols = ler(&["1010", "1011"], &|_, _| None);
        } else if out.gols.is_none() && tem(&DE_GOLS) && !tem(&["corner", "card", "half", "1st"]) {
            let do_mercado = linha(m).or(nome.contains("2 5").then_some(2.5));
            out.gols = ler(&["", ""], &|o, n| {
                let comeca = |p: &[&str]| p.iter().any(|x| n.starts_with(x));
                match linha(o).or(do_mercado) {
                    Some(2.5) if comeca(&["over", "mais", "acima"]) => Some(0),
                    Some(2.5) if comeca(&["under", "menos", "abaixo"]) => Some(1),
                    _ => None,
                }
            });
        }
    }
    out
}

const GOLS_DE: [(&str, &str); 6] = [
    ("participant1Score", "participant2Score"),
    ("homeScore", "awayScore"),
    ("home_score", "away_score"),
    ("participant1", "participant2"),
    ("home", "away"),
    ("p1", "p2"),
];

/// O placar de um jogo da lista, se a resposta o trouxer, em algum dos formatos conhecidos.
pub fn placar(x: &Value) -> Option<Placar> {
    placar_ate(x, 4)
}

fn placar_ate(x: &Value, fundo: usize) -> Option<Placar> {
    if fundo == 0 || !x.is_object() {
        return None;
    }
    let gols = |k: &str| num(&x[k]).filter(|g| *g >= 0.0 && g.fract() == 0.0).map(|g| g as i64);
    let em_texto = |k: &str| {
        let (a, b) = x[k].as_str()?.split_once(['-', ':', 'x', '×'])?;
        let so_numeros = |s: &str| s.trim().bytes().all(|b| b.is_ascii_digit());
        let n = |s: &str| num_texto(s).filter(|_| so_numeros(s)).map(|g| g as i64);
        Some([n(a)?, n(b)?])
    };
    let dentro = ["scores", "fullTime", "fulltime", "ft", "final", "score", "result", "period0", "regular"];
    let mut achados = GOLS_DE.iter().filter_map(|(a, b)| Some([gols(a)?, gols(b)?]));
    let mut textos = ["score", "result", "ft", "fullTime", "fulltime", "final"].iter().filter_map(|k| em_texto(k));
    achados.next().or_else(|| textos.next()).or_else(|| dentro.iter().find_map(|k| placar_ate(&x[*k], fundo - 1)))
}

// ---------------------------------------------------------------------------------------------- a melhor casa
/// Em cada seleção, a casa que pagava mais a partir de cada instante.
#[derive(Default)]
pub struct Quem(BTreeMap<Mk, Vec<Vec<(i64, String)>>>);

impl Quem {
    /// A casa que pagava mais em `t`.
    pub fn em(&self, mk: Mk, s: usize, t: i64) -> Option<&str> {
        self.0.get(&mk)?.get(s)?.iter().take_while(|x| x.0 <= t).last().map(|x| x.1.as_str())
    }
}

/// A maior odd entre as casas, a cada instante, e de quem ela era.
pub fn melhor_das_casas(dados: &IndexMap<&str, &Precos>) -> (Precos, Quem) {
    let (mut out, mut quem) = (Precos::default(), Quem::default());
    for mk in [Mk::Resultado, Mk::Ou] {
        let casas: Vec<_> = dados.iter().filter_map(|(n, d)| Some((*n, d.de(mk)?))).collect();
        let Some(n) = casas.first().map(|c| c.1.len()) else { continue };
        let (mut hs, mut qs) = (vec![], vec![]);
        for s in 0..n {
            let instantes: BTreeSet<i64> = casas.iter().flat_map(|c| &c.1[s]).map(|x| x.0).collect();
            let (mut h, mut q) = (vec![], vec![]);
            for t in instantes {
                let todas = casas.iter().filter_map(|(nome, c)| Some((preco_em(&c[s], t)?, *nome)));
                // empatou na odd: a última no alfabeto, como o max() do Python
                if let Some((o, nome)) = todas.max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1))) {
                    h.push((t, o));
                    q.push((t, nome.to_string()));
                }
            }
            hs.push(h);
            qs.push(q);
        }
        if mk == Mk::Ou {
            out.gols = Some(hs)
        } else {
            out.resultado = Some(hs)
        }
        quem.0.insert(mk, qs);
    }
    (out, quem)
}

/// O jogo com os preços que existiam 6 h antes (ou até 1 h antes). None se não há preço do 1X2 que sirva.
pub fn jogo_vivo(base: Jogo, pinnacle: &Precos, casa: &Precos) -> Option<Jogo> {
    let ini = base.inicio;
    let ler = |mk| {
        let (ph, sh) = (pinnacle.de(mk)?, casa.de(mk)?);
        let em = |t| Some((t, todos(&precos_em(ph, t))?, precos_em(sh, t))).filter(|x| x.2.iter().any(Option::is_some));
        let (t, da_justa, odds) = [ANTES_H, ULTIMO_H].into_iter().find_map(|h| em(ini - h * HORA))?;
        let fechamento = todos(&precos_em(ph, ini)).and_then(|f| sem_margem(&f));
        Some(Mercado { odds, justa: sem_margem(&da_justa)?, fechamento, da_justa, melhor: None, em: t })
    };
    Some(Jogo { resultado: Some(ler(Mk::Resultado)?), gols: ler(Mk::Ou), ..base })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn h(ps: &[(i64, f64)]) -> Historico {
        ps.to_vec()
    }

    #[test]
    fn acha_os_mercados() {
        let preco = |p: f64, t: i64| json!({"players": {"0": [{"price": p, "createdAt": t}]}});
        let t = 1_797_000_000_000_i64;
        let r = json!({"bookmakers": {"Pinnacle": {"markets": {
            "101": {"outcomes": {"101": preco(2.0, t), "102": preco(3.4, t), "103": preco(4.0, t)}},
            "1010": {"outcomes": {"1010": preco(1.9, t), "1011": preco(1.95, t)}},
            "104": {"outcomes": {"104": preco(1.8, t)}}}}}});
        let p = mercados(no_da_casa(&r, "pinnacle"));
        assert_eq!(p.resultado.as_ref().unwrap()[1], h(&[(t, 3.4)]));
        assert!(p.gols.is_some() && p.ambas.is_none()); // falta o "não"
        assert_eq!(ids(no_da_casa(&r, "pinnacle")), ["101", "1010", "104"]);
        let l = json!([{"bookmaker": "bet365", "markets": [{"id": 7, "name": "Over/Under 2.5", "outcomes": [
            {"name": "Over", "odd": "1,90", "ts": t}, {"name": "Under", "odd": 2.0, "ts": t}]}]}]);
        assert_eq!(mercados(no_da_casa(&l, "bet365")).gols.unwrap()[0], h(&[(t, 1.9)]));
        assert!(no_da_casa(&l, "betano").is_none() && mercados(None).vazio());
    }

    #[test]
    fn placares() {
        for (x, p) in [
            (json!({"participant1Score": 2, "participant2Score": "1"}), Some([2, 1])),
            (json!({"score": " 3 - 0 "}), Some([3, 0])),
            (json!({"scores": {"fullTime": {"home": 1, "away": 1}}}), Some([1, 1])),
            (json!({"home": "Bahia", "away": "Vasco"}), None),
        ] {
            assert_eq!(placar(&x), p, "{x}");
        }
    }

    #[test]
    fn a_melhor_casa() {
        let casa = |o: f64, t: i64| Precos { resultado: Some(vec![h(&[(t, o)]); 3]), ..Default::default() };
        let (a, b) = (casa(2.0, 1), casa(2.1, 5));
        let (m, quem) = melhor_das_casas(&[("Betano", &a), ("Bet365", &b)].into_iter().collect());
        assert_eq!(m.resultado.unwrap()[0], h(&[(1, 2.0), (5, 2.1)]));
        assert_eq!((quem.em(Mk::Resultado, 0, 4), quem.em(Mk::Resultado, 0, 9)), (Some("Betano"), Some("Bet365")));
        assert_eq!((quem.em(Mk::Resultado, 0, 0), quem.em(Mk::Ou, 0, 9)), (None, None));
    }

    #[test]
    fn mercados_do_1x2() {
        let hs = [h(&[(1, 2.0), (3, 2.2)]), h(&[(2, 4.0)]), h(&[(1, 4.0)])];
        let dupla = sintetico(Mk::Dupla, &hs).unwrap();
        assert_eq!((dupla.len(), dupla[0].len()), (3, 2)); // só depois de os três terem preço
        assert!((dupla[0][0].1 - 1.3333).abs() < 1e-12);
        assert_eq!(sintetico(Mk::Dnb, &hs).unwrap()[1], h(&[(2, 3.0), (3, 3.0)]));
        assert_eq!(momentos(&hs, 1, 3).into_iter().collect::<Vec<_>>(), [1, 2]);
    }
}
