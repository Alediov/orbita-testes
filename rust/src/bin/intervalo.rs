//! Uma volta do robô do intervalo (intervalo.yml): `intervalo --dados <pasta do ramo>`. A chave gratuita da The Odds API
//! vem em ODDSAPI_KEY.

use orbita_testes::opcoes_da_linha::Opcoes;
use orbita_testes::rodada::Log;
use orbita_testes::rodada::intervalo::rodar;
use orbita_testes::rodada::real::{Real, ms_de_agora};
use std::error::Error;
use std::path::Path;

const PRAZO: f64 = 240.0;

fn main() -> Result<(), Box<dyn Error>> {
    let opcoes = Opcoes::da_linha();
    let pasta = Path::new(opcoes.exige("--dados")?);
    std::fs::create_dir_all(pasta)?;
    if std::env::var("ODDSAPI_KEY").map_or(true, |x| x.trim().is_empty()) {
        println!("sem a chave ODDSAPI_KEY");
        return Ok(());
    }
    rodar(pasta, ms_de_agora(), &mut Real::novo(PRAZO), Log::com_eco())
}
