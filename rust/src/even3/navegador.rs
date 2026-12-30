//! O Chrome sem janela, pelo protocolo de depuração dele: as páginas do Even3 são montadas por JavaScript.

use super::analisar::{Pagina, primeiro_evento};
use super::quando::trecho_programacao;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message, WebSocket};

/// Páginas por navegador: se ele cair no meio, só as deste lote ficam sem ler.
const LOTE: usize = 60;
const ABRIR: Duration = Duration::from_secs(45);
/// Depois de aberta, quanto se espera a rede sossegar.
const SOSSEGAR: Duration = Duration::from_secs(8);
/// Página quase vazia: ela ainda está se montando.
const MONTAR: Duration = Duration::from_secs(3);
const RESPONDER: Duration = Duration::from_secs(30);
const TEXTO_MIN: usize = 300;
const LER: &str = r#"({
    texto: document.body ? document.body.innerText : "",
    url: location.href,
    lds: [...document.querySelectorAll('script[type="application/ld+json"]')].map(s => s.textContent),
    html: document.documentElement.outerHTML,
})"#;

struct Navegador {
    processo: Child,
    pasta: PathBuf,
    porta: u16,
}

impl Drop for Navegador {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
        let _ = std::fs::remove_dir_all(&self.pasta); // o perfil de rascunho que `abrir` criou
    }
}

