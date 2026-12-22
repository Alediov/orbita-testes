//! Uma rodada do copy trading (mercado.yml), a partir da raiz do repositório:
//! `mercado --dados <pasta do ramo> [--escolher] [--prazo <minutos>]`.

use orbita_testes::fonte::lista;
use orbita_testes::opcoes_da_linha::Opcoes;
use orbita_testes::rodada::Log;
use orbita_testes::rodada::mercado::{Entrada, rodar};
use orbita_testes::rodada::real::{Real, ms_de_agora};
use std::error::Error;
use std::path::Path;

fn main() -> Result<(), Box<dyn Error>> {
    let opcoes = Opcoes::da_linha();
    let pasta = Path::new(opcoes.exige("--dados")?);
    std::fs::create_dir_all(pasta)?;
    let mut mundo = Real::novo(opcoes.numero("--prazo", 13.0)? * 60.0);
    let escolher = opcoes.tem("--escolher");
    let e = Entrada { pasta, agora: ms_de_agora(), escolher, exemplo: false, buscar_cdi: true };
    let r = rodar(e, &mut mundo, Log::com_eco())?;
    let carteiras = lista(&r["carteiras"]);
    let positivas =
        carteiras.iter().filter(|c| c["aoVivo"]["3x1"]["retorno"].as_f64().is_some_and(|x| x > 0.0)).count();
    println!(
        "::notice title=Testes de mercado::{} carteiras seguidas; {positivas} positivas ao vivo (3× e 1 min); {} pedidos",
        carteiras.len(),
        r["rodada"]["pedidos"]
    );
    for e in lista(&r["rodada"]["erros"]) {
        println!("::warning title=Testes de mercado::{}", e.as_str().unwrap_or_default());
    }
    Ok(())
}
