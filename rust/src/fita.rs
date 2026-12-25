//! A fita de uma rodada: as respostas da rede e as leituras do relógio, na ordem em que vieram, e o que a rodada devolveu.
//! Repetir a rodada por ela não usa rede. As de `ouro` foram gravadas pelo código antigo, em Python.

use crate::comparar::{Diferencas, comparar};
use crate::fonte::{Casa, ComCreditos, EXECUCOES_MAX, Erro, Fonte, Relogio, Resposta};
use crate::formas::{self, Pedido};
use crate::{ideias, rodada};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::error::Error;
use std::io::{Read, Write};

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
    log: Vec<String>,
    saida: Value,
    #[serde(rename = "estadoDepois")]
    estado_depois: Value,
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

/// Uma rodada repetida: o que saiu diferente do gravado e o que gravar no lugar, se a mudança foi de propósito.
#[derive(Default)]
pub struct Repetida {
    pub diferencas: Diferencas,
    /// a rodada pediu à rede algo que não está na fita: esta fita não serve mais para ela
    pub pediu_outra_coisa: bool,
    /// o que ela deixou de pedir, e que sai da fita
    a_menos: Sobras,
    /// (o caminho no JSON da fita, o valor de agora)
    novo: Vec<(&'static str, Value)>,
}

impl Repetida {
    /// Compara uma parte da fita com a de agora; `frouxo` como em `comparar`.
    pub fn parte(&mut self, onde: &'static str, gravado: &Value, agora: Value, frouxo: bool) {
        self.diferencas.somar(comparar(onde, gravado, &agora, frouxo));
        self.novo.push((onde, agora));
    }

    pub fn trocar(&mut self, onde: &'static str, agora: Value) {
        self.novo.push((onde, agora));
    }

    pub fn pedidos(&mut self, sobras: Sobras) {
        self.pediu_outra_coisa |= !sobras.a_mais.is_empty();
        self.diferencas.somar(comparar("pedidos", &json!([]), &json!(sobras.textos()), false));
        self.a_menos = sobras;
    }

    /// Regrava a fita com o resultado de agora.
    pub fn aceitar(self, caminho: &str) -> Result<(), Box<dyn Error>> {
        if self.pediu_outra_coisa {
            return Err("a rodada faz outros pedidos à rede: apague esta fita".into());
        }
        let mut fita: Value = serde_json::from_str(&descomprimir(caminho)?)?;
        self.a_menos.tirar(&mut fita);
        for (onde, valor) in self.novo {
            *fita.pointer_mut(onde).ok_or_else(|| format!("a fita não tem {onde}"))? = valor;
        }
        let mut arquivo = GzEncoder::new(std::fs::File::create(caminho)?, Compression::best());
        arquivo.write_all(serde_json::to_string(&fita)?.as_bytes())?;
        arquivo.finish()?;
        Ok(())
    }
}

/// Os pedidos a mais e a menos de uma rodada repetida (nada = ela pediu exatamente o mesmo).
#[derive(Default)]
pub struct Sobras {
    a_mais: Vec<String>,
    /// quantas respostas de cada pedido ninguém pediu
    respostas: BTreeMap<String, usize>,
    /// as leituras do relógio que ninguém fez
    restante: usize,
    mono: usize,
}

impl Sobras {
    pub fn textos(&self) -> Vec<String> {
        let mut out = self.a_mais.clone();
        out.extend(self.respostas.iter().map(|(k, n)| format!("pedido que a rodada não fez ({n}×): {k}")));
        let n = self.restante + self.mono;
        if n > 0 {
            out.push(format!("relógio: {n} leituras da fita que a rodada não fez"));
        }
        out
    }

    pub fn a_mais(a_mais: Vec<String>) -> Self {
        Sobras { a_mais, ..Default::default() }
    }

    pub fn juntar(&mut self, outras: Sobras) {
        self.a_mais.extend(outras.a_mais);
        for (k, n) in outras.respostas {
            *self.respostas.entry(k).or_default() += n;
        }
        self.restante += outras.restante;
        self.mono += outras.mono;
    }

