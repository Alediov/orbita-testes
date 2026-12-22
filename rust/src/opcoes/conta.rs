//! Uma versão da venda de opções: o dólar, a moeda comprada (nas calls cobertas e na roda) e as opções vendidas em
//! aberto (as regras estão explicadas em tools/papel/opcoes.py).

use super::mercado::{Aberta, Mercado, Prazo, Procurada, ddmm, escolher_strike, escolher_vencimento, sexta_08};
use super::{Lado, Moeda, r};
use crate::aave::{IDA, VOLTA};
use crate::conta::{CAPITAL, Curva, Eventos};
use crate::num::{arred, maior, menor, pot, soma};
use crate::tempo::{DIA, dia_de};
use crate::texto::{moeda_br, moeda_casas, num_br, pct_br};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Da moeda, por opção vendida ou recomprada, e na entrega dentro do dinheiro; as duas no máximo o teto do valor.
pub const TAXA_OPCAO: f64 = 0.0003;
pub const TAXA_ENTREGA: f64 = 0.00015;
pub const TETO_TAXA: f64 = 0.125;
/// Comprar e vender a moeda à vista.
pub const TAXA_SPOT: f64 = 0.0005;
pub const DESLIZE_SPOT: f64 = 0.0002;
/// Vende do vencimento de sexta até domingo; depois espera a próxima.
const JANELA_VENDA: i64 = 3 * DIA;
/// Prêmio caro: a implícita passa a realizada de 30 dias em pelo menos tantas vezes.
pub const CARO: f64 = 1.2;
pub const DIAS_REALIZADA: i64 = 30;
pub const DIAS_CURTA: i64 = 7;
const ANO: f64 = super::formula::ANO;
const MAX_FECHADAS: usize = 300;
/// Menos moeda que isto é nada.
const NADA: f64 = 1e-12;

/// O que a versão vende.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tipo {
    Put,
    Call,
    /// metade em dólar para uma put, metade na moeda para uma call
    Strangle,
    /// puts até ser exercida, calls até ser chamada
    Roda,
    SegurarMoeda,
    SegurarDolar,
}

impl Tipo {
    pub fn regua(self) -> bool {
        matches!(self, Tipo::SegurarMoeda | Tipo::SegurarDolar)
    }

    /// A régua certa: quem guarda dólar contra o dólar na Aave, quem segura a moeda contra só segurar.
    pub fn regua_certa(self, m: Moeda) -> &'static str {
        match (self, m) {
            (Tipo::Put, _) => "usdc",
            (Tipo::Call, Moeda::Btc) => "segbtc",
            (Tipo::Call, Moeda::Eth) => "segeth",
            _ => "cdi",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    pub moeda: Moeda,
    pub tipo: Tipo,
    /// o delta que procura (as réguas não vendem)
    pub alvo: Option<f64>,
    pub prazo: Prazo,
    /// recompra quando a opção passa a valer tantas vezes o prêmio
    pub recompra: Option<f64>,
    /// a garantia em dólar rende na Aave
    pub na_aave: bool,
    /// só vende com a implícita tantas vezes a realizada
    pub caro: Option<f64>,
    pub risco: &'static str,
    pub grupo: &'static str,
    pub frase: &'static str,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Vendida {
    pub inst: String,
    pub moeda: Moeda,
    pub tipo: Lado,
    #[serde(rename = "K")]
    pub k: f64,
    pub venc: i64,
    /// quantas unidades da moeda
    pub q: f64,
    /// o prêmio por unidade (US$)
    pub premio: f64,
    #[serde(default)]
    taxa: f64,
    pub iv: Option<f64>,
    pub delta: f64,
    pub em: i64,
    /// a última marca
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ult: Option<f64>,
}

impl Vendida {
    fn recebido(&self) -> f64 {
        self.premio * self.q
    }

    pub fn ultima_marca(&self) -> f64 {
        self.ult.unwrap_or(self.premio)
    }

