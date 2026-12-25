//! A conta de um robô: o dinheiro, a posição, as ordens (com taxa e deslize), a liquidação e a conta por dentro.

use super::dca::Ciclo;
use super::grade::{GradeMontada, Lado, Parada};
use super::horas::{Horas, por_instante};
use super::mercado::{Taxas, Vela};
use super::regras::{ALAV_MAX, Jeito, Largura, Mercado, Regras};
use crate::aave::Aave;
use crate::conta::{CAPITAL, Curva, Eventos};
use crate::num::{arred, maior, menor};
use crate::tempo::{HORA, dia_de};
use crate::texto::{moeda_br, pct_br, preco_br};
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Ordens a mercado em BTC e ETH.
pub const DESLIZE: f64 = 0.0005;
/// Menos que isto é uma posição zerada.
const NADA: f64 = 1e-12;

/// (taxa da ordem limite, taxa da ordem a mercado)
pub const fn taxas(m: Mercado) -> (f64, f64) {
    match m {
        Mercado::Perpetuo => (0.00015, 0.00045),
        Mercado::Vista => (0.0004, 0.0007),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Ordem {
    Limite,
    Mercado,
}

/// O que o estado guarda de um robô.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conta {
    /// até que instante já andou
    pub ate: i64,
    pub ini: bool,
    pub morta: bool,
    /// o último fechamento
    pub px: Option<f64>,
    pub degraus: i64,
    pub compras: i64,
    pub ciclos: i64,
    /// financiamento pago
    pub fund: f64,
    pub dia: NoDia,
    #[serde(skip_deserializing)]
    pub buf: Novidades,
    #[serde(default)]
    pub acc: PorDentro,
    #[serde(flatten)]
    pub bolso: Bolso,
    #[serde(default, skip_serializing_if = "Buffer::nao_usa")]
    pub hb: Buffer,
    // a grade
    #[serde(flatten)]
    pub grade: Option<GradeMontada>,
    pub fora: Option<Lado>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faixa: Option<f64>,
    /// o melhor patrimônio desde que a grade foi montada
    #[serde(rename = "picoG", skip_serializing_if = "Option::is_none")]
    pub pico_g: Option<f64>,
    /// a semana em que a grade foi montada
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sem: Option<i64>,
    #[serde(rename = "volDia")]
    pub vol_dia: Option<f64>,
    pub parada: Option<Parada>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remontes: Option<i64>,
    // o DCA
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prox: Option<i64>,
    /// a máxima de cada hora dos últimos 7 dias
    #[serde(default, with = "por_instante", skip_serializing_if = "BTreeMap::is_empty")]
    pub max: BTreeMap<i64, f64>,
    #[serde(rename = "foiAave", default, skip_serializing_if = "std::ops::Not::not")]
    pub foi_aave: bool,
    #[serde(flatten)]
    pub ciclo: Option<Ciclo>,
    /// o DCA com proteção: "esperando" ou "ciclo"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fase: Option<String>,
    // os sinais
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sinal: Option<i8>,
    /// os números da regra, que o app mostra
    pub ind: Option<IndexMap<String, f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melhor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pausa: Option<i64>,
    #[serde(rename = "pxEntrada", skip_serializing_if = "Option::is_none")]
    pub px_entrada: Option<f64>,
    /// o patrimônio e os custos de antes da entrada
    #[serde(rename = "eqEntrada", skip_serializing_if = "Option::is_none")]
    pub eq_entrada: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub c0: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Bolso {
    Vista {
        caixa: f64,
        moeda: f64,
        /// quanto custou a moeda que tem
        base: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        aave: Option<f64>,
    },
    Perpetuo {
        #[serde(rename = "C")]
        colateral: f64,
        p: f64,
        /// o preço médio de entrada
        e: f64,
    },
}

/// As velas de 1 h: a Evolução guarda uma cópia só por mercado e deixa as contas com `null`.
#[derive(Clone, Debug, Default)]
pub enum Buffer {
    #[default]
    NaoUsa,
    EmComum,
    Tem(Horas),
}

/// O dia que está correndo, para o evento que o resume.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NoDia {
    d: Option<String>,
    pub n: i64,
    pub lucro: f64,
}

/// O que aconteceu na vela e ainda não foi para a curva.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Novidades {
    ops: i64,
    pub taxas: f64,
    pub fech: Vec<f64>,
    liq: Vec<(i64, f64)>,
    ev: Vec<(i64, &'static str, String, Option<&'static str>)>,
}

