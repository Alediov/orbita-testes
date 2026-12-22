//! A fita de uma rodada das ideias no Python (tools/ideias/gravar_fita.py): o que havia na pasta, as respostas de cada
//! passo e o que ficou. Repete os passos sem rede e compara.

use super::{Config, Fontes, Legendas, Log, Pasta, Video, antena, descobrir, perfis};
use crate::comparar::{Diferencas, comparar};
use flate2::read::GzDecoder;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::error::Error;

#[derive(Deserialize)]
struct Fita {
    agora: i64,
    config: Config,
    antes: NaPasta,
    antena: Passo<Antena>,
    descobrir: Passo<Value>,
    perfis: Passo<Value>,
}

#[derive(Deserialize)]
struct NaPasta {
    indice: Value,
    videos: Vec<Video>,
    sugestoes: Value,
    canais: Value,
}

#[derive(Deserialize)]
struct Antena {
    indice: Value,
    /// na ordem dos nomes dos arquivos
    videos: Vec<Value>,
}

#[derive(Deserialize)]
struct Passo<T> {
    chamadas: Vec<(String, Value, Value)>,
    log: Vec<String>,
    depois: T,
    #[serde(default)]
    programas: (bool, bool),
    #[serde(default)]
    limites: (usize, usize),
}

/// As respostas de um passo. Um pedido que o Python não fez vira erro e fica anotado.
struct Toca {
    respostas: HashMap<String, VecDeque<Value>>,
    programas: (bool, bool),
    fora: Vec<String>,
}

impl Toca {
    fn pedir<T: DeserializeOwned>(&mut self, metodo: &str, args: Value) -> Result<T, String> {
        let k = format!("{metodo}{args}");
        let Some(mut r) = self.respostas.get_mut(&k).and_then(VecDeque::pop_front) else {
            self.fora.push(format!("pedido que o Python não fez: {k}"));
            return Err("fora da fita".into());
        };
        match r["erro"].as_str() {
            Some(e) => Err(e.into()),
            None => serde_json::from_value(r["ok"].take()).map_err(|e| e.to_string()),
        }
    }
}

impl Fontes for Toca {
    fn pagina(&mut self, url: &str) -> Result<String, String> {
        self.pedir("pagina", json!([url]))
    }

    fn tem_yt_dlp(&self) -> bool {
        self.programas.0
    }

    fn envios(&mut self, canal: &str, n: usize) -> Result<String, String> {
        self.pedir("envios", json!([canal, n]))
    }

    fn legendas(&mut self, video: &str) -> Result<Legendas, String> {
        self.pedir("legendas", json!([video]))
    }

    fn tem_transcript_api(&self) -> bool {
        self.programas.1
    }

    fn falas(&mut self, video: &str, idiomas: &[&str]) -> Result<String, String> {
        self.pedir("falas", json!([video, idiomas]))
    }

    fn pausar(&mut self) {}
}

/// Um passo pela fita: compara o log e os pedidos e devolve o que o passo deu.
fn repetir<T, R>(
    passo: &mut Passo<T>,
    d: &mut Diferencas,
    nome: &str,
    rodar: impl FnOnce(&mut Toca, &mut Log) -> R,
) -> R {
    let mut toca = Toca { respostas: HashMap::new(), programas: passo.programas, fora: vec![] };
    for (metodo, args, r) in passo.chamadas.drain(..) {
        toca.respostas.entry(format!("{metodo}{args}")).or_default().push_back(r);
    }
    let mut log = Log::default();
    let r = rodar(&mut toca, &mut log);
    let log: Vec<String> = log.linhas.into_iter().map(|l| l.texto).collect();
    d.somar(comparar(&format!("{nome}.log"), &json!(passo.log), &json!(log), false));
    let faltou = toca.respostas.iter().filter(|(_, v)| !v.is_empty());
    toca.fora.extend(faltou.map(|(k, v)| format!("pedido que o Rust não fez ({}×): {k}", v.len())));
    d.somar(comparar(&format!("{nome}.pedidos"), &json!([]), &json!(toca.fora), false));
    r
}

pub fn conferir(caminho: &str) -> Result<Diferencas, Box<dyn Error>> {
    let fita = GzDecoder::new(std::fs::File::open(caminho)?);
    let mut f: Fita = serde_json::from_reader(std::io::BufReader::new(fita))?;
    let (agora, config) = (f.agora, &f.config);
    let videos = f.antes.videos.into_iter().map(|v| (v.id.clone(), v)).collect();
    let mut pasta = Pasta { indice: f.antes.indice, videos, sugestoes: f.antes.sugestoes, canais: f.antes.canais };
    let mut d = Diferencas::default();

    let limites = f.antena.limites;
    repetir(&mut f.antena, &mut d, "antena", |toca, log| antena::rodada(&mut pasta, config, toca, agora, limites, log));
    d.somar(comparar("indice", &f.antena.depois.indice, &pasta.indice, false));
    // no arquivo, um vídeo sem um campo é o mesmo que com ele vazio
    pasta.videos.sort_keys();
    let videos: Vec<&Video> = pasta.videos.values().collect();
    d.somar(comparar("videos", &json!(f.antena.depois.videos), &json!(videos), true));

    let r = repetir(&mut f.descobrir, &mut d, "descobrir", |t, log| descobrir::rodada(&pasta, config, t, agora, log));
    d.somar(comparar("sugestoes", &f.descobrir.depois, &r, true));
    let r = repetir(&mut f.perfis, &mut d, "perfis", |t, log| perfis::rodada(&pasta, config, t, agora, log));
    d.somar(comparar("canais", &f.perfis.depois, &r, false));
    Ok(d)
}
