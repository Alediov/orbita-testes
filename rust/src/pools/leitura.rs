//! O que vem do nó da Base (as trocas, os contratos) e do GeckoTerminal.

use super::palavra::{Palavra, razao};
use super::par::{BLOCO_MS, BLOCOS_DIA, Dex, Escolha, Par, Referencia, TOKENS, Troca, da_lista, dez_a};
use super::{Amostra, Conferencia, PEDACO_INI, PoolConferido, PoolNoEstado, Spec};
use crate::fonte::{Erro, Fonte, Relogio, Resposta, estrutura, numero, texto};
use crate::num::{arred, primeiro_maior, repr, soma};
use crate::tempo::{DIA, HORA};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::HashSet;

/// `Swap(address,address,int256,int256,uint160,uint128,int24)`: o mesmo no Uniswap v3 e no Slipstream.
const TOPICO_SWAP: &str = "0xc42079f94a6350d7e6235f29174924f928cc2ac818eb64fed8004e115fbcca67";
// os começos (keccak) das funções dos contratos
const TOKEN0: &str = "0x0dfe1681";
const TOKEN1: &str = "0xd21220a7";
const FEE: &str = "0xddca3f43";
const TICK_SPACING: &str = "0xd0c93a7c";
const DECIMALS: &str = "0x313ce567";
const BALANCE_OF: &str = "0x70a08231";
const GET_POOL_UNI: &str = "0x1698ee82";
const GET_POOL_AERO: &str = "0x28af8d0b";
const GAUGE: &str = "0xa6f19c84";
const STAKED_LIQUIDITY: &str = "0x3ab04b20";
const LIQUIDITY: &str = "0x1a686502";
const UNSTAKED_FEE: &str = "0xb64cc67b";
const REWARD_RATE: &str = "0x7b0a47ee";
const PERIOD_FINISH: &str = "0xebe2b12b";

const FABRICA_UNI: &str = "0x33128a8fC17869897dcE68Ed026d694621f6FDfD";
const FABRICA_AERO: &str = "0x5e7BB104d84c7CB9B682AaC2F3d509f5F406809A";
const UNI_TAXAS: [i64; 3] = [500, 3000, 100];
const AERO_ESPACOS: [i64; 4] = [100, 50, 1, 200];
/// A escolha compara as trocas da última hora de cada candidato.
const AMOSTRA_BLOCOS: i64 = 18_000;

const PEDACO_MIN: i64 = 2_500;
const PEDACO_MAX: i64 = 320_000;
/// O limite do nó num pedido.
const MAX_EVENTOS: f64 = 20_000.0;
/// Não lê os últimos 100 blocos (20 s).
const CONFIRMACOES: i64 = 100;
/// Segundos que precisam sobrar na rodada para buscar mais um pedaço.
const RESERVA: f64 = 90.0;
const PARAMS_REFAZER: i64 = 7 * DIA;
const GECKO_REFAZER: i64 = 12 * HORA;
const MAX_AMOSTRAS: usize = 200;

/// Por que a leitura das trocas parou.
pub enum Parada {
    /// o nó recusou blocos antigos demais
    Antigos(String),
    Falha(Erro),
}

impl From<Erro> for Parada {
    fn from(e: Erro) -> Self {
        Parada::Falha(e)
    }
}

pub struct Leitor<'a> {
    pub fonte: &'a mut dyn Fonte,
    pub relogio: &'a mut dyn Relogio,
    pub log: Vec<String>,
    pub erros: Vec<String>,
}

/// O começo de um texto.
fn cortar(x: impl ToString, n: usize) -> String {
    x.to_string().chars().take(n).collect()
}

/// Um endereço como argumento de uma chamada.
fn argumento(endereco: &str) -> String {
    format!("{:0>64}", endereco.get(2..).unwrap_or("").to_lowercase())
}

fn ou_none(x: Option<impl ToString>) -> String {
    x.map_or("None".into(), |x| x.to_string())
}

/// `[a, b]` dos pools que o nó conhece são candidatos; de onde veio cada um vai no log.
struct Candidato {
    dex: Dex,
    endereco: String,
    origem: String,
}

