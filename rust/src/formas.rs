//! As formas que já rodam em Rust, pelo nome, com a entrada e a saída em JSON.

use crate::cofres;
use crate::conta::Cdi;
use crate::fonte::{Fonte, Relogio};
use serde::Deserialize;
use serde_json::Value;
use std::error::Error;

#[derive(Deserialize)]
pub struct Pedido {
    pub forma: String,
    /// o estado da forma, como a rodada anterior deixou
    pub estado: Value,
    /// o instante da rodada (ms)
    pub agora: i64,
    #[serde(default)]
    pub exemplo: bool,
    pub cdi: Cdi,
    /// os cofres fixados à mão
    #[serde(default)]
    pub fixos: Vec<String>,
}

pub struct Resultado {
    /// o <forma>.json, sem os campos que o papel.py põe em toda forma
    pub saida: Value,
    pub estado: Value,
    pub log: Vec<String>,
}

pub fn rodar(p: Pedido, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Result<Resultado, Box<dyn Error>> {
    if p.forma != "cofres" {
        return Err(format!("a forma {:?} ainda não foi reescrita", p.forma).into());
    }
    let entrada = cofres::Entrada {
        estado: serde_json::from_value(p.estado)?,
        agora: p.agora,
        exemplo: p.exemplo,
        cdi: &p.cdi,
        fixos: p.fixos,
    };
    let r = cofres::rodar(entrada, fonte, relogio)?;
    Ok(Resultado { saida: serde_json::to_value(r.saida)?, estado: serde_json::to_value(r.estado)?, log: r.log })
}
