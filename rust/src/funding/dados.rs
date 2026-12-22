//! Os dados do Funding: as velas de 1 h do perpétuo e do à vista, o financiamento de hora em hora e o juro da Aave.

use crate::fonte::numero;
use crate::num::{maior, soma};
use crate::tempo::{DIA, HORA, iso};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// As moedas do teste.
pub const MOEDAS: [&str; 4] = ["BTC", "ETH", "HYPE", "SOL"];
/// Horas da média de 3 dias, a que as regras olham.
pub const JANELA_MEDIA: i64 = 72;
const TAXA_SPOT: f64 = 0.0007;
const TAXA_PERP: f64 = 0.00045;

/// A moeda da lista com este nome (o estado só tem moedas dela).
pub fn moeda(nome: &str) -> Option<&'static str> {
    MOEDAS.into_iter().find(|m| *m == nome)
}

pub fn deslize(m: &str) -> f64 {
    match m {
        "BTC" => 0.0003,
        "ETH" => 0.0004,
        _ => 0.0008,
    }
}

/// O custo por dólar negociado numa perna: a taxa da corretora e o total com o deslize.
#[derive(Clone, Copy)]
pub struct Custo {
    pub taxa: f64,
    pub total: f64,
}

/// (à vista, perpétuo)
pub fn custos(m: &str) -> (Custo, Custo) {
    let c = |taxa| Custo { taxa, total: taxa + deslize(m) };
    (c(TAXA_SPOT), c(TAXA_PERP))
}

/// O custo de pôr um dólar nas duas pernas.
pub fn custo_por_lado(m: &str) -> f64 {
    let (s, p) = custos(m);
    s.total + p.total
}

/// A alavancagem máxima da corretora, se ela não disser.
fn alav_max_padrao(m: &str) -> i64 {
    match m {
        "BTC" => 40,
        "ETH" => 25,
        "HYPE" => 10,
        _ => 20,
    }
}

/// A margem de manutenção: metade de 1 ÷ a alavancagem máxima.
pub fn manutencao(m: &str, alav_max: Option<i64>) -> f64 {
    1.0 / (2 * alav_max.filter(|a| *a != 0).unwrap_or_else(|| alav_max_padrao(m)).max(1)) as f64
}

pub fn hora_de(ms: i64) -> i64 {
    ms.div_euclid(HORA) * HORA
}

/// As horas cheias depois de `a` até `b`.
pub fn horas(a: i64, b: i64) -> impl Iterator<Item = i64> {
    (hora_de(a) + HORA..=b).step_by(HORA as usize)
}

/// As velas em ordem: (começo, máxima, fechamento).
#[derive(Default)]
pub struct Velas(pub Vec<(i64, f64, f64)>);

impl Velas {
    pub fn ler(lista: &[Value]) -> Self {
        let mut d = BTreeMap::new();
        for c in lista {
            if let (Some(t), Some(fecha)) = (numero(&c["t"]), numero(&c["c"]).filter(|x| *x > 0.0)) {
                let t = t as i64;
                d.insert(t, (t, numero(&c["h"]).filter(|x| *x > 0.0).unwrap_or(fecha), fecha));
            }
        }
        Velas(d.into_values().collect())
    }

    /// (máxima, fechamento) da vela que termina em `t`; sem ela, o último fechamento.
    fn em(&self, t: i64) -> Option<(f64, f64)> {
        let i = self.0.partition_point(|v| v.0 <= t - HORA).checked_sub(1)?;
        let (abre, maxima, fecha) = self.0[i];
        Some((if abre == t - HORA { maxima } else { fecha }, fecha))
    }
}

/// O financiamento por hora cheia.
pub fn ler_taxas(lista: &[Value]) -> BTreeMap<i64, f64> {
    lista.iter().filter_map(|x| Some((hora_de(numero(&x["time"])? as i64), numero(&x["fundingRate"])?))).collect()
}

pub struct DaMoeda {
    pub perp: Velas,
    pub spot: Velas,
    pub taxas: BTreeMap<i64, f64>,
    pub alav_max: i64,
}

/// Os preços de uma moeda numa hora.
#[derive(Clone, Copy)]
pub struct Precos {
    pub perp: f64,
    pub maxima: f64,
    pub vista: f64,
}

/// O juro de depósito de USDC na Aave (por dia UTC) e o de agora.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Aave {
    pub em: i64,
    pub serie: BTreeMap<String, f64>,
    pub atual: Option<f64>,
}

