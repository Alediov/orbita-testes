//! O cliente de LEITURA das APIs públicas: a da Hyperliquid (docs/regras/hl.md, com a documentação dos pedidos) e as
//! outras (docs/regras/rede.md). Nada de ordens, contas ou chaves.
//!
//! O limite é de 1.200 de peso por minuto por IP: o balde leva a conta, com folga, e espera quando precisa. Um 429 ou um
//! erro de rede espera e tenta de novo. As respostas por intervalo de tempo vêm em páginas.

use crate::fonte::{Casa, ComCreditos, Erro, Fonte, Relogio, Resposta, inteiro, lista};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tungstenite::{Message, WebSocket};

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
const URL_THEODDS: &str = "https://api.the-odds-api.com/v4";
const URL_ODDSPAPI: &str = "https://api.oddspapi.io/v4";
/// A OddsPapi gratuita recusa um pedido logo depois do outro (e a recusa também gasta o mês).
const ENTRE_ODDSPAPI: f64 = 6.0;
/// Segundos entre dois pedidos à mesma casa de previsões.
const ENTRE_PREVISOES: f64 = 0.3;
const URL_DEX: &str = "https://api.dexscreener.com";
const URL_RUGCHECK: &str = "https://api.rugcheck.xyz/v1/tokens";
const URL_JITO: &str = "https://bundles.jito.wtf/api/v1/bundles/tip_floor";
const URL_PUMPPORTAL: &str = "wss://pumpportal.fun/api/data";
const URL_SOLANA: &str = "https://solana-rpc.publicnode.com";
/// O nó da fundação Solana, para o que o de cima só dá com chave (precisa de índice).
const URL_SOLANA_OFICIAL: &str = "https://api.mainnet-beta.solana.com";
pub const SOLANA_COM_INDICE: [&str; 2] = ["getTokenLargestAccounts", "getTokenAccountsByOwner"];
/// Os metadados de um token são um JSON pequeno: o que demora mais ou passa disso fica sem dados.
const PRAZO_METADADOS: Duration = Duration::from_secs(8);
const METADADOS_MAX: u64 = 32_768;
/// Sem nenhuma mensagem por tanto tempo, o websocket parou.
const SILENCIO: Duration = Duration::from_secs(30);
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

/// Os bytes de um endereço e os cabeçalhos em texto da resposta.
#[derive(Default)]
pub struct Baixado {
    pub bytes: Vec<u8>,
    pub cabecalhos: HashMap<String, String>,
}

/// A rede e o relógio, trocados nos testes.
pub trait Transporte {
    fn http(&mut self, url: &str, corpo: Option<&Value>) -> Result<Value, Falha>;
    /// Um endereço, com um cabeçalho a mais no pedido.
    fn baixar(&mut self, url: &str, cabecalho: Option<(&str, &str)>) -> Result<Baixado, Falha>;
    /// O começo de um endereço que veio de fora, com pouco tempo.
    fn espiar(&mut self, url: &str) -> Result<Vec<u8>, Falha>;
    /// O que um websocket manda depois das `assinaturas`, por até `segundos` ou `maximo` textos: (ms da chegada, texto).
    fn ouvir(
        &mut self,
        url: &str,
        assinaturas: &[&str],
        segundos: i64,
        maximo: usize,
    ) -> Result<Vec<(i64, String)>, Falha>;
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

    fn baixar(&mut self, url: &str, cabecalho: Option<(&str, &str)>) -> Result<Baixado, Falha> {
        let rede = |e: ureq::Error| Falha::Rede(e.to_string());
        let pedido = self.agente.get(url);
        let pedido = if let Some((nome, valor)) = cabecalho { pedido.header(nome, valor) } else { pedido };
        let mut r = pedido.call().map_err(rede)?;
        if !r.status().is_success() {
            let corpo = r.body_mut().read_to_string().unwrap_or_default();
            return Err(Falha::Http(r.status().as_u16(), corpo.into()));
        }
        let texto = |(k, v): (&ureq::http::HeaderName, &ureq::http::HeaderValue)| {
            Some((k.to_string(), v.to_str().ok()?.to_string()))
        };
        let cabecalhos = r.headers().iter().filter_map(texto).collect();
        let bytes = r.body_mut().with_config().limit(CORPO_MAX).read_to_vec().map_err(rede)?;
        Ok(Baixado { bytes, cabecalhos })
    }