/// De onde veio o resultado (US$).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PorDentro {
    pub tx: f64,
    pub des: f64,
    /// o lucro sem as taxas dos pares da grade, dos ciclos e das operações fechadas
    pub pares: f64,
    pub liq: f64,
    pub juros: f64,
    /// saque, ponte e gás da Aave
    pub ponte: f64,
    /// contas de antes de 09/11/2026: a taxa e o deslize não foram separados
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimado: Option<bool>,
}

/// Os custos e os cuidados de um mercado da bolsa (docs/regras/bolsa.md).
#[derive(Clone, Copy, Debug)]
pub struct NaBolsa {
    /// quantas vezes a taxa normal do perpétuo este mercado cobra
    pub vezes_taxa: f64,
    /// não decide com a bolsa fechada
    pub espera_abrir: bool,
}

/// Com a bolsa de verdade fechada há menos ordens no livro: o deslize é tantas vezes o normal.
pub const DESLIZE_FECHADA: f64 = 3.0;

/// Os índices, o ouro e as ações param de sexta 22h a domingo 23h UTC (17h e 18h de Nova York, no horário de inverno).
pub fn bolsa_fechada(t: i64) -> bool {
    // 01/01/1970 foi uma quinta: as horas desde a segunda
    let hora = (t.div_euclid(HORA) + 72).rem_euclid(168);
    (4 * 24 + 22..6 * 24 + 23).contains(&hora)
}

/// As regras de um robô e o que ele precisa de fora.
pub struct Robo<'a> {
    pub nome: &'a str,
    pub r: Regras,
    /// a margem de manutenção
    mmr: f64,
    pub aave: Option<&'a Aave>,
    /// escreve os eventos (a Evolução não usa)
    pub conta_eventos: bool,
    /// opera num mercado da bolsa
    pub(super) bolsa: Option<NaBolsa>,
}

impl Buffer {
    fn nao_usa(&self) -> bool {
        matches!(self, Buffer::NaoUsa)
    }

    pub fn horas(&self) -> Option<&Horas> {
        match self {
            Buffer::Tem(h) => Some(h),
            _ => None,
        }
    }

    pub fn horas_mut(&mut self) -> &mut Horas {
        if self.horas().is_none() {
            *self = Buffer::Tem(Horas::default());
        }
        match self {
            Buffer::Tem(h) => h,
            _ => unreachable!("acabou de ganhar as horas"),
        }
    }
}

impl Serialize for Buffer {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.horas().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Buffer {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Option::deserialize(d)?.map_or(Buffer::EmComum, Buffer::Tem))
    }
}

impl PorDentro {
    /// A taxa e o deslize pagos até agora.
    pub fn das_ordens(&self) -> f64 {
        self.tx + self.des
    }
}

impl Novidades {
    /// Uma operação que custou `taxa`.
    pub fn pagou(&mut self, taxa: f64) {
        self.ops += 1;
        self.taxas += taxa;
    }
}

impl Conta {
    pub fn nova(r: &Regras, ate: i64) -> Self {
        Conta {
            ate,
            ini: false,
            morta: false,
            px: None,
            degraus: 0,
            compras: 0,
            ciclos: 0,
            fund: 0.0,
            dia: NoDia::default(),
            buf: Novidades::default(),
            acc: PorDentro::default(),
            bolso: match r.mercado {
                Mercado::Vista => Bolso::Vista { caixa: CAPITAL, moeda: 0.0, base: 0.0, aave: Some(0.0) },
                Mercado::Perpetuo => Bolso::Perpetuo { colateral: CAPITAL, p: 0.0, e: 0.0 },
            },
            hb: Buffer::NaoUsa,
            grade: None,
            fora: None,
            faixa: None,
            pico_g: None,
            sem: None,
            vol_dia: None,
            parada: None,
            remontes: None,
            prox: None,
            max: BTreeMap::new(),
            foi_aave: false,
            ciclo: None,
            fase: None,
            sinal: None,
            ind: None,
            melhor: None,
            pausa: None,
            px_entrada: None,
            eq_entrada: None,
            c0: None,
        }
    }

