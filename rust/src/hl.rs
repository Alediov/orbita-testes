//! O cliente de LEITURA das APIs públicas: a da Hyperliquid (tools/mercado/hl.py, com a documentação dos pedidos) e as
//! outras (tools/papel/rede.py). Nada de ordens, contas ou chaves.
//!
//! O limite é de 1.200 de peso por minuto por IP: o balde leva a conta, com folga, e espera quando precisa. Um 429 ou um
//! erro de rede espera e tenta de novo. As respostas por intervalo de tempo vêm em páginas.

use crate::fonte::{Erro, Fonte, Relogio, Resposta, inteiro, lista};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

const URL_INFO: &str = "https://api.hyperliquid.xyz/info";
/// Todos os cofres (~14 MB): o arquivo do próprio site, não documentado.
const URL_COFRES: &str = "https://stats-data.hyperliquid.xyz/Mainnet/vaults";
/// O ranking (~30 MB): também o arquivo do próprio site.
const URL_RANKING: &str = "https://stats-data.hyperliquid.xyz/Mainnet/leaderboard";
const URL_AAVE: &str = "https://api.v3.aave.com/graphql";
const URL_MORPHO: &str = "https://api.morpho.org";
const URL_LLAMA: &str = "https://yields.llama.fi";
const URL_DERIBIT: &str = "https://www.deribit.com/api/v2/public";
const URL_BASE: &str = "https://base-rpc.publicnode.com";
/// Segundos entre dois pedidos ao nó da Base.
const ENTRE_RPC: f64 = 0.12;
const URL_GECKO: &str = "https://api.geckoterminal.com/api/v2";
/// O GeckoTerminal conta os pedidos de todo mundo que divide o IP do Actions: pouca pressa e muita espera.
const ENTRE_GECKO: f64 = 2.5;
const ESPERAS_GECKO: [f64; 3] = [30.0, 60.0, 90.0];
const PRAZO: Duration = Duration::from_secs(40);
const CORPO_MAX: u64 = 200 << 20;
const TENTATIVAS: usize = 5;
const PESO: f64 = 20.0;
const PESO_ESTADO: f64 = 2.0;
const PESO_PAPEL: f64 = 60.0;
pub const PESO_POR_MINUTO: f64 = 1100.0;
/// Menos itens que isso numa página: era a última.
const PAGINA: usize = 500;
const PAGINA_VELAS: usize = 400;

/// Por que um pedido não deu certo.
#[derive(Clone, Debug)]
pub enum Falha {
    /// o código e o corpo, se for JSON
    Http(u16, Value),
    Rede(String),
}

/// A rede e o relógio, trocados nos testes.
pub trait Transporte {
    fn http(&mut self, url: &str, corpo: Option<&Value>) -> Result<Value, Falha>;
    /// Segundos de um relógio que só anda para a frente.
    fn agora(&self) -> f64;
    fn dormir(&mut self, segundos: f64);
}

/// A internet.
pub struct Rede {
    agente: ureq::Agent,
    inicio: Instant,
}

impl Default for Rede {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(PRAZO))
            .http_status_as_error(false)
            .user_agent("orbita-testes/1")
            .build();
        Rede { agente: config.into(), inicio: Instant::now() }
    }
}

impl Transporte for Rede {
    fn http(&mut self, url: &str, corpo: Option<&Value>) -> Result<Value, Falha> {
        let rede = |e: ureq::Error| Falha::Rede(e.to_string());
        let resposta = match corpo {
            Some(c) => self.agente.post(url).header("Content-Type", "application/json").send(c.to_string()),
            None if url.starts_with(URL_GECKO) => {
                self.agente.get(url).header("Accept", "application/json;version=20230302").call()
            }
            None => self.agente.get(url).call(),
        };
        let mut r = resposta.map_err(rede)?;
        let texto = r.body_mut().with_config().limit(CORPO_MAX).read_to_string().map_err(rede);
        if !r.status().is_success() {
            let corpo = texto.ok().and_then(|x| serde_json::from_str(&x).ok());
            return Err(Falha::Http(r.status().as_u16(), corpo.unwrap_or_default()));
        }
        let texto = texto?;
        serde_json::from_str(&texto).map_err(|e| Falha::Rede(format!("resposta ilegível: {e}")))
    }

