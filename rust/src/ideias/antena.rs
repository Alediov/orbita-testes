//! Uma rodada da antena (tools/ideias/ideias.py): os vídeos novos de cada canal, os itens dos feeds e dos sites, e a
//! transcrição do que ainda não tem.

use super::pagina::id_do_canal;
use super::transcricao::{BLOQUEIO, Info, Transcricao, motivo, pelo_transcript_api, pelo_yt_dlp};
use super::{Canal, Config, Fontes, Log, Pasta, VIDEO, Video, feeds, sites};
use crate::tempo::{DIA, iso_utc};
use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cmp::Reverse;

/// Sem transcrição: tenta de novo em até 6 rodadas.
pub const MAX_TENTATIVAS: i64 = 6;
/// Bloqueios seguidos do YouTube: a rodada para de transcrever.
const MAX_BLOQUEIOS: usize = 5;
const GUARDAR_DIAS: i64 = 200;
const MAX_RODADAS: usize = 30;
const VERSAO: i64 = 1;
const PROGRAMAS: [&str; 2] = ["yt-dlp", "youtube-transcript-api"];

/// Um vídeo achado no feed ou na lista de envios.
struct Achado {
    id: String,
    titulo: String,
    publicado: Option<String>,
    descricao: String,
    duracao: Value,
}

#[derive(Default)]
struct Placar {
    ok: usize,
    falhas: usize,
}