    pub fn patrimonio(&self, px: f64) -> f64 {
        match self.bolso {
            _ if self.morta => 0.0,
            Bolso::Vista { caixa, moeda, aave, .. } => caixa + moeda * px + aave.unwrap_or(0.0),
            Bolso::Perpetuo { colateral, p, e } => colateral + p * (px - e),
        }
    }

    /// A posição, na moeda (negativa = vendida).
    pub fn posicao(&self) -> f64 {
        match self.bolso {
            Bolso::Vista { moeda, .. } => moeda,
            Bolso::Perpetuo { p, .. } => p,
        }
    }

    pub fn tem_posicao(&self) -> bool {
        self.posicao().abs() > NADA
    }

    /// A posição no perpétuo; None no à vista ou zerada.
    fn no_perpetuo(&self) -> Option<f64> {
        matches!(self.bolso, Bolso::Perpetuo { .. }).then(|| self.posicao()).filter(|p| p.abs() > NADA)
    }

    pub fn no_vista(&self) -> bool {
        matches!(self.bolso, Bolso::Vista { .. })
    }

    /// O dólar que o à vista tem na mão (no perpétuo, a margem).
    pub fn caixa(&self) -> f64 {
        match self.bolso {
            Bolso::Vista { caixa, .. } => caixa,
            Bolso::Perpetuo { colateral, .. } => colateral,
        }
    }

    /// O dólar na Aave.
    pub fn na_aave(&self) -> f64 {
        match self.bolso {
            Bolso::Vista { aave, .. } => aave.unwrap_or(0.0),
            Bolso::Perpetuo { .. } => 0.0,
        }
    }

    /// Muda o dólar na mão e o da Aave (só no à vista).
    pub fn por_caixa(&mut self, na_mao: f64, na_aave: f64) {
        if let Bolso::Vista { caixa, aave, .. } = &mut self.bolso {
            (*caixa, *aave) = (na_mao, Some(na_aave));
        }
    }

    pub fn preco_medio(&self) -> Option<f64> {
        self.tem_posicao().then_some(match self.bolso {
            Bolso::Vista { moeda, base, .. } => base / moeda,
            Bolso::Perpetuo { e, .. } => e,
        })
    }

    /// Os custos pagos até agora, para medir os da operação que vai abrir.
    pub fn custos_ate_aqui(&self) -> f64 {
        self.acc.das_ordens() + self.fund
    }

    /// Uma operação fechou com `res` já com os custos: na conta por dentro vai o ganho sem eles.
    pub fn fechou(&mut self, res: f64) {
        let agora = self.custos_ate_aqui();
        self.acc.pares += res + (agora - self.c0.unwrap_or(agora));
        self.buf.fech.push(res);
        self.dia.n += 1;
    }

    /// Leva as novidades da vela para a curva e para a linha do tempo.
    fn descarregar(&mut self, curva: &mut Curva, moeda: &str, ev: Option<(&mut Eventos, &str)>) {
        let b = std::mem::take(&mut self.buf);
        if b.ops > 0 || b.taxas != 0.0 {
            curva.operou_n(b.taxas, b.ops);
        }
        b.fech.iter().for_each(|r| curva.fechou(*r));
        b.liq.iter().for_each(|(t, perda)| curva.liquidou(*t, moeda, *perda));
        if let Some((ev, id)) = ev {
            for (t, tipo, texto, motivo) in b.ev {
                ev.com_motivo(t, tipo, texto, Some(id), motivo);
            }
        }
    }
}

impl<'a> Robo<'a> {
    pub fn novo(nome: &'a str, r: Regras, alav_max: i64, aave: Option<&'a Aave>, conta_eventos: bool) -> Self {
        Robo {
            nome,
            r: Regras { alav: menor(ALAV_MAX, r.alav), ..r },
            mmr: 1.0 / (2 * alav_max.max(1)) as f64,
            aave,
            conta_eventos,
            bolsa: None,
        }
    }

