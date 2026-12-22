//! Repete no Rust as rodadas gravadas pelo Python e compara tudo: a saída, o estado, o log, os pedidos e o relógio.
//!
//! Uso: conferir <fita.json.gz>…   (sai com 1 se alguma rodada for diferente)

use orbita_testes::cofres;
use orbita_testes::comparar::{Diferencas, comparar};
use orbita_testes::fita::Fita;
use serde_json::{Value, json};
use std::error::Error;
use std::time::Instant;

/// Os campos que o papel.py põe em toda forma (os pedidos e os segundos da rodada não se repetem).
const COMUNS: [&str; 6] = ["v", "forma", "nome", "agora", "rodada", "exemplo"];

fn main() -> Result<(), Box<dyn Error>> {
    let mut diferentes = 0;
    for caminho in std::env::args().skip(1) {
        let t = Instant::now();
        let d = conferir(&caminho).map_err(|e| format!("{caminho}: {e}"))?;
        let ms = t.elapsed().as_millis();
        let quando = if d.total == 0 { "IGUAL" } else { "DIFERENTE" };
        println!(
            "{quando} {caminho}: {} campos iguais, {} no arredondamento, {} diferentes ({ms} ms)",
            d.iguais, d.quase, d.total
        );
        d.linhas.iter().for_each(|l| println!("  {l}"));
        diferentes += usize::from(d.total > 0);
    }
    if diferentes > 0 {
        return Err(format!("{diferentes} rodada(s) diferente(s)").into());
    }
    Ok(())
}

fn conferir(caminho: &str) -> Result<Diferencas, Box<dyn Error>> {
    let mut fita = Fita::abrir(caminho)?;
    if fita.forma != "cofres" {
        return Err(format!("a forma {:?} ainda não foi reescrita", fita.forma).into());
    }
    let (mut toca, mut ponteiro) = fita.tocar();
    let entrada = cofres::Entrada {
        estado: serde_json::from_value(fita.estado.take())?,
        agora: fita.agora,
        exemplo: fita.exemplo,
        cdi: &fita.referencias.cdi,
        fixos: fita.fixos,
    };
    let r = cofres::rodar(entrada, &mut toca, &mut ponteiro)?;
    if let Some(saida) = fita.saida.as_object_mut() {
        let erros = saida.get("rodada").map_or(json!([]), |r| r["erros"].clone());
        saida.insert("erros".into(), erros);
        saida.retain(|k, _| !COMUNS.contains(&k.as_str()));
    }
    let mut d = comparar("saida", &fita.saida, &r.saida, false);
    d.somar(comparar("estado", &fita.estado_depois, &serde_json::to_value(&r.estado)?, true));
    d.somar(comparar("log", &json!(fita.log), &json!(r.log), false));
    let mut sobras = ponteiro.sobras();
    sobras.extend(toca.sobras());
    d.somar(comparar("pedidos", &Value::Array(vec![]), &json!(sobras), false));
    Ok(d)
}