/// O que o canal tem de novo: o feed dele (com o id velho, procurado de novo pela página do @) e o estado da coleta.
fn do_feed(
    c: &Canal,
    anterior: &Value,
    fontes: &mut dyn Fontes,
    log: &mut Log,
) -> (Vec<Achado>, Value, Option<String>) {
    let chave = &c.chave;
    let mut id = c.channel_id.clone().filter(|x| !x.is_empty());
    id = id.or_else(|| Some(anterior["canais"][chave]["channel_id"].as_str()?.to_string()));
    let mut estado = json!({"nome": c.nome, "handle": c.handle, "channel_id": id, "foco": c.foco,
                            "feed": null, "erro": null, "achados": 0});
    let handle = c.handle.as_deref().filter(|h| !h.is_empty());
    for vez in 0..2 {
        if let (None, Some(h)) = (&id, handle) {
            match fontes.pagina(&format!("https://www.youtube.com/@{h}")) {
                Ok(p) => id = id_do_canal(&p),
                Err(e) => {
                    log.dizer(format!("{chave}: não deu para abrir a página do @{h}: {e}"));
                    estado["erro"] = json!(format!("página do canal: {e}"));
                    break;
                }
            }
            estado["channel_id"] = json!(id);
            log.dizer(format!("{chave}: channel_id pela página do @{h}: {}", id.as_deref().unwrap_or("?")));
        }
        let Some(canal) = &id else { break };
        match feeds::do_canal(fontes, canal) {
            Ok((_, videos)) => {
                (estado["feed"], estado["erro"]) = (json!(true), Value::Null);
                let achado = |v: feeds::DoCanal| Achado {
                    id: v.id,
                    titulo: v.titulo,
                    publicado: v.publicado,
                    descricao: v.descricao,
                    duracao: Value::Null,
                };
                return (videos.into_iter().map(achado).collect(), estado, id);
            }
            Err(e) => {
                log.dizer(format!("{chave}: feed falhou ({e})"));
                (estado["feed"], estado["erro"]) = (json!(false), json!(format!("feed: {e}")));
                if vez == 0 && handle.is_some() {
                    id = None;
                }
            }
        }
    }
    (vec![], estado, id)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Envios {
    entries: Vec<Envio>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Envio {
    id: Option<String>,
    title: Option<String>,
    duration: Value,
}

/// Junta os últimos envios do canal (a 1ª vez dele) ao que veio do feed.
fn juntar_envios(achados: &mut Vec<Achado>, lista: &str) -> Result<usize, String> {
    let lista: Envios = serde_json::from_str(lista).map_err(|e| e.to_string())?;
    let mut n = 0;
    for e in lista.entries {
        let Some(id) = e.id.filter(|x| !x.is_empty()) else { continue };
        n += 1;
        if let Some(a) = achados.iter_mut().find(|a| a.id == id) {
            a.duracao = e.duration;
        } else {
            let titulo = e.title.unwrap_or_default();
            achados.push(Achado { id, titulo, publicado: None, descricao: String::new(), duracao: e.duration });
        }
    }
    Ok(n)
}

impl Video {
    fn novo(a: Achado, canal: &str, agora: &str) -> Self {
        Video {
            canal: canal.into(),
            url: format!("{VIDEO}{}", a.id),
            id: a.id,
            titulo: a.titulo,
            publicado: a.publicado,
            duracao: a.duracao,
            descricao: a.descricao,
            motivo_sem_transcricao: Some("ainda não tentada".into()),
            visto: agora.into(),
            atualizado: agora.into(),
            ..Default::default()
        }
    }

    /// Completa o que faltava com o que o feed traz agora.
    fn completar(&mut self, a: Achado) {
        let vazio = |v: &Value| v.is_null() || *v == json!(0);
        if self.titulo.is_empty() {
            self.titulo = a.titulo;
        }
        if self.descricao.is_empty() {
            self.descricao = a.descricao;
        }
        if vazio(&self.duracao) && !vazio(&a.duracao) {
            self.duracao = a.duracao;
        }
        if let Some(p) = a.publicado.filter(|p| !p.is_empty()) {
            // a que veio pelo site era só aproximada
            let aproximada = self.publicado_aprox == Some(true);
            if aproximada || self.publicado.as_deref().unwrap_or("").is_empty() {
                self.publicado = Some(p);
            }
            if aproximada {
                self.publicado_aprox = None;
            }
        }
    }

    fn com_info(&mut self, info: Info) {
        if info.duration.as_f64().is_some_and(|d| d != 0.0) {
            self.duracao = info.duration; // a da página do vídeo vale mais que a da lista
        }
        if self.publicado.as_deref().unwrap_or("").is_empty() {
            let dia = |d: String| (d.len() == 8).then(|| format!("{}-{}-{}T00:00:00Z", &d[..4], &d[4..6], &d[6..]));
            let hora = info.timestamp.filter(|t| *t != 0.0).map(|t| iso_utc(t as i64 * 1000));
            self.publicado = hora.or_else(|| dia(info.upload_date.or(info.release_date)?));
        }
        if self.descricao.is_empty() {
            self.descricao = info.description.unwrap_or_default();
        }
        if self.titulo.is_empty() {
            self.titulo = info.title.unwrap_or_default();
        }
    }
}

/// Tenta os dois programas, na ordem.
fn transcrever(
    v: &mut Video,
    fontes: &mut dyn Fontes,
    placar: &mut [Placar; 2],
) -> Result<(Transcricao, &'static str), Vec<String>> {
    let mut motivos = vec![];
    for (k, programa) in PROGRAMAS.into_iter().enumerate() {
        let r = match k {
            0 if fontes.tem_yt_dlp() => {
                let (info, r) = pelo_yt_dlp(fontes, &v.id);
                v.com_info(info);
                r
            }
            1 if fontes.tem_transcript_api() => pelo_transcript_api(fontes, &v.id),
            _ => continue,
        };
        match r {
            Ok(t) => {
                placar[k].ok += 1;
                return Ok((t, programa));
            }
            Err(e) => {
                placar[k].falhas += 1;
                motivos.push(format!("{programa}: {}", motivo(&e)));
            }
        }
    }
    Err(motivos)
}

/// Os que ainda não têm transcrição: os nunca tentados antes dos que já falharam, os mais novos primeiro.
fn fila(videos: &IndexMap<String, Video>) -> Vec<String> {
    let falta = |v: &&Video| !v.tem_texto() && v.tentativas < MAX_TENTATIVAS && v.tipo.is_none();
    let mut fila: Vec<&Video> = videos.values().filter(falta).collect();
    fila.sort_by_key(|v| (v.tentativas > 0, Reverse(v.quando())));
    fila.into_iter().map(|v| v.id.clone()).collect()
}

/// Uma rodada: atualiza os vídeos e o índice da pasta e devolve os vídeos velhos que saíram.
pub fn rodada(
    pasta: &mut Pasta,
    config: &Config,
    fontes: &mut dyn Fontes,
    agora: i64,
    (inicio, max): (usize, usize),
    log: &mut Log,
) -> Vec<String> {
    let em = iso_utc(agora);
    let tem = [fontes.tem_yt_dlp(), fontes.tem_transcript_api()];
    let diz = |t: bool| if t { "sim" } else { "não" };
    log.dizer(format!("rodada {em}; yt-dlp {}, youtube-transcript-api {}", diz(tem[0]), diz(tem[1])));

    // 1) descobrir
    let videos = &mut pasta.videos;
    let (mut canais, mut novos) = (serde_json::Map::new(), 0);
    for c in &config.canais {
        let chave = &c.chave;
        let (mut achados, mut estado, id) = do_feed(c, &pasta.indice, fontes, log);
        let primeira = !videos.values().any(|v| v.canal == *chave);
        if let Some(id) = id.as_deref().filter(|_| primeira && tem[0] && inicio > 0) {
            match fontes.envios(id, inicio).and_then(|l| juntar_envios(&mut achados, &l)) {
                Ok(n) => log.dizer(format!("{chave}: 1ª rodada, {n} envios pela playlist")),
                Err(e) => log.dizer(format!("{chave}: lista pelo yt-dlp falhou: {}", motivo(&e))),
            }
        }
        estado["achados"] = json!(achados.len());
        log.dizer(format!("{chave}: {} no feed/lista, channel_id {}", achados.len(), id.as_deref().unwrap_or("?")));
        for a in achados {
            if let Some(v) = videos.get_mut(&a.id) {
                v.completar(a);
            } else {
                novos += 1;
                videos.insert(a.id.clone(), Video::novo(a, chave, &em));
            }
        }
        canais.insert(chave.clone(), estado);
    }
    for coletar in [feeds::coletar, sites::coletar] {
        let (estados, n) = coletar(config, videos, fontes, &em, log);
        canais.extend(estados);
        novos += n;
    }
    log.dizer(format!("{novos} vídeos novos"));

    // 2) transcrever
    let fila = fila(videos);
    let mut placar = [Placar::default(), Placar::default()];
    let (mut bloqueios, mut feitos) = (0, 0);
    for id in fila.iter().take(max) {
        if feitos > 0 {
            fontes.pausar();
        }
        feitos += 1;
        let v = &mut videos[id];
        let feita = transcrever(v, fontes, &mut placar);
        v.tentativas += 1;
        v.atualizado = em.clone();
        match feita {
            Ok((t, programa)) => {
                bloqueios = 0;
                let letras = t.texto.chars().count();
                log.dizer(format!("ok {} {id} ({programa}, {}, {letras} caracteres)", v.canal, t.idioma));
                (v.transcricao, v.idioma) = (Some(t.texto), Some(t.idioma));
                (v.fonte, v.motivo_sem_transcricao) = (Some(programa.into()), None);
            }
            Err(motivos) => {
                bloqueios = if motivos.iter().any(|m| m.ends_with(BLOQUEIO)) { bloqueios + 1 } else { 0 };
                let porque = if motivos.is_empty() { "nenhum método disponível".into() } else { motivos.join("; ") };
                log.dizer(format!("sem transcrição {} {id}: {porque}", v.canal));
                v.motivo_sem_transcricao = Some(porque);
            }
        }
        // insistir só gasta as tentativas dos outros vídeos
        if bloqueios >= MAX_BLOQUEIOS {
            log.dizer(format!("{MAX_BLOQUEIOS} bloqueios seguidos: o resto fica para a próxima rodada"));
            break;
        }
    }
    if fila.len() > feitos {
        log.dizer(format!("{} ficaram para a próxima rodada", fila.len() - feitos));
    }

    // 3) tirar os velhos e refazer o índice
    let limite = agora - GUARDAR_DIAS * DIA;
    let velho = |v: &Video| v.publicado.as_ref().is_some_and(|p| !p.is_empty()) && v.quando() < limite;
    let velhos: Vec<String> = videos.values().filter(|v| velho(v)).map(|v| v.id.clone()).collect();
    videos.retain(|id, _| !velhos.contains(id));
    let mut lista: Vec<&Video> = videos.values().collect();
    lista.sort_by(|a, b| b.quando().cmp(&a.quando()).then_with(|| a.id.cmp(&b.id)));
    let com_texto = lista.iter().filter(|v| v.tem_texto()).count();
    let mut rodadas = pasta.indice["rodadas"].as_array().cloned().unwrap_or_default();
    let metodo = |k: usize| json!({"ok": placar[k].ok, "falhas": placar[k].falhas, "disponivel": tem[k]});
    rodadas.push(json!({
        "em": em, "novos": novos, "transcritos": placar[0].ok + placar[1].ok,
        "metodos": {PROGRAMAS[0]: metodo(0), PROGRAMAS[1]: metodo(1)},
    }));
    let sobra = rodadas.len().saturating_sub(MAX_RODADAS);
    pasta.indice = json!({
        "versao": VERSAO, "atualizado": em,
        "sobre": "Antena de ideias do Órbita: vídeos dos canais acompanhados, com a transcrição em videos/<id>.json.",
        "canais": canais, "total": lista.len(), "comTranscricao": com_texto,
        "videos": lista.iter().map(|v| v.no_indice()).collect::<Vec<_>>(),
        "rodadas": rodadas[sobra..],
    });
    log.dizer(format!("fim: {} vídeos, {com_texto} com transcrição", lista.len()));
    velhos
}

impl Video {
    /// A linha do índice: tudo, menos os textos.
    fn no_indice(&self) -> Value {
        json!({
            "id": self.id, "canal": self.canal, "titulo": self.titulo, "publicado": self.publicado, "url": self.url,
            "duracao": self.duracao, "visto": self.visto, "atualizado": self.atualizado, "idioma": self.idioma,
            "fonte": self.fonte, "motivoSemTranscricao": self.motivo_sem_transcricao, "tentativas": self.tentativas,
            "tipo": self.tipo, "transcricao": self.tem_texto(),
            "caracteres": self.transcricao.as_ref().map_or(0, |t| t.chars().count()),
        })
    }
}
