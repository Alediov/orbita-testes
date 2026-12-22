//! O sorriso: a volatilidade de cada strike sobre a do índice (DVOL), e o meio spread, medidos na cadeia de cada rodada
//! por delta. Sem medida, a curva padrão.

use super::formula::{ANO, Contrato};
use super::mercado::{Aberta, Prazo, Vivo};
use super::{Lado, Moeda, r};
use crate::num::{arred, crescente, limitar, media};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Quantas medidas ficam guardadas: 10 dias de rodadas.
pub const RODADAS: usize = 40;
/// Sem medida da cadeia: a oferta é o preço teórico menos 3%.
pub const MEIO_SPREAD: f64 = 0.03;
/// Razões fora disto são de uma cadeia estranha.
const RAZAO: std::ops::RangeInclusive<f64> = 0.6..=2.5;
const SPREAD_MAX: f64 = 0.5;

/// delta ("0.15") → razão ou meio spread
type PorDelta = BTreeMap<String, f64>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lados {
    put: PorDelta,
    call: PorDelta,
}

impl Lados {
    fn do_lado(&self, l: Lado) -> &PorDelta {
        if l == Lado::Put { &self.put } else { &self.call }
    }
}

/// A medida de uma rodada.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Medida {
    em: i64,
    /// a volatilidade de comparação: "dvol" ou "atm" (a do strike no dinheiro)
    base: String,
    #[serde(flatten)]
    razao: Lados,
    #[serde(default)]
    spread: Lados,
}

/// A média das últimas medidas de uma moeda.
#[derive(Clone, Debug, Serialize)]
pub struct Resumo {
    n: usize,
    fonte: &'static str,
    de: i64,
    ate: i64,
    #[serde(flatten)]
    razao: Lados,
    spread: Lados,
}

/// Junta os valores por delta e resume cada grupo com 4 casas.
fn por_delta<'a>(xs: impl Iterator<Item = (&'a str, f64)>, resumir: impl Fn(&mut Vec<f64>) -> f64) -> PorDelta {
    let mut grupos: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for (d, v) in xs {
        grupos.entry(d).or_default().push(v);
    }
    grupos.into_iter().map(|(d, mut v)| (d.to_string(), arred(resumir(&mut v), 4))).collect()
}

fn a_do_meio(xs: &mut [f64]) -> f64 {
    xs.sort_by(|a, b| crescente(*a, *b));
    xs[xs.len() / 2]
}

fn deltas() -> impl Iterator<Item = f64> {
    (1..=10).map(|i| f64::from(5 * i) / 100.0)
}

/// O delta da tabela mais perto de `d`.
fn da_tabela(d: f64) -> String {
    let perto = deltas().reduce(|a, b| if (b - d).abs() < (a - d).abs() { b } else { a });
    format!("{:.2}", perto.unwrap_or(d))
}

/// Mede o sorriso no vencimento da semana. None sem cadeia ou sem volatilidade de comparação.
pub fn medir(mk: &Vivo, m: Moeda, t: i64) -> Option<Medida> {
    let venc = super::mercado::escolher_vencimento(mk, m, t, Prazo::Semana)?;
    let dvol = mk.dvol(m);
    let base = dvol.or_else(|| mk.no_dinheiro(m, t))?;
    let (mut razoes, mut spreads) = (vec![], vec![]);
    for o in mk.da_moeda(m).filter(|o| o.venc == venc) {
        let Some(iv) = o.iv else { continue };
        let anos = (o.venc - t) as f64 / ANO;
        let d = Contrato { s: o.s, k: o.k, anos, vol: base, lado: o.lado }.delta();
        if !(0.025..=0.525).contains(&d) {
            continue;
        }
        let k = da_tabela(d);
        if RAZAO.contains(&(iv / base)) {
            razoes.push((o.lado, k.clone(), iv / base));
        }
        if let Aberta { bid: Some(bid), ask: Some(ask), mark: Some(mark), .. } = o
            && *mark > 0.0
        {
            let s = (ask - bid) / 2.0 / mark;
            if (0.0..=SPREAD_MAX).contains(&s) {
                spreads.push((o.lado, k, s));
            }
        }
    }
    let do_lado = |xs: &[(Lado, String, f64)], resumir: &dyn Fn(&mut Vec<f64>) -> f64| {
        let um = |l| por_delta(xs.iter().filter(|x| x.0 == l).map(|x| (x.1.as_str(), x.2)), resumir);
        Lados { put: um(Lado::Put), call: um(Lado::Call) }
    };
    let razao = do_lado(&razoes, &|v| media(v));
    let algo = !(razao.put.is_empty() && razao.call.is_empty());
    let base = if dvol.is_some() { "dvol" } else { "atm" }.into();
    algo.then(|| Medida { em: t, base, razao, spread: do_lado(&spreads, &|v| a_do_meio(v)) })
}