    fn espiar(&mut self, url: &str) -> Result<Vec<u8>, Falha> {
        let rede = |e: ureq::Error| Falha::Rede(e.to_string());
        let pedido = self.agente.get(url).config().timeout_global(Some(PRAZO_METADADOS)).build();
        let mut r = pedido.call().map_err(rede)?;
        if !r.status().is_success() {
            return Err(Falha::Http(r.status().as_u16(), Value::Null));
        }
        let mut bytes = vec![];
        r.body_mut().as_reader().take(METADADOS_MAX).read_to_end(&mut bytes).map_err(|e| Falha::Rede(e.to_string()))?;
        Ok(bytes)
    }

    fn ouvir(
        &mut self,
        url: &str,
        assinaturas: &[&str],
        segundos: i64,
        maximo: usize,
    ) -> Result<Vec<(i64, String)>, Falha> {
        let fim = Instant::now() + Duration::from_secs(segundos.max(0) as u64);
        ouvir_websocket(url, assinaturas, fim, maximo).map_err(|e| Falha::Rede(e.to_string()))
    }

    fn agora(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }

    fn dormir(&mut self, segundos: f64) {
        std::thread::sleep(Duration::from_secs_f64(segundos));
    }
}

type ComHora = Vec<(i64, String)>;

fn ouvir_websocket(
    url: &str,
    assinaturas: &[&str],
    fim: Instant,
    maximo: usize,
) -> Result<ComHora, Box<dyn std::error::Error>> {
    let host = url.split('/').nth(2).unwrap_or_default();
    let endereco = (host, 443).to_socket_addrs()?.next().ok_or("endereço desconhecido")?;
    let tcp = TcpStream::connect_timeout(&endereco, SILENCIO)?;
    tcp.set_read_timeout(Some(SILENCIO))?;
    tcp.set_write_timeout(Some(SILENCIO))?;
    let conexao = tcp.try_clone()?;
    let (ws, _) = tungstenite::client_tls(url, tcp).map_err(|e| e.to_string())?;
    juntar_textos(ws, &conexao, assinaturas, fim, maximo)
}

/// `conexao`: a de `ws`, para mudar a espera de cada leitura.
fn juntar_textos<S: Read + Write>(
    mut ws: WebSocket<S>,
    conexao: &TcpStream,
    assinaturas: &[&str],
    fim: Instant,
    maximo: usize,
) -> Result<ComHora, Box<dyn std::error::Error>> {
    for a in assinaturas {
        ws.send(Message::text(*a))?;
    }
    let mut out = vec![];
    while out.len() < maximo {
        let falta = fim.saturating_duration_since(Instant::now());
        if falta.is_zero() {
            break;
        }
        conexao.set_read_timeout(Some(falta.min(SILENCIO)))?;
        // o tempo acabou, silêncio demais ou a conexão caiu: vale o que já chegou
        match ws.read() {
            Ok(Message::Text(texto)) => out.push((ms_de_agora(), texto.to_string())),
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => {}
        }
    }
    let _ = ws.close(None).and_then(|()| ws.flush());
    Ok(out)
}

fn ms_de_agora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub struct Cliente<T> {
    pub rede: T,
    pub pedidos: usize,
    /// o peso gasto até agora no limite da corretora
    pub peso: f64,
    /// o peso que ainda dá para gastar neste minuto, e desde quando
    tem: f64,
    t: f64,
    ultimo_rpc: Option<f64>,
    ultimo_gecko: Option<f64>,
    ultimo_odds: Option<f64>,
    /// o último pedido a cada uma das outras fontes
    ultimo: HashMap<&'static str, f64>,
    /// as chaves gratuitas das apostas, pelo nome da variável de ambiente: nunca vão para o log nem para um erro
    pub chaves: HashMap<String, String>,
}

impl<T: Transporte> Cliente<T> {
    /// `livre`: o peso que o resto da rodada ainda não gastou (o limite é do IP, não do programa).
    pub fn novo(rede: T, livre: f64) -> Self {
        let t = rede.agora();
        Cliente {
            rede,
            pedidos: 0,
            peso: 0.0,
            tem: livre.min(PESO_POR_MINUTO),
            t,
            ultimo_rpc: None,
            ultimo_gecko: None,
            ultimo_odds: None,
            ultimo: HashMap::new(),
            chaves: HashMap::new(),
        }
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
        self.peso += peso;
    }