    pub fn na_bolsa(self, bolsa: Option<NaBolsa>) -> Self {
        Robo { bolsa, ..self }
    }

    pub fn juro(&self, t: i64) -> f64 {
        self.aave.map_or(0.0, |a| a.juro(t))
    }

    pub fn evento(&self, s: &mut Conta, t: i64, tipo: &'static str, texto: impl FnOnce() -> String) {
        self.com_motivo(s, t, tipo, None, texto);
    }

    pub fn com_motivo(
        &self,
        s: &mut Conta,
        t: i64,
        tipo: &'static str,
        motivo: Option<&'static str>,
        texto: impl FnOnce() -> String,
    ) {
        if self.conta_eventos {
            s.buf.ev.push((t, tipo, format!("{}: {}", self.nome, texto()), motivo));
        }
    }

    // ------------------------------------------------------------------ ordens
    /// (a taxa, o deslize) de uma ordem agora
    fn custos(&self, s: &Conta, ordem: Ordem) -> (f64, f64) {
        let (limite, mercado) = taxas(self.r.mercado);
        let vezes = self.bolsa.map_or(1.0, |b| b.vezes_taxa);
        match ordem {
            Ordem::Limite => (limite * vezes, 0.0),
            Ordem::Mercado if self.bolsa.is_some() && bolsa_fechada(s.ate) => {
                (mercado * vezes, DESLIZE * DESLIZE_FECHADA)
            }
            Ordem::Mercado => (mercado * vezes, DESLIZE),
        }
    }

    /// Compra (`qtd` > 0) ou vende a `px`; a mercado com deslize. Devolve o resultado realizado, já sem a taxa.
    pub fn negociar(&self, s: &mut Conta, qtd: f64, px: f64, ordem: Ordem) -> f64 {
        if qtd == 0.0 {
            return 0.0;
        }
        let (f, des) = self.custos(s, ordem);
        let exe = if qtd > 0.0 { px * (1.0 + des) } else { px * (1.0 - des) };
        let taxa = qtd.abs() * exe * f;
        let deslize = qtd.abs() * px * des;
        s.buf.pagou(taxa + deslize);
        s.acc.tx += taxa;
        s.acc.des += deslize;
        match &mut s.bolso {
            Bolso::Vista { caixa, moeda, base, .. } => {
                if qtd > 0.0 {
                    *caixa -= qtd * exe + taxa;
                    *moeda += qtd;
                    *base += qtd * exe;
                    return 0.0;
                }
                let q = menor(-qtd, *moeda);
                let medio = if *moeda > 0.0 { *base / *moeda } else { exe };
                *caixa += q * exe - taxa;
                *base -= q * medio;
                *moeda -= q;
                if *moeda < NADA {
                    (*moeda, *base) = (0.0, 0.0);
                }
                q * (exe - medio) - taxa
            }
            Bolso::Perpetuo { colateral, p, e } => {
                *colateral -= taxa;
                if *p == 0.0 || (*p > 0.0) == (qtd > 0.0) {
                    *e = (p.abs() * *e + qtd.abs() * exe) / (p.abs() + qtd.abs());
                    *p += qtd;
                    return 0.0;
                }
                let fecha = menor(qtd.abs(), p.abs());
                let res = fecha * (exe - *e) * if *p > 0.0 { 1.0 } else { -1.0 };
                *colateral += res;
                let novo = *p + qtd;
                if novo.abs() < NADA {
                    (*p, *e) = (0.0, 0.0);
                } else {
                    if (novo > 0.0) != (*p > 0.0) {
                        *e = exe; // virou de lado
                    }
                    *p = novo;
                }
                res - taxa
            }
        }
    }

    /// Compra com `dolares` (a taxa sai deles). Devolve a quantidade.
    pub fn comprar_dolares(&self, s: &mut Conta, dolares: f64, px: f64, ordem: Ordem) -> f64 {
        let (f, des) = self.custos(s, ordem);
        let dolares = if s.no_vista() { menor(dolares, s.caixa()) } else { dolares };
        if dolares <= 0.01 {
            return 0.0;
        }
        let q = dolares / (px * (1.0 + des) * (1.0 + f));
        self.negociar(s, q, px, ordem);
        q
    }

