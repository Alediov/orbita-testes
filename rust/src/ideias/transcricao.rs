//! A transcrição de um vídeo: as legendas (pt, senão en) pelo yt-dlp e, se falhar, pelo youtube-transcript-api.

use super::texto::{cortar, entidades, regex, sem_tags, uma_linha};
use super::{Fontes, Legendas};
use serde::Deserialize;
use serde_json::Value;

const IDIOMAS: [(&str, &[&str]); 2] = [("pt", &["pt", "pt-BR", "pt-PT"]), ("en", &["en", "en-US"])];
pub const BLOQUEIO: &str = "bloqueio do YouTube a este IP";
const SEM_LEGENDAS: &str = "sem legendas";

/// O que o yt-dlp sabe do vídeo (`.info.json`).
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Info {
    pub duration: Value,
    pub timestamp: Option<f64>,
    pub upload_date: Option<String>,
    pub release_date: Option<String>,
    pub description: Option<String>,
    pub title: Option<String>,
}

pub struct Transcricao {
    pub texto: String,
    pub idioma: String,
}

/// Legenda WebVTT ou SRT em texto corrido. As automáticas do YouTube repetem a linha anterior a cada bloco: fica a 1ª
/// vez de cada linha, comparando com as três últimas.
fn de_legenda(vtt: &str) -> String {
    const FORA: [&str; 5] = ["Kind:", "Language:", "NOTE", "STYLE", "REGION"];
    let tempo = regex!(r"^\d{1,2}:\d{2}(:\d{2})?[.,]\d{3}\s+-->");
    let mut linhas: Vec<String> = vec![];
    for s in vtt.split('\n').map(str::trim) {
        let cabecalho = s == "WEBVTT" || FORA.iter().any(|f| s.starts_with(f));
        if cabecalho || s.bytes().all(|b| b.is_ascii_digit()) || tempo.is_match(s) {
            continue;
        }
        let t = uma_linha(&entidades(&sem_tags(s, "")));
        let som = matches!(t.as_str(), "" | "[Música]" | "[Music]" | "[Aplausos]" | "[Applause]");
        if !som && !linhas[linhas.len().saturating_sub(3)..].contains(&t) {
            linhas.push(t);
        }
    }
    linhas.join(" ")
}

/// O motivo de uma falha, em poucas palavras.
pub fn motivo(erro: &str) -> String {
    const MOTIVOS: [(&str, &[&str]); 4] = [
        (
            BLOQUEIO,
            &[
                "sign in to confirm",
                "not a bot",
                "429",
                "too many requests",
                "ipblocked",
                "blocking requests",
                "blocked",
            ],
        ),
        (
            SEM_LEGENDAS,
            &["no subtitles", "transcriptsdisabled", "subtitles are disabled", "notranscriptfound", "no transcript"],
        ),
        ("estreia ou ao vivo ainda não aconteceu", &["premiere", "live event", "upcoming", "will begin", "this live"]),
        (
            "vídeo indisponível",
            &[
                "private video",
                "video unavailable",
                "members-only",
                "join this channel",
                "no longer available",
                "content isn’t available",
                "content isn't available",
            ],
        ),
    ];
    let m = erro.to_lowercase();
    if let Some((nome, _)) = MOTIVOS.iter().find(|(_, sinais)| sinais.iter().any(|s| m.contains(s))) {
        return (*nome).into();
    }
    let linhas: Vec<&str> = erro.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect();
    // o youtube-transcript-api põe o motivo no meio e termina com um pedido de ajuda
    let causa = linhas.iter().position(|l| l.contains("caused by")).and_then(|k| linhas.get(k + 1));
    format!("erro: {}", cortar(causa.or(linhas.last()).unwrap_or(&"?"), 200))
}

/// Pelo yt-dlp. Os metadados do vídeo vêm mesmo sem legenda.
pub fn pelo_yt_dlp(fontes: &mut dyn Fontes, video: &str) -> (Info, Result<Transcricao, String>) {
    match fontes.legendas(video) {
        Ok(l) => ler_legendas(&l),
        Err(e) => (Info::default(), Err(e)),
    }
}

