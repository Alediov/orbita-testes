//! O vigia dos agendamentos (vigia): o agendamento do GitHub pula rodadas, então a cada volta do robô do
//! intervalo ele dispara o workflow que estiver atrasado e sem rodada na fila.

use crate::tempo::{HORA, instante_iso};
use serde_json::{Value, json};

const MINUTO: i64 = HORA / 60;
/// Quanto cada um pode passar da última rodada.
const LIMITES: [(&str, i64); 4] = [
    ("mercado.yml", 2 * HORA + 45 * MINUTO),
    ("memes.yml", 10 * HORA),
    ("ideias.yml", 14 * HORA),
    ("evolucao.yml", 30 * HORA),
];
/// O Even3 refaz a lista de eventos às 3h00 de Brasília (`lastmod` do sitemap); a busca sai às 3h30, todo dia. O cron do
/// GitHub atrasa de 3 a 8 h e fica de reserva (medido em 27/12/2026).
const EVEN3_HORA: i64 = 6 * HORA + 30 * MINUTO;
const DIA: i64 = 24 * HORA;
/// O papel só com as apostas: a cada hora.
const APOSTAS_MAX: i64 = 80 * MINUTO;
/// A rodada inteira do papel: a cada 6 h.
const PAPEL_MAX: i64 = 7 * HORA;
/// A rodada inteira que falhou só é disparada de novo depois disso.
const PAPEL_DE_NOVO: i64 = 30 * MINUTO;
/// As formas que não dizem quando foi a última rodada inteira.
const OUTRO_RITMO: [&str; 3] = ["apostas", "memes", "evolucao"];
/// O resumo do app espera isso depois de o ramo mudar: a rodada pode ainda acordar o app.yml sozinha.
const APP_FOLGA: i64 = 10 * MINUTO;
/// As formas de uma rodada que ainda não terminou.
const NA_FILA: [&str; 5] = ["queued", "in_progress", "waiting", "pending", "requested"];

type Resposta<T> = Result<T, String>;

/// O que o vigia pergunta e pede ao GitHub.
pub trait GitHub {
    /// As últimas rodadas do workflow (`GET actions/workflows/{wf}/runs`).
    fn rodadas(&mut self, workflow: &str) -> Resposta<Value>;
    /// O último commit do ramo (`GET commits/{ramo}`).
    fn commit(&mut self, ramo: &str) -> Resposta<Value>;
    /// O indice.json do ramo `papel`.
    fn indice(&mut self) -> Resposta<Value>;
    fn disparar(&mut self, workflow: &str, entradas: &Value) -> Resposta<()>;
}

/// As últimas rodadas de um workflow: quando a mais nova foi criada (0 = nunca) e se há uma por terminar.
struct Rodadas {
    ultima: i64,
    na_fila: bool,
}

impl Rodadas {
    fn ler(resposta: &Value) -> Self {
        let xs = resposta["workflow_runs"].as_array().map_or(&[][..], Vec::as_slice);
        let status = |x: &Value| x["status"].as_str().is_some_and(|s| NA_FILA.contains(&s));
        Rodadas {
            ultima: xs.iter().filter_map(|x| instante_iso(x["created_at"].as_str()?)).max().unwrap_or(0),
            na_fila: xs.iter().any(status),
        }
    }
}

/// A busca de hoje do Even3 ainda não saiu, e já passou da hora dela.
fn even3_na_hora(agora: i64, r: &Rodadas) -> bool {
    let hora = agora - agora.rem_euclid(DIA) + EVEN3_HORA;
    !r.na_fila && agora >= hora && r.ultima < hora
}

fn horas(ms: i64) -> String {
    format!("{:.1} h", ms as f64 / HORA as f64)
}

/// A última rodada inteira do papel: a forma mais nova das que só rodam nela (uma que falha fica com a hora antiga).
fn rodada_inteira(indice: &Value) -> Option<i64> {
    let formas = indice["formas"].as_object()?;
    formas.iter().filter(|(k, _)| !OUTRO_RITMO.contains(&k.as_str())).filter_map(|(_, f)| f["agora"].as_i64()).max()
}

