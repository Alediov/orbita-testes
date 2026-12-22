//! Os pedidos de uma rodada: quem respondeu, o que falhou, quantos pedidos cada serviço levou e o tempo que resta.

use super::regras::{MIN, Vela};
use crate::fonte::{Erro, Fonte, Relogio, Resposta, estrutura, inteiro, lista, numero, texto};
use crate::hl::SOLANA_COM_INDICE;
use crate::tempo::{HORA, instante_iso};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::HashMap;

/// O mais que a lista de erros da rodada recebe das fontes que falham token a token.
const ERROS_MAX: usize = 30;
/// Tokens por pedido de pares.
const POR_PEDIDO: usize = 30;
/// Falhas seguidas de um nó da Solana: o que depende dele para nesta rodada.
const FALHAS_RPC: usize = 8;
/// Minutos de velas por par (~16,7 h, o máximo de um pedido).
pub const VELAS: i64 = 1000;
const SOL: &str = "So11111111111111111111111111111111111111112";

/// Conta as falhas seguidas de uma fonte; depois do limite, ela fica de fora no resto da rodada.
pub struct Freio {
    limite: usize,
    seguidas: usize,
    /// a última falha
    pub motivo: Option<String>,
}

impl Freio {
    pub fn novo(limite: usize) -> Self {
        Freio { limite, seguidas: 0, motivo: None }
    }

    pub fn parado(&self) -> bool {
        self.seguidas >= self.limite
    }

    pub fn anotar<T>(&mut self, r: &Resposta<T>) {
        match r {
            Ok(_) => self.seguidas = 0,
            Err(e) => {
                self.seguidas += 1;
                self.motivo = Some(e.0.chars().take(120).collect());
            }
        }
    }
}

/// Um freio para cada nó da Solana: o comum e o que tem índice.
pub fn freios_da_solana() -> [Freio; 2] {
    [Freio::novo(FALHAS_RPC), Freio::novo(FALHAS_RPC)]
}

pub fn motivo(freios: &[Freio]) -> Option<String> {
    freios.iter().find_map(|f| f.motivo.clone())
}

/// Onde um token é negociado contra SOL.
#[derive(Clone, Debug, PartialEq)]
pub struct Par {
    pub endereco: String,
    /// ms, ou 0 se não se sabe
    criado: i64,
    /// SOL por token
    pub preco: Option<f64>,
    /// US$
    pub liquidez: f64,
}

impl Par {
    pub fn criado(&self) -> Option<i64> {
        Some(self.criado).filter(|t| *t != 0)
    }
}

/// Os pares de um token. Só contam a curva do pump.fun e a graduação (o 1º pool da PumpSwap em SOL): qualquer um abre um
/// pool do token contra outra moeda, e o preço dele vem nela.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pares {
    pub curva: Option<Par>,
    pub pool: Option<Par>,
    /// a própria curva não é em SOL
    pub outra_moeda: bool,
    /// tem pares que não contam
    pub outros: bool,
}

impl Pares {
    fn anotar(&mut self, dex: &str, em_sol: bool, endereco: &Value, resto: Par) {
        let lugar = match dex {
            "pumpfun" if !em_sol => {
                self.outra_moeda = true;
                return;
            }
            "pumpfun" => &mut self.curva,
            "pumpswap" if em_sol => &mut self.pool,
            _ => {
                self.outros = true;
                return;
            }
        };
        let Some(endereco) = texto(endereco) else {
            self.outros = true;
            return;
        };
        let fica = |p: &Par| resto.criado == 0 || (p.criado > 0 && p.criado <= resto.criado);
        if !lugar.as_ref().is_some_and(fica) {
            *lugar = Some(Par { endereco: endereco.into(), ..resto });
        }
    }
}

pub struct Rodada<'a> {
    fonte: &'a mut dyn Fonte,
    relogio: &'a mut dyn Relogio,
    pub agora: i64,
    comeco: f64,
    pub log: Vec<String>,
    pub erros: Vec<String>,
    /// As respostas cuja estrutura já foi para o log.
    pub formatos: Vec<String>,
    /// Quantos pedidos cada serviço levou (sem as novas tentativas).
    pub pedidos: IndexMap<&'static str, i64>,
}

fn comeco(e: &Erro, n: usize) -> String {
    e.0.chars().take(n).collect()
}

