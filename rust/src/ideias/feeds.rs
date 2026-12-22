//! Os feeds: o RSS/Atom dos canais do YouTube e o dos blogs, newsletters e podcasts.

use super::texto::{cortar, data, de_html, entidades, id_do_link};
use super::{Config, FEED, Fontes, Log, Video, antena::MAX_TENTATIVAS};
use indexmap::IndexMap;
use roxmltree::{Document, Node, ParsingOptions};
use serde_json::{Value, json};

const ATOM: &str = "http://www.w3.org/2005/Atom";
const YT: &str = "http://www.youtube.com/xml/schemas/2015";
const MEDIA: &str = "http://search.yahoo.com/mrss/";
const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";
const ITUNES: &str = "http://www.itunes.com/dtds/podcast-1.0.dtd";
/// Itens novos por rodada por fonte.
const MAX_FEED: usize = 5;
/// Menos letras que isso é só um resumo.
pub const MIN_TEXTO: usize = 300;

/// Um vídeo no feed do YouTube.
pub struct DoCanal {
    pub id: String,
    pub titulo: String,
    pub publicado: Option<String>,
    pub descricao: String,
    pub vistas: Option<i64>,
    pub curtidas: Option<i64>,
}

fn ler_xml(texto: &str) -> Result<Document<'_>, String> {
    let opcoes = ParsingOptions { allow_dtd: true, ..Default::default() };
    Document::parse_with_options(texto.trim_start_matches('\u{feff}'), opcoes)
        .map_err(|_| "a resposta não é XML".into())
}

type No<'a> = Node<'a, 'a>;

/// O primeiro filho com esse nome (`ns` vazio = sem espaço de nomes).
fn filho<'a>(no: No<'a>, ns: &str, nome: &str) -> Option<No<'a>> {
    no.children().find(|x| x.tag_name().name() == nome && x.tag_name().namespace().unwrap_or("") == ns)
}

fn texto<'a>(no: No<'a>, ns: &str, nome: &str) -> Option<&'a str> {
    filho(no, ns, nome).map(|x| x.text().unwrap_or(""))
}

/// O nome do canal e os vídeos do feed dele (os 15 últimos).
pub fn do_canal(fontes: &mut dyn Fontes, canal: &str) -> Result<(String, Vec<DoCanal>), String> {
    let pagina = fontes.pagina(&format!("{FEED}{canal}"))?;
    let xml = ler_xml(&pagina)?;
    let raiz = xml.root_element();
    let videos = raiz.children().filter(|x| x.has_tag_name((ATOM, "entry"))).filter_map(|e| {
        let id = texto(e, YT, "videoId").filter(|x| !x.is_empty())?;
        let grupo = filho(e, MEDIA, "group");
        let comunidade = grupo.and_then(|g| filho(g, MEDIA, "community"));
        let conta = |nome, campo| filho(comunidade?, MEDIA, nome)?.attribute(campo)?.parse().ok();
        Some(DoCanal {
            id: id.into(),
            titulo: texto(e, ATOM, "title").unwrap_or("").trim().into(),
            publicado: texto(e, ATOM, "published").map(Into::into),
            descricao: grupo.and_then(|g| texto(g, MEDIA, "description")).unwrap_or("").into(),
            vistas: conta("statistics", "views"),
            curtidas: conta("starRating", "count"),
        })
    });
    let videos = videos.collect();
    Ok((texto(raiz, ATOM, "title").unwrap_or("").trim().into(), videos))
}

struct Item {
    titulo: String,
    link: String,
    publicado: Option<String>,
    resumo: String,
    texto: String,
}

fn do_rss(e: No) -> Option<Item> {
    let link = texto(e, "", "link").map(str::trim).filter(|x| !x.is_empty());
    let link = link.or_else(|| filho(e, "", "enclosure")?.attribute("url")).filter(|x| !x.is_empty())?;
    let resumo = texto(e, "", "description").filter(|x| !x.is_empty()).or_else(|| texto(e, ITUNES, "summary"));
    Some(Item::novo(link, texto(e, "", "title"), texto(e, "", "pubDate"), resumo, texto(e, CONTENT, "encoded")))
}

