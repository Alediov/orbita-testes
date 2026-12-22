//! O que o Looping lê das fontes públicas: os juros e as regras do Aave, o staking do Lido, onde o dólar rende (Morpho e
//! Moonwell), a pool de ether × dólar e as velas. A fonte que falha deixa o que já se sabia.

use super::conta::Barra;
use super::garantia::POOL_APR_PADRAO;
use super::taxas::{Chave, PorDia, STAKING_PADRAO, dia_utc};
use crate::fonte::{Erro, Fonte, Resposta, estrutura, inteiro, lista, numero, texto};
use crate::num::primeiro_maior;
use crate::tempo::{DIA, HORA, iso};
use crate::texto::pct_br;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// O pool do Aave v3 na Base.
pub const POOL: &str = "0xA238Dd80C259a72e81d7e4664a9801593F98d1c5";
const BASE: i64 = 8453;
const LIDO: &str = "747c1d2a-c668-4682-b9f9-296708a3dd90";
const DOLAR_REFAZER: i64 = 12 * HORA;
const POOL_REFAZER: i64 = 12 * HORA;
/// A lista de pools da DefiLlama é grande: a escolha vale por uma semana.
const LISTA_REFAZER: i64 = 7 * DIA;
const TVL_MIN: f64 = 1_000_000.0;
/// Os quatro maiores cofres de USDC da Morpho na Base (a lista da API não traz o tamanho de cada um).
const COFRES: [(&str, &str); 4] = [
    ("0xbeeF010f9cb27031ad51e3333f9aF9C6B1228183", "Steakhouse USDC"),
    ("0x7BfA7C4f149E7415b73bdeDfe609237e29CBF34A", "Spark USDC"),
    ("0xeE8F4eC5672F09119b96Ab6fB59C27E1b7e44b61", "Gauntlet USDC Prime"),
    ("0xc1256Ae5FF1cf2719D4937adb3bbCCab2E00A2Ca", "Moonwell Flagship USDC"),
];

/// Uma moeda do Aave: os nomes que a API usa, o endereço conhecido e as taxas que interessam.
struct Moeda {
    nomes: &'static [&'static str],
    endereco: &'static str,
    deposito: Chave,
    emprestimo: Option<Chave>,
}

const MOEDAS: [Moeda; 4] = [
    Moeda {
        nomes: &["WETH"],
        endereco: "0x4200000000000000000000000000000000000006",
        deposito: Chave::SupWeth,
        emprestimo: Some(Chave::BorWeth),
    },
    Moeda {
        nomes: &["wstETH", "WSTETH"],
        endereco: "0xc1CBa3fCea344f92D9239c08C0568f6F2F0ee452",
        deposito: Chave::SupWsteth,
        emprestimo: None,
    },
    Moeda {
        nomes: &["USDC"],
        endereco: "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913",
        deposito: Chave::SupUsdc,
        emprestimo: Some(Chave::BorUsdc),
    },
    Moeda {
        nomes: &["cbBTC", "CBBTC"],
        endereco: "0xcbB7C0000aB88B473b1f5aFd9ef808440eed33Bf",
        deposito: Chave::SupCbbtc,
        emprestimo: None,
    },
];

/// O endereço de cada uma das `MOEDAS`.
pub type Enderecos = [String; 4];

// ---------------------------------------------------------------------------------------------- as regras do Aave
/// O limite de liquidação de uma garantia e o bônus de quem liquida.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Reserva {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ltv: Option<f64>,
    pub lt: f64,
    pub bonus: f64,
}

impl Reserva {
    const fn padrao(lt: f64, bonus: f64) -> Self {
        Reserva { ltv: None, lt, bonus }
    }
}

/// O modo eficiente das moedas ligadas ao ether.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Emode {
    pub lt: f64,
    pub bonus: f64,
    ltv: f64,
    nome: String,
}

/// De onde vieram os números.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeOnde {
    reservas: String,
    emode: String,
}