    // ------------------------------------------------------------------ liquidação
    /// O preço de liquidação da posição do perpétuo.
    pub fn preco_de_liquidacao(&self, s: &Conta) -> Option<f64> {
        let Bolso::Perpetuo { colateral, p, e } = s.bolso else { return None };
        if s.morta || p.abs() < NADA {
            None
        } else if p > 0.0 {
            Some(maior(0.0, (p * e - colateral) / (p * (1.0 - self.mmr))))
        } else {
            Some((colateral - p * e) / (-p * (1.0 + self.mmr)))
        }
    }

    pub fn liquidar(&self, s: &mut Conta, t: i64, px: f64) {
        // a perda é o que ainda restava na conta: o prejuízo da posição até ali já estava no patrimônio
        let perda = maior(0.0, s.patrimonio(px));
        s.buf.liq.push((t, arred(perda, 2)));
        s.acc.liq += perda;
        let lado = if s.posicao() > 0.0 { "comprada" } else { "vendida" };
        self.evento(s, t, "liquidou", || {
            format!(
                "liquidada a {} (posição {lado}); a conta perdeu os {} que restavam e parou.",
                preco_br(px),
                moeda_br(perda)
            )
        });
        s.morta = true;
        s.bolso = Bolso::Perpetuo { colateral: 0.0, p: 0.0, e: 0.0 };
    }

    /// O financiamento da vela, no preço de abertura. Devolve true se a conta foi liquidada nele.
    pub fn financiar(&self, s: &mut Conta, t: i64, px: f64, taxas: &[(i64, f64)]) -> bool {
        let Some(p) = s.no_perpetuo() else { return false };
        for (_, taxa) in taxas {
            let pago = p * px * taxa;
            s.fund += pago;
            if let Bolso::Perpetuo { colateral, .. } = &mut s.bolso {
                *colateral -= pago;
            }
        }
        let cai = s.patrimonio(px) <= self.mmr * p.abs() * px;
        if cai {
            self.liquidar(s, t, px);
        }
        cai
    }

