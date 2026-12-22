//! Roda UMA forma em Rust. O papel.py (que ainda cuida do estado de todas, do CDI e dos arquivos) chama este programa
//! com `--rust` para as formas já reescritas. O que der errado sai em texto no erro padrão, com código diferente de 0.
//!
//! - `forma rodar`: lê da entrada o pedido ({forma, estado, agora, exemplo, cdi, btc, fixos, bdm, chaves}, o `prazo` em segundos e o
//!   `livre`, o peso que ainda dá para gastar na corretora) e escreve {saida, estado, log, pedidos, livre}.
//! - `forma fita <fita.json.gz>`: o mesmo resultado pela fita de uma rodada, sem rede (os testes do papel.py).
//! - `forma pedir <método> <argumentos em JSON>`: um pedido só à corretora (tools/papel/conferir_cliente.py).

use orbita_testes::fita::Fita;
use orbita_testes::fonte::{Fonte, Resposta};
use orbita_testes::formas::{self, Pedido, Resultado};
use orbita_testes::hl::{Cliente, PESO_POR_MINUTO, Prazo, Rede};
use serde::Deserialize;
use serde_json::{Value, json};
use std::error::Error;
use std::io::{stdin, stdout};
use std::process::ExitCode;

#[derive(Deserialize)]
struct Rodada {
    #[serde(flatten)]
    pedido: Pedido,
    prazo: f64,
    livre: f64,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let feito = atender(&args.iter().map(String::as_str).collect::<Vec<_>>())
        .and_then(|v| Ok(serde_json::to_writer(stdout().lock(), &v)?));
    match feito {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn atender(args: &[&str]) -> Result<Value, Box<dyn Error>> {
    match args {
        ["rodar"] => {
            let r: Rodada = serde_json::from_reader(stdin().lock())?;
            let mut relogio = Prazo::novo(r.prazo);
            let mut cli = Cliente::novo(Rede::default(), r.livre);
            let chave = |nome: &String| Some((nome.clone(), std::env::var(nome).ok()?.trim().to_string()));
            cli.chaves = r.pedido.chaves.iter().filter_map(chave).collect();
            let feita = formas::rodar(r.pedido, &mut cli, &mut relogio)?;
            Ok(em_json(feita, cli.pedidos, cli.livre()))
        }
        ["fita", caminho] => {
            let mut fita = Fita::abrir(caminho)?;
            let (mut toca, mut ponteiro) = fita.tocar();
            let feita = formas::rodar(fita.pedido(), &mut toca, &mut ponteiro)?;
            Ok(em_json(feita, 0, PESO_POR_MINUTO))
        }
        ["pedir", metodo, args] => pedir(metodo, &serde_json::from_str(args)?),
        _ => Err("uso: forma rodar | fita <arquivo> | pedir <método> <argumentos>".into()),
    }
}

fn em_json(r: Resultado, pedidos: usize, livre: f64) -> Value {
    json!({"saida": r.saida, "estado": r.estado, "log": r.log, "pedidos": pedidos, "livre": livre})
}

fn pedir(metodo: &str, args: &Value) -> Result<Value, Box<dyn Error>> {
    let mut cli = Cliente::novo(Rede::default(), PESO_POR_MINUTO);
    let texto = |k: usize| args[k].as_str().ok_or(format!("o argumento {k} tem de ser um texto"));
    let numero = |k: usize| args[k].as_i64().ok_or(format!("o argumento {k} tem de ser um número inteiro"));
    let lista = |r: Resposta<Vec<Value>>| r.map(Value::from);
    Ok(match metodo {
        "cofres" => lista(cli.cofres()),
        "cofre" => cli.cofre(texto(0)?),
        "execucoes_entre" => {
            lista(cli.execucoes_entre(texto(0)?, numero(1)?, numero(2)?, usize::try_from(numero(3)?)?))
        }
        "velas" => lista(cli.velas(texto(0)?, texto(1)?, numero(2)?, numero(3)?)),
        "financiamento" => lista(cli.financiamento(texto(0)?, numero(1)?, numero(2)?)),
        "meta_e_contextos" => cli.meta_e_contextos(),
        "spot_meta_e_contextos" => cli.spot_meta_e_contextos(),
        "funding_previsto" => cli.funding_previsto(),
        "ranking" => lista(cli.ranking()),
        "meta" => cli.meta(),
        "papel" => cli.papel(texto(0)?).map(Value::from),
        "estado" => cli.estado(texto(0)?),
        "portfolio" => cli.portfolio(texto(0)?),
        "aave" => cli.aave(texto(0)?),
        "morpho" => cli.morpho(texto(0)?),
        "llama" => cli.llama(texto(0)?),
        "deribit" => cli.deribit(texto(0)?, args[1].clone()),
        "rpc" => cli.rpc(texto(0)?, args[1].clone()),
        "gecko" => cli.gecko(texto(0)?),
        "texto" => cli.arquivo(texto(0)?).map(Value::from),
        "json_url" => cli.json(texto(0)?),
        _ => return Err(format!("pedido desconhecido: {metodo}").into()),
    }?)
}
