//! Uma volta do vigia dos agendamentos (intervalo.yml): `vigia [--olhar]`. Com `--olhar`, só diz o que dispararia.
//! O GITHUB_TOKEN do Actions vem em GH_TOKEN.

use orbita_testes::vigia::{GitHub, vigiar};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct Api {
    agente: ureq::Agent,
    repo: String,
    autorizacao: String,
    olhar: bool,
}

impl Api {
    fn ler(&self, url: &str, com_token: bool) -> Result<Value, String> {
        let pedido = self.agente.get(url).header("Accept", "application/json");
        let pedido = if com_token { pedido.header("Authorization", &self.autorizacao) } else { pedido };
        let texto = pedido.call().and_then(|mut r| r.body_mut().read_to_string()).map_err(|e| e.to_string())?;
        serde_json::from_str(&texto).map_err(|e| e.to_string())
    }

    fn api(&self, caminho: &str) -> String {
        format!("https://api.github.com/repos/{}/{caminho}", self.repo)
    }
}

impl GitHub for Api {
    fn rodadas(&mut self, workflow: &str) -> Result<Value, String> {
        self.ler(&self.api(&format!("actions/workflows/{workflow}/runs?per_page=5")), true)
    }

    fn commit(&mut self, ramo: &str) -> Result<Value, String> {
        self.ler(&self.api(&format!("commits/{ramo}")), true)
    }

    fn indice(&mut self) -> Result<Value, String> {
        self.ler(&format!("https://raw.githubusercontent.com/{}/papel/indice.json", self.repo), false)
    }

    fn disparar(&mut self, workflow: &str, entradas: &Value) -> Result<(), String> {
        if self.olhar {
            return Ok(());
        }
        let url = self.api(&format!("actions/workflows/{workflow}/dispatches"));
        let pedido = self.agente.post(url).header("Authorization", &self.autorizacao);
        let corpo = json!({"ref": "main", "inputs": entradas}).to_string();
        pedido.header("Content-Type", "application/json").send(corpo).map(|_| ()).map_err(|e| e.to_string())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent("orbita-testes/1")
        .build();
    let token = std::env::var("GH_TOKEN").map_err(|_| "falta o GH_TOKEN")?;
    let mut api = Api {
        agente: config.into(),
        repo: std::env::var("GITHUB_REPOSITORY").unwrap_or_else(|_| "Alediov/orbita-testes".into()),
        autorizacao: format!("Bearer {token}"),
        olhar: std::env::args().any(|a| a == "--olhar"),
    };
    let agora = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    vigiar(&mut api, agora).iter().for_each(|l| println!("{l}"));
    Ok(())
}
