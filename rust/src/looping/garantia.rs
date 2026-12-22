//! Bitcoin de garantia no Aave e o dólar emprestado numa pool de ether × dólar de faixa cheia (a ideia e as suposições
//! estão explicadas em tools/papel/garantia.py).

use super::conta::{Barra, FECHAMENTO_PARCIAL, HF_TODA};
use super::taxas::{Chave, Taxas, cresce};
use super::{DESLIZE, GAS_US, Params, TAXA_TROCA};
use crate::conta::{CAPITAL, Curva, Eventos};
use crate::num::{arred, arred_int, maior, menor};
use crate::texto::{moeda_br, moeda_casas, num_br};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A taxa da pool se a DefiLlama não responder (conservadora).
pub const POOL_APR_PADRAO: f64 = 0.10;
const LIQUIDACOES_SEGUIDAS: usize = 20;

#[derive(Clone, Copy, Debug)]
pub struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    /// false: só o bitcoin parado (a régua)
    pub na_pool: bool,
    /// a parte da garantia que pega emprestada
    pub ltv: f64,
    /// a dívida passou desta parte da garantia: tira da pool e paga
    pub defesa: Option<f64>,
    pub grupo: &'static str,
    pub risco: &'static str,
    pub frase: &'static str,
}

/// De onde veio e para onde foi o dinheiro (US$).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Contas {
    dep: f64,
    juro: f64,
    pool: f64,
    il: f64,
    troca: f64,
    desl: f64,
    gas: f64,
    liq: f64,
    defesas: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoEstado {
    pub curva: Curva,
    /// o bitcoin de garantia
    a: f64,
    /// a dívida em dólar
    b: f64,
    /// a liquidez da pool (vale 2·L·√preço do ether)
    #[serde(rename = "L")]
    l: f64,
    montada: bool,
    pub t: i64,
    pb: Option<f64>,
    pe: Option<f64>,
    acc: Contas,
}

pub struct Conta {
    v: Versao,
    lt: f64,
    bonus: f64,
    pub e: NoEstado,
    /// None: não conta o que faz (o teste no passado)
    eventos: Option<Eventos>,
}

impl Conta {
    pub fn nova(v: Versao, params: &Params, inicio: i64) -> Self {
        let e = NoEstado {
            curva: Curva::nova(inicio),
            a: 0.0,
            b: 0.0,
            l: 0.0,
            montada: false,
            t: inicio,
            pb: None,
            pe: None,
            acc: Contas::default(),
        };
        Self::do_estado(v, params, e)
    }

    pub fn do_estado(v: Versao, params: &Params, e: NoEstado) -> Self {
        Conta { v, lt: params.cbbtc.lt, bonus: params.cbbtc.bonus, e, eventos: None }
    }

    pub fn contando(self) -> Self {
        Conta { eventos: Some(Eventos::default()), ..self }
    }

    pub fn fechar(self) -> (NoEstado, Eventos) {
        (self.e, self.eventos.unwrap_or_default())
    }

    fn contar(&mut self, tipo: &str, texto: impl FnOnce(&Self) -> String) {
        if self.eventos.is_some() {
            let texto = texto(self);
            self.eventos.get_or_insert_default().add(self.e.t, tipo, texto, Some(self.v.id));
        }
    }

    fn na_pool(&self, pe: f64) -> f64 {
        if self.e.l > 0.0 { 2.0 * self.e.l * pe.sqrt() } else { 0.0 }
    }

    fn valor(&self, pb: f64, pe: f64) -> f64 {
        self.e.a * pb + self.na_pool(pe) - self.e.b
    }

    fn deve(&self) -> bool {
        self.e.b > 1e-9
    }

    fn saude(&self, pb: f64) -> Option<f64> {
        self.deve().then(|| self.e.a * pb * self.lt / self.e.b)
    }

    fn preco_liquidacao(&self) -> Option<f64> {
        (self.deve() && self.e.a > 0.0).then(|| self.e.b / (self.e.a * self.lt))
    }

    fn cobrar(&mut self, troca: f64) -> f64 {
        let (tr, de) = (troca * TAXA_TROCA, troca * DESLIZE);
        self.e.acc.troca += tr;
        self.e.acc.desl += de;
        self.e.acc.gas += GAS_US;
        tr + de + GAS_US
    }

    fn montar(&mut self, pb: f64, pe: f64) {
        let capital = if self.e.curva.ultimo > 0.0 { self.e.curva.ultimo } else { CAPITAL };
        let mut custo = self.cobrar(capital);
        self.e.a = (capital - custo) / pb;
        if self.v.na_pool {
            self.e.b = self.v.ltv * self.e.a * pb;
            let da_pool = self.cobrar(self.e.b / 2.0); // metade do dólar vira ether para a pool
            self.e.l = (self.e.b - da_pool) / (2.0 * pe.sqrt());
            custo += da_pool;
        }
        self.contar("abriu", |c| {
            let (garantia, custo) = (moeda_br(c.e.a * pb), moeda_br(custo));
            if !c.v.na_pool {
                return format!(
                    "Comprou {garantia} em bitcoin e deixou de garantia no Aave, sem empréstimo (custou {custo})."
                );
            }
            let saude = c.saude(pb).map_or("—".into(), |hf| num_br(hf, 2));
            format!(
                "Pôs {garantia} em bitcoin de garantia no Aave, pegou {} em dólar e pôs na pool de ether × dólar (fator de saúde {saude}; custou {custo}).",
                moeda_br(c.e.b)
            )
        });
        self.e.curva.operou(custo);
        self.e.montada = true;
    }

