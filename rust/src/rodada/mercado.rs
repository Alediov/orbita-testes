//! A rodada do copy trading sobre a pasta do ramo `mercado` (o que cuida dos arquivos no tools/mercado/mercado.py).

use super::publicar::Dieta;
use super::{CDI_PADRAO, Log, Mundo, data_br, gravar, ler_estado};
use crate::conta::{Cdi, cdi_ano_da_serie};
use crate::formas::Pedido;
use crate::num::arred;
use crate::tempo::{DIA, dia_num, iso_utc};
use serde_json::{Value, json};
use std::error::Error;
use std::path::Path;

const V: i64 = 1;
/// O CDI vem desde alguns dias antes do teste no período da 1ª escolha.
const CDI_ANTES: i64 = 35 * DIA;
const MAX_LOG: usize = 1500;
const MAX_RODADAS: usize = 60;
const MAX_ERROS: usize = 10;

pub struct Entrada<'a> {
    pub pasta: &'a Path,
    pub agora: i64,
    /// refaz a escolha das carteiras agora
    pub escolher: bool,
    pub exemplo: bool,
    pub buscar_cdi: bool,
}

/// Devolve o resumo.json.
pub fn rodar(e: Entrada, mundo: &mut dyn Mundo, mut log: Log) -> Result<Value, Box<dyn Error>> {
    let Entrada { pasta, agora, escolher, exemplo, buscar_cdi } = e;
    let mut est = ler_estado(&pasta.join("estado.json"), Some(V))?;
    est.insert("v".into(), json!(V));
    let seguidas = est.get("carteiras").and_then(Value::as_object).map_or(0, |c| c.len());
    log.nota(format!("rodada {} · {seguidas} carteiras seguidas", iso_utc(agora)));
    let mut cdi: Cdi =
        est.get("cdi").filter(|x| !x.is_null()).map_or(Ok(Cdi::new()), |x| serde_json::from_value(x.clone()))?;
    let mut fonte = "fixa";
    if buscar_cdi {
        let inicio = est.get("inicio").and_then(Value::as_i64).filter(|t| *t != 0).unwrap_or(agora);
        match mundo.cdi(&data_br(dia_num(inicio - CDI_ANTES)), &data_br(dia_num(agora))) {
            Ok(serie) => {
                cdi.extend(serie);
                fonte = "bcb";
            }
            Err(e) => {
                let taxa = cdi_ano_da_serie(&cdi, CDI_PADRAO) * 100.0;
                log.nota(format!(
                    "  CDI do Banco Central: {e}; ficam os dias já guardados e, depois deles, {taxa:.2}% ao ano"
                ));
            }
        }
    }
    est.insert("cdi".into(), serde_json::to_value(&cdi)?);
    if escolher {
        est.insert("ultimaEscolha".into(), Value::Null);
    }
    let pedido = Pedido {
        forma: "mercado".into(),
        estado: Value::Object(est),
        agora,
        exemplo,
        cdi,
        btc: Default::default(),
        fixos: vec![],
        bdm: vec![],
        chaves: vec![],
    };
    let r = mundo.forma(pedido)?;
    r.log.into_iter().for_each(|l| log.nota(l));
    let (mut resumo, mut est) = (r.saida, r.estado);
    let campos = resumo.as_object_mut().ok_or("a rodada não devolveu um resumo")?;
    let mut tirar = |nome: &str| campos.shift_remove(nome).unwrap_or_default();
    let erros = tirar("erros").as_array().cloned().unwrap_or_default();
    let gasto = mundo.gastos();
    let info = json!({
        "em": agora, "pedidos": gasto.pedidos, "peso": gasto.peso as i64, "segundos": arred(gasto.segundos, 1),
        "operacoes": tirar("operacoes"), "escolha": tirar("escolha"), "erros": &erros[..erros.len().min(MAX_ERROS)],
    });
    let mut rodadas = est["rodadas"].take().as_array().cloned().unwrap_or_default();
    rodadas.push(info.clone());
    rodadas.drain(..rodadas.len().saturating_sub(MAX_RODADAS));
    est["rodadas"] = json!(rodadas);
    for (k, v) in [
        ("v", json!(V)),
        ("exemplo", json!(exemplo)),
        ("geradoEm", json!(iso_utc(agora))),
        ("agora", json!(agora)),
        ("rodada", info),
    ] {
        resumo[k] = v;
    }
    resumo["referencias"]["cdiFonte"] = json!(fonte);
    Dieta::ler().emagrecer(&mut resumo, "carteiras");
    gravar(&pasta.join("estado.json"), &est)?;
    gravar(&pasta.join("resumo.json"), &resumo)?;
    log.nota(format!(
        "  fim: {} pedidos, peso {}, {:.1} s, {} erros",
        gasto.pedidos,
        gasto.peso as i64,
        gasto.segundos,
        erros.len()
    ));
    log.gravar(&pasta.join("log.txt"), MAX_LOG)?;
    Ok(resumo)
}
