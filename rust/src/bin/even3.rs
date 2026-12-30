//! Os eventos do Even3 (even3.yml): `even3 --dados <pasta do ramo eventos> [--data AAAA-MM-DD]` (sem a data: amanhã).

use orbita_testes::even3::indice::Indice;
use orbita_testes::even3::rodada::{Estado, rodar, velho_demais};
use orbita_testes::even3::{Log, Relogio};
use orbita_testes::ideias::agora;
use orbita_testes::tempo::de_iso;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

const PRAZO: Duration = Duration::from_secs(25 * 60);
const LOG_LINHAS: usize = 800;

/// O que está num JSON, ou nada se ele não existe. Um estragado para a rodada: gravar por cima perderia o histórico.
fn ler<T: DeserializeOwned>(caminho: &Path) -> Result<Option<T>, Box<dyn Error>> {
    match fs::read_to_string(caminho) {
        Ok(t) => Ok(Some(serde_json::from_str(&t).map_err(|e| format!("{}: {e}", caminho.display()))?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opcao = |nome: &str| args.iter().position(|a| a == nome).and_then(|k| args.get(k + 1)).map(|x| x.trim());
    let dados = PathBuf::from(opcao("--dados").ok_or("falta --dados")?);
    let relogio = Relogio(agora());
    let data = match opcao("--data").filter(|d| !d.is_empty()) {
        Some(d) => de_iso(d).ok_or("a data é AAAA-MM-DD")?,
        None => relogio.dia() + 1,
    };
    let pasta = dados.join("even3");
    fs::create_dir_all(&pasta)?;
    let indice: Option<Value> = ler(&pasta.join("indice.json"))?;
    let estado = Estado {
        indice: indice.map_or(Ok(Indice::new()), |mut i| serde_json::from_value(i["eventos"].take()))?,
        vistos: ler(&pasta.join("vistos.json"))?,
        ultimo: ler(&pasta.join("ultimo.json"))?.unwrap_or_default(),
    };
    let mut log = Log::default();
    let (saida, estado) = rodar(data, estado, &relogio, PRAZO, &mut log);

    let indice = serde_json::json!({ "versao": 1, "atualizado": relogio.gerado_em(), "eventos": estado.indice });
    fs::write(pasta.join("indice.json"), indice.to_string())?;
    fs::write(pasta.join("vistos.json"), serde_json::to_string(&estado.vistos)?)?;
    let mut texto = vec![];
    saida.serialize(&mut Serializer::with_formatter(&mut texto, PrettyFormatter::with_indent(b" ")))?;
    fs::write(pasta.join(format!("{}.json", saida.data)), &texto)?;
    fs::write(pasta.join("ultimo.json"), &texto)?;
    for arquivo in fs::read_dir(&pasta)? {
        let arquivo = arquivo?;
        if arquivo.file_name().to_str().is_some_and(|n| velho_demais(n, relogio.dia())) {
            fs::remove_file(arquivo.path())?;
        }
    }
    let antigo = fs::read_to_string(dados.join("log.txt")).unwrap_or_default();
    let cabeca = format!("===== {} =====", relogio.gerado_em());
    let linhas = std::iter::once(cabeca.as_str()).chain(log.linhas.iter().map(String::as_str)).chain([""]);
    let linhas: Vec<&str> = linhas.chain(antigo.lines()).take(LOG_LINHAS).collect();
    Ok(fs::write(dados.join("log.txt"), linhas.join("\n") + "\n")?)
}