impl Aave {
    fn taxa(&self, t: i64) -> f64 {
        let dia = iso(t.div_euclid(DIA));
        match (self.serie.range(..=dia.clone()).next_back(), self.atual) {
            (Some((d, _)), Some(agora)) if *d < dia && self.serie.last_key_value().is_some_and(|u| u.0 == d) => agora,
            (Some((_, v)), _) => *v,
            (None, _) => self.serie.values().next().copied().unwrap_or(0.0),
        }
    }
}

/// As médias já feitas: (moeda, até quando, de quantas horas ou dias) → a média.
pub type Medias = RefCell<HashMap<(&'static str, i64, i64), Option<f64>>>;

pub struct Dados {
    moedas: HashMap<&'static str, DaMoeda>,
    /// None: o caixa rende 0 (o papel fica do lado conservador)
    pub aave: Option<Aave>,
    medias: Medias,
}

impl Dados {
    pub fn novo(moedas: HashMap<&'static str, DaMoeda>, aave: Option<Aave>) -> Self {
        Dados { moedas, aave: aave.filter(|a| !a.serie.is_empty()), medias: RefCell::default() }
    }

    pub fn da(&self, m: &str) -> &DaMoeda {
        &self.moedas[m]
    }

    pub fn alav_max(m: &str, da_corretora: Option<i64>) -> i64 {
        da_corretora.unwrap_or_else(|| alav_max_padrao(m))
    }

    pub fn juro(&self, t: i64) -> f64 {
        self.aave.as_ref().map_or(0.0, |a| maior(0.0, a.taxa(t)))
    }

    /// A 1ª hora com preço do perpétuo.
    pub fn primeira(&self, m: &str) -> Option<i64> {
        Some(self.da(m).perp.0.first()?.0 + HORA)
    }

    /// Os preços em `t`; sem o do à vista, vale o do perpétuo.
    pub fn precos(&self, m: &str, t: i64) -> Option<Precos> {
        let d = self.da(m);
        let (maxima, perp) = d.perp.em(t)?;
        Some(Precos { perp, maxima, vista: d.spot.em(t).map_or(perp, |s| s.1) })
    }

    pub fn taxa(&self, m: &str, t: i64) -> Option<f64> {
        self.da(m).taxas.get(&hora_de(t)).copied()
    }

    /// A média por hora do financiamento nas `n` horas até `t`.
    pub fn media(&self, m: &'static str, t: i64, n: i64) -> Option<f64> {
        let h = hora_de(t);
        *self.medias.borrow_mut().entry((m, h, n)).or_insert_with(|| {
            let vs: Vec<f64> = self.da(m).taxas.range(h - (n - 1) * HORA..=h).map(|x| *x.1).collect();
            (!vs.is_empty()).then(|| soma(vs.iter().copied()) / vs.len() as f64)
        })
    }

    pub fn manutencao(&self, m: &str) -> f64 {
        manutencao(m, Some(self.da(m).alav_max))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn velas_e_buracos() {
        let v = Velas::ler(&[
            json!({"t": 2 * HORA, "h": "12", "c": "11"}),
            json!({"t": 0, "h": "0", "c": "10"}),
            json!({"t": HORA, "h": "9", "c": "0"}),
        ]);
        assert_eq!((v.em(0), v.em(HORA)), (None, Some((10.0, 10.0))));
        assert_eq!((v.em(2 * HORA), v.em(3 * HORA)), (Some((10.0, 10.0)), Some((12.0, 11.0))));
        assert_eq!(v.em(9 * HORA), Some((11.0, 11.0))); // sem a vela, a máxima é o último fechamento
        assert_eq!(horas(HORA + 1, 3 * HORA).collect::<Vec<_>>(), [2 * HORA, 3 * HORA]);
    }

    #[test]
    fn juro_da_aave() {
        let serie = [("1970-01-03".to_string(), 0.03), ("1970-01-05".to_string(), 0.05)].into();
        let mut a = Aave { em: 0, serie, atual: Some(0.09) };
        let no_dia = |a: &Aave, d: i64| a.taxa((d - 1) * DIA + HORA);
        assert_eq!([1, 3, 4, 5, 6].map(|d| no_dia(&a, d)), [0.03, 0.03, 0.03, 0.05, 0.09]);
        a.atual = None;
        assert_eq!(no_dia(&a, 6), 0.05);
    }
}
