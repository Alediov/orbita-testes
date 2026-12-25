//! As formas que já rodam em Rust, pelo nome, com a entrada e a saída em JSON.

use crate::conta::Cdi;
use crate::fonte::{Fonte, Relogio};
use crate::robos::evolucao;
use crate::{
    amanha, apostas, bolsa, cofres, funding, intervalo, looping, memes, mercado, opcoes, pools, previsao, robos,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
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
    /// o fechamento de cada dia do bitcoin
    #[serde(default)]
    pub btc: BTreeMap<String, f64>,
    /// os cofres fixados à mão
    #[serde(default)]
    pub fixos: Vec<String>,
    /// os arquivos de config/bdm/ (os palpites do Theo)
    #[serde(default)]
    pub bdm: Vec<Value>,
    /// os nomes das chaves gratuitas que a rodada tem
    #[serde(default)]
    pub chaves: Vec<String>,
}

pub struct Resultado {
    /// o <forma>.json, sem os campos que a rodada põe em toda forma
    pub saida: Value,
    pub estado: Value,
    pub log: Vec<String>,
}

pub fn rodar(p: Pedido, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Result<Resultado, Box<dyn Error>> {
    let Pedido { forma, estado, agora, exemplo, cdi, btc, fixos, bdm, chaves } = p;
    let cdi = &cdi;
    match forma.as_str() {
        "cofres" => {
            let estado = serde_json::from_value(estado)?;
            let r = cofres::rodar(cofres::Entrada { estado, agora, exemplo, cdi, fixos }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "funding" => {
            let estado = serde_json::from_value(estado)?;
            let r = funding::rodar(funding::Entrada { estado, agora, exemplo, cdi }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "robos" => {
            let estado = serde_json::from_value(estado)?;
            let r = robos::rodar(robos::Entrada { estado, agora, cdi }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "bolsa" => {
            let estado = serde_json::from_value(estado)?;
            let r = bolsa::rodar(bolsa::Entrada { estado, agora, cdi }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "amanha" => {
            let estado = serde_json::from_value(estado)?;
            let r = amanha::rodar(amanha::Entrada { estado, agora, cdi }, fonte)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "evolucao" => {
            let estado = serde_json::from_value(estado)?;
            let r = evolucao::rodar(evolucao::Entrada { estado, agora, exemplo, cdi }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "looping" => {
            let estado = serde_json::from_value(estado)?;
            let r = looping::rodar(looping::Entrada { estado, agora, exemplo, cdi }, fonte)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "opcoes" => {
            let estado = serde_json::from_value(estado)?;
            let r = opcoes::rodar(opcoes::Entrada { estado, agora, exemplo, cdi }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "pools" => {
            let estado = serde_json::from_value(estado)?;
            let r = pools::rodar(pools::Entrada { estado, agora, exemplo, cdi, btc: &btc }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "apostas" => {
            let estado = serde_json::from_value(estado)?;
            let r = apostas::rodar(apostas::Entrada { estado, agora, exemplo, cdi, bdm, chaves }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "previsao" => {
            let estado = serde_json::from_value(estado)?;
            let r = previsao::rodar(previsao::Entrada { estado, agora, exemplo, cdi }, fonte, relogio);
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "memes" => {
            let estado = serde_json::from_value(estado)?;
            let r = memes::rodar(memes::Entrada { estado, agora, exemplo, cdi }, fonte, relogio);
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        "intervalo" => {
            let mut estado = serde_json::from_value(estado)?;
            let (saida, log) = intervalo::rodar(&mut estado, agora, fonte);
            Ok(Resultado { saida, estado: serde_json::to_value(estado)?, log })
        }
        "mercado" => {
            let estado = serde_json::from_value(estado)?;
            let r = mercado::rodar(mercado::Entrada { estado, agora, exemplo, cdi }, fonte, relogio)?;
            Ok(Resultado { saida: r.saida, estado: serde_json::to_value(r.estado)?, log: r.log })
        }
        _ => Err(format!("a forma {forma:?} ainda não foi reescrita").into()),
    }
}
