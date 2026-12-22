//! Os sites sem feed: a página inicial dá os links dos artigos. O artigo com um vídeo do YouTube embutido vira o texto
//! daquele vídeo; sem vídeo, um registro como o dos blogs.

use super::feeds::MIN_TEXTO;
use super::texto::{cortar, data, de_html, entidades, id_do_link, regex, rx, sem_marcas};
use super::{Config, Fontes, Log, Site, VIDEO, Video, antena::MAX_TENTATIVAS};
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::HashSet;

/// Artigos abertos por rodada por site.
const MAX_SITE: usize = 4;
const MAX_TEXTO: usize = 20_000;
/// Páginas comuns que não são artigos.
const IGNORAR: [&str; 24] = [
    "",
    "home",
    "inicio",
    "search",
    "busca",
    "contato",
    "sobre",
    "sobre-nos",
    "politica",
    "politica-de-privacidade",
    "privacidade",
    "termos",
    "termos-de-uso",
    "login",
    "entrar",
    "cadastro",
    "categoria",
    "categorias",
    "tag",
    "tags",
    "autor",
    "feed",
    "rss",
    "sitemap.xml",
];

/// "https://site.test/pasta/x?y" → (https, site.test, /pasta/x, tem consulta)
struct Endereco<'a> {
    esquema: &'a str,
    host: &'a str,
    caminho: String,
    consulta: bool,
}

impl<'a> Endereco<'a> {
    fn ler(url: &'a str) -> Option<Self> {
        let (esquema, resto) = url.split_once("://").filter(|x| matches!(x.0, "http" | "https"))?;
        let fim = resto.find(['/', '?']).unwrap_or(resto.len());
        let (host, resto) = resto.split_at(fim);
        let (caminho, consulta) = resto.split_once('?').map_or((resto, ""), |x| x);
        Some(Endereco { esquema, host, caminho: caminho.into(), consulta: !consulta.is_empty() })
    }

    fn sem_www(&self) -> String {
        let host = self.host.to_lowercase();
        host.strip_prefix("www.").unwrap_or(&host).to_string()
    }
}

/// O link de uma página, inteiro.
fn inteiro(base: &Endereco, href: &str) -> Option<String> {
    let raiz = format!("{}://{}", base.esquema, base.host);
    if let Some(resto) = href.strip_prefix("//") {
        return Some(format!("{}://{resto}", base.esquema));
    }
    if href.starts_with('/') {
        return Some(raiz + href);
    }
    if regex!(r"^[A-Za-z][A-Za-z0-9+.-]*:").is_match(href) {
        return Some(href.into());
    }
    let pasta = base.caminho.rfind('/').map_or("/", |k| &base.caminho[..=k]);
    let mut partes: Vec<&str> = pasta.split('/').filter(|p| !p.is_empty()).collect();
    for p in href.split('/') {
        match p {
            "." => {}
            ".." => _ = partes.pop(),
            _ => partes.push(p),
        }
    }
    Some(format!("{raiz}/{}", partes.join("/")))
}

/// Os links de artigo da página inicial, sem repetir, na ordem dela.
fn links(pagina: &str, site: &Site) -> Result<Vec<String>, String> {
    let base = Endereco::ler(&site.url).ok_or("o endereço do site não vale")?;
    let padrao = site.padrao.as_deref().map(Regex::new).transpose().map_err(|e| e.to_string())?;
    let ignorar: Vec<String> = site.ignorar.iter().map(|i| i.to_lowercase().trim_matches('/').to_string()).collect();
    let mut out = vec![];
    for c in regex!(r#"(?is)<a\b[^>]*?href\s*=\s*["']([^"'#]+)["']"#).captures_iter(pagina) {
        let Some(url) = inteiro(&base, &entidades(c[1].trim())) else { continue };
        let Some(u) = Endereco::ler(&url) else { continue };
        if u.sem_www() != base.sem_www() || u.consulta {
            continue;
        }
        let caminho = u.caminho.trim_matches('/');
        let nome = caminho.to_lowercase();
        let artigo = match &padrao {
            Some(p) => p.is_match(&u.caminho),
            None => !caminho.contains(['/', '.']) && !IGNORAR.contains(&nome.as_str()) && !ignorar.contains(&nome),
        };
        let link = format!("{}://{}/{caminho}", base.esquema, base.host);
        if artigo && !caminho.is_empty() && !out.contains(&link) {
            out.push(link);
        }
    }
    Ok(out)
}