    fn rotulo(&self) -> String {
        format!("{} de {}", if self.tipo == Lado::Put { "put" } else { "call" }, strike(self.k))
    }

    fn marca(&self, mk: &dyn Mercado, t: i64) -> Option<(f64, f64)> {
        let Vendida { moeda, tipo: lado, venc, k, iv, .. } = *self;
        mk.marca(&Procurada { inst: &self.inst, moeda, lado, venc, k, iv }, t)
    }
}

/// De onde veio e para onde foi o dinheiro (US$) e quantas vezes cada coisa aconteceu.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Contas {
    premios: f64,
    pagos: f64,
    pub vendas: f64,
    dentro: f64,
    fora: f64,
    pub recompras: f64,
    pagos_venc: f64,
    rec_custo: f64,
    tx_op: f64,
    tx_ent: f64,
    tx_spot: f64,
    juros: f64,
    aave: f64,
    semanas_fora: f64,
    semanas_caro: f64,
    pub exercidas: f64,
    chamadas: f64,
}

impl Contas {
    /// As taxas da corretora: das opções, da entrega e do à vista.
    pub fn taxas(&self) -> f64 {
        self.tx_op + self.tx_ent + self.tx_spot
    }

    fn custos(&self) -> f64 {
        self.tx_op + self.tx_spot + self.tx_ent + self.aave
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Fase {
    #[default]
    Put,
    Call,
}

/// A última decisão do prêmio caro.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Decisao {
    em: i64,
    iv: Option<f64>,
    rv: Option<f64>,
    rv7: Option<f64>,
    razao: Option<f64>,
    vendeu: bool,
}

fn capital() -> f64 {
    CAPITAL
}

/// O que fica guardado de uma rodada para a outra.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoEstado {
    /// None até a 1ª venda: a conta começa na 1ª sexta
    pub curva: Option<Curva>,
    #[serde(default = "capital")]
    pub caixa: f64,
    /// a moeda comprada
    #[serde(default)]
    pub q: f64,
    #[serde(default)]
    pub pos: Vec<Vendida>,
    /// a sexta da última venda
    #[serde(default)]
    ultima: i64,
    #[serde(default)]
    pub criado: i64,
    #[serde(default)]
    pub acc: Contas,
    /// o último preço da moeda
    s: Option<f64>,
    #[serde(default)]
    na_aave: bool,
    #[serde(default)]
    t: i64,
    #[serde(default)]
    fase: Fase,
    /// (vencimento, resultado, prêmio líquido) de cada opção que acabou
    #[serde(default)]
    fech: Vec<(i64, f64, f64)>,
    filtro: Option<Decisao>,
}

/// O resultado das opções de um vencimento (o strangle junta as duas) e o prêmio líquido delas.
#[derive(Default)]
struct Semana {
    resultado: f64,
    premio: f64,
}

pub struct Conta {
    pub v: Versao,
    pub e: NoEstado,
    /// None: não conta o que faz (o teste no passado)
    eventos: Option<Eventos>,
}

/// Um strike ou um preço da moeda no texto.
fn strike(k: f64) -> String {
    moeda_casas(k, if k >= 100.0 { 0 } else { 2 })
}

fn taxa_da_opcao(s: f64, q: f64, preco: f64) -> f64 {
    menor(TAXA_OPCAO * s * q, TETO_TAXA * preco * q)
}

impl Conta {
    pub fn nova(v: Versao, criado: i64) -> Self {
        let e = NoEstado {
            curva: None,
            caixa: CAPITAL,
            q: 0.0,
            pos: vec![],
            ultima: 0,
            criado,
            acc: Contas::default(),
            s: None,
            na_aave: false,
            t: 0,
            fase: Fase::Put,
            fech: vec![],
            filtro: None,
        };
        Conta { v, e, eventos: None }
    }

    pub fn do_estado(v: Versao, e: NoEstado) -> Self {
        Conta { v, e, eventos: None }
    }