fn cbbtc_padrao() -> Reserva {
    Reserva::padrao(0.78, 0.075)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Params {
    #[serde(rename = "WETH")]
    pub weth: Reserva,
    #[serde(rename = "wstETH")]
    pub wsteth: Reserva,
    #[serde(rename = "USDC")]
    pub usdc: Reserva,
    #[serde(rename = "cbBTC", default = "cbbtc_padrao")]
    pub cbbtc: Reserva,
    pub emode: Emode,
    pub fontes: DeOnde,
    /// quando foram lidos (0: algum pedido falhou, tentar de novo na próxima rodada)
    pub em: i64,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            weth: Reserva::padrao(0.84, 0.05),
            wsteth: Reserva::padrao(0.79, 0.06),
            usdc: Reserva::padrao(0.78, 0.05),
            cbbtc: cbbtc_padrao(),
            emode: Emode { lt: 0.93, bonus: 0.01, ltv: 0.90, nome: "ETH correlated".into() },
            fontes: DeOnde { reservas: "padrão".into(), emode: "padrão".into() },
            em: 0,
        }
    }
}

impl Params {
    /// Na ordem das `MOEDAS`.
    fn reservas(&mut self) -> [&mut Reserva; 4] {
        [&mut self.weth, &mut self.wsteth, &mut self.usdc, &mut self.cbbtc]
    }
}

/// O 1º campo do `getReserveData` (os bits do Aave v3): o LTV, o limite e o bônus, em centésimos de %.
fn reserva(r: &Value) -> Option<Reserva> {
    let palavra = r.as_str()?.strip_prefix("0x")?.get(..64)?;
    let bits = u64::from_str_radix(&palavra[48..], 16).ok()?;
    let campo = |k: u32| ((bits >> (16 * k)) & 0xFFFF) as f64;
    let (ltv, lt, bonus) = (campo(0), campo(1), campo(2)); // o bônus vem como 10500 = 5%
    (lt > 0.0 && bonus >= 10000.0).then(|| Reserva {
        ltv: Some(ltv / 10000.0),
        lt: lt / 10000.0,
        bonus: bonus / 10000.0 - 1.0,
    })
}

/// Uma taxa em fração; acima de 1,5 só pode estar em %.
fn fracao(x: &Value) -> Option<f64> {
    numero(x).map(|v| if v > 1.5 { v / 100.0 } else { v })
}

fn da_base(d: &Value) -> Option<&Value> {
    let mercados = lista(&d["markets"]);
    let do_pool = |m: &&Value| m["address"].as_str().is_some_and(|a| a.eq_ignore_ascii_case(POOL));
    let com_nome = |m: &&Value| m["name"].as_str().is_some_and(|n| n.contains("Base"));
    mercados.iter().find(do_pool).or_else(|| mercados.iter().find(com_nome)).or(mercados.first())
}

// ---------------------------------------------------------------------------------------------- o que fica guardado
/// Onde o dólar rende, fora do Aave.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Deposito {
    // o formato de cada resposta já foi para o log
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    formato_visto: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    historico_visto: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    llama_visto: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    llama: Option<PoolLlama>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serie: Option<PorDia>,
    pub taxa: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<Info>,
    em: i64,
    pub motivo: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Info {
    pub fonte: Option<String>,
    pub nome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    endereco: Option<String>,
    pub tvl: Option<f64>,
    taxa: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recompensa: Option<f64>,
}

/// Um pool da lista da DefiLlama.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PoolLlama {
    pool: String,
    pub projeto: Option<String>,
    pub tvl: Option<f64>,
    /// em %, sem as recompensas
    apy_base: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    apy_reward: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<String>,
    em: i64,
}

impl PoolLlama {
    fn da_lista(x: &Value, agora: i64) -> Option<Self> {
        let campo = |k: &str| texto(&x[k]).map(Into::into);
        Some(PoolLlama {
            pool: campo("pool")?,
            projeto: campo("project"),
            tvl: numero(&x["tvlUsd"]),
            apy_base: numero(&x["apyBase"]),
            apy_reward: numero(&x["apyReward"]),
            meta: campo("poolMeta"),
            em: agora,
        })
    }

