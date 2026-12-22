//! A foto e os números de cada canal seguido (tools/ideias/perfis.py), uma vez por dia, com o histórico dos inscritos.
//! O canal que falha fica com os números da vez anterior.

use super::pagina::perfil;
use super::{Canal, Config, Fontes, Log, Pasta, VIDEO, feeds};
use crate::num::{arred, arred_int, mediana, primeiro_maior};
use crate::tempo::{DIA, Dia, HORA, de_iso, dia_de, instante_iso, iso_utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

const VERSAO: i64 = 1;
const DIAS_HISTORICO: i64 = 400;

#[derive(Clone, Serialize, Deserialize)]
struct NoDia {
    dia: String,
    inscritos: Option<i64>,
    videos: Option<i64>,
}

/// Um canal no `canais.json`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Perfil {
    chave: String,
    nome: String,
    handle: Option<String>,
    channel_id: Option<String>,
    url: Option<String>,
    foco: Option<String>,
    #[serde(rename = "seguidoEm")]
    seguido_em: Value,
    sugerido: bool,
    foto: Option<String>,
    descricao: Option<String>,
    inscritos: Option<i64>,
    videos: Option<i64>,
    historico: Vec<NoDia>,
    recentes: Value,
    atualizado: Option<String>,
    erro: Option<String>,
    cresc30: Value,
    antena: Value,
}

/// Os números dos últimos vídeos do feed.
fn recentes(videos: &[feeds::DoCanal], agora: i64) -> Value {
    if videos.is_empty() {
        return Value::Null;
    }
    let numeros = |f: fn(&feeds::DoCanal) -> Option<i64>| videos.iter().filter_map(f).map(|x| x as f64).collect();
    let (vistas, curtidas): (Vec<f64>, Vec<f64>) = (numeros(|v| v.vistas), numeros(|v| v.curtidas));
    let media = |xs: &[f64]| (!xs.is_empty()).then(|| arred_int(xs.iter().sum::<f64>() / xs.len() as f64));
    let mut datas: Vec<i64> = videos.iter().filter_map(|v| instante_iso(v.publicado.as_deref()?)).collect();
    datas.sort();
    let no_mes = |d: &i64| agora - d < 30 * DIA;
    let por_mes = datas.first().map(|primeira| {
        if datas.len() >= super::MAX_DO_FEED && no_mes(primeira) {
            // o feed não vai mais longe: estima pelo intervalo
            let dias = ((agora - primeira) as f64 / DIA as f64).max(1.0);
            arred(datas.len() as f64 / dias * 30.0, 1)
        } else {
            datas.iter().filter(|d| no_mes(d)).count() as f64
        }
    });
    let melhor = primeiro_maior(videos.iter().filter(|v| v.vistas.is_some()), |v| v.vistas.unwrap_or(0) as f64);
    json!({
        "n": videos.len(), "viewsMedia": media(&vistas), "viewsMediana": mediana(&vistas).map(arred_int),
        "curtidasMedia": media(&curtidas), "porMes": por_mes, "ultimo": datas.last().map(|d| iso_utc(*d)),
        "melhor": melhor.map(|v| json!({"id": v.id, "titulo": v.titulo, "views": v.vistas,
                                        "url": format!("{VIDEO}{}", v.id)})),
    })
}

/// A diferença entre hoje e o dia mais perto de 30 dias atrás (com pelo menos 7 de distância).
fn crescimento(historico: &[NoDia], hoje: Dia) -> Option<Value> {
    let (ultimo, antes) = historico.split_last()?;
    let dia = |h: &NoDia| de_iso(&h.dia);
    let base = antes.iter().rfind(|h| dia(h).is_some_and(|d| d <= hoje - 30)).or(antes.first())?;
    let dias = dia(ultimo)? - dia(base)?;
    let mais = |a: Option<i64>, b: Option<i64>| Some(a? - b?);
    (dias >= 7).then(|| {
        json!({"inscritos": mais(ultimo.inscritos, base.inscritos), "videos": mais(ultimo.videos, base.videos),
               "dias": dias})
    })
}

/// O que a antena já achou do canal.
fn da_antena(indice: &Value, chave: &str) -> Value {
    let todos = indice["videos"].as_array().into_iter().flatten();
    let videos: Vec<&Value> = todos.filter(|v| v["canal"] == chave).collect();
    json!({
        "achados": videos.len(), "comTranscricao": videos.iter().filter(|v| v["transcricao"] == true).count(),
        "ultimoVisto": videos.iter().filter_map(|v| v["visto"].as_str()).filter(|v| !v.is_empty()).max(),
    })
}