    pub fn contando(self) -> Self {
        Conta { eventos: Some(Eventos::default()), ..self }
    }

    pub fn fechar(self) -> (NoEstado, Eventos) {
        (self.e, self.eventos.unwrap_or_default())
    }

    fn contar(&mut self, em: i64, tipo: &str, motivo: Option<&str>, texto: impl FnOnce(&Self) -> String) {
        if self.eventos.is_some() {
            let (texto, id) = (texto(self), self.v.id);
            let ev = self.eventos.get_or_insert_default();
            ev.com_motivo(em, tipo, texto, Some(id), motivo);
        }
    }

    fn operou(&mut self, taxa: f64, n: i64) {
        if let Some(c) = &mut self.e.curva {
            c.operou_n(taxa, n);
        }
    }

    /// O preço da moeda agora ou o último que se viu.
    fn preco(&self, mk: &dyn Mercado, t: i64) -> Option<f64> {
        mk.preco(self.v.moeda, t).or(self.e.s)
    }

    /// Quanto custaria recomprar uma unidade.
    fn marca(&self, mk: &dyn Mercado, t: i64, o: &Vendida) -> f64 {
        o.marca(mk, t).map_or(o.ultima_marca(), |x| x.0)
    }

    pub fn valor(&self, mk: &dyn Mercado, t: i64) -> f64 {
        let v = self.e.caixa + self.e.q * self.preco(mk, t).unwrap_or(0.0);
        self.e.pos.iter().fold(v, |v, o| v - self.marca(mk, t, o) * o.q)
    }

    // -------------------------------------------------------------------------------------------- a Aave
    fn render(&mut self, mk: &dyn Mercado, t: i64) {
        let e = &mut self.e;
        if e.na_aave && e.caixa > 0.0 && e.t != 0 && t > e.t {
            // o juro do dia que acabou: o de hoje ainda muda
            let j = e.caixa * (pot(1.0 + mk.juro(t - 1), (t - e.t) as f64 / ANO) - 1.0);
            e.caixa += j;
            e.acc.juros += j;
        }
        e.t = t;
    }

    fn por_na_aave(&mut self, mk: &dyn Mercado, t: i64) {
        if self.e.na_aave || self.e.caixa <= 1.0 {
            return;
        }
        self.e.caixa -= IDA;
        self.e.acc.aave += IDA;
        self.operou(IDA, 1);
        self.e.na_aave = true;
        self.contar(t, "caixa", None, |c| {
            format!(
                "Pôs {} no empréstimo de dólar da Aave a {} ao ano (saque e gás: {}).",
                moeda_br(c.e.caixa),
                pct_br(mk.juro(t), 1),
                moeda_br(IDA)
            )
        });
    }

    /// Paga com o dólar da conta; com ele na Aave, tirar de lá custa o gás.
    fn pagar(&mut self, valor: f64) {
        self.e.caixa -= valor;
        if self.e.na_aave && valor > 0.0 {
            self.e.caixa -= VOLTA;
            self.e.acc.aave += VOLTA;
            self.operou(VOLTA, 0);
        }
    }

    // -------------------------------------------------------------------------------------------- os vencimentos
    /// Anota o resultado de uma opção que acabou, depois de pagar `pago`.
    fn anotar(&mut self, o: &Vendida, pago: f64, taxa: f64) {
        let res = o.recebido() - o.taxa - pago - taxa;
        if let Some(c) = &mut self.e.curva {
            c.fechou(res);
        }
        self.e.fech.push((o.venc, arred(res, 4), arred(o.recebido() - o.taxa, 4)));
        let sobra = self.e.fech.len().saturating_sub(MAX_FECHADAS);
        self.e.fech.drain(..sobra);
    }

    fn vencer(&mut self, mk: &dyn Mercado, t: i64) {
        let mut abertas = vec![];
        for o in std::mem::take(&mut self.e.pos) {
            let entrega = mk.entrega(self.v.moeda, o.venc);
            match entrega.or_else(|| self.preco(mk, t)) {
                Some(p) if o.venc <= t => self.liquidar(&o, p, entrega.is_some()),
                _ => abertas.push(o),
            }
        }
        self.e.pos = abertas;
    }