impl Navegador {
    fn abrir(agente: &str) -> Result<Self, String> {
        // cada um com a sua pasta: na de um que acabou de fechar ainda pode estar a porta velha
        static ABERTOS: AtomicUsize = AtomicUsize::new(0);
        let n = ABERTOS.fetch_add(1, Ordering::Relaxed);
        let programa = std::env::var("CHROME").unwrap_or_else(|_| "google-chrome".into());
        let pasta = std::env::temp_dir().join(format!("even3-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
        let processo = Command::new(&programa)
            .args(["--headless=new", "--no-sandbox", "--disable-dev-shm-usage", "--disable-gpu", "--mute-audio"])
            .args(["--no-first-run", "--disable-background-networking", "--window-size=1280,900", "--lang=pt-BR"])
            .args(["--remote-debugging-port=0", &format!("--user-agent={agente}")])
            .arg(format!("--user-data-dir={}", pasta.display()))
            .arg("about:blank")
            .env("TZ", "America/Sao_Paulo")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{programa}: {e}"))?;
        let mut nav = Navegador { processo, pasta, porta: 0 };
        let limite = Instant::now() + RESPONDER;
        while nav.porta == 0 {
            if Instant::now() > limite {
                return Err("o navegador não abriu".into());
            }
            std::thread::sleep(Duration::from_millis(100));
            let dito = std::fs::read_to_string(nav.pasta.join("DevToolsActivePort")).unwrap_or_default();
            nav.porta = dito.lines().next().and_then(|p| p.parse().ok()).unwrap_or(0);
        }
        Ok(nav)
    }

    fn aba(&self) -> Result<Aba, String> {
        let config = ureq::Agent::config_builder().proxy(None).timeout_global(Some(RESPONDER)).build();
        let url = format!("http://127.0.0.1:{}/json/new?about:blank", self.porta);
        let resposta = ureq::Agent::from(config).put(&url).send_empty().and_then(|mut r| r.body_mut().read_to_string());
        let alvo: Value = serde_json::from_str(&resposta.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let endereco = alvo["webSocketDebuggerUrl"].as_str().ok_or("o navegador não deu a aba")?;
        let (ws, _) = tungstenite::connect(endereco).map_err(|e| e.to_string())?;
        let mut aba = Aba { ws, ultimo: 0, eventos: vec![] };
        aba.pedir("Page.enable", json!({}))?;
        aba.pedir("Page.setLifecycleEventsEnabled", json!({ "enabled": true }))?;
        aba.pedir("Emulation.setLocaleOverride", json!({ "locale": "pt-BR" }))?;
        // imagem, vídeo e letra não mudam o texto
        let leve = ["Image", "Media", "Font"].map(|t| json!({ "urlPattern": "*", "resourceType": t }));
        aba.pedir("Fetch.enable", json!({ "patterns": leve }))?;
        Ok(aba)
    }
}

struct Aba {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    ultimo: u64,
    /// Os (documento, evento) já vistos: "DOMContentLoaded", "networkIdle"…
    eventos: Vec<(String, String)>,
}

impl Aba {
    fn mandar(&mut self, metodo: &str, params: Value) -> Result<u64, String> {
        self.ultimo += 1;
        let pedido = json!({ "id": self.ultimo, "method": metodo, "params": params }).to_string();
        self.ws.send(Message::text(pedido)).map_err(|e| e.to_string())?;
        Ok(self.ultimo)
    }

    /// A próxima mensagem do navegador, ou nada se o prazo acabou.
    fn ouvir(&mut self, limite: Instant) -> Result<Option<Value>, String> {
        let falta = limite.saturating_duration_since(Instant::now());
        if falta.is_zero() {
            return Ok(None);
        }
        if let MaybeTlsStream::Plain(s) = self.ws.get_ref() {
            s.set_read_timeout(Some(falta)).map_err(|e| e.to_string())?;
        }
        let lida = match self.ws.read() {
            Ok(m) => m,
            Err(Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return Ok(None);
            }
            Err(e) => return Err(e.to_string()),
        };
        let v: Value = lida.to_text().ok().and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null);
        let texto = |v: &Value| v.as_str().unwrap_or("").to_string();
        match v["method"].as_str() {
            Some("Page.lifecycleEvent") => {
                self.eventos.push((texto(&v["params"]["loaderId"]), texto(&v["params"]["name"])));
            }
            Some("Fetch.requestPaused") => {
                let id = &v["params"]["requestId"];
                self.mandar("Fetch.failRequest", json!({ "requestId": id, "errorReason": "Aborted" }))?;
            }
            _ => {}
        }
        Ok(Some(v))
    }

    fn pedir(&mut self, metodo: &str, params: Value) -> Result<Value, String> {
        let id = self.mandar(metodo, params)?;
        let limite = Instant::now() + ABRIR;
        while let Some(mut v) = self.ouvir(limite)? {
            if v["id"] == id {
                let erro = v["error"]["message"].as_str().map(String::from);
                return erro.map_or_else(|| Ok(v["result"].take()), Err);
            }
        }
        Err(format!("{metodo}: sem resposta"))
    }

    /// Espera o evento desse documento; `false` = o prazo acabou.
    fn esperar(&mut self, documento: &str, nome: &str, prazo: Duration) -> Result<bool, String> {
        let limite = Instant::now() + prazo;
        while !self.eventos.iter().any(|(d, n)| d == documento && n == nome) {
            if self.ouvir(limite)?.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn dormir(&mut self, tempo: Duration) -> Result<(), String> {
        let limite = Instant::now() + tempo;
        while self.ouvir(limite)?.is_some() {}
        Ok(())
    }

    fn tela(&mut self) -> Result<Value, String> {
        let mut r = self.pedir("Runtime.evaluate", json!({ "expression": LER, "returnByValue": true }))?;
        if r["exceptionDetails"].is_object() {
            return Err(format!("a página não se deixou ler: {}", r["exceptionDetails"]["text"]));
        }
        Ok(r["result"]["value"].take())
    }

    fn ler(&mut self, url: &str) -> Result<Pagina, String> {
        self.eventos.clear();
        let r = self.pedir("Page.navigate", json!({ "url": url }))?;
        if let Some(e) = r["errorText"].as_str() {
            return Err(e.into());
        }
        let documento = r["loaderId"].as_str().unwrap_or("").to_string();
        if !self.esperar(&documento, "DOMContentLoaded", ABRIR)? {
            return Err(format!("passou de {} s para abrir", ABRIR.as_secs()));
        }
        self.esperar(&documento, "networkIdle", SOSSEGAR)?;
        let mut tela = self.tela()?;
        if tela["texto"].as_str().unwrap_or("").chars().count() < TEXTO_MIN {
            self.dormir(MONTAR)?;
            tela = self.tela()?;
        }
        let texto = |k: &str| tela[k].as_str().unwrap_or("").to_string();
        let lds = tela["lds"].as_array().map_or(&[][..], Vec::as_slice);
        Ok(Pagina {
            texto: texto("texto"),
            url: texto("url"),
            ld: primeiro_evento(lds.iter().filter_map(Value::as_str)),
            programa: trecho_programacao(tela["html"].as_str().unwrap_or("")).into(),
        })
    }
}

/// Abre as páginas, `paralelo` por vez, cada uma com duas tentativas, até `limite`.
pub fn abrir_paginas(
    urls: &[&str],
    agente: &str,
    paralelo: usize,
    limite: Instant,
) -> HashMap<String, Result<Pagina, String>> {
    let lidas = Mutex::new(HashMap::new());
    for lote in urls.chunks(LOTE) {
        let navegador = match Navegador::abrir(agente) {
            Ok(x) => x,
            Err(e) => {
                lidas.lock().unwrap().extend(lote.iter().map(|u| (u.to_string(), Err(e.clone()))));
                continue;
            }
        };
        let proxima = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..paralelo.min(lote.len()) {
                s.spawn(|| {
                    let mut aba: Option<Aba> = None;
                    while let Some(url) = lote.get(proxima.fetch_add(1, Ordering::Relaxed)) {
                        let mut tentar = || {
                            if Instant::now() > limite {
                                return Err(PRAZO.to_string());
                            }
                            // a aba que falhou não se aproveita
                            let mut a = aba.take().map_or_else(|| navegador.aba(), Ok)?;
                            let pagina = a.ler(url)?;
                            aba = Some(a);
                            Ok(pagina)
                        };
                        let lida = tentar().or_else(|e| if e == PRAZO { Err(e) } else { tentar() });
                        lidas.lock().unwrap().insert(url.to_string(), lida);
                    }
                });
            }
        });
    }
    lidas.into_inner().unwrap()
}

/// O erro de quem ficou sem tempo.
pub const PRAZO: &str = "prazo";
