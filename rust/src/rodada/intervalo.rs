//! Uma volta do robô do intervalo sobre a pasta do ramo `intervalo` (o que cuida dos arquivos no docs/regras/intervalo.md).

use super::{Log, Mundo, gravar, ler_estado};
use crate::formas::Pedido;
use crate::tempo::iso_utc;
use serde_json::Value;
use std::error::Error;
use std::path::Path;

const MAX_LOG: usize = 400;

pub fn rodar(pasta: &Path, agora: i64, mundo: &mut dyn Mundo, mut log: Log) -> Result<(), Box<dyn Error>> {
    let r = mundo.forma(Pedido {
        forma: "intervalo".into(),
        estado: Value::Object(ler_estado(&pasta.join("estado.json"), None)?),
        agora,
        exemplo: false,
        cdi: Default::default(),
        btc: Default::default(),
        fixos: vec![],
        bdm: vec![],
        chaves: vec![],
    })?;
    let hora = iso_utc(agora)[..16].replace('T', " ");
    r.log.into_iter().for_each(|l| log.nota(format!("{hora} {l}")));
    gravar(&pasta.join("estado.json"), &r.estado)?;
    gravar(&pasta.join("intervalo.json"), &r.saida)?;
    let novas = log.linhas.len();
    Ok(log.gravar(&pasta.join("log.txt"), MAX_LOG.saturating_sub(novas))?)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conta::Cdi;
    use crate::fonte::Resposta;
    use crate::formas::Resultado;
    use crate::rodada::Gastos;
    use serde_json::json;
    use std::fs;

    /// Conta as voltas no estado; a 3ª falha.
    struct Mentira;

    impl Mundo for Mentira {
        fn bitcoin(&mut self, _: i64, _: i64) -> Resposta<Vec<Value>> {
            unreachable!()
        }
        fn cdi(&mut self, _: &str, _: &str) -> Resposta<Cdi> {
            unreachable!()
        }
        fn forma(&mut self, p: Pedido) -> Result<Resultado, Box<dyn Error>> {
            let n = p.estado["n"].as_i64().unwrap_or(0) + 1;
            if n == 3 {
                return Err("caiu".into());
            }
            Ok(Resultado { saida: json!({"cap": n}), estado: json!({"n": n}), log: vec![format!("volta {n}")] })
        }
        fn gastos(&self) -> Gastos {
            Gastos::default()
        }
    }

    #[test]
    fn uma_volta_que_falha_nao_muda_nada() {
        let pasta = std::env::temp_dir().join(format!("orbita-intervalo-{}", std::process::id()));
        fs::create_dir_all(&pasta).unwrap();
        let volta = || rodar(&pasta, 1_797_900_622_054, &mut Mentira, Log::default());
        volta().unwrap();
        volta().unwrap();
        let ler = |n: &str| fs::read_to_string(pasta.join(n)).unwrap();
        let tudo = || (ler("estado.json"), ler("intervalo.json"), ler("log.txt"));
        let antes = tudo();
        assert_eq!((antes.0.as_str(), antes.1.as_str()), ("{\"n\":2}", "{\"cap\":2}"));
        assert_eq!(antes.2, "2026-12-22 00:50 volta 1\n2026-12-22 00:50 volta 2\n");
        assert!(volta().is_err());
        assert_eq!(tudo(), antes);
        fs::remove_dir_all(pasta).unwrap();
    }
}
