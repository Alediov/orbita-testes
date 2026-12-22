//! O resumo para o app (app.yml): `app --papel <pasta> [--mercado <pasta>] --saida <app.json>`.

use std::error::Error;
use std::path::Path;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opcao = |nome: &str| args.iter().position(|a| a == nome).and_then(|k| args.get(k + 1));
    let exige = |nome: &str| opcao(nome).ok_or(format!("falta {nome}"));
    let saida = exige("--saida")?;
    let r = orbita_testes::app::resumo(Path::new(exige("--papel")?), opcao("--mercado").map(Path::new))?;
    let texto = r.to_string();
    std::fs::write(saida, &texto)?;
    println!("app.json: {} versões, {} KB", r["versoes"].as_array().map_or(0, Vec::len), texto.len() / 1000);
    Ok(())
}
