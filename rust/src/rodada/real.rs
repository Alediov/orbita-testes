//! O mundo de verdade de uma rodada: as APIs públicas, a pasta `config` e as chaves gratuitas das variáveis de ambiente.

use super::{Cdi, Gastos, Mundo};
use crate::fonte::{Erro, Fonte, Resposta, numero, texto};
use crate::formas::{self, Pedido, Resultado};
use crate::hl::{Cliente, PESO_POR_MINUTO, Prazo, Rede};
use crate::tempo::{DIA, dia_de};
use serde_json::Value;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FIXOS: &str = "config/cofres-fixos.json";
const BDM: &str = "config/bdm";
/// Dias de palpites do Theo que uma rodada lê.
const BDM_DIAS: i64 = 10;
const TENTATIVAS_BC: u64 = 3;

pub struct Real {
    cli: Cliente<Rede>,
    relogio: Prazo,
}

impl Real {
    /// `prazo`: os segundos da rodada inteira.
    pub fn novo(prazo: f64) -> Self {
        Real { cli: Cliente::novo(Rede::default(), PESO_POR_MINUTO), relogio: Prazo::novo(prazo) }
    }
}

pub fn ms_de_agora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// As chaves gratuitas de uma forma que o ambiente tem.
fn chaves_de(forma: &str) -> Vec<(String, String)> {
    let nomes: &[&str] = match forma {
        "apostas" => &["ODDSPAPI_KEY", "FOOTBALLDATA_KEY"],
        "intervalo" => &["ODDSAPI_KEY"],
        _ => &[],
    };
    let valor = |nome: &str| std::env::var(nome).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    nomes.iter().filter_map(|n| Some((n.to_string(), valor(n)?))).collect()
}

impl Mundo for Real {
    fn bitcoin(&mut self, ini: i64, fim: i64) -> Resposta<Vec<Value>> {
        self.cli.velas("BTC", "1d", ini, fim)
    }

    fn cdi(&mut self, de: &str, ate: &str) -> Resposta<Cdi> {
        let taxas = serie_do_bc(12, de, ate)?;
        Ok(taxas.into_iter().map(|(d, v)| (d, v / 100.0)).collect())
    }

    fn dolar(&mut self, de: &str, ate: &str) -> Resposta<BTreeMap<String, f64>> {
        serie_do_bc(1, de, ate)
    }

    fn forma(&mut self, mut p: Pedido) -> Result<Resultado, Box<dyn Error>> {
        let chaves = chaves_de(&p.forma);
        p.chaves = chaves.iter().map(|c| c.0.clone()).collect();
        match p.forma.as_str() {
            "cofres" => p.fixos = ler_fixos(Path::new(FIXOS)),
            "apostas" => p.bdm = ler_bdm(Path::new(BDM), p.agora),
            _ => {}
        }
        self.cli.chaves = chaves.into_iter().collect();
        // um defeito numa forma não derruba as outras
        let feita = catch_unwind(AssertUnwindSafe(|| formas::rodar(p, &mut self.cli, &mut self.relogio)));
        feita.unwrap_or_else(|motivo| {
            let texto = motivo.downcast_ref::<String>().map(String::as_str);
            let texto = texto.or(motivo.downcast_ref::<&str>().copied()).unwrap_or("motivo desconhecido");
            Err(format!("Rust: {texto}").into())
        })
    }

    fn gastos(&self) -> Gastos {
        Gastos { pedidos: self.cli.pedidos, peso: self.cli.peso, segundos: self.relogio.passou() }
    }
}

fn agente_do_bc() -> ureq::Agent {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20)));
    config.user_agent("orbita-testes/1").build().into()
}

/// Uma série diária do Banco Central, de `de` até `ate` (dd/mm/aaaa).
fn serie_do_bc(numero: u32, de: &str, ate: &str) -> Resposta<BTreeMap<String, f64>> {
    let url = format!(
        "https://api.bcb.gov.br/dados/serie/bcdata.sgs.{numero}/dados?formato=json&dataInicial={de}&dataFinal={ate}"
    );
    let agente = agente_do_bc();
    // o BC às vezes responde 304 (sem corpo) ou cai por alguns segundos
    for vez in 1.. {
        match ler_bc(&agente, &url) {
            Ok(serie) => return Ok(serie),
            Err(e) if vez >= TENTATIVAS_BC => return Err(Erro(e.to_string())),
            Err(_) => std::thread::sleep(Duration::from_secs(2 * vez)),
        }
    }
    unreachable!("o laço só acaba com a resposta ou o erro")
}