/// Os números de um canal, a partir dos da vez anterior.
fn atualizar(c: &Canal, velho: Perfil, indice: &Value, fontes: &mut dyn Fontes, agora: i64) -> Perfil {
    let id = c.channel_id.clone().filter(|x| !x.is_empty());
    let id = id.or_else(|| Some(indice["canais"][&c.chave]["channel_id"].as_str()?.to_string()));
    let endereco = match (&id, &c.handle) {
        (Some(id), _) => Some(format!("https://www.youtube.com/channel/{id}")),
        (None, h) => h.as_ref().map(|h| format!("https://www.youtube.com/@{h}")),
    };
    let mut p = Perfil {
        chave: c.chave.clone(),
        nome: if c.nome.is_empty() { c.chave.clone() } else { c.nome.clone() },
        handle: c.handle.clone(),
        url: endereco,
        foco: c.foco.clone(),
        seguido_em: c.seguido_em.clone(),
        sugerido: c.sugerido == Some(true),
        channel_id: id.clone(),
        ..velho
    };
    let mut erros = vec![];
    if let Some(id) = &id {
        match fontes.pagina(&format!("https://www.youtube.com/channel/{id}")) {
            Ok(pagina) => {
                let novo = perfil(&pagina);
                p.foto = novo.foto.or(p.foto);
                p.descricao = novo.descricao.or(p.descricao);
                p.inscritos = novo.inscritos.or(p.inscritos);
                p.videos = novo.videos.or(p.videos);
                p.handle = p.handle.filter(|h| !h.is_empty()).or(novo.handle);
                p.atualizado = Some(iso_utc(agora));
            }
            Err(e) => erros.push(format!("página: {e}")),
        }
        match feeds::do_canal(fontes, id) {
            Ok((_, videos)) => p.recentes = recentes(&videos, agora),
            Err(e) => erros.push(format!("feed: {e}")),
        }
    } else {
        erros.push("sem channel_id".into());
    }
    if p.inscritos.is_some() || p.videos.is_some() {
        let (hoje, corte) = (dia_de(agora), dia_de(agora - DIAS_HISTORICO * DIA));
        p.historico.retain(|h| h.dia != hoje);
        p.historico.push(NoDia { dia: hoje, inscritos: p.inscritos, videos: p.videos });
        p.historico.retain(|h| h.dia >= corte);
    }
    p.cresc30 = json!(crescimento(&p.historico, crate::tempo::dia_utc(agora)));
    p.antena = da_antena(indice, &c.chave);
    p.erro = (!erros.is_empty()).then(|| erros.join("; "));
    p
}

/// O `canais.json` tem `cada` horas ou mais?
pub fn precisa(canais: &Value, cada: f64, agora: i64) -> bool {
    let em = canais["em"].as_str().and_then(instante_iso);
    em.is_none_or(|em| (agora - em) as f64 >= cada * HORA as f64)
}

/// Lê todos os canais e devolve o `canais.json`.
pub fn rodada(pasta: &Pasta, config: &Config, fontes: &mut dyn Fontes, agora: i64, log: &mut Log) -> Value {
    let anterior: Vec<Perfil> = serde_json::from_value(pasta.canais["canais"].clone()).unwrap_or_default();
    let mut anterior: HashMap<String, Perfil> = anterior.into_iter().map(|p| (p.chave.clone(), p)).collect();
    let mut canais = vec![];
    for c in &config.canais {
        let p = atualizar(c, anterior.remove(&c.chave).unwrap_or_default(), &pasta.indice, fontes, agora);
        let diz = |x: Option<i64>| x.map_or("?".into(), |x| x.to_string());
        let erro = p.erro.as_ref().map_or(String::new(), |e| format!(" ({e})"));
        log.dizer(format!("{}: {} inscritos, {} vídeos{erro}", p.chave, diz(p.inscritos), diz(p.videos)));
        canais.push(p);
    }
    json!({
        "versao": VERSAO, "em": iso_utc(agora),
        "sobre": "Canais que a antena de ideias acompanha, com foto e números públicos (tools/ideias/perfis.py).",
        "canais": canais,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cresceu() {
        let h = |dia: &str, n| NoDia { dia: dia.into(), inscritos: Some(n), videos: None };
        let hoje = de_iso("2026-12-22").unwrap();
        let hist = [h("2026-11-01", 10), h("2026-11-21", 20), h("2026-12-01", 30), h("2026-12-22", 100)];
        assert_eq!(crescimento(&hist, hoje).unwrap(), json!({"inscritos": 80, "videos": null, "dias": 31}));
        assert!(crescimento(&hist[3..], hoje).is_none());
        assert!(crescimento(&[h("2026-12-20", 1), h("2026-12-22", 2)], hoje).is_none());
    }
}