struct Artigo {
    titulo: String,
    resumo: String,
    texto: String,
    publicado: Option<String>,
    video: Option<String>,
}

/// O `content` de uma marca `<meta>`, nas duas ordens.
fn meta(pagina: &str, nome: &str) -> Option<String> {
    let quem = format!(r#"(?:property|name|itemprop)=["']{}["']"#, regex::escape(nome));
    let ordens = [
        format!(r#"(?i)<meta[^>]+{quem}[^>]*content=["']([^"']*)["']"#),
        format!(r#"(?i)<meta[^>]+content=["']([^"']*)["'][^>]*{quem}"#),
    ];
    let achado = ordens.iter().find_map(|p| Some(rx(p).captures(pagina)?[1].to_string()))?;
    Some(entidades(&achado).trim().to_string())
}

fn ler_artigo(pagina: &str) -> Artigo {
    let um = |r: &Regex| r.captures(pagina).map(|c| c[1].to_string());
    let cheio = |x: &String| !x.is_empty();
    let titulo = meta(pagina, "og:title").filter(cheio).unwrap_or_else(|| {
        let t = um(regex!(r"(?is)<h1[^>]*>(.*?)</h1>")).or_else(|| um(regex!(r"(?is)<title[^>]*>(.*?)</title>")));
        de_html(&t.unwrap_or_default())
    });
    let publicado = meta(pagina, "article:published_time")
        .filter(cheio)
        .or_else(|| meta(pagina, "datePublished").filter(cheio))
        .or_else(|| um(regex!(r#""datePublished"\s*:\s*"([^"]+)""#)));
    let corpo = um(regex!(r"(?is)<article\b[^>]*>(.*)</article>"))
        .or_else(|| um(regex!(r"(?is)<main\b[^>]*>(.*)</main>")))
        .or_else(|| um(regex!(r"(?is)<body\b[^>]*>(.*)</body>")))
        .unwrap_or_else(|| pagina.into());
    let corpo = sem_marcas(&corpo, &["nav", "header", "footer", "aside", "form"]);
    let resumo = meta(pagina, "og:description").filter(cheio).or_else(|| meta(pagina, "description"));
    Artigo {
        titulo,
        resumo: cortar(&resumo.unwrap_or_default(), 600),
        texto: cortar(&de_html(&corpo), MAX_TEXTO),
        publicado: publicado.as_deref().and_then(data),
        video: um(regex!(r"(?:youtube(?:-nocookie)?\.com/(?:embed/|watch\?v=|shorts/)|youtu\.be/)([\w-]{11})")),
    }
}

/// Os artigos novos dos sites sem feed: o estado de cada site e quantos registros entraram.
pub fn coletar(
    config: &Config,
    videos: &mut IndexMap<String, Video>,
    fontes: &mut dyn Fontes,
    agora: &str,
    log: &mut Log,
) -> (IndexMap<String, Value>, usize) {
    let (mut estados, mut novos) = (IndexMap::new(), 0);
    for s in config.sites.iter().filter(|s| s.ativo != Some(false)) {
        let chave = &s.chave;
        let tipo = s.tipo.as_deref().unwrap_or("site");
        let mut estado = json!({"nome": s.nome.as_ref().unwrap_or(chave), "tipo": tipo, "url": s.url, "foco": s.foco,
                                "canal": s.canal, "feed": true, "erro": null, "achados": 0, "fora": true});
        let links = match fontes.pagina(&s.url).and_then(|p| links(&p, s)) {
            Ok(x) => x,
            Err(e) => {
                log.dizer(format!("{chave}: site falhou ({e})"));
                (estado["feed"], estado["erro"]) = (json!(false), json!(format!("site: {e}")));
                estados.insert(chave.clone(), estado);
                continue;
            }
        };
        estado["achados"] = json!(links.len());
        let vistos: HashSet<String> =
            videos.values().flat_map(|v| v.site.iter().chain(std::iter::once(&v.url))).cloned().collect();
        let max = s.max.filter(|m| *m > 0).unwrap_or(MAX_SITE);
        let (mut n, mut com_video) = (0, 0);
        for link in links.iter().filter(|l| !vistos.contains(*l)).take(max) {
            n += 1;
            let a = match fontes.pagina(link) {
                Ok(p) => ler_artigo(&p),
                Err(e) => {
                    log.dizer(format!("{chave}: artigo {link} falhou ({e})"));
                    continue;
                }
            };
            let texto = Some(a.texto).filter(|t| t.chars().count() >= MIN_TEXTO);
            let mut v = Video {
                titulo: a.titulo,
                publicado: Some(a.publicado.clone().unwrap_or_else(|| agora.into())),
                descricao: a.resumo,
                visto: agora.into(),
                ..Default::default()
            };
            if let Some(id) = a.video {
                com_video += 1;
                let v = videos.entry(id.clone()).or_insert_with(|| {
                    novos += 1;
                    v.canal = s.canal.as_ref().unwrap_or(chave).clone();
                    v.publicado_aprox = Some(a.publicado.is_none());
                    v.url = format!("{VIDEO}{id}");
                    v.motivo_sem_transcricao = Some("ainda não tentada".into());
                    v.id = id;
                    v
                });
                v.site = Some(link.clone());
                v.atualizado = agora.into();
                if texto.is_some() && !v.tem_texto() {
                    (v.transcricao, v.idioma) = (texto, Some("pt".into()));
                    (v.fonte, v.motivo_sem_transcricao) = (Some("site".into()), None);
                }
            } else {
                novos += 1;
                v.canal = chave.clone();
                v.id = id_do_link('s', link);
                v.url = link.clone();
                v.tipo = Some(tipo.into());
                v.fonte = texto.as_ref().map(|_| "site".into());
                v.motivo_sem_transcricao = texto.is_none().then(|| "artigo curto".into());
                v.transcricao = texto;
                v.tentativas = MAX_TENTATIVAS;
                v.atualizado = agora.into();
                v.site = Some(link.clone());
                videos.insert(v.id.clone(), v);
            }
        }
        log.dizer(format!(
            "{chave}: {} artigos na página, {n} abertos ({com_video} com vídeo do YouTube)",
            links.len()
        ));
        estados.insert(chave.clone(), estado);
    }
    (estados, novos)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_os_artigos() {
        let site: Site = serde_json::from_value(json!({"chave": "s", "url": "https://www.site.test/"})).unwrap();
        let p = r##"<a href="/">i</a><a class=x href='/Artigo-1/'>a</a><a href="/contato">c</a><a href="/a/b">x</a>
            <a href="https://site.test/dois">b</a><a href="/?p=2">2</a><a href="mailto:x@y">m</a><a href="/logo.png">l</a>
            <a href="//outro.test/x">o</a><a href="./x/../tres">t</a><a href="/Artigo-1#fim">de novo</a>"##;
        let quer = ["https://www.site.test/Artigo-1", "https://www.site.test/dois", "https://www.site.test/tres"];
        assert_eq!(links(p, &site).unwrap(), quer);
        let so = Site { padrao: Some("^/a/".into()), ..site };
        assert_eq!(links(p, &so).unwrap(), ["https://www.site.test/a/b"]);
    }

    #[test]
    fn um_artigo() {
        let a = ler_artigo(
            r#"<meta content="Pr&aacute;tica" property="og:title"><script>"datePublished": "2026-12-13T10:00:00Z"</script>
               <body><article><nav>menu</nav><p>Oi</p><iframe src="https://www.youtube.com/embed/aaaaaaaaa01"></article>"#,
        );
        assert_eq!((a.titulo.as_str(), a.texto.as_str(), a.video.as_deref()), ("Prática", "Oi", Some("aaaaaaaaa01")));
        assert_eq!(a.publicado.as_deref(), Some("2026-12-13T10:00:00Z"));
    }
}