    /// Tira da fita as últimas respostas e leituras que ninguém usou.
    fn tirar(mut self, fita: &mut Value) {
        if let Some(chamadas) = fita["chamadas"].as_array_mut() {
            let mut ficam: Vec<Value> = std::mem::take(chamadas).into_iter().rev().collect();
            ficam.retain(|c| {
                let k = format!("{}{}", c[0].as_str().unwrap_or(""), c[1]);
                let falta = self.respostas.get_mut(&k).filter(|n| **n > 0);
                falta.map(|n| *n -= 1).is_none()
            });
            ficam.reverse();
            *chamadas = ficam;
        }
        for (qual, n) in [("restante", self.restante), ("mono", self.mono)] {
            if let Some(l) = fita["relogio"][qual].as_array_mut() {
                l.truncate(l.len().saturating_sub(n));
            }
        }
    }
}

/// Os campos que a rodada põe em toda forma depois dela (os pedidos e os segundos não se repetem).
const COMUNS: [&str; 6] = ["v", "forma", "nome", "agora", "rodada", "exemplo"];

/// Repete a rodada de uma forma pela fita.
pub fn repetir(caminho: &str) -> Result<Repetida, Box<dyn Error>> {
    let mut fita = Fita::abrir(caminho)?;
    let (mut toca, mut ponteiro) = fita.tocar();
    let r = formas::rodar(fita.pedido(), &mut toca, &mut ponteiro)?;
    if let Some(saida) = fita.saida.as_object_mut()
        && let Some(mut rodada) = saida.remove("rodada")
    {
        saida.insert("erros".into(), rodada["erros"].take());
        saida.retain(|k, _| !COMUNS.contains(&k.as_str()));
    }
    let mut feita = Repetida::default();
    feita.parte("/saida", &fita.saida, r.saida, false);
    feita.parte("/estadoDepois", &fita.estado_depois, r.estado, true);
    feita.parte("/log", &json!(fita.log), json!(r.log), false);
    feita.pedidos(sobras(toca, ponteiro));
    Ok(feita)
}

/// Repete a fita que for: a das ideias e a de uma rodada inteira têm um formato próprio.
pub fn repetir_qualquer(caminho: &str) -> Result<Repetida, Box<dyn Error>> {
    match caminho {
        c if c.ends_with("ideias.json.gz") => ideias::fita::repetir(c),
        c if c.ends_with(rodada::fita::FIM_DO_NOME) => rodada::fita::repetir(c),
        c => repetir(c),
    }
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

/// As respostas da fita. Um pedido que não está nela vira erro e fica anotado.
pub struct Toca {
    respostas: HashMap<String, VecDeque<Value>>,
    fora: Vec<String>,
}

impl Toca {
    fn pedir(&mut self, metodo: &str, args: Value) -> Resposta<Value> {
        let k = format!("{metodo}{args}");
        let Some(mut r) = self.respostas.get_mut(&k).and_then(VecDeque::pop_front) else {
            self.fora.push(format!("pedido que não está na fita: {k}"));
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
}

impl Fonte for Toca {
    fn cofres(&mut self) -> Resposta<Vec<Value>> {
        self.pedir_lista("cofres", json!([]))
    }
    fn cofre(&mut self, endereco: &str) -> Resposta<Value> {
        self.pedir("cofre", json!([endereco]))
    }
    fn execucoes_entre(&mut self, conta: &str, ini: i64, fim: i64, maximo: usize) -> Resposta<Vec<Value>> {
        // o `maximo` padrão não aparece na fita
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
    fn meta_da_bolsa(&mut self, bolsa: &str) -> Resposta<Value> {
        self.pedir("meta_da_bolsa", json!([bolsa]))
    }
    fn desfechos(&mut self) -> Resposta<Value> {
        self.pedir("desfechos", json!([]))
    }
    fn desfecho(&mut self, aposta: i64) -> Resposta<Value> {
        self.pedir("desfecho", json!([aposta]))
    }
    fn livro(&mut self, moeda: &str) -> Resposta<Value> {
        self.pedir("livro", json!([moeda]))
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
        params.sort_all_objects(); // a fita tem os valores pela ordem dos nomes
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

/// O que ficou na fita e o que a rodada pediu além dela.
pub fn sobras(toca: Toca, ponteiro: Ponteiro) -> Sobras {
    let mut a_mais = toca.fora;
    if ponteiro.fora > 0 {
        a_mais.push(format!("relógio: {} leituras que não estão na fita", ponteiro.fora));
    }
    let respostas = toca.respostas.into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| (k, v.len())).collect();
    Sobras { a_mais, respostas, restante: ponteiro.restante.len(), mono: ponteiro.mono.len() }
}

/// O relógio da fita.
pub struct Ponteiro {
    restante: VecDeque<f64>,
    mono: VecDeque<f64>,
    fora: usize,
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