/// "['a', 'b']", em ordem
fn chaves(x: &Value) -> String {
    let mut k: Vec<String> = x.as_object().into_iter().flat_map(|o| o.keys().map(|k| format!("'{k}'"))).collect();
    k.sort_unstable();
    format!("[{}]", k.join(", "))
}

impl<'a> Rodada<'a> {
    pub fn nova(fonte: &'a mut dyn Fonte, relogio: &'a mut dyn Relogio, agora: i64) -> Self {
        let comeco = relogio.agora();
        Rodada { fonte, relogio, agora, comeco, log: vec![], erros: vec![], formatos: vec![], pedidos: IndexMap::new() }
    }

    pub fn restante(&mut self) -> f64 {
        self.relogio.restante()
    }

    /// A hora de verdade, com o que a rodada já andou.
    pub fn agora_mesmo(&mut self) -> i64 {
        self.agora + ((self.relogio.agora() - self.comeco) * 1000.0) as i64
    }

    pub fn anotar(&mut self, texto: String) {
        self.log.push(format!("  memes: {texto}"));
    }

    /// Um erro que pode se repetir em cada token.
    pub fn repetido(&mut self, texto: String) {
        if self.erros.len() < ERROS_MAX {
            self.erros.push(texto);
        }
    }

    fn formato(&mut self, de_que: &str, como: impl FnOnce() -> String) {
        if !self.formatos.iter().any(|x| x == de_que) {
            self.anotar(format!("formato {de_que}: {}", como()));
            self.formatos.push(de_que.into());
        }
    }

    fn contar(&mut self, servico: &'static str) -> &mut dyn Fonte {
        *self.pedidos.entry(servico).or_default() += 1;
        self.fonte
    }

    // ---------------------------------------------------------------------------------- a hora do lançamento
    /// As mensagens do PumpPortal.
    pub fn ouvir(&mut self, segundos: i64, maximo: usize) -> Resposta<Vec<Value>> {
        let r = self.contar("pumpportal").lancamentos(segundos, maximo)?;
        if let Some(m) = r.iter().find(|m| m["txType"] == "create") {
            self.formato("do PumpPortal", || chaves(m));
        }
        Ok(r)
    }

    /// "alto" (algum risco grave), "ok" ou None (sem resposta).
    pub fn rugcheck(&mut self, token: &str) -> Option<String> {
        match self.contar("rugcheck").rugcheck(token) {
            Ok(r) => {
                let grave = |x: &Value| x["level"].as_str().is_some_and(|l| l.eq_ignore_ascii_case("danger"));
                let riscos = r["risks"].as_array()?;
                Some(if riscos.iter().any(grave) { "alto" } else { "ok" }.into())
            }
            Err(e) => {
                self.repetido(format!("RugCheck: {}", comeco(&e, 80)));
                None
            }
        }
    }

    /// Os metadados pelo 1º endereço que responder; cada um tem o seu freio.
    pub fn metadados(&mut self, enderecos: &[String], freios: &mut [Freio]) -> Option<Value> {
        for (url, freio) in enderecos.iter().zip(freios) {
            if freio.parado() {
                continue;
            }
            let r = self.contar("ipfs").metadados(url);
            freio.anotar(&r);
            if let Ok(x) = r {
                if x.as_object().is_some_and(|o| !o.is_empty()) {
                    self.formato("dos metadados", || chaves(&x));
                }
                return Some(x);
            }
        }
        None
    }

    /// Um pedido a um nó da Solana, se o freio dele deixar.
    pub fn solana(&mut self, freios: &mut [Freio; 2], metodo: &str, params: Value) -> Option<Value> {
        let freio = &mut freios[usize::from(SOLANA_COM_INDICE.contains(&metodo))];
        if freio.parado() {
            return None;
        }
        let r = self.contar("solana").solana(metodo, params);
        freio.anotar(&r);
        match r {
            Ok(r) => {
                let vazia = r.is_null() || r.as_array().is_some_and(Vec::is_empty);
                if !vazia {
                    self.formato(&format!("do RPC {metodo}"), || estrutura(&r, 4));
                }
                Some(r)
            }
            Err(e) => {
                self.repetido(format!("RPC {metodo}: {}", comeco(&e, 80)));
                None
            }
        }
    }

