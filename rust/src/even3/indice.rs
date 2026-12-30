//! O índice dos eventos futuros: a busca do site pede reCAPTCHA e volta vazia num servidor, então vale o sitemap (todos os
//! futuros, refeito todo dia às 6h UTC) e o começo de cada página, onde está o JSON-LD com a data e o modo.

use super::analisar::{jsonld, resumo};
use super::inscricao::{VIGENTE, ofertas};
use super::texto::regex;
use super::{Log, Relogio};
use crate::tempo::{Dia, de_iso, iso};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use ureq::ResponseExt;

const SITEMAP: &str = "https://www.even3.com.br/sitemap2/sitemap/";
/// Uma página é relida depois disso (o organizador pode mudar a data ou o formato).
const RELER_DIAS: i64 = 7;
/// As que começam na data ou logo depois dela são relidas sempre.
const PERTO_DIAS: i64 = 2;
/// O começo da página: o JSON-LD fecha perto de 31 KB, a página inteira tem 430.
const LER_MAX: usize = 400_000;
const PRAZO_PAGINA: Duration = Duration::from_secs(30);
const PRAZO_SITEMAP: Duration = Duration::from_secs(60);
/// Como um navegador comum.
pub const NAVEGADOR: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

/// O que se guarda de cada página (chaves curtas: são milhares).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entrada {
    /// O dia em que começa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub d: Option<String>,
    /// O dia em que acaba, se for outro.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f: Option<String>,
    /// "on", "off", "mix", "?" ou "erro".
    pub m: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub n: String,
    /// O endereço final, se mudou.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub u: Option<String>,
    /// 1 = tem ingresso à venda.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<u8>,
    /// O dia em que foi lida.
    pub t: String,
}

impl Entrada {
    /// Online, ou sem dizer.
    pub fn online(&self) -> bool {
        self.m == "on" || self.m == "?"
    }

    pub fn dia(&self) -> &str {
        self.d.as_deref().unwrap_or("")
    }
}

pub type Indice = IndexMap<String, Entrada>;

pub struct Rede(ureq::Agent);

impl Rede {
    pub fn nova() -> Self {
        Rede(ureq::Agent::config_builder().user_agent(NAVEGADOR).build().into())
    }

    fn pegar(&self, url: &str, prazo: Duration) -> Result<ureq::http::Response<ureq::Body>, String> {
        let pedido = self.0.get(url).header("Accept-Language", "pt-BR,pt;q=0.9");
        pedido.config().timeout_global(Some(prazo)).build().call().map_err(|e| e.to_string())
    }

    fn enderecos(&self, url: &str) -> Result<Vec<String>, String> {
        let mut r = self.pegar(url, PRAZO_SITEMAP)?;
        let t = r.body_mut().with_config().limit(64 << 20).read_to_string().map_err(|e| e.to_string())?;
        Ok(regex!(r"<loc>([^<]+)</loc>").captures_iter(&t).map(|c| c[1].trim().to_string()).collect())
    }

    /// Todos os eventos futuros.
    pub fn sitemap(&self, log: &mut Log) -> Result<Vec<String>, String> {
        let mut partes = vec![];
        let mut ultimo = vec![];
        // em 05/11/2026 o índice veio sem os eventos (podia ser o sitemap sendo refeito): tenta de novo
        for tentativa in 1..=4 {
            match self.enderecos(SITEMAP) {
                Ok(l) => {
                    partes = l.iter().filter(|u| u.contains("eventoindividual-futuros")).cloned().collect();
                    if !partes.is_empty() {
                        break;
                    }
                    log.diz(format!(
                        "sitemap (tentativa {tentativa}): {} entradas, nenhuma eventoindividual-futuros",
                        l.len()
                    ));
                    ultimo = l;
                }
                Err(e) => log.diz(format!("sitemap (tentativa {tentativa}): {e}")),
            }
            std::thread::sleep(Duration::from_secs(20 * tentativa));
        }
        if partes.is_empty() {
            ultimo.retain(|u| regex!(r"(?i)evento-?individual|eventos?[-_]futur").is_match(u));
            log.diz(format!("sitemap: usando {} partes de evento com outro nome", ultimo.len()));
            partes = ultimo;
        }
        if partes.is_empty() {
            return Err("o sitemap não tem mais os eventoindividual-futuros".into());
        }
        let mut urls = indexmap::IndexSet::new();
        for p in partes {
            let tentar = |n: u64| {
                std::thread::sleep(Duration::from_secs(2 * n));
                self.enderecos(&p)
            };
            match tentar(0).or_else(|_| tentar(1)).or_else(|_| tentar(2)) {
                Ok(l) => urls.extend(l),
                Err(e) => log.diz(format!("sitemap {p}: {e}")),
            }
        }
        Ok(urls.into_iter().collect())
    }

