//! Uma versão do looping: deposita, toma emprestado contra o depósito e deposita de novo (as regras estão explicadas em
//! tools/papel/looping.py).

use super::taxas::{Chave, Taxas, cresce, dia_utc};
use super::{DESLIZE, GAS_US, Params, TAXA_RELAMPAGO, TAXA_TROCA};
use crate::conta::{CAPITAL, Curva, Eventos};
use crate::num::{arred, maior, menor, ou, soma};
use crate::tempo::{DIA, iso};
use crate::texto::{moeda_br, moeda_casas, num_br, pct_br};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A cada vez o liquidante paga metade da dívida; com o fator de saúde abaixo disto, toda.
pub const FECHAMENTO_PARCIAL: f64 = 0.5;
pub const HF_TODA: f64 = 0.95;
pub const MEDIA_DIAS: i64 = 50;
pub const MEDIA_MIN: usize = 20;
const LIQUIDACOES_SEGUIDAS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tipo {
    /// wstETH × ether, medida em ether (convertido pelo preço do 1º dia)
    Wst,
    /// ether × dólar
    Eth,
    /// só o depósito de dólar: a taxa dele e onde fica
    Dolar(Chave, &'static str),
}

/// Quando o laço fica montado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Regra {
    Sempre,
    Compensa(Compensa),
    /// com o ether acima da média de tantos dias
    SoNaAlta(i64),
}

/// O laço "quando compensa" (o porquê dos números está no looping.py).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compensa {
    /// a diferença staking − juro do ether, por × a mais, na média de `dias_entra` dias
    pub entra: f64,
    pub dias_entra: i64,
    /// e o ganho extra desses dias precisa pagar montar e desmontar
    pub paga_dias: i64,
    /// a média de `dias_sai` dias abaixo disto: desmonta
    pub sai: f64,
    pub dias_sai: i64,
    /// o juro do dia acima do staking por isto: desmonta já
    pub dispara: f64,
    /// fica montado pelo menos estes dias (menos no disparo)
    pub fica: i64,
}

pub const COMPENSA: Compensa =
    Compensa { entra: 0.005, dias_entra: 14, paga_dias: 60, sai: 0.0, dias_sai: 7, dispara: 0.02, fica: 30 };

#[derive(Clone, Copy, Debug)]
pub struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    pub tipo: Tipo,
    pub alav: f64,
    pub regra: Regra,
    /// desalavanca quando o fator de saúde cai a isto
    pub defesa: Option<f64>,
    pub grupo: &'static str,
    pub risco: &'static str,
    pub frase: &'static str,
}

/// De onde veio e para onde foi o dinheiro (US$).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Contas {
    ganho: f64,
    custo: f64,
    pub defesas: f64,
    stake: f64,
    pub rec: f64,
    pag: f64,
    troca: f64,
    desl: f64,
    rel: f64,
    gas: f64,
    liq: f64,
    /// o que a régua do mesmo tipo teria rendido
    regua: f64,
    pub montagens: f64,
    pub desmontagens: f64,
}

impl Contas {
    pub fn custos(&self) -> f64 {
        self.troca + self.desl + self.rel + self.gas
    }
}

/// O topo e a pior queda em dólar de verdade (só no wstETH).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct EmDolar {
    #[serde(skip_serializing_if = "Option::is_none")]
    pico: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    queda: Option<f64>,
}

fn um() -> f64 {
    1.0
}