    /// Espera até `intervalo` segundos depois do último pedido a uma fonte e devolve a hora deste.
    fn espacar(&mut self, ultimo: Option<f64>, intervalo: f64) -> f64 {
        let falta = ultimo.map_or(0.0, |u| u + intervalo - self.rede.agora());
        if falta > 0.0 {
            self.rede.dormir(falta);
        }
        self.rede.agora()
    }

    /// O mesmo, pelo nome da fonte.
    fn espacar_de(&mut self, fonte: &'static str, intervalo: f64) {
        let agora = self.espacar(self.ultimo.get(fonte).copied(), intervalo);
        self.ultimo.insert(fonte, agora);
    }

    fn pedir(&mut self, url: &str, corpo: Option<&Value>) -> Resposta<Value> {
        self.tentar(url, corpo, corpo.and_then(|c| c["type"].as_str()).unwrap_or(url), PESO)
    }

    /// O que a corretora diz de uma conta.
    fn da_conta(&mut self, tipo: &str, conta: &str, peso: f64) -> Resposta<Value> {
        self.tentar(URL_INFO, Some(&json!({"type": tipo, "user": conta})), tipo, peso)
    }

    /// O `result` de um pedido a um nó de uma rede.
    fn json_rpc(&mut self, no: &str, metodo: &str, params: &Value, vezes: usize) -> Resposta<Value> {
        let corpo = json!({"jsonrpc": "2.0", "id": 1, "method": metodo, "params": params});
        let mut r = self.tentar_vezes(no, Some(&corpo), &format!("RPC {metodo}"), 0.0, vezes)?;
        if r["error"].is_object() {
            return Err(Erro(format!("RPC {metodo}: {}", cortar(&r["error"]["message"], 200))));
        }
        Ok(r["result"].take())
    }

    fn tentar(&mut self, url: &str, corpo: Option<&Value>, nome: &str, peso: f64) -> Resposta<Value> {
        let vezes = if url.starts_with(URL_GECKO) { ESPERAS_GECKO.len() + 1 } else { TENTATIVAS };
        self.tentar_vezes(url, corpo, nome, peso, vezes)
    }

