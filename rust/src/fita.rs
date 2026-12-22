//! A fita de uma rodada do Python (tools/papel/fita.py): as respostas da rede e as leituras do relógio, na ordem em que
//! ele as recebeu, e o que ele devolveu. Repetir a rodada por ela não usa rede.

use crate::fonte::{Casa, ComCreditos, EXECUCOES_MAX, Erro, Fonte, Relogio, Resposta};
use crate::formas::Pedido;
use flate2::read::GzDecoder;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Read;

#[derive(Deserialize)]
pub struct Fita {
    forma: String,
    agora: i64,
    #[serde(default)]
    exemplo: bool,
    #[serde(rename = "ref")]
    referencias: Referencias,
    estado: Value,
    #[serde(default)]
    fixos: Vec<String>,
    #[serde(default)]
    bdm: Vec<Value>,
    #[serde(default)]
    chaves: Vec<String>,
    chamadas: Vec<(String, Value, Value)>,
    relogio: Leituras,
    pub log: Vec<String>,
    pub saida: Value,
    #[serde(rename = "estadoDepois")]
    pub estado_depois: Value,
}

#[derive(Deserialize)]
struct Referencias {
    #[serde(default)]
    cdi: crate::conta::Cdi,
    #[serde(default)]
    btc: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
struct Leituras {
    restante: VecDeque<f64>,
    mono: VecDeque<f64>,
}

pub fn descomprimir(caminho: &str) -> std::io::Result<String> {
    let mut texto = String::new();
    GzDecoder::new(std::fs::File::open(caminho)?).read_to_string(&mut texto)?;
    Ok(texto)
}

impl Fita {
    pub fn abrir(caminho: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(serde_json::from_str(&descomprimir(caminho)?)?)
    }

    /// A entrada da rodada, tirada da fita.
    pub fn pedido(&mut self) -> Pedido {
        Pedido {
            forma: self.forma.clone(),
            estado: self.estado.take(),
            agora: self.agora,
            exemplo: self.exemplo,
            cdi: std::mem::take(&mut self.referencias.cdi),
            btc: std::mem::take(&mut self.referencias.btc),
            fixos: std::mem::take(&mut self.fixos),
            bdm: std::mem::take(&mut self.bdm),
            chaves: std::mem::take(&mut self.chaves),
        }
    }

    /// Separa as respostas e o relógio (para a rodada consumir) do resto.
    pub fn tocar(&mut self) -> (Toca, Ponteiro) {
        let mut respostas: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (metodo, args, r) in self.chamadas.drain(..) {
            respostas.entry(format!("{metodo}{args}")).or_default().push_back(r);
        }
        let r = &mut self.relogio;
        (
            Toca { respostas, fora: vec![] },
            Ponteiro { restante: std::mem::take(&mut r.restante), mono: std::mem::take(&mut r.mono), fora: 0 },
        )
    }
}

/// As respostas da fita. Um pedido que o Python não fez vira erro e fica anotado.
pub struct Toca {
    respostas: HashMap<String, VecDeque<Value>>,
    fora: Vec<String>,
}

impl Toca {
    fn pedir(&mut self, metodo: &str, args: Value) -> Resposta<Value> {
        let k = format!("{metodo}{args}");
        let Some(mut r) = self.respostas.get_mut(&k).and_then(VecDeque::pop_front) else {
            self.fora.push(format!("pedido que o Python não fez: {k}"));
            return Err(Erro(format!("fora da fita: {k}")));
        };
        match r.get("erro").and_then(Value::as_str) {
            Some(e) => Err(Erro(e.into())),
            None => Ok(r["ok"].take()),
        }
    }

    fn pedir_lista(&mut self, metodo: &str, args: Value) -> Resposta<Vec<Value>> {
        Ok(match self.pedir(metodo, args)? {
            Value::Array(l) => l,
            _ => vec![],
        })
    }

    /// Os pedidos a mais e a menos (vazio = a rodada pediu exatamente o mesmo).
    pub fn sobras(mut self) -> Vec<String> {
        let mut faltou: Vec<String> = self
            .respostas
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("pedido que o Rust não fez ({}×): {k}", v.len()))
            .collect();
        faltou.sort();
        self.fora.append(&mut faltou);
        self.fora
    }
}