fn ler_legendas(l: &Legendas) -> (Info, Result<Transcricao, String>) {
    let info = l.arquivos.iter().find(|(nome, _)| nome.ends_with(".info.json"));
    let info = info.and_then(|(_, x)| serde_json::from_str(x).ok()).unwrap_or_default();
    // "<id>.pt-orig.vtt" → pt-orig
    let idioma = |nome: &str| nome.rsplit('.').nth(1).unwrap_or("").to_string();
    let subs: Vec<(String, &String)> = l
        .arquivos
        .iter()
        .filter(|(nome, _)| nome.ends_with(".vtt") || nome.ends_with(".srt"))
        .map(|(nome, texto)| (idioma(nome), texto))
        .collect();
    let do_idioma = |quer: &str| subs.iter().find(|(i, _)| i.split('-').next() == Some(quer));
    let Some((idioma, legenda)) = do_idioma("pt").or_else(|| do_idioma("en")).or(subs.first()) else {
        let erro = match (l.codigo, l.erros.as_str()) {
            (0, _) => "no subtitles".into(),
            (c, "") => format!("yt-dlp saiu com {c}"),
            (_, e) => e.into(),
        };
        return (info, Err(erro));
    };
    let texto = de_legenda(legenda);
    if texto.is_empty() {
        return (info, Err("no subtitles (legenda vazia)".into()));
    }
    (info, Ok(Transcricao { texto, idioma: idioma.clone() }))
}

#[derive(Deserialize)]
struct Fala {
    text: String,
}

/// Pelo youtube-transcript-api: um idioma de cada vez, o seguinte só quando não há legenda no primeiro.
pub fn pelo_transcript_api(fontes: &mut dyn Fontes, video: &str) -> Result<Transcricao, String> {
    for (idioma, codigos) in IDIOMAS {
        let saida = fontes.falas(video, codigos)?;
        let falas = match serde_json::from_str::<[Vec<Fala>; 1]>(&saida) {
            Ok([falas]) => falas,
            Err(_) if motivo(&saida) == SEM_LEGENDAS => continue,
            Err(_) => return Err(saida),
        };
        let ditas = falas.iter().filter(|f| !matches!(f.text.as_str(), "[Música]" | "[Music]"));
        let texto = uma_linha(&ditas.map(|f| entidades(&f.text)).collect::<Vec<_>>().join(" "));
        if !texto.is_empty() {
            return Ok(Transcricao { texto, idioma: idioma.into() });
        }
    }
    Err("no transcript".into())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn legendas_que_rolam() {
        let vtt =
            "WEBVTT\nKind: captions\n\n00:00:00.000 --> 00:00:02.000 align:start\n\nolá<00:00:00.500><c> pessoal</c>\n
00:00:02.000 --> 00:00:02.010\nolá pessoal\nvamos ver &amp; ouvir\n\n00:00:04.000 --> 00:00:06.000\n[Música]\n";
        assert_eq!(de_legenda(vtt), "olá pessoal vamos ver & ouvir");
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nUm <i>dois</i>\n\n2\n00:00:02,000 --> 00:00:03,000\ntrês\n";
        assert_eq!(de_legenda(srt), "Um dois três");
    }

    #[test]
    fn motivos() {
        assert_eq!(motivo("HTTP Error 429: Too Many Requests"), BLOQUEIO);
        assert_eq!(motivo("This live event will begin in 3 hours"), "estreia ou ao vivo ainda não aconteceu");
        let api =
            "Could not retrieve! This is most likely caused by:\n\nA forma mudou\n\nIf you are sure, create an issue";
        assert_eq!(motivo(api), "erro: A forma mudou");
        assert_eq!((motivo("ERROR: a\nERROR: b\n"), motivo("")), ("erro: ERROR: b".into(), "erro: ?".into()));
    }

    #[test]
    fn o_portugues_primeiro() {
        let arquivos = [("v.en.vtt", "hello"), ("v.pt-orig.vtt", "oi"), ("v.info.json", r#"{"title": "T"}"#)];
        let arquivos = arquivos.map(|(n, t)| (n.to_string(), t.to_string())).into();
        let (info, t) = ler_legendas(&Legendas { arquivos, ..Default::default() });
        let t = t.unwrap();
        assert_eq!((info.title.as_deref(), t.texto.as_str(), t.idioma.as_str()), (Some("T"), "oi", "pt-orig"));
        let (_, t) = ler_legendas(&Legendas { codigo: 1, erros: "Private video".into(), ..Default::default() });
        assert_eq!(t.err().as_deref(), Some("Private video"));
    }
}