    /// Uma opção venceu com a moeda a `p`.
    fn liquidar(&mut self, o: &Vendida, p: f64, oficial: bool) {
        let diferenca = if o.tipo == Lado::Put { o.k - p } else { p - o.k };
        let pago = maior(0.0, diferenca) * o.q;
        let taxa = if pago > 0.0 { menor(TAXA_ENTREGA * p * o.q, TETO_TAXA * pago) } else { 0.0 };
        self.operou(taxa, i64::from(taxa != 0.0));
        let acc = &mut self.e.acc;
        acc.tx_ent += taxa;
        acc.pagos += pago;
        acc.pagos_venc += pago;
        *(if pago > 0.0 { &mut acc.dentro } else { &mut acc.fora }) += 1.0;
        self.anotar(o, pago, taxa);
        let moeda = if self.v.moeda == Moeda::Btc { "o bitcoin" } else { "o ether" };
        let premio = moeda_br(o.recebido());
        if pago <= 0.0 {
            self.contar(o.venc, "recebeu", None, |_| {
                format!("A {} venceu sem valor ({moeda} a {}): ficou com o prêmio de {premio}.", o.rotulo(), strike(p))
            });
            return;
        }
        self.pagar(pago + taxa);
        if self.v.tipo == Tipo::Roda {
            self.entregar_a_moeda(o, p, moeda);
            return;
        }
        let fonte = if oficial { "o preço de entrega" } else { "o índice da rodada (sem o preço de entrega)" };
        self.contar(o.venc, "pagou", None, |_| {
            format!(
                "A {} venceu dentro: {moeda} fechou a {} (pelo {fonte}) e a conta pagou {}; o prêmio tinha sido {premio}.",
                o.rotulo(),
                strike(p),
                moeda_br(pago)
            )
        });
    }

    /// A roda recebe a moeda da put exercida e entrega a da call chamada, no strike. Conta-se como pagar a diferença
    /// (já paga) e comprar ou vender pelo preço de entrega, sem o custo do à vista.
    fn entregar_a_moeda(&mut self, o: &Vendida, p: f64, moeda: &str) {
        let sigla = self.v.moeda.nome();
        if o.tipo == Lado::Put {
            self.e.caixa -= p * o.q;
            self.e.q += o.q;
            self.e.fase = Fase::Call;
            self.e.acc.exercidas += 1.0;
            self.contar(o.venc, "trocou", Some("exercida"), |_| {
                format!(
                    "A {} foi exercida ({moeda} a {}): a conta comprou {} {sigla} a {} e passa a vender calls sobre eles.",
                    o.rotulo(),
                    strike(p),
                    num_br(o.q, 4),
                    strike(o.k)
                )
            });
            return;
        }
        let q = menor(o.q, self.e.q);
        self.e.caixa += p * q;
        self.e.q -= q;
        if self.e.q < NADA {
            self.e.q = 0.0;
            self.e.fase = Fase::Put;
        }
        self.e.acc.chamadas += 1.0;
        self.contar(o.venc, "trocou", Some("chamada"), |_| {
            format!(
                "A {} foi chamada ({moeda} a {}): a conta vendeu {} {sigla} a {} e volta a vender puts.",
                o.rotulo(),
                strike(p),
                num_br(q, 4),
                strike(o.k)
            )
        });
    }

