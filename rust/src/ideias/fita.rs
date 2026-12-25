//! A fita de uma rodada das ideias: o que havia na pasta, as respostas de cada
//! passo e o que ficou. Repete os passos sem rede e compara.

use super::{Config, Fontes, Legendas, Log, Pasta, Video, antena, descobrir, perfis};
use crate::fita::{Repetida, Sobras, descomprimir};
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

/// As respostas de um passo. Um pedido que não está nela vira erro e fica anotado.
struct Toca {
    respostas: HashMap<String, VecDeque<Value>>,
    programas: (bool, bool),
    fora: Vec<String>,
}

impl Toca {
    fn pedir<T: DeserializeOwned>(&mut self, metodo: &str, args: Value) -> Result<T, String> {
        let k = format!("{metodo}{args}");
        let Some(mut r) = self.respostas.get_mut(&k).and_then(VecDeque::pop_front) else {
            self.fora.push(format!("pedido que não está na fita: {k}"));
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
fn repetir_passo<T, R>(
    passo: &mut Passo<T>,
    feita: &mut Repetida,
    onde_o_log: &'static str,
    rodar: impl FnOnce(&mut Toca, &mut Log) -> R,
) -> R {
    let mut toca = Toca { respostas: HashMap::new(), programas: passo.programas, fora: vec![] };
    for (metodo, args, r) in passo.chamadas.drain(..) {
        toca.respostas.entry(format!("{metodo}{args}")).or_default().push_back(r);
    }
    let mut log = Log::default();
    let r = rodar(&mut toca, &mut log);
    let log: Vec<String> = log.linhas.into_iter().map(|l| l.texto).collect();
    feita.parte(onde_o_log, &json!(passo.log), json!(log), false);
    let faltou = toca.respostas.iter().filter(|(_, v)| !v.is_empty());
    toca.fora.extend(faltou.map(|(k, v)| format!("pedido que o passo não fez ({}×): {k}", v.len())));
    feita.pedidos(Sobras::a_mais(toca.fora));
    r
}

pub fn repetir(caminho: &str) -> Result<Repetida, Box<dyn Error>> {
    let mut f: Fita = serde_json::from_str(&descomprimir(caminho)?)?;
    let (agora, config) = (f.agora, &f.config);
    let videos = f.antes.videos.into_iter().map(|v| (v.id.clone(), v)).collect();
    let mut pasta = Pasta { indice: f.antes.indice, videos, sugestoes: f.antes.sugestoes, canais: f.antes.canais };
    let mut feita = Repetida::default();

    let limites = f.antena.limites;
    repetir_passo(&mut f.antena, &mut feita, "/antena/log", |toca, log| {
        antena::rodada(&mut pasta, config, toca, agora, limites, log)
    });
    feita.parte("/antena/depois/indice", &f.antena.depois.indice, pasta.indice.clone(), false);
    // no arquivo, um vídeo sem um campo é o mesmo que com ele vazio
    pasta.videos.sort_keys();
    let videos: Vec<&Video> = pasta.videos.values().collect();
    feita.parte("/antena/depois/videos", &json!(f.antena.depois.videos), json!(videos), true);

    let r = repetir_passo(&mut f.descobrir, &mut feita, "/descobrir/log", |toca, log| {
        descobrir::rodada(&pasta, config, toca, agora, log)
    });
    feita.parte("/descobrir/depois", &f.descobrir.depois, json!(r), true);
    let r = repetir_passo(&mut f.perfis, &mut feita, "/perfis/log", |toca, log| {
        perfis::rodada(&pasta, config, toca, agora, log)
    });
    feita.parte("/perfis/depois", &f.perfis.depois, json!(r), false);
    Ok(feita)
}