/// O que fica guardado de uma rodada para a outra.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoEstado {
    pub curva: Curva,
    /// a garantia, em unidades da moeda
    a: f64,
    /// a dívida, em unidades da moeda dela
    b: f64,
    /// quanto vale 1 wstETH em ether (começa em 1)
    #[serde(default = "um")]
    r: f64,
    /// o dólar depositado enquanto o "só na alta" está fora
    #[serde(default)]
    u: f64,
    /// a alavancagem em que está montada (1: só a garantia; 0: em dólar)
    #[serde(rename = "L")]
    l: f64,
    #[serde(rename = "montouEm")]
    montou_em: Option<i64>,
    /// o dia (UTC) da última decisão
    dec: Option<String>,
    pub montada: bool,
    pub t: i64,
    /// o último preço do ether
    pub p: Option<f64>,
    /// o preço do ether quando a conta de wstETH começou
    pref: Option<f64>,
    pub acc: Contas,
    #[serde(default)]
    estimado: bool,
    #[serde(default)]
    dol: EmDolar,
}

/// Uma vela: o instante em que acaba, o fechamento e a mínima.
#[derive(Clone, Copy, Debug)]
pub struct Barra {
    pub t: i64,
    pub fech: f64,
    pub min: f64,
}

/// O fechamento do último dia acabado até `t` e a média dos últimos `dias`; None com poucos dias.
pub fn media_movel(diarias: &[Barra], t: i64, dias: i64) -> Option<(f64, f64)> {
    let ate = diarias.partition_point(|x| x.t <= t);
    let ultimos = &diarias[ate.saturating_sub(dias as usize)..ate];
    if ultimos.len() < MEDIA_MIN {
        return None;
    }
    Some((ultimos.last()?.fech, soma(ultimos.iter().map(|x| x.fech)) / ultimos.len() as f64))
}

pub struct Conta {
    pub v: Versao,
    /// o limite de liquidação e o bônus do liquidante
    lt: f64,
    bonus: f64,
    pub e: NoEstado,
    /// None: não conta o que faz (o teste no passado)
    eventos: Option<Eventos>,
}

impl Conta {
    pub fn nova(v: Versao, params: &Params, inicio: i64) -> Self {
        let l = if matches!(v.regra, Regra::Compensa(_)) { 1.0 } else { v.alav };
        let e = NoEstado {
            curva: Curva::nova(inicio),
            a: 0.0,
            b: 0.0,
            r: 1.0,
            u: 0.0,
            l,
            montou_em: None,
            dec: None,
            montada: false,
            t: inicio,
            p: None,
            pref: None,
            acc: Contas::default(),
            estimado: false,
            dol: EmDolar::default(),
        };
        Self::do_estado(v, params, e)
    }

    pub fn do_estado(v: Versao, params: &Params, e: NoEstado) -> Self {
        let (lt, bonus) = match v.tipo {
            Tipo::Wst => (params.emode.lt, params.emode.bonus),
            _ => (params.weth.lt, params.weth.bonus),
        };
        Conta { v, lt, bonus, e, eventos: None }
    }

    pub fn contando(self) -> Self {
        Conta { eventos: Some(Eventos::default()), ..self }
    }

    pub fn fechar(self) -> (NoEstado, Eventos) {
        (self.e, self.eventos.unwrap_or_default())
    }

    fn contar(&mut self, tipo: &str, motivo: Option<&str>, texto: impl FnOnce(&Self) -> String) {
        if self.eventos.is_some() {
            let texto = texto(self);
            let ev = self.eventos.get_or_insert_default();
            ev.com_motivo(self.e.t, tipo, texto, Some(self.v.id), motivo);
        }
    }

    // ------------------------------------------------------------------ quanto vale
    /// O preço que mede a conta: no wstETH, o do ether quando ela começou.
    fn medida(&self, p: f64) -> f64 {
        ou(self.e.pref, p)
    }

    pub fn garantia(&self, p: f64) -> f64 {
        match self.v.tipo {
            Tipo::Wst => self.e.a * self.e.r * self.medida(p),
            Tipo::Eth => self.e.a * p,
            Tipo::Dolar(..) => self.e.a,
        }
    }

    pub fn divida(&self, p: f64) -> f64 {
        if self.v.tipo == Tipo::Wst { self.e.b * self.medida(p) } else { self.e.b }
    }