fn do_atom(e: No) -> Option<Item> {
    let serve = |l: &No| l.has_tag_name((ATOM, "link")) && matches!(l.attribute("rel"), None | Some("alternate"));
    let link = e.children().find(serve)?.attribute("href").filter(|x| !x.is_empty())?;
    let quando = texto(e, ATOM, "published").filter(|x| !x.is_empty()).or_else(|| texto(e, ATOM, "updated"));
    Some(Item::novo(link, texto(e, ATOM, "title"), quando, texto(e, ATOM, "summary"), texto(e, ATOM, "content")))
}

impl Item {
    fn novo(link: &str, titulo: Option<&str>, quando: Option<&str>, resumo: Option<&str>, corpo: Option<&str>) -> Self {
        let resumo = de_html(resumo.unwrap_or(""));
        let corpo = de_html(corpo.unwrap_or(""));
        Item {
            titulo: entidades(titulo.unwrap_or("").trim()),
            link: link.into(),
            publicado: quando.and_then(data),
            texto: if corpo.is_empty() { resumo.clone() } else { corpo },
            resumo: cortar(&resumo, 600),
        }
    }
}

fn itens(pagina: &str) -> Result<Vec<Item>, String> {
    let xml = ler_xml(pagina)?;
    let raiz = xml.root_element();
    let canais = raiz.children().filter(|x| x.has_tag_name("channel"));
    let rss: Vec<No> = canais.flat_map(|c| c.children()).filter(|x| x.has_tag_name("item")).collect();
    if !rss.is_empty() {
        return Ok(rss.into_iter().filter_map(do_rss).collect());
    }
    Ok(raiz.children().filter(|x| x.has_tag_name((ATOM, "entry"))).filter_map(do_atom).collect())
}

/// Os itens novos dos feeds de fora do YouTube: o estado de cada um e quantos entraram.
pub fn coletar(
    config: &Config,
    videos: &mut IndexMap<String, Video>,
    fontes: &mut dyn Fontes,
    agora: &str,
    log: &mut Log,
) -> (IndexMap<String, Value>, usize) {
    let (mut estados, mut novos) = (IndexMap::new(), 0);
    for f in config.feeds.iter().filter(|f| f.ativo != Some(false)) {
        let chave = &f.chave;
        let tipo = f.tipo.as_deref().unwrap_or("blog");
        let mut estado = json!({"nome": f.nome.as_ref().unwrap_or(chave), "tipo": tipo, "url": f.url, "foco": f.foco,
                                "feed": true, "erro": null, "achados": 0, "fora": true});
        let achados = fontes.pagina(&f.url).and_then(|p| itens(&p));
        let mut achados = match achados {
            Ok(x) => x,
            Err(e) => {
                log.dizer(format!("{chave}: feed de fora falhou ({e})"));
                (estado["feed"], estado["erro"]) = (json!(false), json!(format!("feed: {e}")));
                estados.insert(chave.clone(), estado);
                continue;
            }
        };
        if !f.palavras.is_empty() {
            let palavras: Vec<String> = f.palavras.iter().map(|p| p.to_lowercase()).collect();
            achados.retain(|i| {
                let onde = format!("{} {}", i.titulo, i.resumo).to_lowercase();
                palavras.iter().any(|p| onde.contains(p))
            });
        }
        estado["achados"] = json!(achados.len());
        let quantos = achados.len();
        achados.sort_by(|a, b| b.publicado.cmp(&a.publicado));
        let mut n = 0;
        for i in achados {
            let id = id_do_link('r', &i.link);
            if videos.contains_key(&id) {
                continue;
            }
            if n >= f.max.filter(|m| *m > 0).unwrap_or(MAX_FEED) {
                break;
            }
            n += 1;
            let tem = i.texto.chars().count() >= MIN_TEXTO;
            let v = Video {
                canal: chave.clone(),
                titulo: i.titulo,
                publicado: i.publicado,
                url: i.link,
                descricao: i.resumo,
                tipo: Some(tipo.into()),
                transcricao: tem.then_some(i.texto),
                fonte: tem.then(|| "feed".into()),
                motivo_sem_transcricao: (!tem).then(|| "só o resumo do feed".into()),
                tentativas: MAX_TENTATIVAS,
                visto: agora.into(),
                atualizado: agora.into(),
                id: id.clone(),
                ..Default::default()
            };
            videos.insert(id, v);
        }
        novos += n;
        log.dizer(format!("{chave}: {quantos} itens no feed ({tipo}), {n} novos"));
        estados.insert(chave.clone(), estado);
    }
    (estados, novos)
}