    fn agora(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }

    fn dormir(&mut self, segundos: f64) {
        std::thread::sleep(Duration::from_secs_f64(segundos));
    }
}

pub struct Cliente<T> {
    pub rede: T,
    pub pedidos: usize,
    /// o peso que ainda dá para gastar neste minuto, e desde quando
    tem: f64,
    t: f64,
    ultimo_rpc: Option<f64>,
    ultimo_gecko: Option<f64>,
}

impl<T: Transporte> Cliente<T> {
    /// `livre`: o peso que o resto da rodada ainda não gastou (o limite é do IP, não do programa).
    pub fn novo(rede: T, livre: f64) -> Self {
        let t = rede.agora();
        Cliente { rede, pedidos: 0, tem: livre.min(PESO_POR_MINUTO), t, ultimo_rpc: None, ultimo_gecko: None }
    }

    /// O peso livre agora, para quem continuar a rodada.
    pub fn livre(&mut self) -> f64 {
        self.gastar(0.0);
        self.tem
    }

    /// Gasta o peso de um pedido; sem o bastante, espera.
    fn gastar(&mut self, peso: f64) {
        let agora = self.rede.agora();
        self.tem = PESO_POR_MINUTO.min(self.tem + (agora - self.t) * PESO_POR_MINUTO / 60.0);
        self.t = agora;
        if self.tem < peso {
            self.rede.dormir((peso - self.tem) * 60.0 / PESO_POR_MINUTO);
            self.tem = peso;
            self.t = self.rede.agora();
        }
        self.tem -= peso;
    }

    /// Espera até `intervalo` segundos depois do último pedido a uma fonte e devolve a hora deste.
    fn espacar(&mut self, ultimo: Option<f64>, intervalo: f64) -> f64 {
        let falta = ultimo.map_or(0.0, |u| u + intervalo - self.rede.agora());
        if falta > 0.0 {
            self.rede.dormir(falta);
        }
        self.rede.agora()
    }

    fn pedir(&mut self, url: &str, corpo: Option<&Value>) -> Resposta<Value> {
        self.tentar(url, corpo, corpo.and_then(|c| c["type"].as_str()).unwrap_or(url), PESO)
    }

    /// O que a corretora diz de uma conta.
    fn da_conta(&mut self, tipo: &str, conta: &str, peso: f64) -> Resposta<Value> {
        self.tentar(URL_INFO, Some(&json!({"type": tipo, "user": conta})), tipo, peso)
    }

    /// `peso`: quanto gasta do limite da corretora (0 nas outras fontes).
    fn tentar(&mut self, url: &str, corpo: Option<&Value>, nome: &str, peso: f64) -> Resposta<Value> {
        let do_gecko = url.starts_with(URL_GECKO);
        let vezes = if do_gecko { ESPERAS_GECKO.len() + 1 } else { TENTATIVAS };
        let mut espera = 1.0;
        for vez in 1.. {
            self.gastar(peso); // cada tentativa conta no limite da corretora
            self.pedidos += 1;
            let (segundos, erro) = match self.rede.http(url, corpo) {
                Ok(v) => return Ok(v),
                Err(Falha::Http(c @ (429 | 500 | 502 | 503 | 504), _)) => {
                    let padrao = f64::min(60.0, 5.0 * espera);
                    let segundos = if do_gecko && c == 429 { ESPERAS_GECKO.get(vez - 1) } else { None };
                    (segundos.copied().unwrap_or(padrao), format!("HTTP {c} em {nome}"))
                }
                // o nó da Base responde 403 com o erro no corpo ("Archive requests require…")
                Err(Falha::Http(_, corpo)) if corpo["error"].is_object() => {
                    return Err(Erro(format!("{nome}: {}", cortar(&corpo["error"]["message"], 200))));
                }
                Err(Falha::Http(c, _)) => return Err(Erro(format!("HTTP {c} em {nome}"))),
                Err(Falha::Rede(e)) => (f64::min(30.0, 3.0 * espera), format!("rede: {e}")),
            };
            if vez >= vezes {
                return Err(Erro(erro));
            }
            eprintln!("  {erro}; espera {segundos} s");
            self.rede.dormir(segundos);
            espera *= 2.0;
        }
        unreachable!("o laço só acaba com a resposta ou o erro")
    }