    fn recomprar(&mut self, mk: &dyn Mercado, t: i64) {
        let Some(vezes) = self.v.recompra else { return };
        let mut abertas = vec![];
        for o in std::mem::take(&mut self.e.pos) {
            let passou = o.marca(mk, t).filter(|x| x.0 >= vezes * o.premio);
            let (Some((_, ask)), Some(s)) = (passou, self.preco(mk, t)) else {
                abertas.push(o);
                continue;
            };
            let custo = ask * o.q;
            let taxa = taxa_da_opcao(s, o.q, ask);
            self.pagar(custo + taxa);
            self.operou(taxa, 1);
            let acc = &mut self.e.acc;
            acc.tx_op += taxa;
            acc.pagos += custo;
            acc.rec_custo += custo;
            acc.recompras += 1.0;
            self.anotar(&o, custo, taxa);
            self.contar(t, "fechou", None, |_| {
                format!(
                    "Recomprou a {} por {}: ela passou de {} vezes o prêmio ({}). Espera a próxima sexta.",
                    o.rotulo(),
                    moeda_br(custo),
                    num_br(vezes, 0),
                    moeda_br(o.recebido())
                )
            });
        }
        self.e.pos = abertas;
    }

    // -------------------------------------------------------------------------------------------- a venda
    /// Leva a moeda comprada a `parte` do valor da conta, pagando a taxa do à vista e o deslize.
    fn ajustar_moeda(&mut self, s: f64, t: i64, parte: f64, para: &str) {
        let c = TAXA_SPOT + DESLIZE_SPOT;
        let v = self.e.caixa + self.e.q * s;
        let mut dq = v * parte / s - self.e.q;
        if dq.abs() * s < 1.0 {
            return;
        }
        let compra = dq > 0.0;
        if compra {
            dq /= 1.0 + c; // o que se gasta (compra + custo) é o que faltava
        }
        let custo = dq.abs() * s * c;
        if compra {
            self.e.caixa -= dq * s + custo;
            self.contar(t, "comprou", None, |x| {
                format!("Comprou {} {} a {} para {para}.", num_br(dq, 4), x.v.moeda.nome(), strike(s))
            });
        } else {
            self.e.caixa += -dq * s - custo;
        }
        self.e.q += dq;
        self.e.acc.tx_spot += custo;
        self.operou(custo, 1);
    }

    /// Vende uma opção: a put sobre `garantia` em dólar, a call sobre `garantia` em moeda.
    fn vender_uma(
        &mut self,
        mk: &dyn Mercado,
        t: i64,
        (lado, garantia): (Lado, f64),
        (abre, motivo): (&str, Option<&str>),
    ) -> bool {
        let moeda = self.v.moeda;
        let achada = || {
            let venc = escolher_vencimento(mk, moeda, t, self.v.prazo)?;
            escolher_strike(mk.opcoes(moeda, t, lado, venc), t, self.v.alvo?)
        };
        let Some((Aberta { inst, venc, k, s, iv, bid: Some(bid), .. }, delta)) = achada() else { return false };
        let s = mk.preco(moeda, t).unwrap_or(s);
        let put = lado == Lado::Put;
        let q = if put { garantia / k } else { garantia };
        if q <= 0.0 {
            return false;
        }
        let (premio, taxa) = (bid * q, taxa_da_opcao(s, q, bid));
        self.e.caixa += premio - taxa;
        self.operou(taxa, 1);
        let acc = &mut self.e.acc;
        acc.tx_op += taxa;
        acc.premios += premio;
        acc.vendas += 1.0;
        let delta_curto = arred(delta, 3);
        let o = Vendida {
            inst,
            moeda,
            tipo: lado,
            k,
            venc,
            q,
            premio: bid,
            taxa,
            iv,
            delta: delta_curto,
            em: t,
            ult: None,
        };
        self.contar(t, "vendeu", motivo, |_| {
            format!(
                "{abre}Vendeu a {} (vence {}, delta {}) por {}, {} da garantia.",
                o.rotulo(),
                ddmm(venc),
                num_br(delta, 2),
                moeda_br(premio),
                pct_br(premio / maior(1.0, if put { garantia } else { garantia * s }), 2)
            )
        });
        self.e.pos.push(o);
        true
    }

    fn e_hora_de_vender(&self, t: i64) -> bool {
        let sexta = sexta_08(t);
        self.e.pos.is_empty() && sexta > self.e.ultima.max(self.e.criado) && t - sexta < JANELA_VENDA
    }

