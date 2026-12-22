//! O dólar parado no empréstimo de USDC da Aave v3 na rede Base: o juro do dia e quanto custa ir e voltar da corretora.

use crate::fonte::{Fonte, lista, numero, texto};
use crate::num::maior;
use crate::tempo::{DIA, iso};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const POOL: &str = "0xA238Dd80C259a72e81d7e4664a9801593F98d1c5";
const USDC: &str = "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913";
const BASE: i64 = 8453;
/// Pôr na Aave: o saque da corretora (US$ 1) e o gás; tirar, só o gás. A ponte cobra uma parte do valor.
pub const IDA: f64 = 1.05;
pub const VOLTA: f64 = 0.10;
pub const PONTE: f64 = 0.0004;

/// Quanto custa pôr `valor` na Aave (`ida`) ou tirar.
pub fn custo(valor: f64, ida: bool) -> f64 {
    (if ida { IDA } else { VOLTA }) + PONTE * maior(0.0, valor)
}

/// O juro de depósito de USDC na Aave (por dia UTC) e o de agora.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Aave {
    pub em: i64,
    pub serie: BTreeMap<String, f64>,
    pub atual: Option<f64>,
}

impl Aave {
    /// O juro que o dinheiro parado rende em `t`, ao ano (nunca negativo).
    pub fn juro(&self, t: i64) -> f64 {
        maior(0.0, self.taxa(t))
    }

    /// O juro ao ano em `t`; depois do último dia da série, o de agora.
    fn taxa(&self, t: i64) -> f64 {
        let dia = iso(t.div_euclid(DIA));
        match (self.serie.range(..=dia.clone()).next_back(), self.atual) {
            (Some((d, _)), Some(agora)) if *d < dia && self.serie.last_key_value().is_some_and(|u| u.0 == d) => agora,
            (Some((_, v)), _) => *v,
            (None, _) => self.serie.values().next().copied().unwrap_or(0.0),
        }
    }
}

/// O juro de depósito de USDC na Aave v3 da Base (o histórico de 1 ano e o de agora); na falha, o que estava
/// guardado.
pub fn ler(
    fonte: &mut dyn Fonte,
    guardado: Option<Aave>,
    agora: i64,
    erros: &mut Vec<String>,
    log: &mut Vec<String>,
) -> Option<Aave> {
    let consulta = format!(
        r#"{{ supplyAPYHistory(request:{{market:"{POOL}", underlyingToken:"{USDC}", window: LAST_YEAR, chainId: {BASE}}}) {{ date avgRate {{ value }} }} }}"#
    );
    let historico = match fonte.aave(&consulta) {
        Ok(d) => d,
        Err(e) => {
            erros.push(format!("Aave: {e}"));
            let fica = if guardado.is_some() { "fica o da rodada anterior" } else { "o caixa rende 0" };
            log.push(format!("  funding: juro da Aave ({e}); {fica}"));
            return guardado;
        }
    };
    // a taxa vem em fração; acima de 1,5 só pode estar em %
    let taxa = |v: &Value| numero(v).map(|v| if v > 1.5 { v / 100.0 } else { v });
    let serie: BTreeMap<String, f64> = lista(&historico["supplyAPYHistory"])
        .iter()
        .filter_map(|x| Some((texto(&x["date"])?.get(..10)?.to_string(), taxa(&x["avgRate"]["value"])?)))
        .collect();
    let consulta = format!(
        "{{ markets(request:{{chainIds:[{BASE}]}}) {{ name address reserves {{ underlyingToken {{ symbol }} supplyInfo {{ apy {{ value }} }} borrowInfo {{ apy {{ value }} }} }} }} }}"
    );
    let atual = match fonte.aave(&consulta) {
        Ok(d) => {
            let mercados = lista(&d["markets"]);
            let do_pool = |m: &&Value| m["address"].as_str().is_some_and(|a| a.eq_ignore_ascii_case(POOL));
            let da_base = |m: &&Value| m["name"].as_str().is_some_and(|n| n.contains("Base"));
            let m = mercados.iter().find(do_pool).or_else(|| mercados.iter().find(da_base)).or(mercados.first());
            let reservas = m.map_or(&[][..], |m| lista(&m["reserves"]));
            let usdc = reservas.iter().rfind(|r| r["underlyingToken"]["symbol"].as_str() == Some("USDC"));
            usdc.and_then(|r| taxa(&r["supplyInfo"]["apy"]["value"]))
        }
        Err(e) => {
            erros.push(format!("Aave agora: {e}"));
            None
        }
    };
    let Some(ultima) = serie.values().next_back().copied() else {
        erros.push("Aave: histórico do USDC vazio".into());
        return guardado;
    };
    Some(Aave { em: agora, atual: atual.or(Some(ultima)), serie })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::HORA;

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