    pub fn valor(&self, p: f64) -> f64 {
        self.garantia(p) - self.divida(p) + self.e.u
    }

    pub fn alavancada(&self) -> f64 {
        self.e.l
    }

    pub fn deve(&self) -> bool {
        self.e.b > 1e-9
    }

    /// O fator de saúde: abaixo de 1, liquidação. None sem dívida.
    pub fn saude(&self, p: f64) -> Option<f64> {
        let preco = if self.v.tipo == Tipo::Wst { self.e.r } else { p };
        (self.e.b > 1e-12).then(|| self.e.a * preco * self.lt / self.e.b)
    }

    pub fn preco_liquidacao(&self) -> Option<f64> {
        (self.v.tipo == Tipo::Eth && self.e.b > 0.0 && self.e.a > 0.0).then(|| self.e.b / (self.e.a * self.lt))
    }

    fn cobrar(&mut self, troca: f64, relampago: f64) -> f64 {
        let (tr, de, re) = (troca * TAXA_TROCA, troca * DESLIZE, relampago * TAXA_RELAMPAGO);
        let acc = &mut self.e.acc;
        acc.troca += tr;
        acc.desl += de;
        acc.rel += re;
        acc.gas += GAS_US;
        tr + de + re + GAS_US
    }

    // ------------------------------------------------------------------ montar e mudar a alavancagem
    fn montar(&mut self, p: f64, tx: &Taxas, tend: Option<(f64, f64)>) {
        let capital = if self.e.curva.ultimo > 0.0 { self.e.curva.ultimo } else { CAPITAL };
        self.e.l = match self.v.regra {
            Regra::Sempre => self.v.alav,
            Regra::Compensa(c) if self.compensa(&c, self.e.t - 1, tx) => self.v.alav,
            Regra::Compensa(_) => 1.0,
            Regra::SoNaAlta(_) if tend.is_some_and(|(fech, media)| fech > media) => self.v.alav,
            Regra::SoNaAlta(_) => 0.0,
        };
        let l = self.e.l;
        let so_dolar = matches!(self.v.tipo, Tipo::Dolar(..));
        let custo = if so_dolar || l == 0.0 {
            let custo = self.cobrar(0.0, 0.0);
            (self.e.a, self.e.b) = (0.0, 0.0);
            *(if so_dolar { &mut self.e.a } else { &mut self.e.u }) = capital - custo;
            custo
        } else {
            if self.v.tipo == Tipo::Wst {
                self.e.pref = Some(self.medida(p));
            }
            let custo = self.cobrar(l * capital, (l - 1.0) * capital);
            let comprado = l * capital - custo;
            (self.e.a, self.e.b) = match self.v.tipo {
                Tipo::Wst => (comprado / (self.e.r * p), (l - 1.0) * capital / p),
                _ => (comprado / p, (l - 1.0) * capital),
            };
            if l > 1.0 {
                self.e.acc.montagens += 1.0;
            }
            custo
        };
        self.e.curva.operou(custo);
        self.e.montada = true;
        let motivo = match self.v.regra {
            Regra::SoNaAlta(_) => Some(if l == 0.0 { "queda" } else { "alta" }),
            Regra::Compensa(_) if l > 1.0 => Some("compensa"),
            _ => None,
        };
        self.contar("abriu", motivo, |c| c.texto_da_montagem(p, custo));
        self.e.dec = Some(iso(dia_utc(self.e.t)));
    }