    fn comecar(&mut self, t: i64, s: f64) {
        if self.e.curva.is_none() {
            let mut c = Curva::nova(t);
            c.marcar(t, self.e.caixa + self.e.q * s);
            self.e.curva = Some(c);
        }
    }

    /// O começo do texto da venda e o motivo; None: o prêmio está barato e a semana fica de fora.
    fn esta_caro(&mut self, mk: &dyn Mercado, t: i64, minimo: f64) -> Option<(String, &'static str)> {
        let m = self.v.moeda;
        let (iv, rv) = (mk.implicita(m, t), mk.realizada(m, t, DIAS_REALIZADA));
        let rv7 = mk.realizada(m, t, DIAS_CURTA);
        let (Some(i), Some(r)) = (iv, rv) else {
            self.e.filtro = Some(Decisao { em: t, iv, rv, rv7, razao: None, vendeu: true });
            self.e.acc.semanas_caro += 1.0;
            let texto = "Sem a volatilidade realizada (poucas velas): vende como a versão sem filtro. ";
            return Some((texto.into(), "semDados"));
        };
        let razao = i / r;
        let vendeu = razao >= minimo;
        let casas = |x: Option<f64>| x.map(|v| arred(v, 4));
        self.e.filtro = Some(Decisao {
            em: t,
            iv: casas(iv),
            rv: casas(rv),
            rv7: casas(rv7),
            razao: Some(arred(razao, 3)),
            vendeu,
        });
        let texto = format!(
            "implícita {} × realizada de {DIAS_REALIZADA} dias {} (razão {}, mínimo {})",
            pct_br(i, 0),
            pct_br(r, 0),
            num_br(razao, 2),
            num_br(minimo, 2)
        );
        if vendeu {
            self.e.acc.semanas_caro += 1.0;
            return Some((format!("Prêmio caro, {texto}. "), "caro"));
        }
        self.e.acc.semanas_fora += 1.0;
        self.e.ultima = sexta_08(t);
        self.contar(t, "aviso", Some("barato"), |_| {
            format!("Ficou de fora esta semana: {texto}. O dólar continua rendendo na Aave.")
        });
        None
    }

    /// A venda da semana, sobre a conta inteira.
    pub fn vender(&mut self, mk: &dyn Mercado, t: i64) {
        let Some(s) = mk.preco(self.v.moeda, t) else { return };
        self.comecar(t, s);
        if self.v.na_aave {
            self.por_na_aave(mk, t);
        }
        let filtro = match self.v.caro {
            Some(minimo) => match self.esta_caro(mk, t, minimo) {
                Some((texto, motivo)) => (texto, Some(motivo)),
                None => return,
            },
            None => (String::new(), None),
        };
        let filtro = (filtro.0.as_str(), filtro.1);
        let calada = ("", None);
        // a parte da conta em moeda
        let parte = match self.v.tipo {
            Tipo::Call => 1.0,
            Tipo::Strangle => 0.5,
            _ => 0.0,
        };
        let vendeu = if self.v.tipo == Tipo::Roda {
            if self.e.fase == Fase::Call && self.e.q > NADA {
                self.vender_uma(mk, t, (Lado::Call, self.e.q), calada)
            } else {
                self.e.fase = Fase::Put;
                self.vender_uma(mk, t, (Lado::Put, maior(0.0, self.e.caixa)), calada)
            }
        } else {
            self.ajustar_moeda(s, t, parte, "cobrir a call");
            let v = self.e.caixa + self.e.q * s;
            let put = parte < 1.0 && self.vender_uma(mk, t, (Lado::Put, v * (1.0 - parte)), filtro);
            let call = parte > 0.0 && self.vender_uma(mk, t, (Lado::Call, self.e.q), calada);
            put || call
        };
        if vendeu {
            self.e.ultima = sexta_08(t);
        }
    }

