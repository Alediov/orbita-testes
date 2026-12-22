//! A Evolução "as campeãs primeiro": uma linha por espécie, com a campeã (ou a melhor da liga) e o controle no mesmo
//! período. A liga inteira e o laboratório ficam no arquivo da forma.

use super::medidas::{Conta, Ponto};
use super::{curta, seis};
use crate::num::{arred, decrescente};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Evolucao {
    regras: Regras,
    formas: Vec<Forma>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Regras {
    semanas_coroa: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Forma {
    id: Value,
    nome: Value,
    especies: Vec<Especie>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Especie {
    id: Value,
    nome: Value,
    icone: Value,
    controle: Option<Versao>,
    lab: Laboratorio,
    liga: Option<Liga>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Laboratorio {
    g: Value,
    pop: Vec<Versao>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Liga {
    pop: Vec<Versao>,
    campea: Option<Versao>,
    controle: Option<Versao>,
    semanas: Vec<Value>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Versao {
    id: Value,
    nome: Value,
    descricao: Value,
    tipo: Value,
    media: Option<f64>,
    /// [semana, nota, …]
    notas: Vec<Vec<Value>>,
    ao_vivo: Conta,
}

impl Versao {
    fn notas(&self) -> impl Iterator<Item = (i64, f64)> {
        self.notas.iter().filter_map(|x| Some((x.first()?.as_i64()?, x.get(1)?.as_f64()?)))
    }
}

/// A linha pronta e o que decide a posição dela na lista.
struct Linha {
    campea: bool,
    seguidas: usize,
    vantagem: f64,
    json: Value,
}

/// Quantas semanas seguidas, até a última, a versão venceu o controle.
fn seguidas(v: &Versao, controle: &Versao) -> usize {
    let dele: HashMap<i64, f64> = controle.notas().collect();
    let mut dela: Vec<(i64, f64)> = v.notas().collect();
    dela.sort_by_key(|x| std::cmp::Reverse(x.0));
    dela.iter().take_while(|(semana, nota)| dele.get(semana).is_some_and(|c| nota > c)).count()
}

/// A série a partir do dia, recomeçando em 1.000.
fn desde(pts: &[Ponto], dia: &str) -> Vec<Ponto> {
    let r = &pts[pts.iter().position(|x| x.0.as_str() >= dia).unwrap_or(pts.len())..];
    match r.first() {
        Some((_, v0)) if *v0 > 0.0 => {
            let k = 1000.0 / v0;
            r.iter().map(|(d, v)| (d.clone(), arred(v * k, 2))).collect()
        }
        _ => vec![],
    }
}

impl Especie {
    fn linha(&self, forma: &Forma, arquivo: &str, ramo: &str, coroa: i64) -> Linha {
        let vazia = Liga::default();
        let liga = self.liga.as_ref().unwrap_or(&vazia);
        let nome_controle = self.controle.as_ref().map_or(&Value::Null, |c| &c.nome);
        let campea = liga.campea.as_ref().and_then(|c| liga.pop.iter().find(|x| x.id == c.id));
        let alvo = campea.or_else(|| liga.pop.iter().find(|x| x.media.is_some())).or(liga.pop.first());
        let mut linha = Linha { campea: campea.is_some(), seguidas: 0, vantagem: 0.0, json: Value::Null };
        let dela = if let Some(v) = alvo {
            let vazio = Versao::default();
            let controle = liga.controle.as_ref().unwrap_or(&vazio);
            let serie = &v.ao_vivo.serie;
            let inicio = serie.first().map(|x| &x.0);
            let sc = desde(&controle.ao_vivo.serie, inicio.map_or("", String::as_str));
            let do_controle = sc.last().map(|x| x.1 / 1000.0 - 1.0).map(seis);
            linha.seguidas = seguidas(v, controle);
            linha.vantagem = v.ao_vivo.retorno.map_or(0.0, seis) - do_controle.unwrap_or(0.0);
            json!({
                "comecando": false, "desde": inicio, "retorno": v.ao_vivo.retorno.map(seis), "media": v.media.map(seis),
                "versao": {"id": v.id, "nome": v.nome, "descricao": v.descricao, "tipo": v.tipo},
                "controle": {"nome": nome_controle, "media": controle.media.map(seis), "retorno": do_controle},
                "serie": curta(serie), "serieControle": curta(&sc),
            })
        } else {
            // a liga ainda não começou: só a melhor do laboratório
            let versao = self.lab.pop.first().map(|t| json!({"id": t.id, "nome": t.nome, "descricao": t.descricao}));
            json!({
                "comecando": true, "desde": null, "retorno": null, "versao": versao,
                "controle": {"nome": nome_controle, "retorno": null}, "serie": [], "serieControle": [],
            })
        };
        linha.json = json!({
            "forma": forma.id, "nomeForma": forma.nome, "arquivo": arquivo, "ramo": ramo,
            "especie": self.id, "nome": self.nome, "icone": self.icone, "k": coroa, "geracao": self.lab.g,
            "semanas": liga.semanas.len(), "campea": linha.campea, "seguidas": linha.seguidas,
        });
        if let (Value::Object(l), Value::Object(d)) = (&mut linha.json, dela) {
            l.extend(d);
        }
        linha
    }
}

/// As espécies de todos os arquivos: as campeãs primeiro, depois quem venceu o controle mais semanas seguidas.
pub fn campeas<'a>(fontes: impl IntoIterator<Item = (String, &'a str, &'a Evolucao)>) -> Vec<Value> {
    let mut linhas = vec![];
    for (arquivo, ramo, ev) in fontes {
        let coroa = ev.regras.semanas_coroa.unwrap_or(4);
        for f in &ev.formas {
            linhas.extend(f.especies.iter().map(|e| e.linha(f, &arquivo, ramo, coroa)));
        }
    }
    linhas
        .sort_by(|a, b| (b.campea, b.seguidas).cmp(&(a.campea, a.seguidas)).then(decrescente(a.vantagem, b.vantagem)));
    linhas.into_iter().map(|l| l.json).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn versao(v: Value) -> Versao {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn semanas_seguidas_e_a_melhor_da_liga() {
        let v = versao(json!({"notas": [[1, 0.5], [2, 0.1], [3, 0.4], [4, 0.6]]}));
        let c = versao(json!({"notas": [[1, 0.2], [2, 0.3], [3, 0.2], [4, 0.5]]}));
        assert_eq!((seguidas(&v, &c), seguidas(&v, &Versao::default())), (2, 0));
        let pts = [("2026-11-01".into(), 500.0), ("2026-11-02".into(), 550.0)];
        assert_eq!(desde(&pts, "2026-11-02"), [("2026-11-02".to_string(), 1000.0)]);
        // sem campeã, a 1ª com nota; a campeã que saiu da liga não conta
        let ev: Evolucao = serde_json::from_value(json!({"formas": [{"id": "robos", "especies": [
            {"id": "x", "liga": {"pop": [{"id": "a"}, {"id": "b", "media": 0.3}], "campea": {"id": "z"}}},
            {"id": "y", "liga": {"pop": [{"id": "a"}, {"id": "b"}], "campea": {"id": "b"}}},
            {"id": "z", "lab": {"g": 3, "pop": [{"id": "l"}]}}]}]}))
        .unwrap();
        let l = campeas([("evolucao.json".to_string(), "papel", &ev)]);
        let ids: Vec<_> = l.iter().map(|x| (x["especie"].as_str(), x["versao"]["id"].as_str())).collect();
        assert_eq!(ids, [(Some("y"), Some("b")), (Some("x"), Some("b")), (Some("z"), Some("l"))]);
        assert_eq!((&l[2]["comecando"], &l[2]["geracao"], &l[0]["k"]), (&json!(true), &json!(3), &json!(4)));
    }
}
