//! O que há numa página do YouTube: o JSON `ytInitialData` e os canais que aparecem nele.

use super::texto::{cortar, entidades, numero, regex};
use serde_json::{Deserializer, Value};
use std::collections::HashSet;

/// Um canal que apareceu numa página.
#[derive(Clone, Default)]
pub struct Visto {
    pub id: String,
    pub nome: String,
    pub handle: String,
    pub inscritos: Option<i64>,
}

pub fn dados_iniciais(pagina: &str) -> Option<Value> {
    let m = regex!(r#"(?:var ytInitialData|window\["ytInitialData"\])\s*=\s*"#).find(pagina)?;
    Deserializer::from_str(&pagina[m.end()..]).into_iter().next()?.ok()
}

/// O channel_id na página de um canal: primeiro onde só pode ser o do dono dela.
pub fn id_do_canal(pagina: &str) -> Option<String> {
    let padroes = [
        regex!(r#""externalId":"(UC[\w-]{22})""#),
        regex!(r#"<meta itemprop="identifier" content="(UC[\w-]{22})""#),
        regex!(r#""channelId":"(UC[\w-]{22})""#),
        regex!(r"channel_id=(UC[\w-]{22})"),
        regex!(r"/channel/(UC[\w-]{22})"),
    ];
    padroes.iter().find_map(|p| Some(p.captures(pagina)?[1].to_string()))
}

/// O texto de um pedaço do JSON, nas formas que o YouTube usa.
fn texto(x: &Value) -> String {
    let t = |c: &str| x[c].as_str().map(Into::into);
    if let Some(s) = x.as_str() {
        return s.into();
    }
    let partes = |runs: &Vec<Value>| runs.iter().filter_map(|r| r["text"].as_str()).collect();
    t("simpleText").or_else(|| x["runs"].as_array().map(partes)).or_else(|| t("content")).unwrap_or_default()
}

/// Todo objeto com um `channelId` "UC…" e um título.
pub fn canais(dados: &Value) -> Vec<Visto> {
    let (mut achados, mut ids) = (vec![], HashSet::new());
    andar(dados, &mut achados, &mut ids);
    achados
}

fn andar<'a>(x: &'a Value, achados: &mut Vec<Visto>, ids: &mut HashSet<&'a str>) {
    match x {
        Value::Object(o) => {
            if let Some(id) = o.get("channelId").and_then(Value::as_str).filter(|i| i.starts_with("UC")) {
                let nome = [&x["title"], &x["shortBylineText"]].map(texto).into_iter().find(|n| !n.is_empty());
                if let Some(nome) = nome.filter(|_| ids.insert(id)) {
                    achados.push(Visto { id: id.into(), nome: entidades(&nome).trim().into(), ..contatos(x) });
                }
            }
            o.values().for_each(|v| andar(v, achados, ids));
        }
        Value::Array(a) => a.iter().for_each(|v| andar(v, achados, ids)),
        _ => {}
    }
}

/// O @ e os inscritos, que o YouTube troca de lugar entre os dois campos.
fn contatos(x: &Value) -> Visto {
    let [a, b] = [texto(&x["subscriberCountText"]), texto(&x["videoCountText"])];
    let url = x["navigationEndpoint"]["browseEndpoint"]["canonicalBaseUrl"].as_str().unwrap_or("");
    let handle = url
        .strip_prefix("/@")
        .filter(|h| !h.is_empty())
        .map(Into::into)
        .or_else(|| Some(regex!(r"@([A-Za-z0-9_.-]{3,40})").captures(&format!("{a} {b}"))?[1].to_string()));
    let inscritos = if b.to_lowercase().contains("inscrit") { b } else { a };
    let conta = ["inscrit", "subscri"].iter().any(|p| inscritos.to_lowercase().contains(p));
    Visto {
        handle: handle.unwrap_or_default(),
        inscritos: if conta { numero(&inscritos) } else { None },
        ..Default::default()
    }
}

/// Todos os textos (`content` e `simpleText`) de um pedaço do JSON, na ordem.
pub fn textos<'a>(x: &'a Value, out: &mut Vec<&'a str>) {
    match x {
        Value::Object(o) => {
            for (k, v) in o {
                match v.as_str().filter(|_| k == "content" || k == "simpleText") {
                    Some(s) => out.push(s),
                    None => textos(v, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|v| textos(v, out)),
        _ => {}
    }
}

/// A página de um canal: o que o cabeçalho e os metadados dizem.
#[derive(Default)]
pub struct Perfil {
    pub foto: Option<String>,
    pub descricao: Option<String>,
    pub handle: Option<String>,
    pub inscritos: Option<i64>,
    pub videos: Option<i64>,
}

pub fn perfil(pagina: &str) -> Perfil {
    let d = dados_iniciais(pagina).unwrap_or_default();
    let meta = &d["metadata"]["channelMetadataRenderer"];
    let grande = |url: &str| regex!(r"=s\d+-").replace_all(url, "=s176-").into_owned();
    let no_endereco = regex!(r#"/@([^/?"]+)"#).captures(meta["vanityChannelUrl"].as_str().unwrap_or(""));
    let mut p = Perfil {
        foto: meta["avatar"]["thumbnails"].as_array().and_then(|f| Some(grande(f.last()?["url"].as_str()?))),
        descricao: meta["description"].as_str().map(|x| cortar(x.trim(), 600)),
        handle: no_endereco.map(|c| c[1].to_string()),
        ..Default::default()
    };
    let mut cabecalho = vec![];
    textos(&d["header"], &mut cabecalho);
    for t in cabecalho {
        let b = super::texto::dobrar(t);
        if b.contains("inscrit") || b.contains("subscriber") {
            p.inscritos = p.inscritos.or_else(|| numero(t));
        } else if regex!(r"\bvideos?\b").is_match(&b) && regex!(r"\d").is_match(&b) {
            p.videos = p.videos.or_else(|| numero(t));
        } else if let Some(h) = t.strip_prefix('@').filter(|h| !h.is_empty()) {
            p.handle.get_or_insert_with(|| h.into());
        }
    }
    if p.foto.is_none() {
        let solta = regex!(r#""(https://yt3\.(?:googleusercontent|ggpht)\.com/[^"]+)""#).captures(pagina);
        p.foto = solta.map(|c| grande(&c[1]));
    }
    p
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn canais_de_uma_busca() {
        let r = json!({"a": [{"channelRenderer": {"channelId": "UCa", "title": {"simpleText": "Um &amp; Dois"},
                "subscriberCountText": {"simpleText": "@umdois"},
                "videoCountText": {"runs": [{"text": "12,5 mil"}, {"text": " inscritos"}]}}},
            {"channelId": "UCa", "title": "de novo"}, {"channelId": "UCb"}]});
        let pagina = format!("<script>var ytInitialData = {r};</script>");
        let [c] = &canais(&dados_iniciais(&pagina).unwrap())[..] else { panic!("um canal só") };
        assert_eq!((c.nome.as_str(), c.handle.as_str(), c.inscritos), ("Um & Dois", "umdois", Some(12_500)));
        assert!(dados_iniciais("nada").is_none());
    }
}
