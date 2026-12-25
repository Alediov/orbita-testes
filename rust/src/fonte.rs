//! De onde vêm os dados de uma rodada: a rede (ou a fita) e o relógio.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Quantas execuções uma busca traz, se quem pede não diz outro limite (a API guarda as 10.000 mais recentes).
pub const EXECUCOES_MAX: usize = 10_000;

/// Um pedido que falhou, com o texto que vai para o log e para os `erros` da rodada.
#[derive(Clone, Debug, PartialEq)]
pub struct Erro(pub String);

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erro {}

impl Erro {
    /// O código de um pedido que o servidor recusou ("HTTP 404 em …").
    pub fn codigo(&self) -> Option<u16> {
        self.0.strip_prefix("HTTP ")?.split(' ').next()?.parse().ok()
    }
}

pub type Resposta<T> = Result<T, Erro>;

/// As casas dos mercados de previsão.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Casa {
    /// os mercados, os livros e as negociações da Polymarket
    Gamma,
    Clob,
    PmData,
    Kalshi,
    Manifold,
}

impl Casa {
    pub fn nome(self) -> &'static str {
        match self {
            Casa::Gamma => "gamma",
            Casa::Clob => "clob",
            Casa::PmData => "pmdata",
            Casa::Kalshi => "kalshi",
            Casa::Manifold => "manifold",
        }
    }
}

/// As APIs públicas de leitura: a da Hyperliquid (docs/regras/hl.md) e as outras (docs/regras/rede.md).
pub trait Fonte {
    /// Todos os cofres (o arquivo do site, ~14 MB).
    fn cofres(&mut self) -> Resposta<Vec<Value>>;
    /// `vaultDetails` de um cofre (`null` se ele não existe mais).
    fn cofre(&mut self, endereco: &str) -> Resposta<Value>;
    /// As execuções de uma conta entre dois instantes, em ordem; `maximo` corta as que passam disso.
    fn execucoes_entre(&mut self, conta: &str, ini: i64, fim: i64, maximo: usize) -> Resposta<Vec<Value>>;
    fn velas(&mut self, moeda: &str, intervalo: &str, ini: i64, fim: i64) -> Resposta<Vec<Value>>;
    fn financiamento(&mut self, moeda: &str, ini: i64, fim: i64) -> Resposta<Vec<Value>>;
    /// `metaAndAssetCtxs`: [{universe}, [os números de cada perpétuo]]
    fn meta_e_contextos(&mut self) -> Resposta<Value>;
    /// `metaAndAssetCtxs` de uma bolsa criada por terceiros (HIP-3), ex.: "xyz"
    fn meta_da_bolsa(&mut self, bolsa: &str) -> Resposta<Value>;
    /// `outcomeMeta`: {outcomes: [{outcome, name, description, sideSpecs}…]}, as apostas de sim ou não
    fn desfechos(&mut self) -> Resposta<Value>;
    /// `settledOutcome`: {settleFraction, details} de uma aposta que acabou; `null` se ela ainda está aberta
    fn desfecho(&mut self, aposta: i64) -> Resposta<Value>;
    /// `l2Book`: {levels: [[{px, sz}… compras], [… vendas]]}
    fn livro(&mut self, moeda: &str) -> Resposta<Value>;
    /// `spotMetaAndAssetCtxs`: [{tokens, universe}, [os números de cada par à vista]]
    fn spot_meta_e_contextos(&mut self) -> Resposta<Value>;
    /// `predictedFundings`: [[moeda, [[corretora, {fundingRate, fundingIntervalHours}]…]]…]
    fn funding_previsto(&mut self) -> Resposta<Value>;
    /// O ranking público (o arquivo do site): uma linha por carteira.
    fn ranking(&mut self) -> Resposta<Vec<Value>>;
    /// `meta`: {universe: [{name, maxLeverage, isDelisted}…]}
    fn meta(&mut self) -> Resposta<Value>;
    /// O papel de uma conta (`userRole`): "user", "vault", "agent"…
    fn papel(&mut self, conta: &str) -> Resposta<Option<String>>;
    /// `clearinghouseState`: as posições e a margem de uma conta
    fn estado(&mut self, conta: &str) -> Resposta<Value>;
    /// `portfolio`: [[janela, {accountValueHistory, pnlHistory, vlm}]…]
    fn portfolio(&mut self, conta: &str) -> Resposta<Value>;
    /// O `data` de uma consulta à API GraphQL do Aave.
    fn aave(&mut self, consulta: &str) -> Resposta<Value>;
    /// Um caminho da API de leitura da Morpho, ex.: "/v0/vaults-v1/8453:0x…/state".
    fn morpho(&mut self, caminho: &str) -> Resposta<Value>;
    /// Um caminho da DefiLlama (yields), ex.: "/chart/<id do pool>".
    fn llama(&mut self, caminho: &str) -> Resposta<Value>;
    /// O `result` de um método público da Deribit.
    fn deribit(&mut self, metodo: &str, params: Value) -> Resposta<Value>;
    /// O `result` de um pedido ao nó público da rede Base.
    fn rpc(&mut self, metodo: &str, params: Value) -> Resposta<Value>;
    /// Um caminho da API pública do GeckoTerminal, ex.: "/networks/base/pools/0x…".
    fn gecko(&mut self, caminho: &str) -> Resposta<Value>;
    /// Um arquivo de texto (as planilhas do football-data.co.uk).
    fn arquivo(&mut self, url: &str) -> Resposta<String>;
    /// O JSON de um endereço público sem chave (os placares da ESPN).
    fn json(&mut self, url: &str) -> Resposta<Value>;
    /// Um caminho da OddsPapi, ex.: "/fixtures" (a chave é de quem faz o pedido), e quantos pedidos do mês ele gastou.
    fn oddspapi(&mut self, caminho: &str, params: &[(&str, Value)]) -> (Resposta<Value>, i64);
    /// Um caminho da The Odds API (a chave é de quem faz o pedido).
    fn theodds(&mut self, caminho: &str, params: &[(&str, &str)]) -> Resposta<ComCreditos>;
    /// Um endereço da football-data.org (a chave vai no cabeçalho).
    fn fdorg(&mut self, url: &str) -> Resposta<Value>;
    /// Um caminho da API pública de uma casa de previsões, ex.: "/markets?closed=true".
    fn previsao(&mut self, casa: Casa, caminho: &str) -> Resposta<Value>;
    /// As mensagens do PumpPortal (os lançamentos e as graduações do pump.fun) em até `segundos` ou `maximo` delas, com
    /// a hora da chegada (`_t`, em ms) e sem o nome e o símbolo do token.
    fn lancamentos(&mut self, segundos: i64, maximo: usize) -> Resposta<Vec<Value>>;
    /// Um caminho da API pública da DexScreener, ex.: "/tokens/v1/solana/<token>,<token>".
    fn dexscreener(&mut self, caminho: &str) -> Resposta<Value>;
    /// O resumo dos riscos de um token da Solana no RugCheck.
    fn rugcheck(&mut self, token: &str) -> Resposta<Value>;
    /// O começo do JSON de metadados de um token (o endereço já vem conferido).
    fn metadados(&mut self, url: &str) -> Resposta<Value>;
    /// As gorjetas da Jito que entraram nos últimos blocos da Solana.
    fn gorjetas(&mut self) -> Resposta<Value>;
    /// O `result` de um pedido a um nó público da Solana.
    fn solana(&mut self, metodo: &str, params: Value) -> Resposta<Value>;
}