impl Leitor<'_> {
    pub fn tempo(&mut self) -> bool {
        self.relogio.restante() > RESERVA
    }

    pub fn anotar(&mut self, texto: String) {
        self.log.push(format!("  pools: {texto}"));
    }

    // ------------------------------------------------------------------ o nó da Base
    fn chamar(&mut self, para: &str, dados: &str) -> Resposta<Value> {
        self.fonte.rpc("eth_call", json!([{"to": para, "data": dados}, "latest"]))
    }

    fn ler_numero(&mut self, para: &str, funcao: &str) -> Resposta<Palavra> {
        let r = self.chamar(para, funcao)?;
        let x = r.as_str().unwrap_or("0x");
        let hex = x.get(2..).map(|x| x.get(..64).unwrap_or(x));
        hex.and_then(Palavra::de_hex).ok_or_else(|| Erro(format!("resposta que não é um número: {}", cortar(x, 80))))
    }

    fn ler_pequeno(&mut self, para: &str, funcao: &str) -> Resposta<i64> {
        self.ler_numero(para, funcao).map(Palavra::pequeno)
    }

    fn ler_endereco(&mut self, para: &str, dados: &str) -> Resposta<Option<String>> {
        let r = self.chamar(para, dados)?;
        let x = r.as_str().filter(|x| x.len() >= 42);
        Ok(x.and_then(|x| x.get(x.len() - 40..)).map(|x| format!("0x{x}")))
    }

    /// O último bloco confirmado, se a rede ainda está no ritmo que o código conhece.
    pub fn referencia(&mut self) -> Resposta<Referencia> {
        let campo = |b: &Value, k: &str| {
            let v = b[k].as_str().and_then(|x| Palavra::de_hex(x.get(2..)?));
            v.map(Palavra::pequeno).ok_or_else(|| Erro(format!("um bloco veio sem {k:?}")))
        };
        let b = self.fonte.rpc("eth_getBlockByNumber", json!(["latest", false]))?;
        let (bloco, ms) = (campo(&b, "number")?, campo(&b, "timestamp")? * 1000);
        let ontem = self.fonte.rpc("eth_getBlockByNumber", json!([format!("{:#x}", bloco - BLOCOS_DIA), false]))?;
        let ritmo = (ms - campo(&ontem, "timestamp")? * 1000) as f64 / BLOCOS_DIA as f64;
        let certo = BLOCO_MS as f64;
        if (ritmo - certo).abs() > certo * 0.02 {
            let agora = format!("{ritmo:.0} ms, e não {BLOCO_MS}");
            return Err(Erro(format!("a Base mudou o ritmo dos blocos ({agora}): conferir BLOCO_MS")));
        }
        Ok(Referencia { bloco: bloco - CONFIRMACOES, ms: ms - CONFIRMACOES * BLOCO_MS })
    }

    pub fn preco_do_gas(&mut self) -> Resposta<i64> {
        let r = self.fonte.rpc("eth_gasPrice", json!([]))?;
        let v = r.as_str().and_then(|x| Palavra::de_hex(x.get(2..)?));
        v.map(Palavra::pequeno).ok_or_else(|| Erro(format!("resposta sem número: {r}")))
    }

    fn eventos(&mut self, endereco: &str, de: i64, ate: i64) -> Resposta<Value> {
        let filtro = json!({"address": endereco, "topics": [TOPICO_SWAP], "fromBlock": format!("{de:#x}"),
                            "toBlock": format!("{ate:#x}")});
        self.fonte.rpc("eth_getLogs", json!([filtro]))
    }

    /// Lê as trocas de [`de`, `ate`] em pedaços que se ajustam sozinhos, enquanto houver tempo; `usar` recebe o último
    /// bloco de cada pedaço e as trocas dele.
    pub fn trocas(
        &mut self,
        par: &Par,
        (de, ate): (i64, i64),
        r: Referencia,
        pedaco: &mut super::Pedaco,
        usar: &mut dyn FnMut(i64, &[Troca]),
    ) -> Result<(), Parada> {
        let mut a = de;
        while a <= ate {
            if !self.tempo() {
                return Ok(());
            }
            let n = if pedaco.n > 0 { pedaco.n } else { PEDACO_INI };
            let b = ate.min(a + n - 1);
            let logs = match self.eventos(&par.endereco, a, b) {
                Ok(Value::Array(l)) => l,
                Ok(outra) => {
                    let tipo = estrutura(&outra, 1);
                    return Err(Erro(format!("eth_getLogs sem lista ({tipo})")).into());
                }
                Err(e) => {
                    let m = e.0.to_lowercase();
                    if ["archive", "personal token", "pruned"].iter().any(|x| m.contains(x)) {
                        return Err(Parada::Antigos(e.0));
                    }
                    if n <= PEDACO_MIN {
                        return Err(e.into());
                    }
                    pedaco.n = PEDACO_MIN.max(n / 2);
                    pedaco.teto = Some(n);
                    let porque = cortar(e, 120);
                    self.anotar(format!("pedaço de {n} blocos recusado ({porque}); tentando com {}", pedaco.n));
                    continue;
                }
            };
            let mut trocas: Vec<Troca> = logs.iter().filter_map(|x| par.ler_troca(x, r)).collect();
            trocas.sort_by_key(|x| (x.bloco, x.indice));
            let quantos = logs.len() as f64;
            if quantos < MAX_EVENTOS * 0.3 && n < PEDACO_MAX {
                let teto = pedaco.teto.map_or(PEDACO_MAX, |t| t * 3 / 4); // não volta a pedir tanto
                pedaco.n = n.max(PEDACO_MAX.min(n * 2).min(teto));
            } else if quantos > MAX_EVENTOS * 0.8 {
                pedaco.n = PEDACO_MIN.max(n / 2);
            }
            usar(b, &trocas);
            a = b + 1;
        }
        Ok(())
    }

    // ------------------------------------------------------------------ os contratos
    /// O WETH/USDC de sempre é mesmo ele (uma vez por semana)?
    pub fn conferir_pool(&mut self, st: &mut PoolNoEstado, agora: i64) -> Resposta<()> {
        if st.pool.as_ref().is_some_and(|c| agora - c.em < PARAMS_REFAZER) {
            return Ok(());
        }
        let lidos = self
            .ler_endereco(super::POOL, TOKEN0)
            .and_then(|t| Ok((t.unwrap_or_default(), self.ler_pequeno(super::POOL, FEE)?)));
        match lidos {
            Ok((token0, fee)) => {
                if !token0.eq_ignore_ascii_case(da_lista("WETH").endereco) || fee != 500 {
                    return Err(Erro(format!("o pool não é o esperado (token0 {token0}, taxa {fee}): conferir POOL")));
                }
                st.pool = Some(PoolConferido { em: agora, token0, fee: Some(fee) });
            }
            Err(e) => {
                self.erros.push(format!("conferência do pool: {e}"));
                self.anotar(format!("conferência do pool: {e}"));
            }
        }
        Ok(())
    }

    /// Os decimais de um token, lidos uma vez.
    fn decimais(&mut self, nome: &str, guardados: &mut IndexMap<String, i64>) -> i64 {
        if let Some(d) = guardados.get(nome) {
            return *d;
        }
        let t = da_lista(nome);
        let lido = self.ler_pequeno(t.endereco, DECIMALS).and_then(|d| match d {
            1..=36 => Ok(d),
            _ => Err(Erro(format!("decimals() = {d}"))),
        });
        match lido {
            Err(e) => {
                self.anotar(format!("decimals() de {nome} falhou ({e}); usando {}", t.decimais));
                t.decimais
            }
            Ok(d) => {
                if d != t.decimais {
                    self.anotar(format!("{nome} tem {d} decimais (o código esperava {}); usando {d}", t.decimais));
                }
                guardados.insert(nome.into(), d);
                d
            }
        }
    }

    /// Os pools que podem ser o de `spec`: os que as fábricas conhecem e os de páginas públicas, sem repetir.
    fn candidatos(&mut self, spec: &Spec) -> Vec<Candidato> {
        let (mut vistos, mut out) = (HashSet::new(), vec![]);
        let mut por = |dex, endereco: Option<String>, origem: String| {
            let Some(endereco) = endereco else { return };
            let zero = endereco[2..].bytes().all(|b| b == b'0');
            if !zero && vistos.insert(endereco.to_lowercase()) {
                out.push(Candidato { dex, endereco, origem });
            }
        };
        for (base, cot) in spec.pares {
            let par = format!("{}{}", argumento(da_lista(base).endereco), argumento(da_lista(cot).endereco));
            if spec.dexes.contains(&Dex::Uni) {
                for taxa in UNI_TAXAS {
                    match self.ler_endereco(FABRICA_UNI, &format!("{GET_POOL_UNI}{par}{taxa:064x}")) {
                        Ok(e) => por(Dex::Uni, e, format!("fábrica {taxa}")),
                        Err(e) => {
                            self.anotar(format!("fábrica do Uniswap ({base}/{cot} {taxa}): {}", cortar(e, 100)));
                        }
                    }
                }
            }
            if spec.dexes.contains(&Dex::Aero) {
                for espaco in AERO_ESPACOS {
                    match self.ler_endereco(FABRICA_AERO, &format!("{GET_POOL_AERO}{par}{espaco:064x}")) {
                        Ok(e) => por(Dex::Aero, e, format!("fábrica do Slipstream, espaço {espaco}")),
                        Err(e) => {
                            self.anotar(format!("fábrica do Slipstream ({base}/{cot} {espaco}): {}", cortar(e, 100)));
                            break;
                        }
                    }
                }
            }
        }
        for (dex, endereco) in spec.conhecidos {
            por(*dex, Some((*endereco).into()), "conhecido".into());
        }
        out
    }

    /// Lê um candidato e as trocas da última hora dele; None se não for o par certo.
    fn examinar(
        &mut self,
        c: &Candidato,
        spec: &Spec,
        decimais: &mut IndexMap<String, i64>,
        r: Referencia,
    ) -> Resposta<Option<Escolha>> {
        let end = &c.endereco;
        let (Some(token0), Some(token1)) = (self.ler_endereco(end, TOKEN0)?, self.ler_endereco(end, TOKEN1)?) else {
            return Ok(None);
        };
        let nome = |e: &str| TOKENS.iter().find(|t| t.endereco.eq_ignore_ascii_case(e)).map(|t| t.nome);
        let (sim0, sim1) = (nome(&token0), nome(&token1));
        let par = spec.pares.iter().find(|(b, c)| {
            (sim0, sim1) == (Some(b), Some(c)) || (sim0, sim1) == (Some(c), Some(b)) // em qualquer ordem
        });
        let (Some((base, cotacao)), Some(sim0), Some(sim1)) = (par, sim0, sim1) else {
            self.anotar(format!("{end} não é {} (token0 {token0}, token1 {token1})", spec.nome));
            return Ok(None);
        };
        let fee = self.ler_pequeno(end, FEE)?;
        let espaco = self.ler_pequeno(end, TICK_SPACING).unwrap_or(match fee {
            100 => 1,
            3000 => 60,
            10_000 => 200,
            _ => 10,
        });
        let (dec0, dec1) = (self.decimais(sim0, decimais), self.decimais(sim1, decimais));
        let (mut gauge, mut unstaked_fee) = (None, None);
        if c.dex == Dex::Aero {
            let existe = |g: &String| g[2..].bytes().any(|b| b != b'0');
            gauge = self.ler_endereco(end, GAUGE).ok().flatten().filter(existe);
            unstaked_fee = self.ler_pequeno(end, UNSTAKED_FEE).ok();
        }
        let mut e = Escolha {
            endereco: end.clone(),
            dex: c.dex,
            token0,
            token1,
            sim0: sim0.into(),
            sim1: sim1.into(),
            base: (*base).into(),
            cotacao: (*cotacao).into(),
            dec0,
            dec1,
            fee,
            espaco,
            medida: spec.medida,
            gauge,
            unstaked_fee,
            trocas_hora: 0,
            volume_hora: 0.0,
            origem: Some(c.origem.clone()),
            em: 0,
            candidatos: vec![],
        };
        let logs = self.eventos(end, r.bloco - AMOSTRA_BLOCOS, r.bloco)?;
        let par = Par::novo(&e);
        let volumes: Vec<f64> =
            crate::fonte::lista(&logs).iter().filter_map(|x| Some(par.ler_troca(x, r)?.volume)).collect();
        e.trocas_hora = volumes.len() as i64;
        e.volume_hora = arred(soma(volumes), 6);
        Ok(Some(e))
    }

    /// Escolhe o pool de `spec`, uma vez para sempre: entre os que são o par certo, o de maior volume na última hora (no
    /// Aerodrome, só os que têm gauge, se houver algum).
    pub fn escolher(
        &mut self,
        spec: &Spec,
        decimais: &mut IndexMap<String, i64>,
        r: Referencia,
        agora: i64,
    ) -> Resposta<Escolha> {
        let mut vistos = vec![];
        for c in self.candidatos(spec) {
            match self.examinar(&c, spec, decimais, r) {
                Ok(e) => vistos.extend(e),
                Err(e) => {
                    self.anotar(format!("candidato {} ({}) não respondeu: {}", c.endereco, c.origem, cortar(e, 100)))
                }
            }
        }
        let com_trocas = || vistos.iter().filter(|e| e.volume_hora > 0.0);
        let so_com_gauge = spec.gauge && com_trocas().any(|e| e.gauge.is_some());
        let melhor =
            primeiro_maior(com_trocas().filter(|e| !so_com_gauge || e.gauge.is_some()), |e| e.volume_hora).cloned();
        let Some(mut m) = melhor else {
            let n = vistos.len();
            return Err(Erro(format!("{}: nenhum candidato com trocas na última hora ({n} conferidos)", spec.nome)));
        };
        m.em = agora;
        let resumo = |e: &Escolha| {
            json!({"endereco": e.endereco, "dex": e.dex, "fee": e.fee, "espaco": e.espaco,
                "par": format!("{}/{}", e.base, e.cotacao), "trocasHora": e.trocas_hora, "volumeHora": e.volume_hora,
                "gauge": e.gauge})
        };
        m.candidatos = vistos.iter().map(resumo).collect();
        let lista: Vec<String> = vistos
            .iter()
            .map(|e| format!("('{}', '{}', {}, {})", cortar(&e.endereco, 10), e.dex.nome(), e.fee, e.trocas_hora))
            .collect();
        self.anotar(format!(
            "{}: escolhido {} ({}, {}/{}, taxa {}, espaço {}, token0 {}, decimais {}/{}, {} trocas na última hora, gauge {}, unstakedFee {}); candidatos: [{}]",
            spec.id,
            m.endereco,
            m.dex.nome(),
            m.base,
            m.cotacao,
            m.fee,
            m.espaco,
            m.sim0,
            m.dec0,
            m.dec1,
            m.trocas_hora,
            ou_none(m.gauge.as_ref()),
            ou_none(m.unstaked_fee),
            lista.join(", ")
        ));
        Ok(m)
    }

    /// Uma vez por semana: o pool ainda tem os mesmos tokens? A taxa pode ter mudado.
    pub fn reconferir(&mut self, conferido: &mut Option<i64>, e: &mut Escolha, agora: i64) -> Resposta<()> {
        if agora - conferido.unwrap_or(e.em) < PARAMS_REFAZER {
            return Ok(());
        }
        let t0 = self.ler_endereco(&e.endereco, TOKEN0)?;
        if !t0.as_ref().is_some_and(|t| t.eq_ignore_ascii_case(&e.token0)) {
            return Err(Erro(format!("o pool {} não é o esperado (token0 {})", e.endereco, ou_none(t0))));
        }
        let fee = self.ler_pequeno(&e.endereco, FEE)?;
        if fee != 0 && fee != e.fee {
            self.anotar(format!("a taxa do {} mudou de {} para {fee}", e.endereco, e.fee));
            e.fee = fee;
        }
        *conferido = Some(agora);
        Ok(())
    }

    /// Uma amostra do gauge do Aerodrome: quanto AERO paga, a parte da liquidez em stake e o preço do AERO.
    pub fn ler_gauge(&mut self, st: &mut PoolNoEstado, agora: i64) {
        let Some(e) = &mut st.escolha else { return };
        let Some(g) = e.gauge.clone() else { return };
        let mut ler = || -> Resposta<(f64, i64, u128, u128)> {
            let por_segundo = self.ler_numero(&g, REWARD_RATE)?.em_f64() / 1e18;
            let fim = self.ler_pequeno(&g, PERIOD_FINISH)?;
            let acabou = fim != 0 && fim * 1000 < agora;
            let em_stake = self.ler_numero(&e.endereco, STAKED_LIQUIDITY)?.u128();
            let liq = self.ler_numero(&e.endereco, LIQUIDITY)?.u128();
            Ok((if acabou { 0.0 } else { por_segundo }, fim, em_stake, liq))
        };
        let (rate, fim, em_stake, liq) = match ler() {
            Ok(x) => x,
            Err(erro) => {
                self.erros.push(format!("gauge de {}: {erro}", cortar(&e.endereco, 10)));
                return self.anotar(format!("gauge: {erro}"));
            }
        };
        if let Ok(v) = self.ler_pequeno(&e.endereco, UNSTAKED_FEE) {
            e.unstaked_fee = Some(v);
        }
        if let Ok(v @ 1..) = self.ler_pequeno(&e.endereco, FEE) {
            e.fee = v;
        }
        if !std::mem::replace(&mut st.gauge_visto, true) {
            self.anotar(format!(
                "gauge {g}: rewardRate {} AERO/s, periodFinish {fim}, stakedLiquidity {em_stake}, liquidity {liq}, unstakedFee {}, fee {}",
                repr(rate),
                ou_none(e.unstaked_fee),
                e.fee
            ));
        }
        let ultimo = st.amostras.iter().rev().find_map(|a| a.preco.filter(|p| *p != 0.0));
        let preco = self.preco_do_aero(&mut st.aero_visto).or(ultimo);
        st.amostras.push(Amostra { em: agora, rate, frac: (liq != 0).then(|| razao(em_stake, liq)), fim, preco });
        let sobra = st.amostras.len().saturating_sub(MAX_AMOSTRAS);
        st.amostras.drain(..sobra);
    }

    fn preco_do_aero(&mut self, visto: &mut bool) -> Option<f64> {
        let aero = da_lista("AERO").endereco.to_lowercase();
        match self.fonte.gecko(&format!("/networks/base/tokens/{aero}")) {
            Ok(r) => {
                let a = &r["data"]["attributes"];
                if !std::mem::replace(visto, true) {
                    let formato = campos(a);
                    self.anotar(format!("formato do preço do AERO no GeckoTerminal: {formato}"));
                }
                numero(&a["price_usd"])
            }
            Err(e) => {
                self.erros.push(format!("preço do AERO: {e}"));
                None
            }
        }
    }

    /// Quanto o pool guarda de cada token.
    pub fn saldos(&mut self, par: &Par, st: &mut PoolNoEstado) {
        let dados = format!("{BALANCE_OF}{}", argumento(&par.endereco));
        let mut ler = |token: &str, dec: i64| Ok(razao(self.ler_numero(token, &dados)?.u128(), dez_a(dec)));
        let lidos: Resposta<_> = ler(&par.token0, par.dec0).and_then(|a| Ok((a, ler(&par.token1, par.dec1)?)));
        match lidos {
            Ok(x) => st.saldos = Some(x),
            Err(e) => self.erros.push(format!("saldos de {}: {e}", cortar(&par.endereco, 10))),
        }
    }

    /// O volume de 24 h do WETH/USDC no GeckoTerminal, para comparar com o nosso (a cada 12 h).
    pub fn conferencia(&mut self, st: &mut PoolNoEstado, agora: i64) {
        if st.gecko.as_ref().is_some_and(|g| agora - g.em < GECKO_REFAZER) {
            return;
        }
        let visto = st.gecko.as_ref().is_some_and(|g| g.formato_visto);
        match self.fonte.gecko(&format!("/networks/base/pools/{}", super::POOL.to_lowercase())) {
            Ok(r) => {
                let a = &r["data"]["attributes"];
                if !visto {
                    let formato = campos(a);
                    self.anotar(format!("formato do GeckoTerminal: {formato}"));
                }
                let (volume24h, tvl) = (numero(&a["volume_usd"]["h24"]), numero(&a["reserve_in_usd"]));
                st.gecko = Some(Conferencia { em: agora, volume24h, tvl, formato_visto: true });
            }
            Err(e) => self.erros.push(format!("GeckoTerminal: {e}")),
        }
    }
}

/// As chaves dos atributos; sem eles, um objeto vazio.
fn campos(a: &Value) -> String {
    if a.is_object() { estrutura(a, 2) } else { "{}".into() }
}

/// O endereço de um token do GeckoTerminal ("base_0x…").
pub fn endereco_do_id(id: &Value) -> Option<&str> {
    texto(id)?.rsplit('_').next().filter(|x| x.starts_with("0x"))
}
