//! Uma rodada das formas do ramo `papel` (papel.yml, memes.yml e evolucao.yml), a partir da raiz do repositório:
//! `papel --dados <pasta do ramo> [--formas cofres,funding] [--prazo <minutos>]`. As chaves gratuitas das apostas vêm das
//! variáveis de ambiente. Uma forma que falha não para as outras (fica `ok: false` no índice).

use orbita_testes::opcoes_da_linha::Opcoes;
use orbita_testes::rodada::Log;
use orbita_testes::rodada::papel::{Entrada, de_sempre, rodar};
use orbita_testes::rodada::real::{Real, ms_de_agora};
use std::error::Error;
use std::path::Path;

fn main() -> Result<(), Box<dyn Error>> {
    let opcoes = Opcoes::da_linha();
    let pasta = Path::new(opcoes.exige("--dados")?);
    std::fs::create_dir_all(pasta)?;
    let formas = opcoes.valor("--formas").map_or_else(de_sempre, |f| f.split(',').map(Into::into).collect());
    let mut mundo = Real::novo(opcoes.numero("--prazo", 20.0)? * 60.0);
    let e = Entrada { pasta, agora: ms_de_agora(), formas, exemplo: false, buscar_cdi: true };
    let falharam = rodar(e, &mut mundo, Log::com_eco())?;
    for f in falharam {
        println!("::warning title=Testes de mercado::{f} falhou nesta rodada");
    }
    Ok(())
}