    fn texto_da_montagem(&self, p: f64, custo: f64) -> String {
        let (l, wst) = (self.e.l, self.v.tipo == Tipo::Wst);
        let custo = moeda_br(custo);
        if let Tipo::Dolar(_, onde) = self.v.tipo {
            let em = if onde == "Aave" { "no" } else { "na" };
            return format!("Depositou {} em USDC {em} {onde}.", moeda_br(self.e.a));
        }
        if let Regra::SoNaAlta(dias) = self.v.regra
            && l == 0.0
        {
            return format!(
                "O ether está abaixo da média de {dias} dias (ou ainda sem a média): deixou {} em USDC no Aave, esperando a alta.",
                moeda_br(self.e.u)
            );
        }
        let (moeda, garantia) = (if wst { "wstETH" } else { "ether" }, moeda_br(self.garantia(p)));
        if l == 1.0 {
            let extra = if matches!(self.v.regra, Regra::Compensa(_)) {
                " O laço espera o staking pagar mais que o juro do ether."
            } else {
                ""
            };
            return format!(
                "Comprou {garantia} em {moeda} e depositou no Aave, sem empréstimo (custou {custo}).{extra}"
            );
        }
        let divida = if wst { format!("{} ETH", num_br(self.e.b, 4)) } else { moeda_br(self.e.b) };
        let saude = self.saude(p).map_or("—".into(), |hf| num_br(hf, 2));
        format!(
            "Montou o laço de {}×: {garantia} em {moeda} de garantia e {divida} de dívida (fator de saúde {saude}; custou {custo}).",
            num_br(l, 1)
        )
    }

    /// Muda a alavancagem para `l` (0: tudo em dólar), pagando a troca sobre o que muda na garantia e o empréstimo
    /// relâmpago sobre o que muda na dívida.
    fn rebalancear(&mut self, p: f64, l: f64, motivo: &str, texto: impl FnOnce() -> String) {
        let antes = self.valor(p);
        if antes <= 0.0 {
            return;
        }
        let alvo = |total: f64| (l * total, maior(0.0, l - 1.0) * total);
        let (garantia, divida) = alvo(antes);
        let custo = self.cobrar((garantia - self.garantia(p)).abs(), (divida - self.divida(p)).abs());
        let depois = antes - custo;
        let (garantia, divida) = alvo(depois);
        if self.v.tipo == Tipo::Wst {
            let pref = self.medida(p);
            (self.e.a, self.e.b) = (garantia / (self.e.r * pref), divida / pref);
        } else {
            (self.e.a, self.e.b) = (garantia / p, divida);
            self.e.u = if l == 0.0 { depois } else { 0.0 };
        }
        let acc = &mut self.e.acc;
        *(if l > self.e.l { &mut acc.montagens } else { &mut acc.desmontagens }) += 1.0;
        self.e.l = l;
        self.e.curva.operou(custo);
        self.contar("reequilibrou", Some(motivo), |_| format!("{} (custou {}).", texto(), moeda_br(custo)));
    }

    // ------------------------------------------------------------------ quando montar e desmontar
    /// O que o laço ganha a mais que o 1×, ao ano, pela diferença média dos `dias` até `t`.
    fn ganho_extra(&self, t: i64, tx: &Taxas, dias: i64) -> f64 {
        (self.v.alav - 1.0) * soma((0..dias).map(|i| tx.diferenca(t - i * DIA))) / dias as f64
    }

    fn compensa(&self, c: &Compensa, t: i64, tx: &Taxas) -> bool {
        let a_mais = self.v.alav - 1.0;
        let ganho = self.ganho_extra(t, tx, c.dias_entra);
        let ida_e_volta = 2.0 * (TAXA_TROCA + DESLIZE + TAXA_RELAMPAGO) * a_mais;
        ganho / maior(1e-9, a_mais) >= c.entra
            && ganho * c.paga_dias as f64 / 365.0 >= ida_e_volta
            && tx.taxa(Chave::BorWeth, t) < tx.do_wsteth(t)
    }

