//! O teste de estresse de uma versão de laço pelas taxas de agora: o juro disparando, o wstETH descolando do ether, o
//! ether caindo. Pela conta montada; quando ela está fora do laço, pela versão montada em teoria.

use super::Params;
use super::conta::{Conta, Tipo, Versao};
use super::taxas::{Chave, Taxas};
use crate::num::arred;
use serde_json::{Value, json};

pub const JURO: [f64; 2] = [2.0, 5.0];
pub const DESVIO: [f64; 3] = [0.02, 0.05, 0.06];
pub const QUEDA: [f64; 2] = [0.2, 0.4];

pub fn estresse(v: &Versao, conta: Option<&Conta>, tx: &Taxas, t: i64, params: &Params, p: f64) -> Option<Value> {
    let l = v.alav;
    let wst = v.tipo == Tipo::Wst;
    if l <= 1.0 || matches!(v.tipo, Tipo::Dolar(..)) {
        return None;
    }
    let montada = conta.filter(|c| c.e.montada && c.deve() && c.valor(p) > 0.0);
    // a garantia e a dívida em partes do patrimônio
    let (c, d) = montada.map_or((l, l - 1.0), |x| (x.garantia(p) / x.valor(p), x.divida(p) / x.valor(p)));
    let lt = if wst { params.emode.lt } else { params.weth.lt };
    let hf = montada.and_then(|x| x.saude(p)).unwrap_or(c * lt / d);
    let (deposito, juro) = if wst {
        (tx.do_wsteth(t), tx.taxa(Chave::BorWeth, t))
    } else {
        (tx.taxa(Chave::SupWeth, t), tx.taxa(Chave::BorUsdc, t))
    };
    let rende = c * deposito - d * juro;
    let juro_alto: Vec<Value> = JURO
        .iter()
        .map(|k| {
            let r = c * deposito - d * k * juro;
            // quantos dias assim apagam um ano de ganho
            let dias = (rende > 0.0 && r < 0.0).then(|| arred(365.0 * rende / -r, 1));
            json!({"vezes": k, "juro": arred(k * juro, 5), "rendeAno": arred(r, 5), "diasApagam": dias})
        })
        .collect();
    let mut out = json!({"alav": l, "base": if montada.is_some() { "agora" } else { "teorica" },
        "juroAgora": arred(juro, 5), "rendeAno": arred(rende, 5), "juroPerde": arred(c * deposito / d, 5),
        "juroAlto": juro_alto});
    let proprios = if wst {
        let desvio: Vec<Value> = DESVIO
            .iter()
            .map(|x| {
                let no_mercado = hf * (1.0 - x);
                json!({"desvio": x, "hfAave": arred(hf, 4), "hfSeMercado": arred(no_mercado, 4),
                       "liquidariaSeMercado": no_mercado < 1.0, "perdaSaindo": arred(c * x, 4)})
            })
            .collect();
        json!({"tipo": "wst", "stakingAgora": arred(deposito, 5), "juroRegua": arred(deposito, 5), "desvio": desvio,
               "desvioLiquida": if hf > 1.0 { arred(1.0 - 1.0 / hf, 4) } else { 0.0 }, "oraculo": "câmbio do staking"})
    } else {
        let quedas: Vec<Value> = QUEDA
            .iter()
            .map(|x| {
                let depois = hf * (1.0 - x);
                json!({"queda": x, "hf": arred(depois, 4), "liquida": depois < 1.0, "perda": arred(c * x, 4)})
            })
            .collect();
        let queda = match montada {
            Some(x) => x.preco_liquidacao().map(|pl| 1.0 - pl / p),
            None => Some(1.0 - d / (c * lt)),
        };
        json!({"tipo": "eth", "depositoAgora": arred(deposito, 5), "quedas": quedas,
               "quedaLiquida": queda.map(|x| arred(x, 4)), "hfAgora": arred(hf, 4),
               "oraculo": "preço de mercado (Chainlink)"})
    };
    for (k, x) in proprios.as_object()? {
        out[k] = x.clone();
    }
    Some(out)
}
