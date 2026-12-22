//! O placar público da ESPN (sem chave): os jogos de um campeonato num dia.

use crate::apostas::leitura::{cheio, cheio_de, em_texto, instante, num, pega};
use crate::fonte::lista;
use serde_json::Value;

pub fn endereco(liga: &str, dia: &str) -> String {
    format!("https://site.api.espn.com/apis/site/v2/sports/soccer/{liga}/scoreboard?dates={dia}")
}

#[derive(Clone, Debug)]
pub struct Lado {
    pub id: String,
    pub nome: String,
    /// até o fim do jogo, com a prorrogação
    pub gols: Option<f64>,
    /// só nos 90 minutos
    pub gols_90: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Jogo {
    pub id: String,
    pub inicio: Option<i64>,
    pub casa: Lado,
    pub fora: Lado,
    pub terminou: bool,
    /// "pre", "in" ou "post"
    pub estado: String,
    pub intervalo: bool,
    pub periodo: Value,
    /// o minuto, com o jogo rolando
    pub minuto: Option<i64>,
}

impl Lado {
    fn ler(c: &Value, prorrogou: bool) -> Self {
        let time = &c["team"];
        let gols = num(&c["score"]);
        // com prorrogação ou pênaltis o placar vai até o fim: valem os dois primeiros tempos (None se a ESPN não os
        // traz: a aposta acaba anulada, e não liquidada errado)
        let tempo = |k: usize| pega(&c["linescores"][k], &["value", "displayValue"]).and_then(num);
        Lado {
            id: cheio_de(time, &["id"]).or_else(|| cheio_de(c, &["id"])).map(em_texto).unwrap_or_default(),
            nome: cheio_de(time, &["displayName", "name", "shortDisplayName"]).map(em_texto).unwrap_or_default(),
            gols,
            gols_90: if prorrogou { tempo(0).zip(tempo(1)).map(|(a, b)| a + b) } else { gols },
        }
    }
}

/// O número do começo do texto ("67'" → 67).
fn do_comeco(s: &str) -> Option<i64> {
    let fim = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..fim].parse().ok()
}

pub fn jogos(r: &Value) -> Vec<Jogo> {
    let ler = |e: &Value| {
        let comp = &e["competitions"][0];
        let status = cheio_de(comp, &["status"]).unwrap_or(&e["status"]);
        let tipo = &status["type"];
        let nome = em_texto(&tipo["name"]).to_uppercase();
        let detalhe = cheio_de(tipo, &["shortDetail", "detail"]).map(em_texto).unwrap_or_default();
        let estado = em_texto(&tipo["state"]);
        let prorrogou = nome.ends_with("_AET") || nome.ends_with("_PEN");
        let lado = |k: &str| {
            let c = lista(&comp["competitors"]).iter().rfind(|c| c["homeAway"] == k)?;
            Some(Lado::ler(c, prorrogou))
        };
        Some(Jogo {
            id: em_texto(&e["id"]),
            inicio: cheio_de(e, &["date"]).or_else(|| cheio_de(comp, &["date"])).and_then(instante),
            casa: lado("home")?,
            fora: lado("away")?,
            terminou: cheio(&tipo["completed"]) || estado == "post",
            intervalo: nome == "STATUS_HALFTIME"
                || ["HT", "HALFTIME", "HALF TIME"].contains(&detalhe.trim().to_uppercase().as_str()),
            periodo: status["period"].clone(),
            minuto: do_comeco(&em_texto(&status["displayClock"])).filter(|_| estado == "in"),
            estado,
        })
    };
    lista(&r["events"]).iter().filter_map(ler).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_o_placar() {
        let lado = |k: &str, nome: &str, gols: &str| {
            json!({"homeAway": k, "team": {"id": nome.len(), "displayName": nome}, "score": gols,
                "linescores": [{"value": 1}, {"displayValue": "0"}, {"value": 1}]})
        };
        let jogo = |st: Value| {
            let lados = [lado("home", "Bahia", "2"), lado("away", "Vasco", "1")];
            json!({"events": [{"id": "9", "date": "2026-11-02T21:30Z", "competitions": [{"competitors": lados,
                "status": {"type": st, "displayClock": "67'", "period": 2}}]}, {"id": "10"}]})
        };
        let ler = |st| jogos(&jogo(st)).remove(0);
        let a = ler(json!({"name": "STATUS_FULL_TIME", "completed": true, "state": "post"}));
        assert!(a.terminou && a.minuto.is_none() && a.casa.gols_90 == Some(2.0) && a.casa.id == "5");
        let b = ler(json!({"name": "STATUS_FINAL_AET", "completed": true}));
        assert_eq!((b.casa.gols, b.casa.gols_90, b.fora.gols_90), (Some(2.0), Some(1.0), Some(1.0)));
        let c = ler(json!({"name": "STATUS_HALFTIME", "state": "in"}));
        assert!(c.intervalo && !c.terminou && c.minuto == Some(67));
    }
}
