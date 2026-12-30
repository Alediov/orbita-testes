//! Os concursos de Cascavel (concursos.yml): `concursos --dados <pasta do ramo concursos> [--materiais <pasta>]…`

use orbita_testes::concursos::{Erro, Estado, Site, ler_materiais, pastas, rodar};
use orbita_testes::ideias::agora;
use orbita_testes::tempo::{dia_de, iso_utc};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::ser::{PrettyFormatter, Serializer};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{error::Error, fs, io, thread};

/// Entre uma página e outra: o site é de graça.
const PAUSA: Duration = Duration::from_secs(1);
const LOG_LINHAS: usize = 400;

struct Pci(ureq::Agent);

impl Site for Pci {
    fn pegar(&mut self, url: &str) -> Result<String, Erro> {
        thread::sleep(PAUSA);
        let tentar =
            |_| self.0.get(url).header("Accept-Language", "pt-BR").call().and_then(|mut r| r.body_mut().read_to_vec());
        let mut erro = String::new();
        for n in 1..=3 {
            match tentar(n) {
                Ok(corpo) => return Ok(String::from_utf8_lossy(&corpo).into_owned()),
                Err(ureq::Error::StatusCode(404)) => return Err(Erro::NaoExiste),
                Err(e) => erro = e.to_string(),
            }
            thread::sleep(Duration::from_secs(5 * n));
        }
        Err(Erro::Outro(erro))
    }
}

/// O que está num JSON, ou o vazio se ele não existe. Um estragado para a rodada: gravar por cima perderia o histórico.
fn ler<T: DeserializeOwned + Default>(caminho: &Path) -> Result<T, Box<dyn Error>> {
    match fs::read_to_string(caminho) {
        Ok(t) => Ok(serde_json::from_str(&t).map_err(|e| format!("{}: {e}", caminho.display()))?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}

fn gravar(caminho: &Path, x: &impl Serialize) -> Result<(), Box<dyn Error>> {
    let mut texto = vec![];
    x.serialize(&mut Serializer::with_formatter(&mut texto, PrettyFormatter::with_indent(b" ")))?;
    Ok(fs::write(caminho, texto)?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opcoes = |nome: &'static str| args.windows(2).filter(move |a| a[0] == nome).map(|a| &a[1]);
    let dados = PathBuf::from(opcoes("--dados").next().ok_or("falta --dados")?);
    let pasta = dados.join("concursos");
    fs::create_dir_all(&pasta)?;
    let (ultimo, indice) = (pasta.join("ultimo.json"), pasta.join("indice.json"));
    let estado = Estado { ultimo: ler(&ultimo)?, indice: ler(&indice)? };
    let (hoje, mut log) = (dia_de(agora()), vec![]);
    let materiais = ler_materiais(&pastas(opcoes("--materiais")), &mut log);
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(40)))
        .user_agent("Mozilla/5.0 (compatible; busca-de-concursos/1.0)")
        .build();
    let estado = rodar(&hoje, &iso_utc(agora()), estado, &materiais, &mut Pci(config.into()), &mut log);
    log.iter().for_each(|l| println!("{l}"));
    gravar(&ultimo, &estado.ultimo)?;
    gravar(&indice, &estado.indice)?;
    let antigo = fs::read_to_string(dados.join("log.txt")).unwrap_or_default();
    let cabeca = format!("== {hoje}");
    let linhas = std::iter::once(cabeca.as_str()).chain(log.iter().map(String::as_str));
    let linhas: Vec<&str> = linhas.chain(antigo.lines().take(LOG_LINHAS)).collect();
    Ok(fs::write(dados.join("log.txt"), linhas.join("\n") + "\n")?)
}