    /// A mediana da taxa de prioridade recente (micro-lamports por unidade de computação).
    pub fn prioridade(&mut self) -> Option<i64> {
        match self.contar("solana").solana("getRecentPrioritizationFees", json!([])) {
            Ok(r) => {
                let taxa = |x: &Value| inteiro(&x["prioritizationFee"]).unwrap_or(0);
                let mut xs: Vec<i64> = lista(&r).iter().filter(|x| x.is_object()).map(taxa).collect();
                xs.sort_unstable();
                xs.get(xs.len() / 2).copied()
            }
            Err(e) => {
                self.erros.push(format!("taxa de prioridade: {e}"));
                None
            }
        }
    }

    /// (a mediana, o percentil 75) das gorjetas da Jito, em SOL.
    pub fn gorjetas(&mut self) -> (Option<f64>, Option<f64>) {
        let r = match self.contar("jito").gorjetas() {
            Ok(r) => r,
            Err(e) => {
                self.erros.push(format!("Jito: {}", comeco(&e, 80)));
                return (None, None);
            }
        };
        let x = r.get(0).unwrap_or(&r);
        if !x.is_object() {
            return (None, None);
        }
        self.formato("da Jito", || chaves(x));
        (numero(&x["landed_tips_50th_percentile"]), numero(&x["landed_tips_75th_percentile"]))
    }

    /// O preço do SOL em US$ na hora `t`, pela Hyperliquid.
    pub fn preco_do_sol(&mut self, t: i64) -> Option<f64> {
        match self.fonte.velas("SOL", "1h", t - 2 * HORA, t + HORA) {
            Ok(vs) => {
                let perto = vs.iter().min_by_key(|c| (inteiro(&c["t"]).unwrap_or(0) - t).abs());
                perto.and_then(|c| numero(&c["c"]))
            }
            Err(e) => {
                self.erros.push(format!("preço do SOL: {e}"));
                None
            }
        }
    }