    fn decidir_pela_diferenca(&mut self, c: &Compensa, p: f64, tx: &Taxas) {
        let (t, alav) = (self.e.t, self.v.alav);
        let d = t - 1; // só o que já se sabia: as taxas até o dia que acabou
        if self.e.l <= 1.0 {
            if self.compensa(c, d, tx) {
                let g = self.ganho_extra(d, tx, c.dias_entra);
                self.e.montou_em = Some(t);
                self.rebalancear(p, alav, "compensa", || {
                    format!(
                        "Montou o laço de {}×: o staking passou a pagar {} ponto ao ano a mais que o juro do ether (média de {} dias), {} pontos a mais no laço",
                        num_br(alav, 0),
                        num_br(g / (alav - 1.0) * 100.0, 2),
                        c.dias_entra,
                        num_br(g * 100.0, 2)
                    )
                });
            }
            return;
        }
        let (staking, juro) = (tx.do_wsteth(d), tx.taxa(Chave::BorWeth, d));
        let cedo = self.e.montou_em.is_some_and(|m| t - m < c.fica * DIA);
        if juro >= staking + c.dispara {
            self.rebalancear(p, 1.0, "juro", || {
                format!(
                    "Desmontou para 1×: o juro do ether disparou a {} ao ano, contra {} do staking",
                    pct_br(juro, 2),
                    pct_br(staking, 2)
                )
            });
        } else if !cedo && self.ganho_extra(d, tx, c.dias_sai) < c.sai {
            self.rebalancear(p, 1.0, "diferenca", || {
                format!(
                    "Desmontou para 1×: a diferença entre o staking e o juro do ether sumiu (média de {} dias)",
                    c.dias_sai
                )
            });
        }
    }

    fn decidir_pela_media(&mut self, dias: i64, p: f64, (fech, media): (f64, f64)) {
        let alvo = if fech > media { self.v.alav } else { 0.0 };
        if alvo == self.e.l {
            return;
        }
        let (fech, media) = (moeda_casas(fech, 0), moeda_casas(media, 0));
        if alvo > 0.0 {
            let x = alvo.to_string().replace('.', ",");
            self.rebalancear(p, alvo, "alta", || {
                format!("O ether fechou a {fech}, acima da média de {dias} dias ({media}): montou o {x}× de novo")
            });
        } else {
            self.rebalancear(p, 0.0, "queda", || {
                format!(
                    "O ether fechou a {fech}, abaixo da média de {dias} dias ({media}): vendeu tudo, pagou a dívida e deixou o dólar no Aave"
                )
            });
        }
    }

    // ------------------------------------------------------------------ o passo
    /// O período de `ms` que acaba com a vela `x`. `tend`: o fechamento e a média, só para o "só na alta".
    pub fn passo(&mut self, x: Barra, ms: i64, tx: &Taxas, tend: Option<(f64, f64)>) {
        let (t, p) = (x.t, x.fech);
        self.e.t = t;
        self.e.p = Some(p);
        if !self.e.montada {
            self.montar(p, tx, tend);
            self.e.curva.marcar(t, self.valor(p));
            self.marcar_em_dolar(p);
            return;
        }
        self.render(t - 1, ms, p, tx); // o que termina à meia-noite (UTC) é do dia que acabou
        self.liquidar(x.min);
        if let (Some(limite), Some(hf)) = (self.v.defesa, self.saude(p))
            && hf < limite
            && self.valor(p) > 0.0
        {
            self.desalavancar(p, hf);
        }
        // as regras de montar e desmontar: uma decisão por dia (UTC)
        if self.v.regra != Regra::Sempre && self.valor(p) > 0.0 {
            let hoje = Some(iso(dia_utc(t)));
            if hoje != self.e.dec {
                self.e.dec = hoje;
                match (self.v.regra, tend) {
                    (Regra::Compensa(c), _) => self.decidir_pela_diferenca(&c, p, tx),
                    (Regra::SoNaAlta(dias), Some(tend)) => self.decidir_pela_media(dias, p, tend),
                    _ => {}
                }
            }
        }
        if self.v.tipo == Tipo::Eth {
            self.e.curva.marcar(t, self.valor(x.min));
        }
        self.e.curva.marcar(t, self.valor(p));
        self.marcar_em_dolar(p);
    }

