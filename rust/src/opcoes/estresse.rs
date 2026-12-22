//! E se o preço saltasse num fim de semana, com a volatilidade maior?

use super::conta::{Conta, Versao};
use super::formula::{ANO, Contrato};
use super::mercado::{Mercado, VOL_PADRAO, Vivo};
use super::{Lado, r};
use crate::num::{arred, maior};
use crate::tempo::DIA;
use serde_json::{Value, json};

pub const CHOQUES: [f64; 4] = [-0.15, -0.30, 0.15, 0.30];
/// Quantas vezes a volatilidade aumenta numa queda e numa alta.
pub const VOL_QUEDA: f64 = 1.3;
pub const VOL_ALTA: f64 = 1.1;
pub const DIAS: i64 = 2;

/// A conta depois de cada choque, sobre as posições de agora; sem elas, as que a versão venderia agora. `premio`: o
/// prêmio médio por semana e de onde ele veio. As altas, só em quem segura a moeda ou vendeu call.
pub fn estresse(
    v: &Versao,
    conta: Option<Conta>,
    mk: &Vivo,
    t: i64,
    premio: Option<(f64, &'static str)>,
) -> Option<Value> {
    if v.tipo.regua() {
        return None;
    }
    let s = mk.preco(v.moeda, t)?;
    let aberta = conta.filter(|c| !c.e.pos.is_empty() || c.e.q > 1e-12);
    let base = if aberta.is_some() { "agora" } else { "teorica" };
    let c = aberta.unwrap_or_else(|| {
        let mut c = Conta::nova(Versao { na_aave: false, caro: None, ..*v }, 0);
        c.vender(mk, t);
        c
    });
    let antes = c.valor(mk, t);
    if (base == "teorica" && c.e.pos.is_empty()) || antes <= 0.0 {
        return None;
    }
    let na_alta = c.e.q > 1e-12 || c.e.pos.iter().any(|o| o.tipo == Lado::Call);
    let vol = mk.implicita(v.moeda, t).unwrap_or(VOL_PADRAO);
    let choques = CHOQUES.iter().filter(|x| **x < 0.0 || na_alta).map(|x| {
        let s = s * (1.0 + x);
        let vezes = if *x < 0.0 { VOL_QUEDA } else { VOL_ALTA };
        let depois = c.e.pos.iter().fold(c.e.caixa + c.e.q * s, |valor, o| {
            let anos = maior(0.0, (o.venc - (t + DIAS * DIA)) as f64 / ANO);
            valor - Contrato { s, k: o.k, anos, vol: o.iv.unwrap_or(vol) * vezes, lado: o.tipo }.preco() * o.q
        });
        let perda = antes - depois;
        let em_premios = premio.filter(|p| p.0 > 0.0 && perda > 0.0).map(|p| arred(perda / p.0, 1));
        json!({"variacao": x, "perda": r(perda, 2), "perdaPct": arred(perda / antes, 4), "semanasDePremio": em_premios})
    });
    let choques: Vec<Value> = choques.collect();
    let posicoes = c.e.pos.iter().map(|o| json!({"tipo": o.tipo, "strike": o.k, "vence": o.venc, "q": arred(o.q, 6)}));
    let posicoes: Vec<Value> = posicoes.collect();
    Some(json!({"base": base, "preco": arred(s, 2), "valor": arred(antes, 2), "dias": DIAS,
        "vol": {"queda": VOL_QUEDA, "alta": VOL_ALTA}, "posicoes": posicoes, "naMoeda": arred(c.e.q * s, 2),
        "premioSemana": premio.map(|p| r(p.0, 2)), "premioFonte": premio.map(|p| p.1), "choques": choques}))
}