    /// Lê o começo da página, até fechar o JSON-LD.
    fn cabeca(&self, url: &str, hoje: &str, agora: i64) -> Result<Entrada, String> {
        let mut r = self.pegar(url, PRAZO_PAGINA)?;
        let fim = r.get_uri().to_string();
        let (mut lido, mut leitor, mut pedaco) = (vec![], r.body_mut().as_reader(), [0; 16384]);
        while lido.len() < LER_MAX {
            let n = leitor.read(&mut pedaco).map_err(|e| e.to_string())?;
            lido.extend_from_slice(&pedaco[..n]);
            let texto = String::from_utf8_lossy(&lido);
            if n == 0 || texto.find("application/ld+json").is_some_and(|i| texto[i..].contains("</script>")) {
                break;
            }
        }
        let ld = jsonld(&String::from_utf8_lossy(&lido));
        let do_ld = resumo(&ld);
        let (d, f) = (do_ld.quando.data, do_ld.quando.ate);
        Ok(Entrada {
            f: f.filter(|f| Some(f) != d.as_ref()),
            d,
            m: do_ld.modo.into(),
            n: do_ld.nome.chars().take(120).collect(),
            u: Some(fim).filter(|u| u.trim_end_matches('/') != url.trim_end_matches('/')),
            a: ofertas(&ld, agora).iter().any(|o| o.situacao == VIGENTE).then_some(1),
            t: hoje.into(),
        })
    }
}

/// As páginas a ler hoje, as mais importantes primeiro (se o prazo acabar, o resto fica para amanhã): as novas, as perto da
/// data, as velhas e as online (a inscrição abre e fecha todo dia).
fn precisa<'a>(urls: &'a [String], indice: &Indice, data: Dia, hoje: Dia, ate: &str) -> Vec<&'a String> {
    let (de, perto) = (iso(data), iso(data + PERTO_DIAS));
    let logo = |e: &Entrada| de.as_str() <= e.dia() && e.dia() <= perto.as_str();
    let ordem = |u: &&String| indice.get(*u).map_or((false, true), |e| (true, !logo(e)));
    let reler = |u: &&String| {
        let Some(e) = indice.get(*u).filter(|e| e.m != "erro") else { return true };
        let velha = de_iso(&e.t).is_none_or(|t| hoje - t >= RELER_DIAS);
        velha || logo(e) || (e.online() && de.as_str() <= e.dia() && e.dia() <= ate)
    };
    let mut lista: Vec<&String> = urls.iter().filter(reler).collect();
    lista.sort_by_key(ordem);
    lista
}

/// O índice em dia, só com as páginas do sitemap. `ate`: o último dia que interessa.
pub fn atualizar(
    rede: &Rede,
    urls: &[String],
    antes: &Indice,
    (data, ate): (Dia, &str),
    relogio: &Relogio,
    (limite, paralelo): (Instant, usize),
    log: &mut Log,
) -> Indice {
    let (hoje, agora) = (relogio.dia(), relogio.agora());
    let mut novo: Indice = urls.iter().filter_map(|u| Some((u.clone(), antes.get(u)?.clone()))).collect();
    let fila = precisa(urls, &novo, data, hoje, ate);
    log.diz(format!("índice: {} no sitemap, {} já conhecidas, {} para ler", urls.len(), novo.len(), fila.len()));
    let (hoje, proxima) = (iso(hoje), AtomicUsize::new(0));
    let (mut lidas, mut erros) = (0, 0);
    std::thread::scope(|s| {
        let (manda, recebe) = mpsc::channel();
        for _ in 0..paralelo {
            let (manda, fila, hoje, proxima) = (manda.clone(), &fila, &hoje, &proxima);
            s.spawn(move || {
                while let Some(&u) =
                    fila.get(proxima.fetch_add(1, Ordering::Relaxed)).filter(|_| Instant::now() < limite)
                {
                    let _ = manda.send((u, rede.cabeca(u, hoje, agora)));
                }
            });
        }
        drop(manda);
        for (u, lida) in recebe {
            match lida {
                Ok(e) => {
                    novo.insert(u.clone(), e);
                    lidas += 1;
                }
                Err(e) => {
                    erros += 1;
                    novo.entry(u.clone()).or_insert_with(|| Entrada {
                        m: "erro".into(),
                        t: hoje.clone(),
                        ..Default::default()
                    });
                    if erros <= 5 {
                        log.diz(format!("  erro em {u}: {e}"));
                    }
                }
            }
        }
    });
    let resto = fila.len() - lidas - erros;
    let sobra = if resto > 0 { format!("; o prazo acabou e {resto} ficam para amanhã") } else { String::new() };
    log.diz(format!("índice: {lidas} lidas, {erros} erros{sobra}"));
    novo
}