    /// Um pedido que devolve uma lista; a cada `por` itens, mais 1 de peso.
    fn pagina(&mut self, corpo: &Value, por: usize) -> Resposta<Vec<Value>> {
        let Value::Array(l) = self.pedir(URL_INFO, Some(corpo))? else { return Ok(vec![]) };
        self.gastar(l.len().div_ceil(por) as f64);
        Ok(l)
    }
}

fn instante(x: &Value, campo: &str) -> Resposta<i64> {
    inteiro(&x[campo]).ok_or_else(|| Erro(format!("resposta em formato desconhecido (sem {campo:?}): {x}")))
}

fn passo_de(intervalo: &str) -> Resposta<i64> {
    Ok(match intervalo {
        "1m" => 60_000,
        "5m" => 300_000,
        "15m" => 900_000,
        "1h" => 3_600_000,
        "1d" => 86_400_000,
        _ => return Err(Erro(format!("intervalo desconhecido: {intervalo}"))),
    })
}

impl<T: Transporte> Fonte for Cliente<T> {
    fn cofres(&mut self) -> Resposta<Vec<Value>> {
        Ok(match self.pedir(URL_COFRES, None)? {
            Value::Array(l) => l,
            _ => vec![],
        })
    }

    fn cofre(&mut self, endereco: &str) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "vaultDetails", "vaultAddress": endereco})))
    }

    fn execucoes_entre(&mut self, conta: &str, ini: i64, fim: i64, maximo: usize) -> Resposta<Vec<Value>> {
        let (mut vistas, mut out, mut de) = (HashSet::new(), vec![], ini);
        loop {
            let pag = self.pagina(
                &json!({"type": "userFillsByTime", "user": conta, "startTime": de, "aggregateByTime": true, "endTime": fim}),
                20,
            )?;
            let (n, antes) = (pag.len(), out.len());
            for f in pag {
                let t = instante(&f, "time")?;
                de = de.max(t);
                if vistas.insert((f["tid"].to_string(), f["hash"].to_string(), t)) {
                    out.push((t, f));
                }
            }
            if n < PAGINA || out.len() == antes || out.len() >= maximo {
                break;
            }
        }
        out.sort_by_key(|x| x.0);
        Ok(out.into_iter().map(|x| x.1).collect())
    }

    fn velas(&mut self, moeda: &str, intervalo: &str, ini: i64, fim: i64) -> Resposta<Vec<Value>> {
        let passo = passo_de(intervalo)?;
        let (mut out, mut de) = (BTreeMap::new(), ini);
        while de <= fim {
            let req = json!({"coin": moeda, "interval": intervalo, "startTime": de, "endTime": fim});
            let pag = self.pagina(&json!({"type": "candleSnapshot", "req": req}), 60)?;
            let (n, mut ultima) = (pag.len(), de - passo);
            for c in pag {
                let t = instante(&c, "t")?;
                ultima = ultima.max(t);
                out.insert(t, c);
            }
            if n < PAGINA_VELAS || ultima < de || ultima + passo > fim {
                break;
            }
            de = ultima + passo;
        }
        Ok(out.into_values().collect())
    }

    fn financiamento(&mut self, moeda: &str, ini: i64, fim: i64) -> Resposta<Vec<Value>> {
        let (mut out, mut de) = (BTreeMap::new(), ini);
        while de <= fim {
            let pag =
                self.pagina(&json!({"type": "fundingHistory", "coin": moeda, "startTime": de, "endTime": fim}), 20)?;
            let (n, mut ultima) = (pag.len(), de);
            for x in pag {
                let t = instante(&x, "time")?;
                ultima = ultima.max(t);
                out.insert(t, x);
            }
            if n < PAGINA || ultima <= de {
                break;
            }
            de = ultima + 1;
        }
        Ok(out.into_values().collect())
    }

    fn meta_e_contextos(&mut self) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "metaAndAssetCtxs"})))
    }

    fn spot_meta_e_contextos(&mut self) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "spotMetaAndAssetCtxs"})))
    }

    fn funding_previsto(&mut self) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "predictedFundings"})))
    }

    fn ranking(&mut self) -> Resposta<Vec<Value>> {
        Ok(match self.pedir(URL_RANKING, None)?["leaderboardRows"].take() {
            Value::Array(l) => l,
            _ => vec![],
        })
    }

    fn meta(&mut self) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "meta"})))
    }

    fn papel(&mut self, conta: &str) -> Resposta<Option<String>> {
        Ok(self.da_conta("userRole", conta, PESO_PAPEL)?["role"].as_str().map(Into::into))
    }

    fn estado(&mut self, conta: &str) -> Resposta<Value> {
        self.da_conta("clearinghouseState", conta, PESO_ESTADO)
    }

    fn portfolio(&mut self, conta: &str) -> Resposta<Value> {
        self.da_conta("portfolio", conta, PESO)
    }

    fn aave(&mut self, consulta: &str) -> Resposta<Value> {
        let mut r = self.tentar(URL_AAVE, Some(&json!({"query": consulta})), "Aave GraphQL", 0.0)?;
        let erros = lista(&r["errors"]);
        if !erros.is_empty() {
            let textos: Vec<String> = erros.iter().take(3).map(|e| cortar(&e["message"], 160)).collect();
            return Err(Erro(format!("Aave GraphQL: {}", textos.join("; "))));
        }
        Ok(r["data"].take())
    }

    fn morpho(&mut self, caminho: &str) -> Resposta<Value> {
        self.tentar(&format!("{URL_MORPHO}{caminho}"), None, "Morpho", 0.0)
    }

    fn llama(&mut self, caminho: &str) -> Resposta<Value> {
        let nome = format!("DefiLlama {}", caminho.split('/').nth(1).unwrap_or(caminho));
        self.tentar(&format!("{URL_LLAMA}{caminho}"), None, &nome, 0.0)
    }

    fn deribit(&mut self, metodo: &str, params: Value) -> Resposta<Value> {
        let campos = params.as_object().into_iter().flatten();
        let consulta: Vec<String> =
            campos.map(|(k, v)| format!("{k}={}", v.as_str().map_or(v.to_string(), Into::into))).collect();
        let url = format!("{URL_DERIBIT}/{metodo}?{}", consulta.join("&"));
        Ok(self.tentar(&url, None, &format!("Deribit {metodo}"), 0.0)?["result"].take())
    }

    fn rpc(&mut self, metodo: &str, params: Value) -> Resposta<Value> {
        self.ultimo_rpc = Some(self.espacar(self.ultimo_rpc, ENTRE_RPC));
        let corpo = json!({"jsonrpc": "2.0", "id": 1, "method": metodo, "params": params});
        let mut r = self.tentar(URL_BASE, Some(&corpo), &format!("RPC {metodo}"), 0.0)?;
        if r["error"].is_object() {
            return Err(Erro(format!("RPC {metodo}: {}", cortar(&r["error"]["message"], 200))));
        }
        Ok(r["result"].take())
    }

    fn gecko(&mut self, caminho: &str) -> Resposta<Value> {
        self.ultimo_gecko = Some(self.espacar(self.ultimo_gecko, ENTRE_GECKO));
        let sem_consulta: String = caminho.chars().take_while(|c| *c != '?').take(60).collect();
        self.tentar(&format!("{URL_GECKO}{caminho}"), None, &format!("GeckoTerminal {sem_consulta}"), 0.0)
    }
}