    /// `peso`: quanto gasta do limite da corretora (0 nas outras fontes).
    fn tentar_vezes(
        &mut self,
        url: &str,
        corpo: Option<&Value>,
        nome: &str,
        peso: f64,
        vezes: usize,
    ) -> Resposta<Value> {
        let do_gecko = url.starts_with(URL_GECKO);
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

    /// Um erro sem as chaves: ele vai para o log, que é público.
    fn sem_chaves(&self, erro: &str) -> Erro {
        Erro(self.chaves.values().fold(erro.into(), |e, chave| e.replace(chave, "***")))
    }

    /// Os bytes de um endereço das apostas (docs/regras/odds.md). `pausa`: quanto esperar depois de um 429.
    fn insistir(
        &mut self,
        url: &str,
        rotulo: &str,
        vezes: usize,
        cabecalho: Option<(&str, &str)>,
        pausa: Option<f64>,
    ) -> Resposta<Vec<u8>> {
        let mut espera = 1.0;
        for vez in 1.. {
            self.pedidos += 1;
            let (segundos, erro) = match self.rede.baixar(url, cabecalho) {
                Ok(v) => return Ok(v.bytes),
                Err(Falha::Http(c @ (429 | 500 | 502 | 503 | 504), _)) => {
                    let pausa = pausa.filter(|_| c == 429);
                    (pausa.unwrap_or(f64::min(60.0, 5.0 * espera)), format!("HTTP {c} em {rotulo}"))
                }
                Err(Falha::Http(c, corpo)) => {
                    // as APIs dizem em JSON o que está errado no pedido
                    let motivo = corpo.as_str().filter(|x| x.starts_with('{')).unwrap_or_default().replace('\n', " ");
                    let motivo: String = motivo.chars().take(160).collect();
                    let separa = if motivo.is_empty() { "" } else { ": " };
                    return Err(self.sem_chaves(&format!("HTTP {c} em {rotulo}{separa}{motivo}")));
                }
                Err(Falha::Rede(e)) => (f64::min(30.0, 3.0 * espera), format!("rede em {rotulo}: {e}")),
            };
            if vez >= vezes {
                return Err(self.sem_chaves(&erro));
            }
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

    fn meta_da_bolsa(&mut self, bolsa: &str) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "metaAndAssetCtxs", "dex": bolsa})))
    }

    fn desfechos(&mut self) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "outcomeMeta"})))
    }

    fn desfecho(&mut self, aposta: i64) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "settledOutcome", "outcome": aposta})))
    }

    fn livro(&mut self, moeda: &str) -> Resposta<Value> {
        self.pedir(URL_INFO, Some(&json!({"type": "l2Book", "coin": moeda})))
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
        self.json_rpc(URL_BASE, metodo, &params, TENTATIVAS)
    }

    fn gecko(&mut self, caminho: &str) -> Resposta<Value> {
        self.ultimo_gecko = Some(self.espacar(self.ultimo_gecko, ENTRE_GECKO));
        let sem_consulta: String = caminho.chars().take_while(|c| *c != '?').take(60).collect();
        self.tentar(&format!("{URL_GECKO}{caminho}"), None, &format!("GeckoTerminal {sem_consulta}"), 0.0)
    }

    fn arquivo(&mut self, url: &str) -> Resposta<String> {
        Ok(decodificar(self.insistir(url, url, 3, None, None)?))
    }

    fn json(&mut self, url: &str) -> Resposta<Value> {
        let rotulo = sem_consulta(url);
        ler_json(&self.insistir(url, rotulo, 3, None, None)?, rotulo)
    }

    fn oddspapi(&mut self, caminho: &str, params: &[(&str, Value)]) -> (Resposta<Value>, i64) {
        let Some(chave) = self.chaves.get("ODDSPAPI_KEY") else {
            return (Err(Erro("falta a chave da OddsPapi".into())), 1);
        };
        let mut consulta: String = params
            .iter()
            .map(|(k, v)| format!("{k}={}&", na_url(&v.as_str().map_or(v.to_string(), Into::into))))
            .collect();
        consulta.push_str(&format!("apiKey={}", na_url(chave)));
        self.espacar(self.ultimo_odds, ENTRE_ODDSPAPI);
        let (antes, rotulo) = (self.pedidos, format!("OddsPapi {caminho}"));
        // só 2 tentativas: cada uma gasta um pedido do mês
        let r = self
            .insistir(&format!("{URL_ODDSPAPI}{caminho}?{consulta}"), &rotulo, 2, None, Some(2.0 * ENTRE_ODDSPAPI))
            .and_then(|x| ler_json(&x, &rotulo));
        self.ultimo_odds = Some(self.rede.agora());
        (r, (self.pedidos - antes) as i64)
    }

    fn theodds(&mut self, caminho: &str, params: &[(&str, &str)]) -> Resposta<ComCreditos> {
        let chave = self.chaves.get("ODDSAPI_KEY").ok_or(Erro("falta a chave da The Odds API".into()))?;
        let consulta: String = params.iter().map(|(k, v)| format!("{k}={}&", na_url(v))).collect();
        let url = format!("{URL_THEODDS}{caminho}?{consulta}apiKey={}", na_url(chave));
        self.pedidos += 1;
        // uma vez só: cada pedido pode gastar créditos
        let r = self.rede.baixar(&url, None).map_err(|e| match e {
            Falha::Http(c, corpo) => self.sem_chaves(&format!("HTTP {c}: {}", cortar(&corpo, 200))),
            Falha::Rede(e) => self.sem_chaves(&e),
        })?;
        let creditos = |k: &str| Some(r.cabecalhos.get(k)?.trim().parse::<f64>().ok()? as i64);
        Ok(ComCreditos(ler_json(&r.bytes, caminho)?, creditos("x-requests-remaining"), creditos("x-requests-last")))
    }

    fn fdorg(&mut self, url: &str) -> Resposta<Value> {
        let (chave, rotulo) = (self.chaves.get("FOOTBALLDATA_KEY").cloned().unwrap_or_default(), sem_consulta(url));
        ler_json(&self.insistir(url, rotulo, 2, Some(("X-Auth-Token", &chave)), None)?, rotulo)
    }

    fn previsao(&mut self, casa: Casa, caminho: &str) -> Resposta<Value> {
        let (base, nome) = match casa {
            Casa::Gamma => ("https://gamma-api.polymarket.com", "Polymarket Gamma"),
            Casa::Clob => ("https://clob.polymarket.com", "Polymarket CLOB"),
            Casa::PmData => ("https://data-api.polymarket.com", "Polymarket Data"),
            Casa::Kalshi => ("https://api.elections.kalshi.com/trade-api/v2", "Kalshi"),
            Casa::Manifold => ("https://api.manifold.markets/v0", "Manifold"),
        };
        self.espacar_de(casa.nome(), ENTRE_PREVISOES);
        let rotulo = format!("{nome} {}", sem_consulta(caminho));
        ler_json(&self.insistir(&format!("{base}{caminho}"), &rotulo, 3, None, None)?, &rotulo)
    }

    fn lancamentos(&mut self, segundos: i64, maximo: usize) -> Resposta<Vec<Value>> {
        self.pedidos += 1;
        let assinaturas = [r#"{"method": "subscribeNewToken"}"#, r#"{"method": "subscribeMigration"}"#];
        let textos = self.rede.ouvir(URL_PUMPPORTAL, &assinaturas, segundos, maximo).map_err(|e| match e {
            Falha::Http(c, _) => Erro(format!("PumpPortal: HTTP {c}")),
            Falha::Rede(e) => Erro(format!("PumpPortal: {e}")),
        })?;
        let mensagem = |(ms, texto): (i64, String)| {
            let mut m: Map<String, Value> = serde_json::from_str(&texto).ok()?;
            // qualquer um escolhe o nome, inclusive ofensivo: não passa daqui
            m.retain(|k, _| k != "name" && k != "symbol");
            m.insert("_t".into(), ms.into());
            Some(Value::Object(m))
        };
        Ok(textos.into_iter().filter_map(mensagem).collect())
    }

    fn dexscreener(&mut self, caminho: &str) -> Resposta<Value> {
        self.espacar_de("dex", 1.1);
        let rotulo = "DexScreener tokens";
        ler_json(&self.insistir(&format!("{URL_DEX}{caminho}"), rotulo, 3, None, None)?, rotulo)
    }

    fn rugcheck(&mut self, token: &str) -> Resposta<Value> {
        self.espacar_de("rugcheck", 1.1);
        let url = format!("{URL_RUGCHECK}/{token}/report/summary");
        ler_json(&self.insistir(&url, "RugCheck", 3, None, None)?, "RugCheck")
    }

    fn metadados(&mut self, url: &str) -> Resposta<Value> {
        self.espacar_de("ipfs", 0.5);
        self.pedidos += 1;
        let rotulo = "metadados (IPFS)";
        // uma vez só: o que não abre de primeira fica sem dados
        let bytes = self.rede.espiar(url).map_err(|e| match e {
            Falha::Http(c, _) => Erro(format!("HTTP {c} em {rotulo}")),
            Falha::Rede(e) => Erro(format!("rede em {rotulo}: {e}")),
        })?;
        ler_json(&bytes, rotulo)
    }

    fn gorjetas(&mut self) -> Resposta<Value> {
        self.espacar_de("jito", 1.0);
        let rotulo = "Jito (gorjetas)";
        ler_json(&self.insistir(URL_JITO, rotulo, 3, None, None)?, rotulo)
    }

    fn solana(&mut self, metodo: &str, params: Value) -> Resposta<Value> {
        let oficial = SOLANA_COM_INDICE.contains(&metodo);
        let (no, url) = if oficial { ("solana_oficial", URL_SOLANA_OFICIAL) } else { ("solana", URL_SOLANA) };
        self.espacar_de(no, 0.3);
        self.json_rpc(url, metodo, &params, 3)
    }
}

