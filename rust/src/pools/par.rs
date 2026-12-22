//! A matemática da liquidez concentrada (Uniswap v3) e os números de um pool. Por dentro tudo é em token1; √P é sempre
//! a raiz do preço do token0 em token1.

use super::palavra::{Palavra, razao};
use crate::num::pot;
use crate::tempo::{DIA, dia_num};
use crate::texto::{moeda_casas, num_br};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TICK_MIN: f64 = -887_270.0;
pub const TICK_MAX: f64 = 887_270.0;
/// Desde 05/11/2026 (antes, 2 s): cada rodada confere.
pub const BLOCO_MS: i64 = 200;
pub const BLOCOS_DIA: i64 = DIA / BLOCO_MS;
/// A nossa troca ao reposicionar, num pool de dezenas de milhões.
pub const DESLIZE: f64 = 0.0001;
/// A taxa de dados da L1 nas 3 transações (estimativa fixa, em US$).
const L1_US: f64 = 0.01;
/// Tirar a liquidez, trocar e pôr de novo (3 transações).
pub const GAS_UNIDADES: f64 = 700_000.0;
/// A parte da taxa que vai para o gauge, em milionésimos, se o pool não disser.
const UNSTAKED_PADRAO: i64 = 100_000;
const ETH_PADRAO: f64 = 3000.0;

pub struct Token {
    pub nome: &'static str,
    pub endereco: &'static str,
    pub decimais: i64,
    /// como os textos o chamam
    pub por_extenso: &'static str,
}

const fn token(nome: &'static str, endereco: &'static str, decimais: i64, por_extenso: &'static str) -> Token {
    Token { nome, endereco, decimais, por_extenso }
}

pub const TOKENS: [Token; 7] = [
    token("WETH", "0x4200000000000000000000000000000000000006", 18, "ether"),
    token("USDC", "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913", 6, "dólar"),
    token("cbBTC", "0xcbB7C0000aB88B473b1f5aFd9ef808440eed33Bf", 8, "bitcoin"),
    token("USDT", "0xfde4C96c8593536E31F229EA8f37b2ADa2699bb2", 6, "tether"),
    token("EURC", "0x60a3E35Cc302bFA44Cb288Bc5a4F316Fdb1adb42", 6, "euro digital"),
    token("BRZ", "0xE9185Ee218cae427aF7B9764A011bb89FeA761B4", 18, "real digital"),
    token("AERO", "0x940181a94A35A4569E4529A3CDfB74e38FD98631", 18, "AERO"),
];

/// Um dos `TOKENS`.
pub fn da_lista(nome: &str) -> &'static Token {
    TOKENS.iter().find(|t| t.nome == nome).unwrap_or(&TOKENS[0])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dex {
    Uni,
    Aero,
}

impl Dex {
    pub fn nome(self) -> &'static str {
        if self == Dex::Aero { "aero" } else { "uni" }
    }
}

/// Em que a conta é medida: dólar, ou bitcoin (convertido pelo preço do dia em que ela começou).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Medida {
    Usd,
    Btc,
}

/// Uma faixa de preço, em √P.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Faixa {
    pub a: f64,
    pub b: f64,
}

impl Faixa {
    pub fn tem(&self, s: f64) -> bool {
        self.a <= s && s <= self.b
    }

    /// (token0, token1) de uma posição de liquidez `l` com o preço em `s`.
    pub fn quantias(&self, l: f64, s: f64) -> (f64, f64) {
        if s <= self.a {
            (l * (1.0 / self.a - 1.0 / self.b), 0.0)
        } else if s >= self.b {
            (0.0, l * (self.b - self.a))
        } else {
            (l * (1.0 / s - 1.0 / self.b), l * (s - self.a))
        }
    }

    /// A taxa (token0, token1) que a liquidez `l` ganha quando uma troca leva o preço de `s0` a `s1`.
    pub fn taxa_no_trecho(&self, l: f64, s0: f64, s1: f64, taxa: f64) -> (f64, f64) {
        let (lo, hi) = if s0 < s1 { (s0, s1) } else { (s1, s0) };
        let (a, b) = (lo.max(self.a), hi.min(self.b));
        if a >= b || l <= 0.0 {
            return (0.0, 0.0);
        }
        let k = taxa / (1.0 - taxa);
        if s1 < s0 { (l * (1.0 / a - 1.0 / b) * k, 0.0) } else { (0.0, l * (b - a) * k) }
    }
}