fn ler_bc(agente: &ureq::Agent, url: &str) -> Result<BTreeMap<String, f64>, Box<dyn Error>> {
    let pedido = agente.get(url).header("Cache-Control", "no-cache").header("Pragma", "no-cache");
    let texto = pedido.call()?.body_mut().read_to_string()?;
    let linhas: Vec<Value> = serde_json::from_str(&texto)?;
    linhas.iter().map(|x| valor_do_dia(x).ok_or(format!("linha em formato desconhecido: {x}").into())).collect()
}

/// {"data": "21/12/2026", "valor": "0.055131"} → ("2026-12-21", 0,055131)
fn valor_do_dia(x: &Value) -> Option<(String, f64)> {
    let partes: Vec<&str> = texto(&x["data"])?.split('/').collect();
    let [d, m, a] = partes[..] else { return None };
    Some((format!("{a}-{m}-{d}"), numero(&x["valor"])?))
}

/// Os endereços fixados à mão (arquivo ausente ou inválido = nenhum).
fn ler_fixos(arquivo: &Path) -> Vec<String> {
    let d: Value = fs::read_to_string(arquivo).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut out: Vec<String> = vec![];
    for x in crate::fonte::lista(&d["fixos"]) {
        let endereco = if x.is_object() { &x["endereco"] } else { x };
        let e = endereco.as_str().unwrap_or_default().trim().to_lowercase();
        let hexa = e.strip_prefix("0x").is_some_and(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        if hexa && !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// Os arquivos dos últimos dias de config/bdm/ (AAAA-MM-DD.json) que têm palpites.
fn ler_bdm(pasta: &Path, agora: i64) -> Vec<Value> {
    let corte = dia_de(agora - BDM_DIAS * DIA);
    let nomes = fs::read_dir(pasta).into_iter().flatten().flatten().filter_map(|x| x.file_name().into_string().ok());
    let do_dia = |n: &String| {
        let dia = n.strip_suffix(".json").and_then(|d| Some((d, crate::tempo::de_iso(d)?)));
        dia.is_some_and(|(d, _)| d.len() == 10 && d >= corte.as_str())
    };
    let mut nomes: Vec<String> = nomes.filter(do_dia).collect();
    nomes.sort();
    let ler = |n: &String| -> Option<Value> { serde_json::from_str(&fs::read_to_string(pasta.join(n)).ok()?).ok() };
    nomes.iter().filter_map(ler).filter(|d| d["palpites"].is_array()).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_linha_do_banco_central() {
        let x = json!({"data": "21/12/2026", "valor": "0.055131"});
        assert_eq!(valor_do_dia(&x), Some(("2026-12-21".into(), 0.055131)));
        assert_eq!(valor_do_dia(&json!({"data": "21/12"})), None);
    }

    #[test]
    fn a_configuracao() {
        let pasta = std::env::temp_dir().join(format!("orbita-config-{}", std::process::id()));
        fs::create_dir_all(&pasta).unwrap();
        let por = |nome: &str, x: Value| fs::write(pasta.join(nome), x.to_string()).unwrap();
        let (a, b) = (format!("0x{}", "aB".repeat(20)), format!("0x{}", "1".repeat(40)));
        por("fixos.json", json!({"fixos": [{"endereco": a}, b, a.to_lowercase(), "0x12", 3]}));
        assert_eq!(ler_fixos(&pasta.join("fixos.json")), [a.to_lowercase(), b]);
        assert!(ler_fixos(&pasta.join("nenhum.json")).is_empty());
        for (dia, x) in [("2026-12-21", json!([1])), ("2026-12-20", json!([])), ("2026-01-01", json!([]))] {
            por(&format!("{dia}.json"), json!({"data": dia, "palpites": x}));
        }
        por("2026-12-19.json", json!({"data": "2026-12-19"}));
        let datas: Vec<Value> = ler_bdm(&pasta, 1_797_900_622_054).iter().map(|d| d["data"].clone()).collect();
        assert_eq!(datas, ["2026-12-20", "2026-12-21"]);
        fs::remove_dir_all(pasta).unwrap();
    }
}