fn sem_consulta(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

fn ler_json(dados: &[u8], rotulo: &str) -> Resposta<Value> {
    serde_json::from_slice(dados).map_err(|_| Erro(format!("JSON inválido em {rotulo}")))
}

/// Um valor dentro da consulta de um endereço.
pub fn na_url(x: &str) -> String {
    let comum = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    x.bytes().map(|b| if comum(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// As planilhas do football-data vêm em UTF-8 (às vezes com BOM), em cp1252 ou em latin-1.
fn decodificar(dados: Vec<u8>) -> String {
    const CP1252: [char; 32] = [
        '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0', '‘', '’', '“', '”',
        '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
    ];
    match String::from_utf8(dados) {
        Ok(s) => s.strip_prefix('\u{feff}').map(Into::into).unwrap_or(s),
        Err(e) => {
            let dados = e.into_bytes();
            let latin1 = dados.iter().any(|b| [0x81, 0x8d, 0x8f, 0x90, 0x9d].contains(b));
            let letra = |b: &u8| match b {
                0x80..=0x9f if !latin1 => CP1252[usize::from(b - 0x80)],
                _ => char::from(*b),
            };
            dados.iter().map(letra).collect()
        }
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

    /// Segundos desde o começo da rodada.
    pub fn passou(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }
}

impl Relogio for Prazo {
    fn restante(&mut self) -> f64 {
        self.prazo - self.agora()
    }

    fn agora(&mut self) -> f64 {
        self.passou()
    }
}

/// Uma corretora de mentira para os testes das formas: responde a cada pedido com o que a função disser.
#[cfg(test)]
pub mod de_mentira {
    use super::*;

    pub struct Corretora<F> {
        responder: F,
        t: f64,
    }

    impl<F: FnMut(&Value) -> Value> Transporte for Corretora<F> {
        /// O corpo do pedido (o da vela, sem o `req` em volta) ou, sem corpo, o endereço.
        fn http(&mut self, url: &str, corpo: Option<&Value>) -> Result<Value, Falha> {
            let c = corpo.cloned().unwrap_or_else(|| json!(url));
            let mut r = (self.responder)(&c);
            if let (Some(req), Some(l)) = (c["req"].as_object(), r.as_array_mut()) {
                let (de, ate) = (req["startTime"].as_i64().unwrap(), req["endTime"].as_i64().unwrap());
                l.retain(|v| (de..=ate).contains(&v["t"].as_i64().unwrap()));
                l.truncate(PAGINA);
            }
            Ok(r)
        }
        fn baixar(&mut self, _: &str, _: Option<(&str, &str)>) -> Result<Baixado, Falha> {
            Err(Falha::Rede("sem rede".into()))
        }
        fn espiar(&mut self, _: &str) -> Result<Vec<u8>, Falha> {
            Err(Falha::Rede("sem rede".into()))
        }
        fn ouvir(&mut self, _: &str, _: &[&str], _: i64, _: usize) -> Result<Vec<(i64, String)>, Falha> {
            Err(Falha::Rede("sem rede".into()))
        }
        fn agora(&self) -> f64 {
            self.t
        }
        fn dormir(&mut self, s: f64) {
            self.t += s;
        }
    }

    pub fn corretora<F: FnMut(&Value) -> Value>(responder: F) -> Cliente<Corretora<F>> {
        Cliente::novo(Corretora { responder, t: 0.0 }, PESO_POR_MINUTO)
    }

    /// Um relógio com todo o tempo do mundo.
    pub struct Folgado;

    impl Relogio for Folgado {
        fn restante(&mut self) -> f64 {
            1e6
        }
        fn agora(&mut self) -> f64 {
            0.0
        }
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
        fn baixar(&mut self, url: &str, _: Option<(&str, &str)>) -> Result<Baixado, Falha> {
            self.corpos.push(json!(url));
            self.falhas
                .pop_front()
                .map_or_else(|| Ok(Baixado { bytes: b"{\"n\": 1}".to_vec(), ..Default::default() }), Err)
        }
        fn espiar(&mut self, url: &str) -> Result<Vec<u8>, Falha> {
            self.baixar(url, None).map(|b| b.bytes)
        }
        fn ouvir(&mut self, url: &str, _: &[&str], _: i64, _: usize) -> Result<Vec<(i64, String)>, Falha> {
            self.corpos.push(json!(url));
            let textos = [r#"{"txType": "create", "mint": "abc", "name": "Feio", "symbol": "F"}"#, "[1]", "ruído"];
            Ok(textos.iter().zip(5..).map(|(x, ms)| (ms, x.to_string())).collect())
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
    fn a_oddspapi_espera_conta_e_esconde_a_chave() {
        let mut c = cliente(0, &[]);
        assert_eq!(c.oddspapi("/sports", &[]).0.unwrap_err().0, "falta a chave da OddsPapi");
        c.chaves.insert("ODDSPAPI_KEY".into(), "segredo".into());
        assert_eq!(c.oddspapi("/fixtures", &[("to", json!("2026-11-01T00:00:00Z"))]), (Ok(json!({"n": 1})), 1));
        assert_eq!(c.rede.corpos[0], "https://api.oddspapi.io/v4/fixtures?to=2026-11-01T00%3A00%3A00Z&apiKey=segredo");
        c.rede.falhas = [Falha::Http(429, Value::Null), Falha::Rede("em ?apiKey=segredo".into())].into();
        let (r, gasto) = c.oddspapi("/fixtures", &[]);
        assert_eq!(r.unwrap_err().0, "rede em OddsPapi /fixtures: em ?apiKey=***");
        assert_eq!((gasto, c.rede.t), (2, 6.0 + 12.0));
        c.rede.falhas = [Falha::Http(404, Value::Null)].into();
        let e = c.arquivo("https://x/y.csv").unwrap_err();
        assert_eq!((e.0.as_str(), e.codigo()), ("HTTP 404 em https://x/y.csv", Some(404)));
    }

    #[test]
    fn as_fontes_das_memecoins() {
        let mut c = cliente(0, &[]);
        assert_eq!(c.lancamentos(360, 3000).unwrap(), [json!({"txType": "create", "mint": "abc", "_t": 5})]);
        c.rede.falhas = vec![Falha::Http(429, Value::Null); 4].into();
        assert_eq!(c.rugcheck("abc").unwrap_err().0, "HTTP 429 em RugCheck"); // 3 tentativas
        assert_eq!(c.metadados("https://x/ipfs/y").unwrap_err().0, "HTTP 429 em metadados (IPFS)"); // uma só
        assert_eq!((c.pedidos, c.rede.falhas.len()), (5, 0));
        c.rede.falhas = [Falha::Rede("caiu".into())].into();
        assert!(c.dexscreener("/tokens/v1/solana/abc").is_ok());
        let t = c.rede.t;
        c.dexscreener("/tokens/v1/solana/abc").unwrap();
        assert!(
            c.rede.t - t < 1.1
                && c.rede.corpos.last() == Some(&json!("https://api.dexscreener.com/tokens/v1/solana/abc"))
        );
    }

    #[test]
    fn ouve_o_websocket_ate_o_tempo_acabar() {
        let porta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = porta.local_addr().unwrap();
        let servidor = std::thread::spawn(move || {
            let mut ws = tungstenite::accept(porta.accept().unwrap().0).unwrap();
            let pedido = ws.read().unwrap().to_string();
            for m in [Message::text("um"), Message::Ping("x".into()), Message::text("dois")] {
                ws.send(m).unwrap();
            }
            assert!(matches!(ws.read(), Ok(Message::Pong(_))));
            let _ = ws.read(); // espera o cliente se despedir
            pedido
        });
        let tcp = TcpStream::connect(endereco).unwrap();
        let conexao = tcp.try_clone().unwrap();
        let (ws, _) = tungstenite::client(format!("ws://{endereco}/x"), tcp).unwrap();
        let fim = Instant::now() + Duration::from_millis(300);
        let ouvidos = juntar_textos(ws, &conexao, &["assinar"], fim, 10).unwrap();
        assert_eq!(ouvidos.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["um", "dois"]);
        assert!(ouvidos[0].0 > 1_700_000_000_000 && Instant::now() >= fim);
        assert_eq!(servidor.join().unwrap(), "assinar");
    }

    #[test]
    fn as_planilhas_em_qualquer_codigo() {
        let ler = |b: &[u8]| decodificar(b.to_vec());
        assert_eq!(ler("\u{feff}Grêmio".as_bytes()), "Grêmio");
        assert_eq!((ler(b"Gr\xeamio \x96"), ler(b"\x81\xea")), ("Grêmio –".into(), "\u{81}ê".into()));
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