/// A média das razões e a mediana dos spreads das medidas guardadas.
pub fn resumir(medidas: &[Medida]) -> Option<Resumo> {
    let xs = &medidas[medidas.len().saturating_sub(RODADAS)..];
    let todas = |de: fn(&Medida) -> &Lados, resumir: &dyn Fn(&mut Vec<f64>) -> f64| {
        let um = |l| por_delta(xs.iter().flat_map(|x| de(x).do_lado(l)).map(|(d, v)| (d.as_str(), *v)), resumir);
        Lados { put: um(Lado::Put), call: um(Lado::Call) }
    };
    Some(Resumo {
        n: xs.len(),
        fonte: "cadeia",
        de: xs.iter().map(|x| x.em).min()?,
        ate: xs.iter().map(|x| x.em).max()?,
        razao: todas(|x| &x.razao, &|v| media(v)),
        spread: todas(|x| &x.spread, &|v| a_do_meio(v)),
    })
}

/// A curva padrão: linear em (0,5 − delta). A put longe do preço é o seguro contra a queda e custa mais.
fn razao_padrao(l: Lado, d: f64) -> f64 {
    let inclinacao = if l == Lado::Put { 0.40 } else { 0.10 };
    1.0 + inclinacao * (0.5 - limitar(d, 0.0, 0.5))
}

/// A curva padrão no formato do resumo, para o app mostrar.
pub fn padrao() -> Value {
    let lado = |l| -> PorDelta { deltas().map(|d| (format!("{d:.2}"), r(razao_padrao(l, d), 4))).collect() };
    json!({"n": 0, "fonte": "padrao", "put": lado(Lado::Put), "call": lado(Lado::Call),
           "spread": Lados::default(), "meioSpreadPadrao": MEIO_SPREAD})
}

/// Pontos (delta, valor) em ordem: linear entre eles, constante fora.
#[derive(Clone, Debug, Default)]
struct Reta(Vec<(f64, f64)>);

impl Reta {
    fn nova(t: &PorDelta) -> Self {
        let pontos = t.iter().filter_map(|(d, v)| Some((d.parse().ok()?, *v)));
        Reta(pontos.filter(|x| x.1 != 0.0).collect())
    }

    fn em(&self, d: f64) -> Option<f64> {
        let (primeiro, ultimo) = (self.0.first()?, self.0.last()?);
        if d <= primeiro.0 {
            return Some(primeiro.1);
        }
        let trecho = self.0.windows(2).find(|x| d <= x[1].0).filter(|_| d < ultimo.0);
        Some(trecho.map_or(ultimo.1, |x| {
            let ((a, ra), (b, rb)) = (x[0], x[1]);
            ra + (rb - ra) * (d - a) / (b - a)
        }))
    }
}

/// O sorriso e o spread de uma moeda prontos para cotar.
#[derive(Clone, Debug, Default)]
pub struct Curvas {
    razao: [Reta; 2],
    spread: [Reta; 2],
}

impl Curvas {
    pub fn novas(s: &Resumo) -> Self {
        let duas = |l: &Lados| [Reta::nova(&l.put), Reta::nova(&l.call)];
        Curvas { razao: duas(&s.razao), spread: duas(&s.spread) }
    }

    /// Quantas vezes a volatilidade do índice vale a de um strike de delta `d`.
    pub fn razao(&self, l: Lado, d: f64) -> f64 {
        self.razao[l as usize].em(d).unwrap_or_else(|| razao_padrao(l, d))
    }

    pub fn meio_spread(&self, l: Lado, d: f64) -> f64 {
        self.spread[l as usize].em(d).unwrap_or(MEIO_SPREAD)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn curvas() {
        let c = Curvas::default();
        assert!((c.razao(Lado::Put, 0.15) - 1.14).abs() < 1e-12 && (c.razao(Lado::Call, 0.9) - 1.0).abs() < 1e-12);
        let t: PorDelta = [("0.10".into(), 1.2), ("0.20".into(), 1.1), ("0.30".into(), 0.0)].into();
        let reta = Reta::nova(&t);
        assert_eq!([0.05, 0.1, 0.2, 0.5].map(|d| reta.em(d)), [Some(1.2), Some(1.2), Some(1.1), Some(1.1)]);
        assert!((reta.em(0.15).unwrap() - 1.15).abs() < 1e-12 && Reta::default().em(0.1).is_none());
        assert_eq!(
            (da_tabela(0.026), da_tabela(0.175), da_tabela(0.52)),
            ("0.05".into(), "0.15".into(), "0.50".into())
        );
    }
}