    /// As réguas começam na mesma 1ª sexta que as outras e depois só seguram.
    fn segurar(&mut self, mk: &dyn Mercado, t: i64) {
        let sexta = sexta_08(t);
        if self.e.curva.is_some() || sexta <= self.e.criado || t - sexta >= JANELA_VENDA {
            return;
        }
        let Some(s) = mk.preco(self.v.moeda, t) else { return };
        self.comecar(t, s);
        if self.v.tipo == Tipo::SegurarMoeda {
            self.ajustar_moeda(s, t, 1.0, "segurar (a régua)");
        } else {
            self.por_na_aave(mk, t);
        }
        self.e.ultima = sexta;
    }

    /// O que a conta faz em `t`: os juros, os vencimentos, a recompra e a venda de sexta.
    pub fn agir(&mut self, mk: &dyn Mercado, t: i64) {
        self.render(mk, t);
        if self.v.tipo.regua() {
            self.segurar(mk, t);
        } else {
            self.vencer(mk, t);
            self.recomprar(mk, t);
            if self.e_hora_de_vender(t) {
                self.vender(mk, t);
            }
        }
        self.e.s = self.preco(mk, t);
        for o in &mut self.e.pos {
            o.ult = o.marca(mk, t).map(|x| x.0).or(o.ult);
        }
    }

    /// [`Self::agir`] e o ponto da curva.
    pub fn passo(&mut self, mk: &dyn Mercado, t: i64) {
        self.agir(mk, t);
        let v = self.valor(mk, t);
        if let Some(c) = &mut self.e.curva {
            c.marcar(t, v);
        }
    }

    // -------------------------------------------------------------------------------------------- os números do app
    /// Os números próprios da versão no `extra` da curva, depois do último passo.
    pub fn resumir(&mut self, mk: &dyn Mercado, t: i64) {
        let x = self.extra(mk, t);
        if let (Some(c), Value::Object(x)) = (&mut self.e.curva, x) {
            c.extra = x;
        }
    }

    fn semanas(&self) -> BTreeMap<i64, Semana> {
        let mut out: BTreeMap<i64, Semana> = BTreeMap::new();
        for (venc, resultado, premio) in &self.e.fech {
            let s = out.entry(*venc).or_default();
            s.resultado += resultado;
            s.premio += premio;
        }
        out
    }

    /// O pior vencimento e quantas semanas do prêmio médio ele apagou.
    fn pior_semana(&self, semanas: &BTreeMap<i64, Semana>, medio: Option<f64>) -> Option<Value> {
        let (venc, pior) = semanas.iter().reduce(|a, b| if b.1.resultado < a.1.resultado { b } else { a })?;
        let perda = maior(0.0, -pior.resultado);
        let dias = if self.v.prazo == Prazo::Semana { 7 } else { 30 };
        Some(json!({"de": dia_de(venc - dias * DIA), "vence": dia_de(*venc), "perda": r(perda, 2),
            "resultado": r(pior.resultado, 2), "premioMedio": medio.map(|x| r(x, 2)), "semanas": semanas.len(),
            "semanasDePremio": medio.filter(|x| *x > 0.0).map(|x| arred(perda / x, 1))}))
    }

    /// De onde veio o resultado: prêmios − pagos − recompras − custos + juros + o que está em aberto + o preço da
    /// moeda (o que sobra).
    fn por_dentro(&self, mk: &dyn Mercado, t: i64) -> Value {
        let a = &self.e.acc;
        let resultado = self.valor(mk, t) - CAPITAL;
        let taxas = a.tx_op + a.tx_spot;
        let custos = taxas + a.tx_ent + a.aave;
        let aberto = self.e.pos.iter().fold(0.0, |v, o| v - self.marca(mk, t, o) * o.q);
        let conhecido = a.premios - a.pagos_venc - a.rec_custo - custos + a.juros + aberto;
        json!({"premios": r(a.premios, 4), "pagos": r(a.pagos_venc, 4), "recompras": r(a.rec_custo, 4),
            "taxas": r(taxas, 4), "entrega": r(a.tx_ent, 4), "aave": r(a.aave, 4), "juros": r(a.juros, 4),
            "custos": r(custos, 4), "emAberto": r(aberto, 4), "preco": r(resultado - conhecido, 4),
            "resultado": r(resultado, 4)})
    }