    /// A taxa de agora: a do último dia da série (a da lista pode ter uma semana).
    fn taxa(&self, serie: &PorDia) -> Option<f64> {
        serie.values().next_back().copied().or(self.apy_base.map(|v| v / 100.0))
    }

    fn vale(&self, agora: i64) -> bool {
        agora - self.em < LISTA_REFAZER
    }
}

/// A pool de ether × dólar que recebe o empréstimo do bitcoin.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PoolEth {
    pub serie: Option<PorDia>,
    pub taxa: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<PoolLlama>,
    em: i64,
    pub motivo: Option<String>,
}

// ---------------------------------------------------------------------------------------------- as leituras
pub struct Leitor<'a> {
    pub fonte: &'a mut dyn Fonte,
    pub log: Vec<String>,
    pub erros: Vec<String>,
}

/// O começo de um erro, para ficar guardado.
fn cortado(e: &Erro) -> Option<String> {
    Some(e.0.chars().take(200).collect())
}

fn maior_tvl<'a>(pools: impl Iterator<Item = &'a Value>) -> Option<&'a Value> {
    primeiro_maior(pools, |x| numero(&x["tvlUsd"]).unwrap_or(0.0))
}

fn na_base(x: &Value) -> bool {
    x["chain"].as_str().is_some_and(|c| c.eq_ignore_ascii_case("base"))
}