impl Fonte for Toca {
    fn cofres(&mut self) -> Resposta<Vec<Value>> {
        self.pedir_lista("cofres", json!([]))
    }
    fn cofre(&mut self, endereco: &str) -> Resposta<Value> {
        self.pedir("cofre", json!([endereco]))
    }
    fn execucoes_entre(&mut self, conta: &str, ini: i64, fim: i64, maximo: usize) -> Resposta<Vec<Value>> {
        // o `maximo` padrão do hl.py não aparece na fita
        let args = if maximo == EXECUCOES_MAX { json!([conta, ini, fim]) } else { json!([conta, ini, fim, maximo]) };
        self.pedir_lista("execucoes_entre", args)
    }
    fn velas(&mut self, moeda: &str, intervalo: &str, ini: i64, fim: i64) -> Resposta<Vec<Value>> {
        self.pedir_lista("velas", json!([moeda, intervalo, ini, fim]))
    }
    fn financiamento(&mut self, moeda: &str, ini: i64, fim: i64) -> Resposta<Vec<Value>> {
        self.pedir_lista("financiamento", json!([moeda, ini, fim]))
    }
    fn meta_e_contextos(&mut self) -> Resposta<Value> {
        self.pedir("meta_e_contextos", json!([]))
    }
    fn spot_meta_e_contextos(&mut self) -> Resposta<Value> {
        self.pedir("spot_meta_e_contextos", json!([]))
    }
    fn funding_previsto(&mut self) -> Resposta<Value> {
        self.pedir("funding_previsto", json!([]))
    }
    fn ranking(&mut self) -> Resposta<Vec<Value>> {
        self.pedir_lista("ranking", json!([]))
    }
    fn meta(&mut self) -> Resposta<Value> {
        self.pedir("meta", json!([]))
    }
    fn papel(&mut self, conta: &str) -> Resposta<Option<String>> {
        Ok(self.pedir("papel", json!([conta]))?.as_str().map(Into::into))
    }
    fn estado(&mut self, conta: &str) -> Resposta<Value> {
        self.pedir("estado", json!([conta]))
    }
    fn portfolio(&mut self, conta: &str) -> Resposta<Value> {
        self.pedir("portfolio", json!([conta]))
    }
    fn aave(&mut self, consulta: &str) -> Resposta<Value> {
        self.pedir("aave", json!([consulta]))
    }
    fn morpho(&mut self, caminho: &str) -> Resposta<Value> {
        self.pedir("morpho", json!([caminho]))
    }
    fn llama(&mut self, caminho: &str) -> Resposta<Value> {
        self.pedir("llama", json!([caminho]))
    }
    fn deribit(&mut self, metodo: &str, mut params: Value) -> Resposta<Value> {
        params.sort_all_objects(); // o Python anota os valores pela ordem dos nomes
        let valores = params.as_object().into_iter().flat_map(|p| p.values().cloned());
        self.pedir("deribit", std::iter::once(json!(metodo)).chain(valores).collect())
    }
    fn rpc(&mut self, metodo: &str, params: Value) -> Resposta<Value> {
        self.pedir("rpc", json!([metodo, params]))
    }
    fn gecko(&mut self, caminho: &str) -> Resposta<Value> {
        self.pedir("gecko", json!([caminho]))
    }
    fn arquivo(&mut self, url: &str) -> Resposta<String> {
        Ok(self.pedir("texto", json!([url]))?.as_str().unwrap_or_default().into())
    }
    fn json(&mut self, url: &str) -> Resposta<Value> {
        self.pedir("json_url", json!([url]))
    }
    fn oddspapi(&mut self, caminho: &str, params: &[(&str, Value)]) -> (Resposta<Value>, i64) {
        let mut campos = params.to_vec();
        campos.sort_by_key(|x| x.0);
        let args = std::iter::once(json!(caminho)).chain(campos.into_iter().map(|x| x.1));
        (self.pedir("oddspapi", args.collect()), 1)
    }
    fn theodds(&mut self, caminho: &str, params: &[(&str, &str)]) -> Resposta<ComCreditos> {
        let mut campos = params.to_vec();
        campos.sort_unstable();
        let r = self.pedir("theodds", std::iter::once(caminho).chain(campos.into_iter().map(|x| x.1)).collect())?;
        ComCreditos::deserialize(r).map_err(|e| Erro(e.to_string()))
    }
    fn fdorg(&mut self, url: &str) -> Resposta<Value> {
        self.pedir("json_chave", json!([url]))
    }
    fn previsao(&mut self, casa: Casa, caminho: &str) -> Resposta<Value> {
        self.pedir(casa.nome(), json!([caminho]))
    }
    fn lancamentos(&mut self, segundos: i64, maximo: usize) -> Resposta<Vec<Value>> {
        self.pedir_lista("pumpportal_ouvir", json!([segundos, maximo]))
    }
    fn dexscreener(&mut self, caminho: &str) -> Resposta<Value> {
        self.pedir("dexscreener", json!([caminho]))
    }
    fn rugcheck(&mut self, token: &str) -> Resposta<Value> {
        self.pedir("rugcheck", json!([token]))
    }
    fn metadados(&mut self, url: &str) -> Resposta<Value> {
        self.pedir("metadados", json!([url]))
    }
    fn gorjetas(&mut self) -> Resposta<Value> {
        self.pedir("jito", json!([]))
    }
    fn solana(&mut self, metodo: &str, params: Value) -> Resposta<Value> {
        self.pedir("solana", json!([metodo, params]))
    }
}

/// O relógio da fita.
pub struct Ponteiro {
    restante: VecDeque<f64>,
    mono: VecDeque<f64>,
    fora: usize,
}

impl Ponteiro {
    pub fn sobras(&self) -> Vec<String> {
        let n = self.restante.len() + self.mono.len();
        let mut out = vec![];
        if n > 0 {
            out.push(format!("relógio: {n} leituras do Python que o Rust não fez"));
        }
        if self.fora > 0 {
            out.push(format!("relógio: {} leituras que o Python não fez", self.fora));
        }
        out
    }
}

impl Relogio for Ponteiro {
    fn restante(&mut self) -> f64 {
        self.restante.pop_front().unwrap_or_else(|| {
            self.fora += 1;
            0.0
        })
    }
    fn agora(&mut self) -> f64 {
        self.mono.pop_front().unwrap_or_else(|| {
            self.fora += 1;
            f64::MAX
        })
    }
}