    /// Quantas semanas do prêmio médio pagam os custos, e o que os prêmios e os juros já deixaram.
    fn empate(&self, medio: Option<f64>) -> Value {
        let a = &self.e.acc;
        let custos = a.custos();
        let sobra = a.premios + a.juros - a.pagos_venc - a.rec_custo - custos;
        let em_semanas = |v: f64| medio.filter(|x| *x > 0.0).map(|x| arred(v / x, 1));
        json!({"custos": r(custos, 2), "premioSemana": medio.map(|x| r(x, 2)), "semanas": em_semanas(custos),
            "sobra": r(sobra, 2), "jaPagou": sobra >= 0.0,
            "semanasParaRecuperar": if sobra >= 0.0 { Some(0.0) } else { em_semanas(-sobra) }})
    }

    fn extra(&self, mk: &dyn Mercado, t: i64) -> Value {
        let (e, a) = (&self.e, &self.e.acc);
        let (na_moeda, por_dentro) = (arred(e.q * self.preco(mk, t).unwrap_or(0.0), 2), self.por_dentro(mk, t));
        let mut x = match self.v.tipo {
            Tipo::SegurarDolar => json!({"naMoeda": 0.0, "moeda": "USDC", "porDentro": por_dentro}),
            Tipo::SegurarMoeda => json!({"naMoeda": na_moeda, "moeda": self.v.moeda, "porDentro": por_dentro}),
            _ => {
                let aberta = e.pos.first().map(|o| {
                    let nome = if o.tipo == Lado::Put { "Put" } else { "Call" };
                    let outras = if e.pos.len() > 1 { format!(" (+{})", e.pos.len() - 1) } else { String::new() };
                    format!("{nome} {} · vence {}{outras}", num_br(o.k, 0), ddmm(o.venc))
                });
                let semanas = self.semanas();
                let medio =
                    (!semanas.is_empty()).then(|| soma(semanas.values().map(|s| s.premio)) / semanas.len() as f64);
                let mut x = json!({"premios": arred(a.premios, 4), "pagos": arred(a.pagos, 4), "vendas": a.vendas as i64,
                    "dentro": a.dentro as i64, "semValor": a.fora as i64, "recompras": a.recompras as i64,
                    "emAberto": aberta, "naMoeda": na_moeda, "moeda": self.v.moeda, "porDentro": por_dentro,
                    "empate": self.empate(medio)});
                if let Some(p) = self.pior_semana(&semanas, medio) {
                    x["piorSemana"] = p;
                }
                x
            }
        };
        if self.v.na_aave {
            x["naAave"] = json!(if e.na_aave { arred(e.caixa, 2) } else { 0.0 });
            x["juros"] = json!(arred(a.juros, 4));
            x["juroAgora"] = json!(arred(mk.juro(t), 5));
        }
        if self.v.tipo == Tipo::Roda {
            x["fase"] = json!(e.fase);
            x["exercidas"] = json!(a.exercidas as i64);
            x["chamadas"] = json!(a.chamadas as i64);
        }
        if let Some(minimo) = self.v.caro {
            x["filtro"] = json!({"vendeu": a.semanas_caro as i64, "fora": a.semanas_fora as i64, "minimo": minimo,
                "dias": DIAS_REALIZADA, "ultima": e.filtro});
        }
        x
    }

    /// O que a conta segura agora, em palavras.
    pub fn membros(&self) -> Vec<String> {
        if self.e.pos.is_empty() && self.e.q > 1e-9 {
            return vec![format!("{} comprado", self.v.moeda.nome())];
        }
        self.e.pos.iter().map(Vendida::rotulo).collect()
    }
}