    // ---------------------------------------------------------------------------------- 24 h depois
    /// Os pares de cada token: a DexScreener e, para quem ela não conhece, o GeckoTerminal. Quem não vem de nenhum dos
    /// dois não tem par: ninguém negociou.
    pub fn pares(&mut self, tokens: &[&str]) -> Resposta<HashMap<String, Pares>> {
        let mut out = HashMap::new();
        for grupo in tokens.chunks(POR_PEDIDO) {
            let r = self.contar("dex").dexscreener(&format!("/tokens/v1/solana/{}", grupo.join(",")))?;
            let pares = lista(if r.is_array() { &r } else { &r["pairs"] });
            if let Some(p) = pares.first() {
                self.formato("da DexScreener", || estrutura(p, 2));
            }
            for p in pares {
                let Some(token) = p["baseToken"]["address"].as_str().filter(|t| grupo.contains(t)) else { continue };
                let moeda = &p["quoteToken"];
                let simbolo = moeda["symbol"].as_str().unwrap_or_default().to_uppercase();
                let resto = Par {
                    endereco: String::new(),
                    criado: inteiro(&p["pairCreatedAt"]).unwrap_or(0),
                    preco: numero(&p["priceNative"]),
                    liquidez: numero(&p["liquidity"]["usd"]).unwrap_or(0.0),
                };
                let em_sol = moeda["address"] == SOL || simbolo == "SOL" || simbolo == "WSOL";
                let dex = p["dexId"].as_str().unwrap_or_default();
                let dele: &mut Pares = out.entry(token.to_string()).or_default();
                dele.anotar(dex, em_sol, &p["pairAddress"], resto);
            }
        }
        let faltam: Vec<&str> = tokens.iter().copied().filter(|t| !out.contains_key(*t)).collect();
        for grupo in faltam.chunks(POR_PEDIDO) {
            let caminho = format!("/networks/solana/tokens/multi/{}?include=top_pools", grupo.join(","));
            match self.contar("gecko").gecko(&caminho) {
                Ok(r) => self.pares_do_gecko(&r, grupo, &mut out),
                Err(e) if e.codigo() == Some(404) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    fn pares_do_gecko(&mut self, r: &Value, grupo: &[&str], out: &mut HashMap<String, Pares>) {
        let incluidos = lista(&r["included"]);
        if let Some(x) = incluidos.first() {
            self.formato("dos pares do GeckoTerminal", || estrutura(x, 3));
        }
        let pools: HashMap<&str, &Value> = incluidos.iter().filter_map(|x| Some((x["id"].as_str()?, x))).collect();
        for t in lista(&r["data"]) {
            let Some(token) = t["attributes"]["address"].as_str().filter(|t| grupo.contains(t)) else { continue };
            let dele = out.entry(token.into()).or_default();
            for ref_ in lista(&t["relationships"]["top_pools"]["data"]) {
                let Some(x) = ref_["id"].as_str().and_then(|id| pools.get(id)) else { continue };
                let at = &x["attributes"];
                let lado = |k: &str| x["relationships"][k]["data"]["id"].as_str().unwrap_or_default();
                let em_sol = lado("base_token") == format!("solana_{token}")
                    && lado("quote_token").strip_prefix("solana_") == Some(SOL);
                let resto = Par {
                    endereco: String::new(),
                    criado: at["pool_created_at"].as_str().and_then(instante_iso).unwrap_or(0),
                    preco: numero(&at["base_token_price_native_currency"]),
                    liquidez: numero(&at["reserve_in_usd"]).unwrap_or(0.0),
                };
                let dex = if lado("dex") == "pump-fun" { "pumpfun" } else { lado("dex") };
                dele.anotar(dex, em_sol, &at["address"], resto);
            }
        }
    }

    /// As velas de minuto de um par até `antes`, em SOL por token: vazio se o GeckoTerminal não conhece o par, None se
    /// ele falhou.
    pub fn velas(&mut self, par: &str, token: &str, antes: i64) -> Option<Vec<Vela>> {
        self.velas_de(par, token, antes, "minute", VELAS)
    }

    /// As de 1 h.
    pub fn velas_de_hora(&mut self, par: &str, token: &str, antes: i64) -> Option<Vec<Vela>> {
        self.velas_de(par, token, antes, "hour", 200)
    }

    fn velas_de(&mut self, par: &str, token: &str, antes: i64, escala: &str, quantas: i64) -> Option<Vec<Vela>> {
        let caminho = format!(
            "/networks/solana/pools/{par}/ohlcv/{escala}?aggregate=1&limit={quantas}&currency=token&token={token}&before_timestamp={}",
            antes.div_euclid(1000)
        );
        let r = match self.contar("gecko").gecko(&caminho) {
            Ok(r) => r,
            Err(e) if e.codigo() == Some(404) => return Some(vec![]),
            Err(e) => {
                self.repetido(format!("GeckoTerminal: {}", comeco(&e, 80)));
                return None;
            }
        };
        let linhas = lista(&r["data"]["attributes"]["ohlcv_list"]);
        if !linhas.is_empty() {
            self.formato(&format!("das velas ({escala}) do GeckoTerminal"), || estrutura(&r, 4));
        }
        let vela = |x: &Value| {
            let v = |i: usize| x.get(i).and_then(numero);
            let preco = |i: usize| v(i).filter(|p| *p > 0.0);
            let t = v(0).filter(|t| *t != 0.0)? as i64 * 1000;
            Some(Vela { t, abre: preco(1)?, maxima: preco(2)?, minima: preco(3)?, fecha: preco(4)? })
        };
        let mut out: Vec<Vela> = linhas.iter().filter_map(vela).collect();
        out.sort_by(|a, b| b.partial_cmp(a).map_or(std::cmp::Ordering::Equal, std::cmp::Ordering::reverse));
        Some(out)
    }
}

/// O fim das primeiras velas de minuto de um par que começou em `t`.
pub fn primeiras(t: i64) -> i64 {
    t + VELAS * MIN
}

#[cfg(test)]
mod testes {
    use super::*;

    fn par(criado: i64) -> Par {
        Par { endereco: String::new(), criado, preco: None, liquidez: 0.0 }
    }

    #[test]
    fn so_a_curva_e_a_graduacao_contam() {
        let mut p = Pares::default();
        p.anotar("pumpswap", true, &json!("b"), par(20));
        p.anotar("pumpswap", true, &json!("a"), par(10)); // o 1º pool é a graduação
        p.anotar("pumpswap", true, &json!("c"), par(0));
        assert_eq!((p.pool.clone().unwrap().endereco, p.outros), ("a".into(), false));
        p.anotar("raydium", true, &json!("d"), par(5));
        p.anotar("pumpswap", false, &json!("e"), par(5));
        assert!(p.outros && p.curva.is_none() && !p.outra_moeda && p.pool.unwrap().criado() == Some(10));
        let mut p = Pares::default();
        p.anotar("pumpfun", false, &json!("x"), par(5));
        assert!(p.outra_moeda && p.curva.is_none());
    }
}
