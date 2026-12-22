//! A antena de ideias (ideias.yml), um passo por vez, sobre a pasta do ramo `ideias`:
//!
//! - `ideias antena --dados <pasta> [--config <arquivo>] [--inicio 30] [--max 40]`
//! - `ideias descobrir --dados <pasta> [--config <arquivo>] [--cada <dias>]`
//! - `ideias perfis --dados <pasta> [--config <arquivo>] [--cada <horas>]`

use orbita_testes::ideias::rede::Rede;
use orbita_testes::ideias::{Config, Log, Pasta, Video, agora, antena, descobrir, perfis};
use orbita_testes::tempo::iso_utc;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

const ENTRE_PAGINAS: Duration = Duration::from_millis(2500);

/// O que está num JSON, ou o vazio se ele não existe ou não vale.
fn ler<T: DeserializeOwned + Default>(caminho: &Path) -> T {
    fs::read_to_string(caminho).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn gravar(caminho: &Path, x: &impl Serialize) -> Result<(), Box<dyn Error>> {
    let mut texto = vec![];
    x.serialize(&mut Serializer::with_formatter(&mut texto, PrettyFormatter::with_indent(b" ")))?;
    texto.push(b'\n');
    let rascunho = caminho.with_extension("tmp");
    fs::write(&rascunho, texto)?;
    Ok(fs::rename(rascunho, caminho)?)
}

fn abrir(dados: &Path) -> Result<Pasta, Box<dyn Error>> {
    let mut arquivos: Vec<PathBuf> =
        fs::read_dir(dados.join("videos"))?.map(|x| Ok(x?.path())).collect::<Result<_, std::io::Error>>()?;
    arquivos.retain(|a| a.extension().is_some_and(|e| e == "json"));
    arquivos.sort();
    let videos = arquivos.iter().map(|a| ler::<Video>(a)).filter(|v| !v.id.is_empty());
    Ok(Pasta {
        videos: videos.map(|v| (v.id.clone(), v)).collect(),
        indice: ler(&dados.join("indice.json")),
        sugestoes: ler(&dados.join("sugestoes.json")),
        canais: ler(&dados.join("canais.json")),
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opcao = |nome: &str| args.iter().position(|a| a == nome).and_then(|k| args.get(k + 1)).map(String::as_str);
    let numero = |nome: &str, padrao: f64| opcao(nome).map_or(Ok(padrao), str::parse::<f64>);
    let passo = args.first().map_or("", String::as_str);
    let dados = PathBuf::from(opcao("--dados").ok_or("falta --dados")?);
    fs::create_dir_all(dados.join("videos"))?;
    let config: Config =
        serde_json::from_str(&fs::read_to_string(opcao("--config").unwrap_or("config/ideias-canais.json"))?)?;
    let mut pasta = abrir(&dados)?;
    let mut log = Log { eco: true, ..Default::default() };
    let agora = agora();
    match passo {
        "antena" => {
            let limites = (numero("--inicio", 30.0)? as usize, numero("--max", 40.0)? as usize);
            let mut rede = Rede::nova(Duration::ZERO);
            let velhos = antena::rodada(&mut pasta, &config, &mut rede, agora, limites, &mut log);
            let arquivo = |id: &str| dados.join("videos").join(format!("{id}.json"));
            pasta.videos.iter().try_for_each(|(id, v)| gravar(&arquivo(id), v))?;
            velhos.iter().filter(|id| arquivo(id).exists()).try_for_each(|id| fs::remove_file(arquivo(id)))?;
            gravar(&dados.join("indice.json"), &pasta.indice)?;
        }
        "descobrir" => {
            let cada = numero("--cada", 0.0)?;
            if cada > 0.0 && !descobrir::precisa(&pasta.sugestoes, cada, agora) {
                println!("a última descoberta tem menos de {cada} dias: nada a fazer");
                return Ok(());
            }
            let sugestoes = descobrir::rodada(&pasta, &config, &mut Rede::nova(ENTRE_PAGINAS), agora, &mut log);
            gravar(&dados.join("sugestoes.json"), &sugestoes)?;
        }
        "perfis" => {
            let cada = numero("--cada", 20.0)?;
            if !perfis::precisa(&pasta.canais, cada, agora) {
                println!("canais.json tem menos de {cada} h: nada a fazer");
                return Ok(());
            }
            let canais: Value = perfis::rodada(&pasta, &config, &mut Rede::nova(ENTRE_PAGINAS), agora, &mut log);
            gravar(&dados.join("canais.json"), &canais)?;
        }
        _ => return Err("falta o passo: antena, descobrir ou perfis".into()),
    }
    // a antena começa o log da rodada; os outros passos continuam nele
    let novo = passo == "antena";
    let mut arquivo =
        fs::OpenOptions::new().create(true).write(true).append(!novo).truncate(novo).open(dados.join("log.txt"))?;
    for l in &log.linhas {
        let quem = if novo { String::new() } else { format!("[{passo}] ") };
        writeln!(arquivo, "{} {quem}{}", &iso_utc(l.quando)[11..19], l.texto)?;
    }
    Ok(())
}