    /// Pela mínima da vela, enquanto o fator de saúde estiver abaixo de 1.
    fn liquidar(&mut self, min: f64) {
        for _ in 0..LIQUIDACOES_SEGUIDAS {
            let Some(pl) = self.preco_liquidacao().filter(|_| self.saude(min).is_some_and(|hf| hf < 1.0)) else {
                return;
            };
            let pl = maior(min, pl); // o liquidante age quando o fator chega a 1
            let toda = self.saude(pl).is_some_and(|hf| hf < HF_TODA);
            let parte = if toda { self.e.b } else { self.e.b * FECHAMENTO_PARCIAL };
            let tomado = menor(self.e.a, parte * (1.0 + self.bonus) / pl);
            let pago = tomado * pl / (1.0 + self.bonus);
            let multa = tomado * pl - pago;
            self.e.a -= tomado;
            self.e.b = maior(0.0, self.e.b - pago);
            self.e.acc.liq += multa;
            self.e.curva.liquidou(self.e.t, "BTC", multa);
            self.contar("liquidou", |_| {
                format!(
                    "O bitcoin caiu a {}: o Aave vendeu {} BTC da garantia para pagar {} da dívida (multa de {}).",
                    moeda_casas(pl, 0),
                    num_br(tomado, 5),
                    moeda_br(pago),
                    moeda_br(multa)
                )
            });
        }
    }

    fn defender(&mut self, pb: f64, pe: f64) {
        let Some(limite) = self.v.defesa.filter(|_| self.deve() && self.e.a > 0.0) else { return };
        if self.e.b / (self.e.a * pb) <= limite {
            return;
        }
        let tirar = menor(self.na_pool(pe), self.e.b - self.v.ltv * self.e.a * pb);
        if tirar <= 0.0 {
            return;
        }
        let custo = self.cobrar(tirar / 2.0); // a metade em ether volta a dólar
        self.e.l = maior(0.0, self.e.l - tirar / (2.0 * pe.sqrt()));
        self.e.b = maior(0.0, self.e.b - (tirar - custo));
        self.e.acc.defesas += 1.0;
        self.e.curva.operou(custo);
        self.contar("reequilibrou", |_| {
            format!(
                "A dívida passou de {}% da garantia: tirou {} da pool e pagou a dívida (custou {}).",
                arred_int(limite * 100.0),
                moeda_br(tirar),
                moeda_br(custo)
            )
        });
    }

    /// O período de `ms` que acaba com a vela `x` do bitcoin, com o ether em `pe` e a pool pagando `apr` ao ano (None:
    /// sem a taxa, vale a padrão).
    pub fn passo(&mut self, x: Barra, pe: f64, ms: i64, tx: &Taxas, apr: Option<f64>) {
        let pb = x.fech;
        self.e.t = x.t;
        (self.e.pb, self.e.pe) = (Some(pb), Some(pe));
        if !self.e.montada {
            self.montar(pb, pe);
            self.e.curva.marcar(x.t, self.valor(pb, pe));
            return;
        }
        let d = x.t - 1; // as taxas do dia que acabou
        let (a0, b0) = (self.e.a, self.e.b);
        self.e.a *= cresce(tx.taxa(Chave::SupCbbtc, d), ms);
        self.e.b *= cresce(tx.taxa(Chave::BorUsdc, d), ms);
        self.e.acc.dep += (self.e.a - a0) * pb;
        self.e.acc.juro += self.e.b - b0;
        if self.e.l > 0.0 {
            let antes = self.na_pool(pe);
            self.e.l *= cresce(apr.unwrap_or(POOL_APR_PADRAO), ms);
            self.e.acc.pool += self.na_pool(pe) - antes;
        }
        self.liquidar(x.min);
        self.defender(pb, pe);
        self.e.curva.marcar(x.t, self.valor(x.min, pe));
        self.e.curva.marcar(x.t, self.valor(pb, pe));
    }

    /// Escreve os números próprios da forma na curva (depois do último passo da rodada; `apr`: a taxa dele).
    pub fn resumir(&mut self, apr: Option<f64>) {
        let (Some(pb), Some(pe)) = (self.e.pb, self.e.pe) else { return };
        let a = &self.e.acc;
        let r = |v: f64| arred(v, 4);
        let x = json!({"hf": self.saude(pb).map(r), "garantia": "cbBTC", "divida": (self.e.b > 0.0).then_some("USDC"),
            "precoLiquidacao": self.preco_liquidacao().map(|v| arred(v, 2)), "precoBtc": arred(pb, 2),
            "precoEth": arred(pe, 2), "emprestado": (self.e.a > 0.0).then(|| r(self.e.b / (self.e.a * pb))),
            "naPool": arred(self.na_pool(pe), 2), "taxaPool": arred(apr.unwrap_or(POOL_APR_PADRAO), 5),
            "taxaPoolFonte": if apr.is_some() { "DefiLlama" } else { "padrão" },
            "porDentro": {"dep": r(a.dep), "juro": r(a.juro), "pool": r(a.pool), "il": r(a.il), "troca": r(a.troca),
                          "desl": r(a.desl), "gas": r(a.gas), "liq": r(a.liq), "defesas": r(a.defesas)}});
        self.e.curva.extra = x.as_object().cloned().unwrap_or_default();
    }
}