/// O que o papel.yml deve rodar: as entradas e o motivo.
fn papel(agora: i64, r: &Rodadas, inteira: Option<i64>) -> Option<(Value, String)> {
    let parado = agora - r.ultima;
    if r.na_fila {
        return None;
    }
    if let Some(t) = inteira.filter(|t| agora - t > PAPEL_MAX && parado > PAPEL_DE_NOVO) {
        return Some((json!({}), format!("a última rodada inteira foi há {}", horas(agora - t))));
    }
    (parado > APOSTAS_MAX)
        .then(|| (json!({"formas": "apostas"}), format!("a última foi há {:.0} min", parado as f64 / MINUTO as f64)))
}

/// O app.yml deve rodar: um dos ramos mudou depois do último resumo, e já passou a folga.
fn resumo_atrasado(agora: i64, r: &Rodadas, ramos: &[i64]) -> bool {
    let novo = ramos.iter().copied().max().unwrap_or(0);
    !r.na_fila && novo > r.ultima && agora - novo > APP_FOLGA
}

/// Uma volta: dispara o que está atrasado e devolve as linhas do log.
pub fn vigiar(gh: &mut dyn GitHub, agora: i64) -> Vec<String> {
    let mut log = vec![];
    let mut anotar = |oque: &str, r: Resposta<Option<String>>| match r {
        Ok(None) => {}
        Ok(Some(feito)) => log.push(format!("vigia: disparou {oque} {feito}")),
        Err(e) => log.push(format!("vigia: {oque}: {e}")),
    };
    for (wf, limite) in LIMITES {
        let mut olhar = || {
            let r = Rodadas::ler(&gh.rodadas(wf)?);
            if r.na_fila || agora - r.ultima <= limite {
                return Ok(None);
            }
            gh.disparar(wf, &json!({}))?;
            Ok(Some(format!("(a última foi há {})", horas(agora - r.ultima))))
        };
        anotar(wf, olhar());
    }
    let mut olhar_even3 = || {
        if !even3_na_hora(agora, &Rodadas::ler(&gh.rodadas("even3.yml")?)) {
            return Ok(None);
        }
        gh.disparar("even3.yml", &json!({}))?;
        Ok(Some("(a busca das 3h30)".into()))
    };
    anotar("even3.yml", olhar_even3());
    let mut olhar_papel = || {
        let r = Rodadas::ler(&gh.rodadas("papel.yml")?);
        let inteira = gh.indice().ok().and_then(|i| rodada_inteira(&i));
        let Some((entradas, motivo)) = papel(agora, &r, inteira) else { return Ok(None) };
        gh.disparar("papel.yml", &entradas)?;
        Ok(Some(match entradas["formas"].as_str() {
            Some(f) => format!("com {f} ({motivo})"),
            None => format!("({motivo})"),
        }))
    };
    anotar("papel.yml", olhar_papel());
    let mut ramos = vec![];
    for ramo in ["papel", "mercado"] {
        match gh.commit(ramo) {
            Ok(c) => ramos.extend(c["commit"]["committer"]["date"].as_str().and_then(instante_iso)),
            Err(e) => anotar(&format!("ramo {ramo}"), Err(e)),
        }
    }
    let mut olhar_app = || {
        if !resumo_atrasado(agora, &Rodadas::ler(&gh.rodadas("app.yml")?), &ramos) {
            return Ok(None);
        }
        gh.disparar("app.yml", &json!({}))?;
        Ok(Some("(o papel mudou depois do último resumo)".into()))
    };
    anotar("app.yml", olhar_app());
    log
}

#[cfg(test)]
mod testes {
    use super::*;

    const AGORA: i64 = 100 * HORA;

    fn r(ultima: i64, na_fila: bool) -> Rodadas {
        Rodadas { ultima, na_fila }
    }