/// O fechamento de cada dia do bitcoin.
#[derive(Clone, Debug, Default)]
pub struct Bitcoin(Vec<(i64, f64)>);

impl Bitcoin {
    pub fn novo(serie: &crate::conta::Cdi) -> Self {
        Bitcoin(serie.iter().map(|(d, v)| (crate::tempo::ordinal(d), *v)).collect())
    }

    /// O do dia, ou o último antes dele (ou o primeiro).
    pub fn em(&self, t: i64) -> f64 {
        let i = self.0.partition_point(|x| x.0 <= dia_num(t));
        self.0.get(i.saturating_sub(1)).map_or(1.0, |x| x.1)
    }

    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }
}

/// O pool escolhido para um par, como fica no estado.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Escolha {
    pub endereco: String,
    pub dex: Dex,
    pub token0: String,
    pub token1: String,
    pub sim0: String,
    pub sim1: String,
    pub base: String,
    pub cotacao: String,
    pub dec0: i64,
    pub dec1: i64,
    pub fee: i64,
    pub espaco: i64,
    pub medida: Medida,
    #[serde(default)]
    pub gauge: Option<String>,
    #[serde(default)]
    pub unstaked_fee: Option<i64>,
    #[serde(default)]
    pub trocas_hora: i64,
    #[serde(default)]
    pub volume_hora: f64,
    #[serde(default)]
    pub origem: Option<String>,
    #[serde(default)]
    pub em: i64,
    #[serde(default)]
    pub candidatos: Vec<Value>,
}

/// Uma troca no pool.
#[derive(Clone, Copy, Debug)]
pub struct Troca {
    pub t: i64,
    pub bloco: i64,
    pub indice: i64,
    /// √P depois da troca
    pub s: f64,
    /// a liquidez ativa, crua
    pub liq: f64,
    /// na cotação
    pub volume: f64,
}

/// Um bloco e a hora dele: a Base faz um a cada 0,2 s, exatos.
#[derive(Clone, Copy, Debug)]
pub struct Referencia {
    pub bloco: i64,
    pub ms: i64,
}

impl Referencia {
    pub fn hora_de(&self, bloco: i64) -> i64 {
        self.ms + (bloco - self.bloco) * BLOCO_MS
    }
}

/// Os números de um pool escolhido e como converter para a unidade da conta.
#[derive(Clone, Debug)]
pub struct Par {
    /// o WETH/USDC de sempre
    pub legado: bool,
    pub endereco: String,
    pub dex: Dex,
    pub token0: String,
    pub token1: String,
    pub base: String,
    pub cot: String,
    pub dec0: i64,
    pub dec1: i64,
    escala: f64,
    /// liquidez crua = L × isto
    pub escala_l: f64,
    pub fee: i64,
    pub espaco: i64,
    pub unstaked: i64,
    pub gauge: Option<String>,
    pub medida: Medida,
    /// a cotação é o token0: o preço da base é 1/P
    pub cot0: bool,
    pub btc: Bitcoin,
    pub eth_usd: Option<f64>,
}

impl Par {
    pub fn novo(e: &Escolha) -> Self {
        let metade = |d: i64| pot(10.0, d as f64 / 2.0);
        let mut par = Par {
            legado: false,
            endereco: e.endereco.clone(),
            dex: e.dex,
            token0: e.token0.clone(),
            token1: e.token1.clone(),
            base: e.base.clone(),
            cot: e.cotacao.clone(),
            dec0: e.dec0,
            dec1: e.dec1,
            escala: metade(e.dec0 - e.dec1),
            escala_l: metade(e.dec0 + e.dec1),
            fee: e.fee,
            espaco: e.espaco,
            unstaked: 0,
            gauge: e.gauge.clone(),
            medida: e.medida,
            cot0: e.cotacao == e.sim0,
            btc: Bitcoin::default(),
            eth_usd: None,
        };
        par.com_unstaked(e.unstaked_fee);
        par
    }

    /// Só o Slipstream tem essa parte.
    pub fn com_unstaked(&mut self, lida: Option<i64>) {
        if self.dex == Dex::Aero {
            self.unstaked = lida.unwrap_or(if self.gauge.is_some() { UNSTAKED_PADRAO } else { 0 });
        }
    }