/// O começo de um texto que veio de fora.
fn cortar(x: &Value, n: usize) -> String {
    x.as_str().unwrap_or("sem mensagem").chars().take(n).collect()
}

/// O relógio de uma rodada que tem `prazo` segundos a partir de agora.
pub struct Prazo {
    inicio: Instant,
    prazo: f64,
}

impl Prazo {
    pub fn novo(prazo: f64) -> Self {
        Prazo { inicio: Instant::now(), prazo }
    }
}

impl Relogio for Prazo {
    fn restante(&mut self) -> f64 {
        self.prazo - self.agora()
    }

    fn agora(&mut self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::VecDeque;

    /// Uma corretora de mentira: um item por segundo desde 0, em páginas, com as falhas da fila antes.
    #[derive(Default)]
    struct Mentira {
        falhas: VecDeque<Falha>,
        itens: i64,
        t: f64,
        corpos: Vec<Value>,
    }

    impl Transporte for Mentira {
        fn http(&mut self, _: &str, corpo: Option<&Value>) -> Result<Value, Falha> {
            if let Some(f) = self.falhas.pop_front() {
                return Err(f);
            }
            let c = corpo.cloned().unwrap_or_default();
            self.corpos.push(c.clone());
            let pedido = if c["req"].is_object() { &c["req"] } else { &c };
            let (de, ate) = (pedido["startTime"].as_i64().unwrap(), pedido["endTime"].as_i64().unwrap());
            let campo = if c["req"].is_object() { "t" } else { "time" };
            let todos = (0..self.itens).map(|k| (k, k * 60_000)).filter(|x| (de..=ate).contains(&x.1));
            Ok(todos.take(500).map(|(k, t)| json!({campo: t, "tid": k})).collect())
        }
        fn agora(&self) -> f64 {
            self.t
        }
        fn dormir(&mut self, s: f64) {
            self.t += s;
        }
    }

    fn cliente(itens: i64, falhas: &[Falha]) -> Cliente<Mentira> {
        Cliente::novo(
            Mentira { itens, falhas: falhas.iter().cloned().collect(), ..Default::default() },
            PESO_POR_MINUTO,
        )
    }

    #[test]
    fn junta_as_paginas_sem_repetir() {
        let fim = 1200 * 60_000;
        let mut c = cliente(1200, &[]);
        assert_eq!(c.execucoes_entre("0x1", 0, fim, 10_000).unwrap().len(), 1200);
        assert_eq!(c.pedidos, 3); // a próxima página começa no último horário da anterior
        assert_eq!(cliente(1200, &[]).execucoes_entre("0x1", 0, fim, 600).unwrap().len(), 999);
        assert_eq!(cliente(1200, &[]).velas("BTC", "1m", 0, fim).unwrap().len(), 1200);
        assert_eq!(cliente(1200, &[]).financiamento("BTC", 0, fim).unwrap().len(), 1200);
        assert!(cliente(0, &[]).velas("BTC", "1m", 0, fim).unwrap().is_empty());
        assert!(cliente(1, &[]).velas("BTC", "7m", 0, fim).is_err());
    }

    #[test]
    fn tenta_de_novo_so_quando_adianta() {
        let mut c =
            cliente(3, &[Falha::Http(429, Value::Null), Falha::Rede("caiu".into()), Falha::Http(502, Value::Null)]);
        assert_eq!(c.financiamento("BTC", 0, 1_000_000).unwrap().len(), 3);
        assert_eq!((c.pedidos, c.rede.t), (4, 5.0 + 6.0 + 20.0));
        let mut c = cliente(3, &[Falha::Http(422, Value::Null)]);
        assert_eq!(c.financiamento("BTC", 0, 1).unwrap_err().0, "HTTP 422 em fundingHistory");
        let mut c = cliente(3, &[Falha::Http(403, json!({"error": {"message": "Archive requests require a token"}}))]);
        assert_eq!(c.rpc("eth_getLogs", json!([])).unwrap_err().0, "RPC eth_getLogs: Archive requests require a token");
        let mut c = cliente(3, &vec![Falha::Http(429, Value::Null); 4]);
        assert_eq!(c.gecko("/x?y=1").unwrap_err().0, "HTTP 429 em GeckoTerminal /x");
        assert_eq!((c.pedidos, c.rede.t), (4, 180.0));
        let mut c = cliente(3, &vec![Falha::Rede("caiu".into()); 5]);
        assert_eq!(c.financiamento("BTC", 0, 1).unwrap_err().0, "rede: caiu");
        assert_eq!(c.pedidos, 5);
    }

    #[test]
    fn respeita_o_limite_por_minuto() {
        let mut c = cliente(1, &[]);
        for _ in 0..200 {
            c.financiamento("BTC", 0, 1).unwrap(); // pesa 21
        }
        let gasto = 200.0 * 21.0;
        assert!((c.rede.t - (gasto - PESO_POR_MINUTO) * 60.0 / PESO_POR_MINUTO).abs() < 1e-6);
    }
}
