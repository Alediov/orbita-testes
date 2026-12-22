//! O nome das pools como a tela mostra.

use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Pool {
    pub id: String,
    nome: Option<String>,
    par: Option<String>,
    dex: Option<String>,
    pub medida: Option<String>,
    pub observado: bool,
    /// As arrojadas: a pool muda a cada escolha.
    variavel: bool,
}

fn moeda(sigla: &str) -> &str {
    match sigla {
        "WETH" => "ether",
        "cbBTC" => "bitcoin",
        "USDC" => "dólar",
        "USDT" => "tether",
        "EURC" => "euro digital",
        "BRZ" => "real digital",
        _ => sigla,
    }
}

impl Pool {
    /// "Ether × dólar · Uniswap"
    pub fn nome_curto(&self) -> String {
        if self.variavel {
            return self.nome.clone().unwrap_or_else(|| "Arrojadas".into());
        }
        let par = self.par.as_ref().or(self.nome.as_ref()).map_or("", String::as_str);
        let mut siglas = par.split('/').map(moeda);
        let (base, cotada) = (siglas.next().unwrap_or(""), siglas.next().unwrap_or(""));
        let mut nome = if cotada.is_empty() {
            base.to_string()
        } else {
            let mut letras = base.chars();
            let inicial: String = letras.next().into_iter().flat_map(char::to_uppercase).collect();
            format!("{inicial}{} × {cotada}", letras.as_str())
        };
        if let Some(dex) = &self.dex {
            nome.push_str(&format!(" · {dex}"));
        }
        nome
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes() {
        let p = |par: &str, dex: Option<&str>| {
            Pool { par: Some(par.into()), dex: dex.map(Into::into), ..Default::default() }.nome_curto()
        };
        assert_eq!(p("WETH/USDC", Some("Uniswap")), "Ether × dólar · Uniswap");
        assert_eq!((p("USDT/cbBTC", None), p("XYZ", None)), ("Tether × bitcoin".into(), "XYZ".into()));
        assert_eq!(Pool { variavel: true, ..Default::default() }.nome_curto(), "Arrojadas");
    }
}