    /// Uniswap v3 WETH/USDC 0,05%.
    pub fn de_sempre() -> Self {
        let (weth, usdc) = (da_lista("WETH"), da_lista("USDC"));
        let e = Escolha {
            endereco: super::POOL.into(),
            dex: Dex::Uni,
            token0: weth.endereco.into(),
            token1: usdc.endereco.into(),
            sim0: weth.nome.into(),
            sim1: usdc.nome.into(),
            base: weth.nome.into(),
            cotacao: usdc.nome.into(),
            dec0: weth.decimais,
            dec1: usdc.decimais,
            fee: 500,
            espaco: 10,
            medida: Medida::Usd,
            gauge: None,
            unstaked_fee: None,
            trocas_hora: 0,
            volume_hora: 0.0,
            origem: None,
            em: 0,
            candidatos: vec![],
        };
        Par { legado: true, ..Par::novo(&e) }
    }

    pub fn taxa(&self) -> f64 {
        self.fee as f64 / 1e6
    }

    /// Taxa e deslize da nossa troca ao pôr e reposicionar.
    pub fn custo(&self) -> f64 {
        self.taxa() + DESLIZE
    }

    /// A fração da taxa de quem não está no gauge que vai para ele.
    pub fn parte_gauge(&self) -> f64 {
        self.unstaked as f64 / 1e6
    }

    fn s_do_tick(&self, tick: f64) -> f64 {
        (tick * 1.0001_f64.ln() / 2.0).exp() * self.escala
    }

    fn tick_do_s(&self, s: f64) -> f64 {
        pot(s / self.escala, 2.0).ln() / 1.0001_f64.ln()
    }

    pub fn cheia(&self) -> Faixa {
        Faixa { a: self.s_do_tick(TICK_MIN), b: self.s_do_tick(TICK_MAX) }
    }

    /// `largura` para cada lado do preço, arredondada para fora nos ticks do pool.
    pub fn faixa(&self, s: f64, largura: f64) -> Faixa {
        let (p, e) = (s * s, self.espaco as f64);
        let ta = (self.tick_do_s((p * (1.0 - largura)).sqrt()) / e).floor() * e;
        let mut tb = (self.tick_do_s((p * (1.0 + largura)).sqrt()) / e).ceil() * e;
        if tb <= ta {
            tb = ta + e;
        }
        Faixa { a: self.s_do_tick(ta.max(TICK_MIN)), b: self.s_do_tick(tb.min(TICK_MAX)) }
    }

    pub fn largura_min(&self) -> f64 {
        pot(1.0001, self.espaco as f64) - 1.0
    }

    // ------------------------------------------------------------------ preços e unidades
    /// O preço da base na cotação.
    pub fn preco_base(&self, s: f64) -> f64 {
        let p = s * s;
        if self.cot0 { 1.0 / p } else { p }
    }

    pub fn em_btc(&self) -> bool {
        self.cot == "cbBTC"
    }

    pub fn usd_cot(&self, t: i64) -> f64 {
        if self.em_btc() { self.btc.em(t) } else { 1.0 }
    }

    /// US$ de 1 token1.
    pub fn usd_t1(&self, s: f64, t: i64) -> f64 {
        (if self.cot0 { 1.0 / (s * s) } else { 1.0 }) * self.usd_cot(t)
    }

    /// Unidades da conta por token1; `pref` é o preço do bitcoin quando ela começou.
    pub fn u1(&self, s: f64, pref: Option<f64>) -> f64 {
        let f = if self.cot0 { 1.0 / (s * s) } else { 1.0 };
        if self.medida == Medida::Btc { f * crate::num::ou(pref, 1.0) } else { f }
    }

    /// US$ por ether.
    fn eth(&self, s: f64, t: i64) -> f64 {
        if self.legado {
            s * s
        } else if self.base == "WETH" {
            self.preco_base(s) * self.usd_cot(t)
        } else {
            crate::num::ou(self.eth_usd, ETH_PADRAO)
        }
    }

    /// O gás de uma operação, em US$.
    pub fn gas_usd(&self, gas_wei: f64, s: f64, t: i64, unidades: f64) -> f64 {
        gas_wei * unidades / 1e18 * self.eth(s, t) + L1_US
    }

    /// O mesmo em token1.
    pub fn gas_t1(&self, gas_wei: f64, s: f64, t: i64, unidades: f64, fracao: f64) -> f64 {
        self.gas_usd(gas_wei, s, t, unidades) * fracao / self.usd_t1(s, t).max(1e-18)
    }