/// Uma resposta da The Odds API, com os créditos que restam no mês e os que o pedido gastou (se ela disse).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ComCreditos(pub Value, pub Option<i64>, pub Option<i64>);

pub trait Relogio {
    /// Segundos até o prazo da rodada.
    fn restante(&mut self) -> f64;
    /// Segundos de um relógio que só anda para a frente.
    fn agora(&mut self) -> f64;
}

/// Um número que a API manda como número ou como texto (`float(x)`), se for finito.
pub fn numero(x: &Value) -> Option<f64> {
    let v = match x {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse().ok()?,
        Value::Bool(b) => f64::from(u8::from(*b)),
        _ => return None,
    };
    v.is_finite().then_some(v)
}

pub fn inteiro(x: &Value) -> Option<i64> {
    x.as_i64().or_else(|| numero(x).map(|v| v as i64))
}

/// Um texto não vazio.
pub fn texto(x: &Value) -> Option<&str> {
    x.as_str().filter(|s| !s.is_empty())
}

pub fn lista(x: &Value) -> &[Value] {
    x.as_array().map_or(&[], Vec::as_slice)
}

/// Um campo que existe, mesmo null.
pub fn presente<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(d).map(Some)
}

/// As chaves de uma resposta sem os valores, como o Python as escreve: vai no log da 1ª rodada de uma fonte, para
/// conferir o formato.
pub fn estrutura(x: &Value, fundo: usize) -> String {
    match x {
        Value::Object(o) if fundo > 0 => {
            let campos: Vec<String> =
                o.iter().take(10).map(|(k, v)| format!("'{k}': {}", dentro(v, fundo - 1))).collect();
            format!("{{{}}}", campos.join(", "))
        }
        Value::Array(l) if fundo > 0 => format!("[{}]", l.first().map_or(String::new(), |v| dentro(v, fundo - 1))),
        _ if fundo == 0 => "…".into(),
        Value::Null => "NoneType".into(),
        Value::Bool(_) => "bool".into(),
        Value::Number(n) if n.is_f64() => "float".into(),
        Value::Number(_) => "int".into(),
        _ => "str".into(),
    }
}

fn dentro(x: &Value, fundo: usize) -> String {
    let e = estrutura(x, fundo);
    if fundo > 0 && (x.is_object() || x.is_array()) { e } else { format!("'{e}'") }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn so_as_chaves() {
        let x = json!({"a": [{"b": 1.5}, 2], "c": null, "d": []});
        assert_eq!(estrutura(&x, 4), "{'a': [{'b': 'float'}], 'c': 'NoneType', 'd': []}");
        assert_eq!(estrutura(&x, 1), "{'a': '…', 'c': '…', 'd': '…'}");
        assert_eq!(estrutura(&x["c"], 2), "NoneType");
    }

    #[test]
    fn numeros_da_api() {
        assert_eq!(numero(&json!("12.5")), Some(12.5));
        assert_eq!((numero(&json!("NaN")), numero(&json!(null)), numero(&json!("x"))), (None, None, None));
        assert_eq!((inteiro(&json!(1797900622054i64)), inteiro(&json!("7"))), (Some(1797900622054), Some(7)));
    }
}
