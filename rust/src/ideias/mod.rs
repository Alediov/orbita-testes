//! A antena de ideias (docs/regras/ideias.md): os vídeos e artigos novos dos canais, blogs e sites que ele acompanha, com o
//! texto (`antena`), os canais parecidos (`descobrir`) e a foto e os números de cada canal (`perfis`). Tudo público, sem
//! chave; quem lê e classifica é a tarefa do repositório do app.

pub mod antena;
pub mod descobrir;
mod feeds;
pub mod fita;
mod pagina;
pub mod perfis;
pub mod rede;
mod sites;
mod texto;
mod transcricao;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

const FEED: &str = "https://www.youtube.com/feeds/videos.xml?channel_id=";
const VIDEO: &str = "https://www.youtube.com/watch?v=";
/// Os vídeos do feed do YouTube têm sempre no máximo 15 itens.
const MAX_DO_FEED: usize = 15;

/// O que baixar as legendas de um vídeo deixou.
#[derive(Default, Deserialize)]
pub struct Legendas {
    pub codigo: i32,
    pub erros: String,
    /// nome do arquivo → o que está nele (o `.info.json` e as legendas)
    pub arquivos: BTreeMap<String, String>,
}

/// As páginas públicas e os dois programas de legendas.
pub trait Fontes {
    fn pagina(&mut self, url: &str) -> Result<String, String>;
    fn tem_yt_dlp(&self) -> bool;
    /// O JSON dos últimos `n` envios do canal, pelo yt-dlp.
    fn envios(&mut self, canal: &str, n: usize) -> Result<String, String>;
    fn legendas(&mut self, video: &str) -> Result<Legendas, String>;
    fn tem_transcript_api(&self) -> bool;
    /// O que o youtube-transcript-api imprime: o JSON das falas ou o motivo.
    fn falas(&mut self, video: &str, idiomas: &[&str]) -> Result<String, String>;
    /// Entre dois vídeos, para não parecer robô.
    fn pausar(&mut self);
}

/// `config/ideias-canais.json`.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Config {
    canais: Vec<Canal>,
    feeds: Vec<Feed>,
    sites: Vec<Site>,
    /// As buscas gerais dos canais parecidos.
    buscas: Vec<String>,
    idiomas: Option<Vec<String>>,
    dispensados: Vec<Dispensado>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Canal {
    chave: String,
    nome: String,
    handle: Option<String>,
    channel_id: Option<String>,
    foco: Option<String>,
    buscas: Vec<String>,
    #[serde(rename = "seguidoEm")]
    seguido_em: Value,
    /// Seguido pelo app, a partir de uma sugestão daqui.
    sugerido: Option<bool>,
}

impl Canal {
    /// O foco dos seguidos pelo app é só "parecido com X": não diz o assunto.
    fn assunto(&self) -> &str {
        if self.sugerido == Some(true) { "" } else { self.foco.as_deref().unwrap_or("") }
    }
}

#[derive(Deserialize)]
struct Feed {
    chave: String,
    nome: Option<String>,
    url: String,
    tipo: Option<String>,
    foco: Option<String>,
    #[serde(default)]
    palavras: Vec<String>,
    max: Option<usize>,
    ativo: Option<bool>,
}

#[derive(Deserialize)]
struct Site {
    chave: String,
    nome: Option<String>,
    url: String,
    tipo: Option<String>,
    foco: Option<String>,
    /// O canal dono dos vídeos embutidos nos artigos.
    canal: Option<String>,
    #[serde(default)]
    ignorar: Vec<String>,
    padrao: Option<String>,
    max: Option<usize>,
    ativo: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Dispensado {
    channel_id: Option<String>,
    handle: Option<String>,
}

/// Um vídeo, artigo ou episódio (`videos/<id>.json`).
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Video {
    pub canal: String,
    pub id: String,
    titulo: String,
    publicado: Option<String>,
    /// A data é a de quando o site foi lido.
    #[serde(skip_serializing_if = "Option::is_none")]
    publicado_aprox: Option<bool>,
    url: String,
    duracao: Value,
    descricao: String,
    /// Só os de fora do YouTube: blog, newsletter, podcast ou site.
    #[serde(skip_serializing_if = "Option::is_none")]
    tipo: Option<String>,
    transcricao: Option<String>,
    idioma: Option<String>,
    fonte: Option<String>,
    motivo_sem_transcricao: Option<String>,
    tentativas: i64,
    visto: String,
    atualizado: String,
    /// O artigo de onde o vídeo veio.
    #[serde(skip_serializing_if = "Option::is_none")]
    site: Option<String>,
}

impl Video {
    /// Quando foi publicado, em ms (0 sem data).
    fn quando(&self) -> i64 {
        self.publicado.as_deref().and_then(crate::tempo::instante_iso).unwrap_or(0)
    }

    fn tem_texto(&self) -> bool {
        self.transcricao.as_ref().is_some_and(|t| !t.is_empty())
    }
}

/// O que há no ramo `ideias`.
#[derive(Default)]
pub struct Pasta {
    pub indice: Value,
    pub videos: IndexMap<String, Video>,
    pub sugestoes: Value,
    pub canais: Value,
}

impl Pasta {
    /// Os vídeos do YouTube (sem os itens dos blogs e podcasts).
    fn do_youtube(&self) -> impl Iterator<Item = &Video> {
        self.videos.values().filter(|v| v.tipo.is_none())
    }
}

pub struct Linha {
    /// ms
    pub quando: i64,
    pub texto: String,
}

/// O log da rodada, também na tela.
#[derive(Default)]
pub struct Log {
    pub linhas: Vec<Linha>,
    pub eco: bool,
}

impl Log {
    pub fn dizer(&mut self, texto: String) {
        if self.eco {
            println!("{texto}");
        }
        self.linhas.push(Linha { quando: agora(), texto });
    }
}

/// O relógio, em ms.
pub fn agora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
