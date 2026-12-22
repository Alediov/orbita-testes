//! As páginas públicas, o yt-dlp e o youtube-transcript-api de verdade.

use super::{Fontes, Legendas, VIDEO};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

/// Como um navegador comum: o YouTube recusa quem não se parece com um.
const NAVEGADOR: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";
/// O aviso de cookies já respondido (senão vem a página dele).
const COOKIES: &str = "SOCS=CAI; CONSENT=YES+";
const PRAZO: Duration = Duration::from_secs(30);
const PRAZO_PROGRAMA: u32 = 180;
const ENTRE_VIDEOS: Duration = Duration::from_secs(4);
const PAGINA_MAX: u64 = 64 << 20;

pub struct Rede {
    agente: ureq::Agent,
    /// Entre duas páginas.
    pausa: Duration,
    ultima: Option<Instant>,
    yt_dlp: Option<PathBuf>,
    transcript_api: Option<PathBuf>,
}

impl Rede {
    pub fn nova(pausa: Duration) -> Self {
        let config = ureq::Agent::config_builder().timeout_global(Some(PRAZO)).user_agent(NAVEGADOR).build();
        Rede {
            agente: config.into(),
            pausa,
            ultima: None,
            yt_dlp: instalado("yt-dlp"),
            transcript_api: instalado("youtube_transcript_api"),
        }
    }

    fn yt_dlp(&self, args: &[&str]) -> Result<Saida, String> {
        rodar(self.yt_dlp.as_ref().ok_or("sem o yt-dlp")?, args)
    }
}

fn instalado(programa: &str) -> Option<PathBuf> {
    let caminhos = std::env::var_os("PATH")?;
    std::env::split_paths(&caminhos).map(|p| p.join(programa)).find(|p| p.is_file())
}

struct Saida {
    codigo: i32,
    saida: String,
    erros: String,
}

/// Um programa de fora, com prazo (o `timeout` sai com 124).
fn rodar(programa: &PathBuf, args: &[&str]) -> Result<Saida, String> {
    let r = Command::new("timeout").arg(PRAZO_PROGRAMA.to_string()).arg(programa).args(args).output();
    let r = r.map_err(|e| e.to_string())?;
    let codigo = r.status.code().unwrap_or(-1);
    let texto = |x: &[u8]| String::from_utf8_lossy(x).into_owned();
    let erros = if codigo == 124 { format!("passou de {PRAZO_PROGRAMA} s") } else { texto(&r.stderr) };
    Ok(Saida { codigo, saida: texto(&r.stdout), erros })
}

impl Fontes for Rede {
    fn pagina(&mut self, url: &str) -> Result<String, String> {
        if let Some(t) = self.ultima {
            std::thread::sleep(self.pausa.saturating_sub(t.elapsed()));
        }
        self.ultima = Some(Instant::now());
        let pedido =
            self.agente.get(url).header("Accept-Language", "pt-BR,pt;q=0.9,en;q=0.8").header("Cookie", COOKIES);
        let corpo = pedido.call().and_then(|mut r| r.body_mut().with_config().limit(PAGINA_MAX).read_to_vec());
        Ok(String::from_utf8_lossy(&corpo.map_err(|e| e.to_string())?).into_owned())
    }

    fn tem_yt_dlp(&self) -> bool {
        self.yt_dlp.is_some()
    }

    fn envios(&mut self, canal: &str, n: usize) -> Result<String, String> {
        // a playlist "UU…" do canal "UC…" tem todos os envios, com os Shorts
        let playlist = format!("https://www.youtube.com/playlist?list=UU{}", canal.get(2..).unwrap_or(""));
        let r =
            self.yt_dlp(&["--flat-playlist", "-J", "--playlist-end", &n.to_string(), "--no-warnings", &playlist])?;
        match (r.codigo, r.erros.is_empty()) {
            (0, _) => Ok(r.saida),
            (c, true) => Err(format!("yt-dlp saiu com {c}")),
            _ => Err(r.erros),
        }
    }

    fn legendas(&mut self, video: &str) -> Result<Legendas, String> {
        let pasta = std::env::temp_dir().join(format!("ideias-{}-{video}", std::process::id()));
        std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
        let r = self.yt_dlp(&[
            "--skip-download",
            "--write-subs",
            "--write-auto-subs",
            "--write-info-json",
            "--sub-langs",
            "pt.*,pt,en.*,en,-live_chat",
            "--sub-format",
            "vtt/srt/best",
            "--no-warnings",
            "--no-progress",
            "-o",
            &pasta.join("%(id)s.%(ext)s").to_string_lossy(),
            &format!("{VIDEO}{video}"),
        ]);
        let arquivos = std::fs::read_dir(&pasta).into_iter().flatten().filter_map(|x| {
            let x = x.ok()?;
            let nome = x.file_name().into_string().ok()?;
            let serve = [".info.json", ".vtt", ".srt"].iter().any(|f| nome.ends_with(f));
            serve.then(|| Some((nome, String::from_utf8_lossy(&std::fs::read(x.path()).ok()?).into_owned())))?
        });
        let arquivos = arquivos.collect();
        let _ = std::fs::remove_dir_all(&pasta); // é só o rascunho desta chamada
        r.map(|r| Legendas { codigo: r.codigo, erros: r.erros, arquivos })
    }

    fn tem_transcript_api(&self) -> bool {
        self.transcript_api.is_some()
    }

    fn falas(&mut self, video: &str, idiomas: &[&str]) -> Result<String, String> {
        let programa = self.transcript_api.as_ref().ok_or("sem o youtube-transcript-api")?;
        let r = rodar(programa, &[&[video, "--format", "json", "--languages"], idiomas].concat())?;
        Ok(if r.codigo == 0 || r.erros.is_empty() { r.saida } else { r.erros })
    }

    fn pausar(&mut self) {
        std::thread::sleep(ENTRE_VIDEOS);
    }
}