    /// Um preço da base na cotação, como os textos o escrevem.
    pub fn texto(&self, p: f64) -> String {
        if self.em_btc() {
            return format!("{} BTC", num_br(p, 5));
        }
        moeda_casas(
            p,
            if p >= 100.0 {
                0
            } else if p >= 0.5 {
                2
            } else {
                4
            },
        )
    }

    pub fn texto_preco(&self, s: f64) -> String {
        self.texto(self.preco_base(s))
    }

    pub fn nome_base(&self) -> &'static str {
        da_lista(&self.base).por_extenso
    }

    pub fn nome_cot(&self) -> &'static str {
        da_lista(&self.cot).por_extenso
    }

    /// Um evento `Swap`; None se não for um.
    pub fn ler_troca(&self, log: &Value, r: Referencia) -> Option<Troca> {
        let dados = log["data"].as_str()?.get(2..)?;
        let campo = |i: usize| Palavra::de_hex(dados.get(i * 64..(i + 1) * 64)?);
        let (quantia0, quantia1, raiz, liq, _) = (campo(0)?, campo(1)?, campo(2)?, campo(3)?, campo(4)?);
        let bloco = Palavra::de_hex(log["blockNumber"].as_str()?.get(2..)?)?.pequeno();
        let indice = match log.get("logIndex").and_then(Value::as_str) {
            Some(x) => Palavra::de_hex(x.get(2..)?)?.pequeno(),
            None => 0,
        };
        let s = raiz.em_f64() / pot(2.0, 96.0) * self.escala;
        if s <= 0.0 {
            return None;
        }
        let (quantia, dec) = if self.cot0 { (quantia0, self.dec0) } else { (quantia1, self.dec1) };
        let volume = razao(quantia.modulo(), dez_a(dec));
        Some(Troca { t: r.hora_de(bloco), bloco, indice, s, liq: liq.em_f64(), volume })
    }
}

pub fn dez_a(decimais: i64) -> u128 {
    10u128.pow(decimais.clamp(0, 36) as u32)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn quantias_e_taxa() {
        let f = Faixa { a: 45.0, b: 55.0 };
        let (x, y) = f.quantias(10.0, 50.0);
        assert!(perto(x, 10.0 * (1.0 / 50.0 - 1.0 / 55.0)) && perto(y, 50.0));
        assert_eq!((f.quantias(10.0, 40.0).1, f.quantias(10.0, 60.0).0), (0.0, 0.0));
        // só o pedaço dentro da faixa paga, na moeda que entrou
        let (t0, t1) = f.taxa_no_trecho(10.0, 40.0, 50.0, 0.0005);
        assert!(t0 == 0.0 && perto(t1, 10.0 * 5.0 * 0.0005 / 0.9995));
        assert!(f.taxa_no_trecho(10.0, 50.0, 48.0, 0.0005).0 > 0.0);
        assert_eq!(f.taxa_no_trecho(10.0, 60.0, 70.0, 0.0005), (0.0, 0.0));
    }

    #[test]
    fn faixa_nos_ticks() {
        let par = Par::de_sempre();
        let f = par.faixa(50.0, 0.03);
        assert!(f.a * f.a <= 2425.0 && f.b * f.b >= 2575.0 && f.a * f.a > 2420.0 && f.b * f.b < 2580.0);
        assert!(par.cheia().a < 1e-9);
    }

    #[test]
    fn le_a_troca() {
        // 1 WETH vendido por 2.500 USDC, preço 2.500: √P cru = 50 / 10^6
        let raiz = (50.0 / 1e6 * 2f64.powi(96)) as u128;
        let palavra = |v: u128| format!("{v:064x}");
        let menos_usdc = format!("{}{:032x}", "f".repeat(32), (-2_500_000_000i128) as u128);
        let dados = format!("0x{}{menos_usdc}{}{}{}", palavra(10u128.pow(18)), palavra(raiz), palavra(7), palavra(1));
        let log = json!({"data": dados, "blockNumber": "0x64", "logIndex": "0x3"});
        let t = Par::de_sempre().ler_troca(&log, Referencia { bloco: 90, ms: 1000 }).unwrap();
        assert_eq!((t.t, t.bloco, t.indice, t.volume, t.liq), (3_000, 100, 3, 2500.0, 7.0));
        assert!(perto(t.s, 50.0));
        assert!(Par::de_sempre().ler_troca(&json!({"data": "0x12"}), Referencia { bloco: 90, ms: 0 }).is_none());
    }
}