    // ------------------------------------------------------------------ o dia
    /// Na virada do dia, um evento resume os degraus ou os ciclos do dia que acabou.
    pub fn virar_dia(&self, s: &mut Conta, t: i64) {
        let d = dia_de(t);
        let Some(antes) = s.dia.d.replace(d.clone()) else { return };
        if antes == d {
            return;
        }
        let NoDia { n, lucro, .. } = std::mem::replace(&mut s.dia, NoDia { d: Some(d), ..Default::default() });
        if n == 0 {
            return;
        }
        let dia = format!("{}/{}", &antes[8..10], &antes[5..7]);
        match self.r.jeito {
            Jeito::Grade(_) => {
                let lucrou = lucro.abs() >= 0.005;
                self.evento(s, t - 1, if lucrou { "fechou" } else { "comprou" }, || {
                    let degraus = if n == 1 { "degrau executado" } else { "degraus executados" };
                    let par = if lucrou {
                        format!("lucro de {} nos pares que fecharam", moeda_br(lucro))
                    } else {
                        "nenhum par fechou".into()
                    };
                    format!("{n} {degraus} no dia {dia}, {par}.")
                });
            }
            Jeito::Protecao(x) => self.evento(s, t - 1, "fechou", || {
                if n == 1 {
                    format!("ciclo fechado com +{} ({}) no dia {dia}.", pct_br(x.alvo, 1), moeda_br(lucro))
                } else {
                    format!("{n} ciclos fechados no dia {dia}, lucro de {}.", moeda_br(lucro))
                }
            }),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ andar
    /// Passa pela conta as velas de depois de onde ela parou. Devolve quantas usou.
    pub fn processar(
        &self,
        s: &mut Conta,
        curva: &mut Curva,
        velas: &[Vela],
        taxas: &Taxas,
        mut ev: Option<(&mut Eventos, &str)>,
    ) -> usize {
        let mut n = 0;
        for v in velas {
            if v.t < s.ate {
                continue;
            }
            self.vela(s, v, taxas);
            s.descarregar(curva, self.r.moeda, ev.as_mut().map(|(e, id)| (&mut **e, *id)));
            if s.morta {
                curva.marcar(v.fim, 0.0);
            } else {
                curva.marcar(v.fim, menor(s.patrimonio(v.baixa), s.patrimonio(v.alta)));
                curva.marcar(v.fim, s.patrimonio(v.fecho));
            }
            s.px = Some(v.fecho);
            s.ate = v.fim + 1;
            n += 1;
        }
        n
    }

    // ------------------------------------------------------------------ números para o app
    pub fn extra(&self, s: &Conta) -> Value {
        let px = s.px.unwrap_or(0.0);
        let comprado = s.posicao() * px;
        let caixa = if s.no_vista() { s.caixa() } else { s.patrimonio(px) };
        let protecao = matches!(self.r.jeito, Jeito::Protecao(_));
        let medio = s.preco_medio().filter(|x| *x != 0.0);
        let mut out = json!({"comprado": arred(comprado, 2), "caixa": arred(caixa, 2),
            "degrausExecutados": if protecao { s.compras } else { s.degraus }, "precoMedio": medio.map(|x| arred(x, 4)),
            "foraDaGrade": matches!(self.r.jeito, Jeito::Grade(_)) && s.fora.is_some()});
        if !s.no_vista() {
            out["fundingPago"] = json!(arred(s.fund, 4));
        }
        match self.r.jeito {
            Jeito::Protecao(_) => out["ciclos"] = json!(s.ciclos),
            Jeito::Grade(g) => {
                let pela_oscilacao = matches!(g.largura, Largura::Oscilacoes(_));
                if g.saida.is_some() {
                    out["parada"] = json!(s.parada.is_some());
                    out["remontes"] = json!(s.remontes.unwrap_or(0));
                }
                if pela_oscilacao || g.saida.is_some() {
                    out["faixaAgora"] = json!(s.faixa.map(|x| arred(x, 6)));
                }
                if pela_oscilacao {
                    out["volDia"] = json!(s.vol_dia);
                }
            }
            Jeito::Sinal(x) => {
                out["lado"] = json!(s.lado());
                out["indicadores"] = json!(s.ind);
                out["regra"] = json!(x.regra.nome());
                out["entradas"] = json!(s.compras);
            }
            Jeito::Dca(d) if d.caixa => out["naAave"] = json!(arred(s.na_aave(), 2)),
            _ => {}
        }
        out["porDentro"] = s.por_dentro(px);
        out
    }
}

impl Conta {
    /// O lado da posição: −1, 0 (fora, ou só poeira) ou 1.
    pub fn lado(&self) -> i8 {
        let q = self.posicao();
        let px = self.px.filter(|x| *x != 0.0).or(self.px_entrada).unwrap_or(0.0);
        if q.abs() < NADA || (px != 0.0 && q.abs() * px < 0.5) {
            0
        } else if q > 0.0 {
            1
        } else {
            -1
        }
    }

    /// resultado = pares + financiamento + juros − taxas − deslize − ponte − liquidações + preço (o que sobra: o ganho ou
    /// a perda da moeda que a conta segura).
    fn por_dentro(&self, px: f64) -> Value {
        let a = &self.acc;
        let resultado = if px != 0.0 { self.patrimonio(px) - CAPITAL } else { 0.0 };
        let fin = -self.fund;
        let custos = a.tx + a.des + a.ponte;
        let preco = resultado - (a.pares + fin + a.juros - custos - a.liq);
        let r = |x: f64| arred(x, 4) + 0.0; // + 0,0: sem "-0.0" no JSON
        let mut out = json!({"pares": r(a.pares), "preco": r(preco), "financiamento": r(fin), "juros": r(a.juros),
            "taxas": r(a.tx), "deslize": r(a.des), "ponte": r(a.ponte), "liquidacoes": r(a.liq), "custos": r(custos),
            "resultado": r(resultado)});
        if a.estimado == Some(true) {
            out["estimado"] = json!(true);
        }
        out
    }
}