    /// O staking e os juros do período, pelas taxas do dia de `d`.
    fn render(&mut self, d: i64, ms: i64, p: f64, tx: &Taxas) {
        let antes = maior(0.0, self.valor(p));
        let juro = |c: Chave| cresce(tx.taxa(c, d), ms);
        let NoEstado { a, b, r, u, acc, pref, .. } = &mut self.e;
        let (a0, b0, r0, u0) = (*a, *b, *r, *u);
        match self.v.tipo {
            Tipo::Wst => {
                let pref = pref.unwrap_or(p);
                *a *= juro(Chave::SupWsteth);
                *r *= juro(Chave::Stake);
                *b *= juro(Chave::BorWeth);
                acc.ganho += (*a * *r - a0 * r0) * pref;
                acc.custo += (*b - b0) * pref;
                acc.stake += a0 * (*r - r0) * pref;
                acc.rec += (*a - a0) * *r * pref;
                acc.pag += (*b - b0) * pref;
                acc.regua += antes * (cresce(tx.do_wsteth(d), ms) - 1.0);
            }
            Tipo::Eth => {
                *a *= juro(Chave::SupWeth);
                *b *= juro(Chave::BorUsdc);
                *u *= juro(Chave::SupUsdc);
                acc.ganho += (*a - a0) * p + (*u - u0);
                acc.custo += *b - b0;
                acc.rec += (*a - a0) * p + (*u - u0);
                acc.pag += *b - b0;
                acc.regua += antes * (juro(Chave::SupWeth) - 1.0);
            }
            Tipo::Dolar(taxa, _) => {
                *a *= juro(taxa);
                acc.ganho += *a - a0;
                acc.rec += *a - a0;
            }
        }
    }