impl Leitor<'_> {
    /// As taxas de agora e o endereço de cada moeda.
    pub fn mercado(&mut self, formato_visto: bool) -> Resposta<(IndexMap<Chave, f64>, Enderecos)> {
        let consulta = |token: &str| {
            format!(
                "{{ markets(request:{{chainIds:[{BASE}]}}) {{ name address reserves {{ underlyingToken {{ {token} }} supplyInfo {{ apy {{ value }} }} borrowInfo {{ apy {{ value }} }} }} }} }}"
            )
        };
        let dados = match self.fonte.aave(&consulta("symbol address")) {
            Ok(d) => d,
            Err(e) => {
                self.log.push(format!("  looping: o GraphQL recusou o endereço dos tokens ({e}); usando a consulta conferida e os endereços fixos"));
                self.erros.push(format!("mercados com endereço: {e}"));
                self.fonte.aave(&consulta("symbol"))?
            }
        };
        let m = da_base(&dados).ok_or_else(|| Erro("o GraphQL do Aave não trouxe o mercado da Base".into()))?;
        if !formato_visto {
            self.log.push(format!("  looping: formato do mercado: {}", estrutura(m, 4)));
        }
        let mut atual = IndexMap::new();
        let mut enderecos = MOEDAS.each_ref().map(|m| m.endereco.to_string());
        for r in lista(&m["reserves"]) {
            let token = &r["underlyingToken"];
            let simbolo = token["symbol"].as_str().unwrap_or("");
            let Some(k) = MOEDAS.iter().position(|m| m.nomes.contains(&simbolo)) else { continue };
            if let Some(e) = token["address"].as_str().filter(|e| e.starts_with("0x")) {
                enderecos[k] = e.into();
            }
            if let Some(v) = fracao(&r["supplyInfo"]["apy"]["value"]) {
                atual.insert(MOEDAS[k].deposito, v);
            }
            if let (Some(c), Some(v)) = (MOEDAS[k].emprestimo, fracao(&r["borrowInfo"]["apy"]["value"])) {
                atual.insert(c, v);
            }
        }
        Ok((atual, enderecos))
    }

    /// Os juros de cada dia do último ano. O que falha fica de fora.
    pub fn historicos(&mut self, enderecos: &Enderecos) -> IndexMap<Chave, PorDia> {
        let mut out = IndexMap::new();
        for (m, endereco) in MOEDAS.iter().zip(enderecos) {
            let pedidos = [("supplyAPYHistory", Some(m.deposito)), ("borrowAPYHistory", m.emprestimo)];
            for (campo, chave) in pedidos.into_iter().filter_map(|(campo, c)| Some((campo, c?))) {
                let consulta = format!(
                    r#"{{ {campo}(request:{{market:"{POOL}", underlyingToken:"{endereco}", window: LAST_YEAR, chainId: {BASE}}}) {{ date avgRate {{ value }} }} }}"#
                );
                let nome = chave.nome();
                match self.fonte.aave(&consulta) {
                    Ok(d) => {
                        let do_dia = |x: &Value| Some((dia_do_texto(&x["date"])?, fracao(&x["avgRate"]["value"])?));
                        let serie: PorDia = lista(&d[campo]).iter().filter_map(do_dia).collect();
                        if serie.is_empty() {
                            self.erros.push(format!("histórico {nome} vazio"));
                        } else {
                            out.insert(chave, serie);
                        }
                    }
                    Err(e) => {
                        self.erros.push(format!("histórico {nome}: {e}"));
                        self.log.push(format!("  looping: histórico {nome}: {e}"));
                    }
                }
            }
        }
        out
    }

    /// O rendimento do staking do Lido em cada dia.
    pub fn staking(&mut self) -> Option<PorDia> {
        match self.serie_llama(LIDO) {
            Ok(s) => Some(s).filter(|s| !s.is_empty()),
            Err(e) => {
                self.erros.push(format!("staking (DefiLlama): {e}"));
                self.log
                    .push(format!("  looping: staking (DefiLlama): {e}; usando {} ao ano", pct_br(STAKING_PADRAO, 1)));
                None
            }
        }
    }

    /// A taxa de cada dia de um pool, sem as recompensas quando a fonte as separa.
    fn serie_llama(&mut self, pool: &str) -> Resposta<PorDia> {
        let r = self.fonte.llama(&format!("/chart/{pool}"))?;
        let do_dia = |x: &Value| {
            let taxa = numero(&x["apyBase"]).or_else(|| numero(&x["apy"]))?;
            Some((dia_do_texto(&x["timestamp"])?, taxa / 100.0))
        };
        Ok(lista(&r["data"]).iter().filter_map(do_dia).collect())
    }

    // ------------------------------------------------------------------ onde o dólar rende mais
    /// Morpho ou Moonwell, a cada 12 h; na falha, fica o da leitura anterior e o `motivo` diz o porquê.
    pub fn deposito(&mut self, nome: &str, g: &mut Deposito, agora: i64) {
        if g.serie.is_some() && g.taxa.is_some() && agora - g.em < DOLAR_REFAZER {
            return;
        }
        let lido = if nome == "morpho" { self.morpho(g, agora) } else { self.pela_llama(nome, "Moonwell", g, agora) };
        match lido {
            Ok((serie, taxa, info)) => {
                if !serie.is_empty() || g.serie.is_none() {
                    g.serie = Some(serie);
                }
                (g.taxa, g.info, g.motivo) = (Some(taxa), Some(info), None);
            }
            Err(e) => {
                self.erros.push(format!("{nome}: {e}"));
                self.log.push(format!("  looping: {nome}: {e}"));
                g.motivo = cortado(&e);
            }
        }
        g.em = agora;
    }

    /// O maior cofre de USDC da Morpho; se a API falhar, pela DefiLlama. A taxa já é sem a comissão do cofre.
    fn morpho(&mut self, g: &mut Deposito, agora: i64) -> Resposta<(PorDia, f64, Info)> {
        self.cofre_da_morpho(g).or_else(|e| {
            self.erros.push(format!("Morpho: {e}"));
            self.log.push(format!("  looping: Morpho: {e}; tentando a DefiLlama"));
            self.pela_llama("morpho", "Morpho", g, agora)
        })
    }

    fn cofre_da_morpho(&mut self, g: &mut Deposito) -> Resposta<(PorDia, f64, Info)> {
        let ((endereco, nome), tvl) = self.maior_cofre(g)?;
        let caminho = format!("/v0/vaults-v1/{BASE}:{endereco}/apy/history?lookback=one_year");
        let r = self.fonte.morpho(&caminho)?;
        let pontos = lista(&r["data"]);
        if !g.historico_visto {
            let amostra = json!(pontos.get(..1).unwrap_or_default());
            self.log.push(format!("  looping: formato do histórico da Morpho: {}", estrutura(&amostra, 3)));
            g.historico_visto = true;
        }
        let ponto = |x: &Value| {
            let (taxa, t) = (fracao(&x["apy"])?, numero(&x["timestamp"]).filter(|t| *t != 0.0)?);
            Some((if t < 1e12 { t * 1000.0 } else { t }, taxa))
        };
        let pontos: Vec<(f64, f64)> = pontos.iter().filter_map(ponto).collect();
        let ultimo = pontos.iter().copied().reduce(|a, b| if b > a { b } else { a });
        let taxa = ultimo.ok_or_else(|| Erro("Morpho: o cofre veio sem taxa".into()))?.1;
        let serie = pontos.into_iter().map(|(ms, v)| (iso(dia_utc(ms as i64)), v)).collect();
        let info = Info {
            fonte: Some("Morpho".into()),
            nome: Some(nome.into()),
            endereco: Some(endereco.into()),
            tvl: Some(tvl),
            taxa: Some(taxa),
            recompensa: None,
        };
        Ok((serie, taxa, info))
    }

    /// O cofre com mais dinheiro entre os da lista; um que não responde fica de fora.
    fn maior_cofre(&mut self, g: &mut Deposito) -> Resposta<((&'static str, &'static str), f64)> {
        let (mut melhor, mut falha) = (None::<(_, f64)>, Erro(String::new()));
        for cofre in COFRES {
            let r = match self.fonte.morpho(&format!("/v0/vaults-v1/{BASE}:{}/state", cofre.0)) {
                Ok(r) => r,
                Err(e) => {
                    falha = e;
                    continue;
                }
            };
            if !g.formato_visto {
                self.log.push(format!("  looping: formato da Morpho (cofre): {}", estrutura(&r, 3)));
                g.formato_visto = true;
            }
            let d = if r["data"].is_object() { &r["data"] } else { &r };
            let tvl = numero(&d["total_assets"]).unwrap_or(0.0) / 1e6;
            if melhor.is_none_or(|m| tvl > m.1) {
                melhor = Some((cofre, tvl));
            }
        }
        let melhor = melhor.ok_or(falha)?;
        if melhor.1 < TVL_MIN {
            return Err(Erro("Morpho: nenhum cofre de USDC na Base com US$ 1 mi ou mais".into()));
        }
        Ok(melhor)
    }

    /// O depósito de USDC de um projeto na Base, pela DefiLlama.
    fn pela_llama(&mut self, projeto: &str, nome: &str, g: &mut Deposito, agora: i64) -> Resposta<(PorDia, f64, Info)> {
        let pool = self.pool_do_projeto(projeto, g, agora)?;
        let serie = self.serie_llama(&pool.pool)?;
        let taxa = pool.taxa(&serie).ok_or_else(|| Erro(format!("DefiLlama: o pool da {nome} veio sem taxa")))?;
        let info = Info {
            fonte: Some(format!("DefiLlama ({nome})")),
            nome: pool.projeto,
            endereco: None,
            tvl: pool.tvl,
            taxa: Some(taxa),
            recompensa: pool.apy_reward.filter(|v| *v != 0.0).map(|v| v / 100.0),
        };
        Ok((serie, taxa, info))
    }

    fn pool_do_projeto(&mut self, projeto: &str, g: &mut Deposito, agora: i64) -> Resposta<PoolLlama> {
        if let Some(p) = g.llama.as_ref().filter(|p| p.vale(agora)) {
            return Ok(p.clone());
        }
        let r = self.fonte.llama("/pools")?;
        let pools = lista(&r["data"]);
        if !g.llama_visto {
            let amostra = pools.iter().find(|x| x.is_object()).unwrap_or(&Value::Null);
            self.log.push(format!("  looping: formato da DefiLlama /pools: {}", estrutura(amostra, 2)));
            g.llama_visto = true;
        }
        let serve = |x: &&Value| {
            let simbolo = x["symbol"].as_str().unwrap_or("").to_uppercase();
            na_base(x)
                && x["project"].as_str().is_some_and(|p| p.to_lowercase().starts_with(projeto))
                && simbolo.split('-').next().is_some_and(|s| s.contains("USDC"))
                && x.get("exposure").is_none_or(|e| e == "single")
                && numero(&x["tvlUsd"]).is_some_and(|v| v >= TVL_MIN)
        };
        let p = maior_tvl(pools.iter().filter(serve)).and_then(|x| PoolLlama::da_lista(x, agora)).ok_or_else(|| {
            Erro(format!("DefiLlama: nenhum pool de USDC de US$ 1 mi ou mais na Base do projeto {projeto}"))
        })?;
        g.llama = Some(PoolLlama { meta: None, ..p.clone() });
        Ok(p)
    }

    // ------------------------------------------------------------------ a pool de ether × dólar
    /// A pool de WETH/USDC da Base com mais dinheiro (a taxa a cada 12 h); na falha, fica a anterior.
    pub fn pool_eth(&mut self, g: &mut PoolEth, agora: i64) {
        if g.serie.is_some() && agora - g.em < POOL_REFAZER {
            return;
        }
        match self.ler_pool_eth(g.info.as_ref(), agora) {
            Ok((serie, info)) => {
                (g.taxa, g.motivo) = (info.taxa(&serie), None);
                g.info = Some(info);
                if !serie.is_empty() {
                    g.serie = Some(serie);
                }
            }
            Err(e) => {
                self.erros.push(format!("pool de ether (DefiLlama): {e}"));
                let padrao = pct_br(POOL_APR_PADRAO, 1);
                self.log.push(format!("  looping: pool de ether (DefiLlama): {e}; usando {padrao} ao ano"));
                g.motivo = cortado(&e);
            }
        }
        g.serie.get_or_insert_default();
        g.em = agora;
    }

    fn ler_pool_eth(&mut self, antes: Option<&PoolLlama>, agora: i64) -> Resposta<(PorDia, PoolLlama)> {
        let info = match antes.filter(|p| p.vale(agora)) {
            Some(p) => p.clone(),
            None => {
                let r = self.fonte.llama("/pools")?;
                let serve = |x: &&Value| {
                    let simbolo = x["symbol"].as_str().unwrap_or("").to_uppercase().replace("WETH", "ETH");
                    na_base(x)
                        && ["ETH-USDC", "USDC-ETH"].contains(&simbolo.as_str())
                        && numero(&x["tvlUsd"]).is_some_and(|v| v > 0.0)
                        && numero(&x["apyBase"]).is_some()
                };
                let achada = maior_tvl(lista(&r["data"]).iter().filter(serve));
                let p = achada
                    .and_then(|x| PoolLlama::da_lista(x, agora))
                    .ok_or_else(|| Erro("DefiLlama: nenhuma pool de WETH/USDC na Base".into()))?;
                PoolLlama { apy_reward: None, ..p }
            }
        };
        Ok((self.serie_llama(&info.pool)?, info))
    }

    // ------------------------------------------------------------------ as regras do Aave
    /// O limite e o bônus de cada reserva (pela rede) e o e-mode (pelo GraphQL). O que falhar fica com o de antes.
    pub fn params(&mut self, enderecos: &Enderecos, antes: Option<Params>, agora: i64) -> Params {
        let mut p = antes.unwrap_or_default();
        let mut falhou = false;
        for (k, endereco) in enderecos.iter().enumerate() {
            let dados = format!("0x35ea6a75{:0>64}", endereco[2..].to_lowercase());
            match self.fonte.rpc("eth_call", json!([{"to": POOL, "data": dados}, "latest"])) {
                Ok(r) => {
                    if let Some(lida) = reserva(&r) {
                        *p.reservas()[k] = lida;
                        p.fontes.reservas = "getReserveData".into();
                    }
                }
                Err(e) => {
                    falhou = true;
                    let nome = MOEDAS[k].nomes[0];
                    self.erros.push(format!("getReserveData {nome}: {e}"));
                }
            }
        }
        let consulta = format!(
            "{{ markets(request:{{chainIds:[{BASE}]}}) {{ address eModeCategories {{ id label maxLTV {{ value }} liquidationThreshold {{ value }} liquidationPenalty {{ value }} }} }} }}"
        );
        match self.fonte.aave(&consulta) {
            Ok(d) => {
                let m = da_base(&d).unwrap_or(&Value::Null);
                if let Some(e) = lista(&m["eModeCategories"]).iter().find_map(emode_do_ether) {
                    p.emode = e;
                    p.fontes.emode = "GraphQL".into();
                } else {
                    let formato = estrutura(m, 3);
                    self.log.push(format!("  looping: e-mode não achado no GraphQL ({formato}); fica o de antes"));
                }
            }
            Err(e) => {
                falhou = true;
                self.log.push(format!("  looping: e-mode pelo GraphQL: {e}; fica o de antes"));
            }
        }
        p.em = if falhou { 0 } else { agora };
        p
    }

    // ------------------------------------------------------------------ as velas
    /// As velas de uma moeda, da mais velha para a mais nova. Na falha, nenhuma.
    pub fn velas(&mut self, (moeda, nome): (&str, &str), intervalo: &str, ini: i64, fim: i64) -> Vec<Barra> {
        let passo = if intervalo == "1h" { HORA } else { DIA };
        match self.fonte.velas(moeda, intervalo, ini, fim) {
            Ok(velas) => velas
                .iter()
                .filter_map(|v| {
                    let fech = numero(&v["c"]).filter(|x| *x != 0.0)?;
                    let min = numero(&v["l"]).filter(|x| *x != 0.0).unwrap_or(fech);
                    Some(Barra { t: inteiro(&v["t"])? + passo, fech, min })
                })
                .collect(),
            Err(e) => {
                self.erros.push(format!("velas {intervalo} do {nome}: {e}"));
                vec![]
            }
        }
    }
}

