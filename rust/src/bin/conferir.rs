//! Repete no Rust as rodadas gravadas pelo Python e compara tudo: a saída, o estado, o log, os pedidos e o relógio.
//!
//! Uso: conferir <fita.json.gz>…   (sai com 1 se alguma rodada for diferente)
//!      conferir --json <do Python> <do Rust>   (dois arquivos, sem fita)

use orbita_testes::comparar::{Diferencas, comparar};
use orbita_testes::fita::Fita;
use orbita_testes::formas;
use orbita_testes::ideias;
use orbita_testes::rodada;
use serde_json::{Value, json};
use std::error::Error;
use std::time::Instant;

/// Os campos que o papel.py põe em toda forma dele (os pedidos e os segundos da rodada não se repetem).
const COMUNS: [&str; 6] = ["v", "forma", "nome", "agora", "rodada", "exemplo"];

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut diferentes = 0;
    if let [opcao, python, rust] = &args[..]
        && opcao == "--json"
    {
        diferentes += dizer(rust, || Ok(comparar("", &ler_json(python)?, &ler_json(rust)?, false)))?;
    } else {
        for caminho in &args {
            // as das ideias e as de uma rodada inteira têm um formato próprio
            let conferir = match caminho {
                c if c.ends_with("/ideias.json.gz") => ideias::fita::conferir,
                c if c.ends_with(rodada::fita::FIM_DO_NOME) => rodada::fita::conferir,
                _ => conferir,
            };
            diferentes += dizer(caminho, || conferir(caminho))?;
        }
    }
    if diferentes > 0 {
        return Err(format!("{diferentes} diferente(s)").into());
    }
    Ok(())
}

fn ler_json(caminho: &str) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&std::fs::read_to_string(caminho)?)?)
}

/// Compara e escreve o resultado: 1 se deu diferença.
fn dizer(nome: &str, comparar: impl FnOnce() -> Result<Diferencas, Box<dyn Error>>) -> Result<usize, Box<dyn Error>> {
    let t = Instant::now();
    let d = comparar().map_err(|e| format!("{nome}: {e}"))?;
    let ms = t.elapsed().as_millis();
    let quando = if d.total == 0 { "IGUAL" } else { "DIFERENTE" };
    println!(
        "{quando} {nome}: {} campos iguais, {} no arredondamento, {} diferentes ({ms} ms)",
        d.iguais, d.quase, d.total
    );
    d.linhas.iter().for_each(|l| println!("  {l}"));
    Ok(usize::from(d.total > 0))
}

fn conferir(caminho: &str) -> Result<Diferencas, Box<dyn Error>> {
    let mut fita = Fita::abrir(caminho)?;
    let (mut toca, mut ponteiro) = fita.tocar();
    let r = formas::rodar(fita.pedido(), &mut toca, &mut ponteiro)?;
    if let Some(saida) = fita.saida.as_object_mut()
        && let Some(mut rodada) = saida.remove("rodada")
    {
        saida.insert("erros".into(), rodada["erros"].take());
        saida.retain(|k, _| !COMUNS.contains(&k.as_str()));
    }
    let mut d = comparar("saida", &fita.saida, &r.saida, false);
    d.somar(comparar("estado", &fita.estado_depois, &r.estado, true));
    d.somar(comparar("log", &json!(fita.log), &json!(r.log), false));
    let mut sobras = ponteiro.sobras();
    sobras.extend(toca.sobras());
    d.somar(comparar("pedidos", &Value::Array(vec![]), &json!(sobras), false));
    Ok(d)
}