    fn marcar_em_dolar(&mut self, p: f64) {
        if self.v.tipo != Tipo::Wst {
            return;
        }
        let v = self.em_dolar(p);
        let pico = maior(ou(self.e.dol.pico, CAPITAL), v);
        let queda = maior(self.e.dol.queda.unwrap_or(0.0), if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
        self.e.dol = EmDolar { pico: Some(pico), queda: Some(queda) };
    }

    /// O patrimônio da conta de wstETH pelo preço do ether de agora.
    fn em_dolar(&self, p: f64) -> f64 {
        (self.e.a * self.e.r - self.e.b) * p
    }

    /// O Aave vende a garantia, com multa, enquanto o fator de saúde na mínima estiver abaixo de 1.
    fn liquidar(&mut self, min: f64) {
        for _ in 0..LIQUIDACOES_SEGUIDAS {
            let Some(hf) = self.saude(min).filter(|hf| *hf < 1.0 && self.e.a > 0.0) else { return };
            let eth = self.v.tipo == Tipo::Eth;
            // o preço da garantia na moeda da dívida: o liquidante age quando o fator chega a 1 (no wstETH, ele não
            // depende do preço)
            let preco = self.preco_liquidacao().map_or(self.e.r, |pl| maior(min, pl));
            let hf = if eth { self.e.a * preco * self.lt / self.e.b } else { hf };
            let toda = hf < HF_TODA;
            let paga = if toda { self.e.b } else { FECHAMENTO_PARCIAL * self.e.b };
            let tomado = menor(self.e.a, paga * (1.0 + self.bonus) / preco);
            let em_dolar = if eth { 1.0 } else { self.medida(self.e.p.unwrap_or(0.0)) };
            let perda = (tomado * preco - paga) * em_dolar;
            self.e.b -= paga;
            self.e.a -= tomado;
            self.e.acc.liq += perda;
            self.e.curva.liquidou(self.e.t, if eth { "ETH" } else { "wstETH" }, perda);
            self.contar("liquidou", None, |_| {
                let porque = if eth {
                    format!("o ether caiu a {}", moeda_casas(preco, 0))
                } else {
                    "o juro do ether passou o staking por tempo demais".into()
                };
                let (parte, quanto) = if toda { ("", "toda a") } else { (" em parte", "metade da") };
                format!(
                    "Liquidada{parte}: {porque} e o Aave vendeu {} da garantia para pagar {quanto} dívida; a multa custou {}.",
                    moeda_br(tomado * (preco * em_dolar)),
                    moeda_br(perda)
                )
            });
            if toda {
                return;
            }
        }
    }

    /// Vende um pouco do ether e paga a dívida, voltando à alavancagem da versão.
    fn desalavancar(&mut self, p: f64, hf: f64) {
        let venda = self.garantia(p) - self.v.alav * self.valor(p);
        if venda <= 1.0 {
            return;
        }
        let custo = self.cobrar(venda, 0.0);
        self.e.a -= venda / p;
        self.e.b -= venda - custo;
        self.e.curva.operou(custo);
        self.e.acc.defesas += 1.0;
        self.contar("reequilibrou", Some("defesa"), |c| {
            format!(
                "Defesa: o fator de saúde caiu a {}; vendeu {} de ether e pagou a dívida, voltando a {}× (custou {}).",
                num_br(hf, 2),
                moeda_br(venda),
                num_br(c.v.alav, 1),
                moeda_br(custo)
            )
        });
    }

    // ------------------------------------------------------------------ os números para o app
    /// O que a régua do mesmo tipo rende ao ano agora (sem o preço).
    fn da_regua(&self, tx: &Taxas) -> f64 {
        match self.v.tipo {
            Tipo::Wst => tx.do_wsteth(self.e.t),
            Tipo::Eth => tx.taxa(Chave::SupWeth, self.e.t),
            Tipo::Dolar(taxa, _) => tx.taxa(taxa, self.e.t),
        }
    }

    fn rende_ano(&self, p: f64, tx: &Taxas) -> Option<f64> {
        let total = self.valor(p);
        let taxa = |c| tx.taxa(c, self.e.t);
        (total > 0.0).then(|| match self.v.tipo {
            Tipo::Wst => {
                let dela = taxa(Chave::SupWsteth) + taxa(Chave::Stake);
                (self.garantia(p) * dela - self.divida(p) * taxa(Chave::BorWeth)) / total
            }
            Tipo::Eth => {
                (self.garantia(p) * taxa(Chave::SupWeth) - self.e.b * taxa(Chave::BorUsdc)
                    + self.e.u * taxa(Chave::SupUsdc))
                    / total
            }
            Tipo::Dolar(c, _) => taxa(c),
        })
    }

    /// De onde veio o resultado. O preço é o que sobra: o ether, na conta ether × dólar; perto de 0 no wstETH.
    fn por_dentro(&self, p: f64) -> Value {
        let a = &self.e.acc;
        let (resultado, custos) = (self.valor(p) - CAPITAL, a.custos());
        let preco = resultado - (a.stake + a.rec - a.pag - custos - a.liq);
        let r = |v: f64| arred(v, 4) + 0.0; // + 0.0: sem "-0.0" no JSON
        let mut out = json!({"staking": r(a.stake), "juroRecebido": r(a.rec), "juroPago": r(a.pag),
            "troca": r(a.troca), "deslize": r(a.desl), "relampago": r(a.rel), "gas": r(a.gas), "custos": r(custos),
            "liquidacoes": r(a.liq), "preco": r(preco), "resultado": r(resultado),
            "montagens": a.montagens as i64, "desmontagens": a.desmontagens as i64});
        if self.e.estimado {
            out["estimado"] = json!(true);
        }
        out
    }

    /// Em quantos meses o que o laço rende a mais que a régua, pelas taxas de agora, paga o que montar custou a mais.
    fn empate(&self, p: f64, tx: &Taxas, rende: Option<f64>) -> Option<Value> {
        if self.v.alav <= 1.0 || matches!(self.v.tipo, Tipo::Dolar(..)) {
            return None;
        }
        let a = &self.e.acc;
        let total = a.custos();
        // o que a régua também paga (comprar a moeda uma vez) não conta contra o laço
        let custo = maior(0.0, total - (CAPITAL * (TAXA_TROCA + DESLIZE) + GAS_US));
        let ganho = if self.e.l <= 1.0 {
            Some(0.0) // no 1× ou fora, o laço não está ganhando nada a mais agora
        } else {
            rende.map(|r| (r - self.da_regua(tx)) * self.valor(p))
        };
        let meses = ganho.filter(|g| *g > 0.0).map(|g| arred(custo / (g / 12.0), 1));
        // no ether × dólar o ganho do laço é o preço, não o juro
        let pelo_juro = self.v.tipo == Tipo::Wst;
        let sobra = pelo_juro.then_some((a.stake + a.rec - a.pag) - a.regua - custo - a.liq);
        Some(json!({"custo": arred(custo, 4), "custoTotal": arred(total, 4), "ganhoAno": ganho.map(|g| arred(g, 4)),
            "meses": meses, "sobra": sobra.map(|s| arred(s, 4)), "jaPagou": sobra.map(|s| s >= 0.0),
            "pelo": if pelo_juro { "juro" } else { "preco" }}))
    }

    /// Escreve os números próprios do looping na curva (depois do último passo da rodada).
    pub fn resumir(&mut self, tx: &Taxas) {
        let Some(p) = self.e.p.filter(|_| self.e.montada) else { return };
        let (total, rende) = (self.valor(p), self.rende_ano(p, tx));
        let (garantia, divida) = match self.v.tipo {
            Tipo::Wst => ("wstETH", Some("ETH")),
            Tipo::Eth => ("ETH", Some("USDC")),
            Tipo::Dolar(..) => ("USDC", None),
        };
        let a = &self.e.acc;
        let mut x = json!({"hf": self.saude(p).map(|v| arred(v, 4)),
            "alavAgora": (total > 0.0).then(|| arred(self.garantia(p) / total, 3)), "rendeAno": rende.map(|v| arred(v, 5)),
            "ganhoJuros": arred(a.ganho, 4), "custoJuros": arred(a.custo, 4), "defesas": a.defesas as i64,
            "garantia": garantia, "divida": divida, "precoLiquidacao": self.preco_liquidacao().map(|v| arred(v, 2)),
            "porDentro": self.por_dentro(p)});
        if let Some(e) = self.empate(p, tx, rende) {
            x["empate"] = e;
        }
        let laco = match self.v.regra {
            Regra::Sempre => None,
            Regra::Compensa(_) => Some(if self.e.l > 1.0 { "montado" } else { "1×" }),
            Regra::SoNaAlta(_) => Some(if self.e.l > 0.0 { "alta" } else { "fora" }),
        };
        if let Some(laco) = laco {
            (x["montadaEm"], x["laco"]) = (json!(self.e.l), json!(laco));
        }
        if self.e.u > 0.0 {
            x["emUsdc"] = json!(arred(self.e.u, 2));
        }
        if let Tipo::Dolar(_, onde) = self.v.tipo {
            x["onde"] = json!(onde);
        }
        if let (Tipo::Wst, Some(pref)) = (self.v.tipo, self.e.pref) {
            let v = self.em_dolar(p);
            x["emDolar"] = json!(arred(v, 2));
            x["precoRef"] = json!(arred(pref, 2));
            x["dolar"] = json!({"retorno": arred(v / CAPITAL - 1.0, 6), "ether": arred(p / pref - 1.0, 6),
                                "piorQueda": arred(self.e.dol.queda.unwrap_or(0.0), 6)});
        }
        self.e.curva.extra = x.as_object().cloned().unwrap_or_default();
    }
}