/// O dia de um "2026-12-22T00:00:00Z".
fn dia_do_texto(x: &Value) -> Option<String> {
    texto(x).map(|s| s.chars().take(10).collect())
}

fn emode_do_ether(cat: &Value) -> Option<Emode> {
    let nome = cat["label"].as_str()?;
    let rotulo = nome.to_lowercase();
    if !rotulo.contains("eth") || rotulo.contains("stable") {
        return None;
    }
    let padrao = Params::default().emode;
    let lt = fracao(&cat["liquidationThreshold"]["value"]).filter(|v| *v > 0.5 && *v < 1.0)?;
    // a multa vem como 1,01 ou 0,01
    let multa = numero(&cat["liquidationPenalty"]["value"]).filter(|v| *v != 0.0);
    Some(Emode {
        lt,
        bonus: multa.map_or(padrao.bonus, |v| if v > 1.0 { v - 1.0 } else { v }),
        ltv: fracao(&cat["maxLTV"]["value"]).filter(|v| *v != 0.0).unwrap_or(padrao.ltv),
        nome: nome.into(),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_bits_da_reserva() {
        // LTV 81%, limite 84%, bônus 105%
        let palavra = (10500u64 << 32) | (8400 << 16) | 8100;
        let r = reserva(&json!(format!("0x{palavra:064x}{:064x}", 7))).unwrap();
        assert_eq!((r.ltv, r.lt), (Some(0.81), 0.84));
        assert!((r.bonus - 0.05).abs() < 1e-12);
        assert!(reserva(&json!("0x12")).is_none() && reserva(&json!(format!("0x{:064x}", 0))).is_none());
    }

    #[test]
    fn emode() {
        let cat = |nome: &str| json!({"label": nome, "liquidationThreshold": {"value": "0.95"}, "liquidationPenalty": {"value": "1.01"}});
        let e = emode_do_ether(&cat("ETH correlated")).unwrap();
        assert_eq!((e.lt, e.ltv), (0.95, 0.90));
        assert!((e.bonus - 0.01).abs() < 1e-12 && emode_do_ether(&cat("ETH stablecoins")).is_none());
    }
}