    #[test]
    fn resumo_do_app() {
        let velha = r(97 * HORA, false);
        assert!(resumo_atrasado(AGORA, &velha, &[99 * HORA + 30 * MINUTO]));
        assert!(!resumo_atrasado(AGORA, &velha, &[AGORA - 5 * MINUTO])); // a rodada ainda pode acordar o app.yml
        assert!(!resumo_atrasado(AGORA, &r(99 * HORA, false), &[98 * HORA, 90 * HORA]));
        assert!(!resumo_atrasado(AGORA, &r(97 * HORA, true), &[98 * HORA]));
        assert!(!resumo_atrasado(AGORA, &velha, &[]));
    }

    #[test]
    fn even3_sai_na_hora_uma_vez_por_dia() {
        let dia = 4 * DIA;
        let ontem = r(dia - 10 * HORA, false);
        assert!(!even3_na_hora(dia + 6 * HORA, &ontem)); // o Even3 acabou de refazer a lista
        assert!(even3_na_hora(dia + EVEN3_HORA, &ontem));
        assert!(even3_na_hora(dia + 20 * HORA, &ontem));
        assert!(!even3_na_hora(dia + 7 * HORA, &r(dia + EVEN3_HORA + MINUTO, false)));
        assert!(!even3_na_hora(dia + 7 * HORA, &r(dia - 10 * HORA, true)));
        assert!(even3_na_hora(dia + 7 * HORA, &r(dia + 5 * HORA, false))); // rodou antes da lista nova
    }

    #[test]
    fn a_forma_que_falha_nao_dispara_sem_parar() {
        let indice = json!({"formas": {"cofres": {"agora": 80 * HORA}, "robos": {"agora": 98 * HORA},
                                        "apostas": {"agora": 99 * HORA}, "evolucao": {}}});
        assert_eq!(rodada_inteira(&indice), Some(98 * HORA));
        let feita = r(AGORA - 31 * MINUTO, false);
        assert_eq!(papel(AGORA, &feita, Some(98 * HORA)), None);
        let inteira = (json!({}), "a última rodada inteira foi há 8.0 h".to_string());
        assert_eq!(papel(AGORA, &feita, Some(92 * HORA)), Some(inteira));
        assert_eq!(papel(AGORA, &r(AGORA - 12 * MINUTO, false), Some(92 * HORA)), None);
        let apostas = papel(AGORA, &r(98 * HORA, false), None).unwrap();
        assert_eq!(apostas, (json!({"formas": "apostas"}), "a última foi há 120 min".into()));
        assert_eq!(papel(AGORA, &r(98 * HORA, true), Some(80 * HORA)), None);
    }

    /// Todo workflow rodou há 12 h; o `ideias.yml` não responde.
    #[derive(Default)]
    struct Mentira(Vec<String>);

    impl GitHub for Mentira {
        fn rodadas(&mut self, wf: &str) -> Resposta<Value> {
            match wf {
                "ideias.yml" => Err("HTTP 502".into()),
                _ => Ok(json!({"workflow_runs": [{"created_at": "1970-01-04T16:00:00Z", "status": "completed"}]})),
            }
        }
        fn commit(&mut self, _: &str) -> Resposta<Value> {
            Ok(json!({"commit": {"committer": {"date": "1970-01-05T00:00:00Z"}}}))
        }
        fn indice(&mut self) -> Resposta<Value> {
            Err("HTTP 404".into())
        }
        fn disparar(&mut self, wf: &str, entradas: &Value) -> Resposta<()> {
            self.0.push(format!("{wf} {entradas}"));
            Ok(())
        }
    }

    #[test]
    fn uma_volta() {
        let mut gh = Mentira::default();
        let log = vigiar(&mut gh, AGORA);
        assert_eq!(gh.0, ["mercado.yml {}", "memes.yml {}", r#"papel.yml {"formas":"apostas"}"#, "app.yml {}"]);
        assert_eq!(log.len(), 5);
        assert_eq!(log[2], "vigia: ideias.yml: HTTP 502");
    }
}
