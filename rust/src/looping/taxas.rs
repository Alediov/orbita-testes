//! As taxas ao ano de cada dia (UTC) e a de agora: o que os depósitos rendem e o que os empréstimos cobram.

use crate::num::{maior, pot};
use crate::tempo::{DIA, Dia, de_iso};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// dia UTC ("AAAA-MM-DD") → taxa ao ano (fração)
pub type PorDia = BTreeMap<String, f64>;

/// O staking do Lido, quando a fonte falha.
pub const STAKING_PADRAO: f64 = 0.028;
const ANO: f64 = (365 * DIA) as f64;

/// De que é a taxa: o depósito ("sup") ou o empréstimo ("bor") de uma moeda, ou o staking do ether.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Chave {
    #[serde(rename = "sup:WETH")]
    SupWeth,
    #[serde(rename = "bor:WETH")]
    BorWeth,
    #[serde(rename = "sup:wstETH")]
    SupWsteth,
    #[serde(rename = "sup:USDC")]
    SupUsdc,
    #[serde(rename = "bor:USDC")]
    BorUsdc,
    #[serde(rename = "sup:cbBTC")]
    SupCbbtc,
    #[serde(rename = "stake")]
    Stake,
    #[serde(rename = "sup:morpho")]
    SupMorpho,
    #[serde(rename = "sup:moonwell")]
    SupMoonwell,
}

impl Chave {
    pub fn nome(self) -> &'static str {
        match self {
            Chave::SupWeth => "sup:WETH",
            Chave::BorWeth => "bor:WETH",
            Chave::SupWsteth => "sup:wstETH",
            Chave::SupUsdc => "sup:USDC",
            Chave::BorUsdc => "bor:USDC",
            Chave::SupCbbtc => "sup:cbBTC",
            Chave::Stake => "stake",
            Chave::SupMorpho => "sup:morpho",
            Chave::SupMoonwell => "sup:moonwell",
        }
    }
}

/// O dia (UTC) de um instante.
pub fn dia_utc(ms: i64) -> Dia {
    ms.div_euclid(DIA)
}

/// O quanto um valor cresce em `ms` a uma taxa ao ano.
pub fn cresce(taxa: f64, ms: i64) -> f64 {
    pot(1.0 + maior(-0.99, taxa), ms as f64 / ANO)
}

/// Um valor por dia, sem buracos: o dia que falta fica com o de antes.
#[derive(Default)]
pub struct Diaria {
    primeiro: Dia,
    valores: Vec<f64>,
}

impl Diaria {
    pub fn nova(s: &PorDia) -> Self {
        let mut dias = s.iter().filter_map(|(d, v)| Some((de_iso(d)?, *v)));
        let Some((primeiro, v)) = dias.next() else { return Diaria::default() };
        let mut valores = vec![v];
        for (d, v) in dias {
            let antes = valores[valores.len() - 1];
            valores.resize((d - primeiro) as usize, antes);
            valores.push(v);
        }
        Diaria { primeiro, valores }
    }

    fn acabou(&self, d: Dia) -> bool {
        d >= self.primeiro + self.valores.len() as i64
    }

    /// O valor do dia; antes do primeiro, o do primeiro; depois do último, o do último.
    pub fn em(&self, d: Dia) -> Option<f64> {
        let k = usize::try_from(d - self.primeiro).unwrap_or(0);
        self.valores.get(k).or(self.valores.last()).copied()
    }
}

pub struct Taxas {
    serie: IndexMap<Chave, Diaria>,
    atual: IndexMap<Chave, f64>,
}

impl Taxas {
    pub fn novas(serie: &IndexMap<Chave, &PorDia>, atual: IndexMap<Chave, f64>) -> Self {
        Taxas { serie: serie.iter().map(|(k, s)| (*k, Diaria::nova(s))).collect(), atual }
    }

    pub fn tem(&self, c: Chave) -> bool {
        self.agora(c).is_some() || self.serie.get(&c).is_some_and(|s| !s.valores.is_empty())
    }

    pub fn agora(&self, c: Chave) -> Option<f64> {
        self.atual.get(&c).copied()
    }

    /// A taxa ao ano no dia de `t`; depois do último dia da série, a de agora.
    pub fn taxa(&self, c: Chave, t: i64) -> f64 {
        let (d, agora) = (dia_utc(t), self.agora(c));
        let da_serie = self.serie.get(&c).filter(|s| !s.acabou(d) || agora.is_none()).and_then(|s| s.em(d));
        da_serie.or(agora).unwrap_or(if c == Chave::Stake { STAKING_PADRAO } else { 0.0 })
    }

    /// O que o wstETH depositado rende: o staking e o juro do depósito.
    pub fn do_wsteth(&self, t: i64) -> f64 {
        self.taxa(Chave::Stake, t) + self.taxa(Chave::SupWsteth, t)
    }

    /// O que o wstETH depositado rende a mais que o juro do ether.
    pub fn diferenca(&self, t: i64) -> f64 {
        self.do_wsteth(t) - self.taxa(Chave::BorWeth, t)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_taxa_de_cada_dia() {
        let s: PorDia = [("1970-01-03".into(), 0.03), ("1970-01-05".into(), 0.05)].into();
        let em = |atual: &[(Chave, f64)], d: i64| {
            let tx = Taxas::novas(&[(Chave::SupUsdc, &s)].into_iter().collect(), atual.iter().copied().collect());
            tx.taxa(Chave::SupUsdc, (d - 1) * DIA)
        };
        assert_eq!([1, 3, 4, 5, 6].map(|d| em(&[(Chave::SupUsdc, 0.09)], d)), [0.03, 0.03, 0.03, 0.05, 0.09]);
        assert_eq!(em(&[], 6), 0.05);
        let vazias = Taxas::novas(&IndexMap::new(), IndexMap::new());
        assert_eq!((vazias.taxa(Chave::Stake, 0), vazias.taxa(Chave::BorWeth, 0)), (STAKING_PADRAO, 0.0));
        assert!((cresce(0.1, 365 * DIA) - 1.1).abs() < 1e-12);
    }
}
