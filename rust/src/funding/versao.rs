//! Uma versão do Funding andando de hora em hora: decide entrar, sair, trocar de moeda ou reequilibrar.

use super::dados::{Dados, JANELA_MEDIA, Precos, custo_por_lado, custos, moeda};
use super::posicao::Posicao;
use super::textos::Versao;
use super::{ANO_H, Limites, Regra, ao_ano};
use crate::conta::{Curva, Eventos};
use crate::num::{arred, maior, menor, pot, primeiro_maior, soma};
use crate::tempo::{DIA, dia_de, dia_num, ms_do_dia, segunda_feira};
use crate::texto::{moeda_br, num_br, pct_br};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SEMANA: i64 = 7 * DIA;
/// Pôr na Aave: o saque da corretora (US$ 1) e o gás; tirar, só o gás. A ponte cobra uma parte do valor.
pub const CAIXA_IDA: f64 = 1.05;
pub const CAIXA_VOLTA: f64 = 0.10;
pub const PONTE: f64 = 0.0004;
/// Rodízio com caixa: volta da Aave quando a melhor moeda paga isto a mais que o juro.
pub const CAIXA_FOLGA: f64 = 0.03;
/// Só quando compensa: o previsto (a média destas horas) tem de pagar a ida e a volta nestes dias.
pub const COMPENSA_DIAS: i64 = 14;
pub const COMPENSA_FICA: i64 = 3 * DIA;
pub const COMPENSA_PREVISTO_H: i64 = 8;
/// Rodízio calmo: a outra moeda à frente há estes dias, com a diferença pagando a troca nestes outros.
pub const CALMO_DIAS: i64 = 3;
pub const CALMO_PAGA_DIAS: i64 = 14;
/// Os dias do ritmo de ganho, na conta por dentro.
const RITMO_DIAS: usize = 7;

pub fn custo_caixa(valor: f64, ida: bool) -> f64 {
    (if ida { CAIXA_IDA } else { CAIXA_VOLTA }) + PONTE * maior(0.0, valor)
}

/// Em quantos dias uma taxa por hora paga um custo (os dois sobre o tamanho de uma perna).
fn dias_para_pagar(custo: f64, taxa_hora: f64) -> Option<f64> {
    (taxa_hora > 0.0).then(|| custo / (taxa_hora * 24.0))
}

/// O começo da semana (segunda-feira, 0h de Brasília).
pub fn semana_de(ms: i64) -> i64 {
    ms_do_dia(segunda_feira(dia_num(ms)))
}

fn ddmm(ms: i64) -> String {
    let d = dia_de(ms);
    format!("{}/{}", &d[8..], &d[5..7])
}

fn qtd(q: f64, preco: f64) -> String {
    let casas = match preco {
        p if p >= 1000.0 => 4,
        p if p >= 50.0 => 3,
        _ => 2,
    };
    num_br(q, casas)
}

fn preco_txt(p: f64) -> String {
    if p >= 1000.0 { format!("US$ {}", num_br(p, 0)) } else { moeda_br(p) }
}

/// De onde veio o resultado (US$), somado desde o começo.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Acumulado {
    #[serde(rename = "rec")]
    recebido: f64,
    #[serde(rename = "pag")]
    pago: f64,
    /// a base (perpétuo ÷ à vista − 1): soma e horas
    #[serde(rename = "bS")]
    base_soma: f64,
    #[serde(rename = "bN")]
    base_n: f64,
    /// o financiamento da moeda, em todas as horas
    #[serde(rename = "fS")]
    taxa_soma: f64,
    #[serde(rename = "fN")]
    taxa_n: f64,
    /// e só nas horas em que esteve dentro
    #[serde(rename = "dS")]
    dentro_soma: f64,
    #[serde(rename = "dN")]
    dentro_n: f64,
    #[serde(rename = "tx")]
    taxas: f64,
    #[serde(rename = "des")]
    deslize: f64,
    #[serde(rename = "reeq")]
    reequilibrio: f64,
    aave: f64,
    /// a ponte e o gás de ir e voltar da Aave
    gas: f64,
    #[serde(rename = "liq")]
    liquidado: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Semana {
    ini: i64,
    /// o financiamento recebido menos o pago
    liq: f64,
}

/// O que fica no estado.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoEstado {
    pub curva: Curva,
    pos: Posicao,
    moeda: String,
    dentro: bool,
    pub t: i64,
    /// quando entrou na moeda de agora
    troca: Option<i64>,
    entrada_valor: Option<f64>,
    acc: Acumulado,
    semana: Semana,
    /// moeda → (perpétuo, à vista) do último passo
    precos: BTreeMap<String, (f64, f64)>,
    #[serde(default)]
    na_aave: bool,
    /// rodízio calmo: a moeda que está à frente, e desde quando
    lider: Option<String>,
    lider_desde: Option<i64>,
    /// dia → (financiamento e juros, horas)
    #[serde(default)]
    dias: BTreeMap<String, (f64, i64)>,
}

/// Por que está montando a posição.
#[derive(Clone, Copy, PartialEq)]
enum Montagem {
    Abriu,
    Entrou,
    Trocou,
    Reequilibrou,
}

impl Montagem {
    fn tipo(self) -> &'static str {
        match self {
            Montagem::Abriu => "abriu",
            Montagem::Entrou => "entrou",
            Montagem::Trocou => "trocou",
            Montagem::Reequilibrou => "reequilibrou",
        }
    }
}

type Medias = Vec<(&'static str, f64)>;

fn da(medias: &Medias, m: &str) -> Option<f64> {
    medias.iter().find(|x| x.0 == m).map(|x| x.1)
}

pub struct Conta<'a> {
    v: &'static Versao,
    d: &'a Dados,
    pub limites: Limites,
    moeda: &'static str,
    lider: Option<&'static str>,
    pub e: NoEstado,
    pub ev: Eventos,
}

impl<'a> Conta<'a> {
    pub fn nova(v: &'static Versao, d: &'a Dados, inicio: i64, limites: Limites) -> Self {
        let curva = Curva::nova(inicio);
        let e = NoEstado {
            pos: Posicao::com_caixa(curva.capital),
            curva,
            moeda: v.moedas[0].into(),
            dentro: false,
            t: inicio,
            troca: None,
            entrada_valor: None,
            acc: Acumulado::default(),
            semana: Semana { ini: semana_de(inicio), liq: 0.0 },
            precos: BTreeMap::new(),
            na_aave: false,
            lider: None,
            lider_desde: None,
            dias: BTreeMap::new(),
        };
        Self::do_estado(v, d, e, limites)
    }

    pub fn do_estado(v: &'static Versao, d: &'a Dados, e: NoEstado, limites: Limites) -> Self {
        let nome = moeda(&e.moeda).unwrap_or(v.moedas[0]);
        let lider = e.lider.as_deref().and_then(moeda);
        Conta { v, d, limites, moeda: nome, lider, e, ev: Eventos::default() }
    }

    /// O estado pronto para guardar, com os números próprios da forma na conta.
    pub fn fechar(mut self) -> (NoEstado, Eventos) {
        self.e.moeda = self.moeda.into();
        self.e.lider = self.lider.map(Into::into);
        if let Value::Object(extra) = self.extra() {
            self.e.curva.extra = extra;
        }
        (self.e, self.ev)
    }

    fn evento(&mut self, t: i64, tipo: &str, texto: String) {
        self.ev.add(t, tipo, texto, Some(self.v.id));
    }

    // ------------------------------------------------------------------ o passo
    /// A hora `t` (cheia): liquidação pela máxima, financiamento, juro da Aave, a regra, o reequilíbrio e a marcação.
    pub fn passo(&mut self, t: i64) {
        self.e.t = t;
        self.virar_semana(t);
        let m = self.moeda;
        let taxa = self.d.taxa(m, t);
        let mut ganho = 0.0;
        if let Some(p) = self.d.precos(m, t).filter(|_| self.e.dentro && self.e.pos.qp > 0.0) {
            self.liquidar_se(t, p);
            if let Some(taxa) = taxa {
                if self.e.pos.qp > 0.0 {
                    let v = self.e.pos.financiar(taxa, p.perp);
                    *(if v >= 0.0 { &mut self.e.acc.recebido } else { &mut self.e.acc.pago }) += v.abs();
                    self.e.semana.liq += v;
                    ganho += v;
                }
                self.e.acc.dentro_soma += taxa;
                self.e.acc.dentro_n += 1.0;
            }
            self.e.acc.base_soma += p.perp / p.vista - 1.0;
            self.e.acc.base_n += 1.0;
        }
        if self.e.na_aave && self.e.pos.caixa > 0.0 {
            let j = self.e.pos.caixa * (pot(1.0 + self.d.juro(t), 1.0 / ANO_H) - 1.0);
            self.e.pos.caixa += j;
            self.e.acc.aave += j;
            ganho += j;
        }
        self.anotar_ganho(t, ganho);
        if let Some(taxa) = taxa {
            self.e.acc.taxa_soma += taxa;
            self.e.acc.taxa_n += 1.0;
        }

        self.regra(t);

        if self.e.dentro
            && self.e.pos.qs + self.e.pos.qp > 0.0
            && self.d.precos(self.moeda, t).is_some_and(|p| self.e.pos.fora_do_ponto(p.perp, self.v.alav))
        {
            self.montar(t, Montagem::Reequilibrou, String::new());
        }
        if self.v.caixa && !self.e.dentro && !self.e.na_aave && self.e.pos.caixa > 1.0 {
            self.por_na_aave(t);
        }
        self.marcar(t);
    }

    fn virar_semana(&mut self, t: i64) {
        let ini = semana_de(t);
        let Semana { ini: antes, liq } = self.e.semana;
        if ini == antes {
            return;
        }
        if liq.abs() >= 0.005 {
            let periodo = format!("na semana de {} a {}", ddmm(antes), ddmm(ini - DIA));
            let (tipo, texto) = if liq > 0.0 {
                ("recebeu", format!("Recebeu {} de financiamento {periodo}.", moeda_br(liq)))
            } else {
                let v = moeda_br(-liq);
                (
                    "pagou",
                    format!("Pagou {v} de financiamento {periodo}: a taxa ficou negativa e quem está vendido paga."),
                )
            };
            self.evento(ini, tipo, texto);
        }
        self.e.semana = Semana { ini, liq: 0.0 };
    }

    fn liquidar_se(&mut self, t: i64, p: Precos) {
        let m = self.moeda;
        let Some(perda) = self.e.pos.liquidar_se(p.maxima, self.d.manutencao(m)) else { return };
        self.e.curva.liquidou(t, m, perda);
        self.e.acc.liquidado += perda;
        let (ate, v) = (preco_txt(p.maxima), moeda_br(perda));
        let texto = format!(
            "Liquidado o vendido de {m}: a moeda subiu até {ate} e a conta perdeu {v} de margem; o à vista ficou com a conta."
        );
        self.evento(t, "liquidou", texto);
    }

    /// O ganho da hora no balde do dia, para o ritmo da conta por dentro.
    fn anotar_ganho(&mut self, t: i64, v: f64) {
        let b = self.e.dias.entry(dia_de(t)).or_default();
        b.0 += v;
        b.1 += 1;
        while self.e.dias.len() > RITMO_DIAS + 1 {
            self.e.dias.pop_first();
        }
    }

    fn marcar(&mut self, t: i64) {
        let m = self.moeda;
        if let Some(p) = self.d.precos(m, t) {
            self.e.precos.insert(m.into(), (p.perp, p.vista));
        }
        let valor = match self.e.precos.get(m) {
            Some((perp, vista)) => self.e.pos.valor(*vista, *perp),
            None => self.e.pos.caixa,
        };
        self.e.curva.marcar(t, valor);
    }

    // ------------------------------------------------------------------ a Aave
    fn por_na_aave(&mut self, t: i64) {
        let c = self.mover_caixa(true);
        let texto = format!(
            "Pôs {} no empréstimo de dólar da Aave a {} ao ano (saque, ponte e gás: {}).",
            moeda_br(self.e.pos.caixa),
            pct_br(self.d.juro(t), 1),
            moeda_br(c)
        );
        self.evento(t, "caixa", texto);
    }

    fn mover_caixa(&mut self, ida: bool) -> f64 {
        let v = self.e.pos.caixa;
        let c = custo_caixa(v, ida);
        self.e.pos.caixa = maior(0.0, v - c);
        self.e.acc.gas += c;
        self.e.curva.operou(c);
        self.e.na_aave = ida;
        c
    }

    // ------------------------------------------------------------------ operações
    /// Monta ou reequilibra na moeda de agora. Sem preço, fica como está.
    fn montar(&mut self, t: i64, por: Montagem, mut antes: String) {
        let m = self.moeda;
        let Some(p) = self.d.precos(m, t) else { return };
        let abrindo = por != Montagem::Reequilibrou;
        if self.e.na_aave && abrindo {
            let c = self.mover_caixa(false);
            antes = format!("Tirou o dinheiro da Aave (gás e ponte: {}). {antes}", moeda_br(c));
        }
        let vendido_antes = self.e.pos.qp;
        let a = self.e.pos.montar(p.vista, p.perp, self.v.alav, custos(m));
        self.e.acc.taxas += menor(a.taxa, a.custo);
        self.e.acc.deslize += maior(0.0, a.custo - a.taxa);
        self.e.curva.operou_n(a.custo, a.pernas);
        let custou = moeda_br(a.custo);
        if abrindo {
            self.e.entrada_valor = Some(self.e.pos.valor(p.vista, p.perp));
            self.e.dentro = true;
            let texto = format!(
                "{antes}Montou a posição em {m}: comprou {} no à vista e vendeu {} no perpétuo a {}.",
                qtd(self.e.pos.qs, p.vista),
                qtd(self.e.pos.qp, p.perp),
                preco_txt(p.perp)
            );
            self.evento(t, por.tipo(), texto);
        } else if a.pernas > 0 {
            self.e.acc.reequilibrio += a.custo;
            let quanto = qtd(a.dq.abs(), p.vista);
            let texto = if vendido_antes <= 0.0 && self.e.pos.qp > 0.0 {
                format!("Remontou o vendido de {m} depois da liquidação (custou {custou}).")
            } else if a.dq < 0.0 {
                format!(
                    "Reequilibrou a margem: vendeu {quanto} {m} do à vista e recomprou o mesmo no perpétuo para repor a margem do vendido (custou {custou})."
                )
            } else {
                format!(
                    "Reequilibrou: a margem do vendido tinha sobrado, então comprou mais {quanto} {m} no à vista e vendeu o mesmo no perpétuo (custou {custou})."
                )
            };
            self.evento(t, por.tipo(), texto);
        }
    }

    fn desmontar(&mut self, t: i64, texto: Option<String>) {
        let Some(p) = self.d.precos(self.moeda, t) else { return };
        let a = self.e.pos.desmontar(p.vista, p.perp, custos(self.moeda));
        self.e.acc.taxas += menor(a.taxa, a.custo);
        self.e.acc.deslize += maior(0.0, a.custo - a.taxa);
        self.e.curva.operou_n(a.custo, a.pernas);
        if let Some(v) = self.e.entrada_valor.take() {
            self.e.curva.fechou(self.e.pos.caixa - v);
        }
        self.e.dentro = false;
        if let Some(texto) = texto {
            self.evento(t, "saiu", texto);
        }
    }

    // ------------------------------------------------------------------ as regras
    fn regra(&mut self, t: i64) {
        match self.v.regra {
            Regra::Fixa if !self.e.dentro => self.montar(t, Montagem::Abriu, String::new()),
            Regra::Fixa => {}
            Regra::Seletiva => self.seletiva(t),
            Regra::Rodizio => self.rodizio(t),
            Regra::RodizioCaixa => self.rodizio_caixa(t),
            Regra::Compensa => self.compensa(t),
            Regra::RodizioCalmo => self.rodizio_calmo(t),
        }
    }

    fn seletiva(&mut self, t: i64) {
        let Some(a) = self.d.media(self.moeda, t, JANELA_MEDIA).map(ao_ano) else { return };
        let Limites { entra, sai, .. } = self.limites;
        if !self.e.dentro && a > entra {
            let antes = format!("Entrou: o financiamento médio de 3 dias subiu para {} ao ano. ", pct_br(a, 1));
            self.montar(t, Montagem::Entrou, antes);
        } else if self.e.dentro && a < sai {
            let onde = if self.v.caixa { "vai para a Aave" } else { "fica parado" };
            let (a, entra) = (pct_br(a, 1), pct_br(entra, 0));
            let texto = format!(
                "Saiu: o financiamento caiu para {a} ao ano; o dinheiro {onde} até voltar a passar de {entra}."
            );
            self.desmontar(t, Some(texto));
        }
    }

    /// A média de 3 dias de cada moeda com preço.
    fn medias(&self, t: i64) -> Medias {
        let com_preco = |m: &&&str| self.d.precos(m, t).is_some();
        self.v.moedas.iter().filter(com_preco).filter_map(|m| Some((*m, self.d.media(m, t, JANELA_MEDIA)?))).collect()
    }

    fn trocar(&mut self, t: i64, melhor: &'static str, medias: &Medias) {
        let de = self.moeda;
        let ano = |m| da(medias, m).map_or("sem dados".into(), |x| pct_br(ao_ano(x), 1));
        let texto = format!(
            "Trocou de {de} para {melhor}: o financiamento médio de 3 dias de {melhor} estava em {} ao ano ({de}: {}). ",
            ano(melhor),
            ano(de)
        );
        self.desmontar(t, None);
        self.marcar(t); // o preço da moeda antiga fica guardado
        self.moeda = melhor;
        self.e.troca = Some(t);
        self.montar(t, Montagem::Trocou, texto);
    }

    fn abrir_na_melhor(&mut self, t: i64, melhor: Option<(&'static str, f64)>) {
        let mut texto = String::new();
        if let Some((m, media)) = melhor {
            self.moeda = m;
            self.e.troca = Some(t);
            texto = format!("Escolheu {m} (financiamento médio de 3 dias: {} ao ano). ", pct_br(ao_ano(media), 1));
        }
        self.montar(t, Montagem::Abriu, texto);
    }

    /// Outra moeda paga `dif` a mais, e a última troca já tem uma semana.
    fn trocar_se_pagar_mais(&mut self, t: i64, (melhor, media): (&'static str, f64), medias: &Medias) {
        let vale = da(medias, self.moeda).is_none_or(|atual| ao_ano(media - atual) >= self.limites.dif);
        if melhor != self.moeda && t - self.e.troca.unwrap_or(0) >= SEMANA && vale {
            self.trocar(t, melhor, medias);
        }
    }

    fn rodizio(&mut self, t: i64) {
        let medias = self.medias(t);
        let melhor = primeiro_maior(medias.iter().copied(), |x| x.1);
        match melhor {
            _ if !self.e.dentro => self.abrir_na_melhor(t, melhor),
            Some(melhor) => self.trocar_se_pagar_mais(t, melhor, &medias),
            None => {}
        }
    }

    fn rodizio_caixa(&mut self, t: i64) {
        let medias = self.medias(t);
        let Some(melhor) = primeiro_maior(medias.iter().copied(), |x| x.1) else { return };
        // o vendido é uma parte do dinheiro: o financiamento sobre o dinheiro todo
        let rende = ao_ano(melhor.1) * (self.v.alav / (self.v.alav + 1.0));
        let juro = self.d.juro(t);
        if !self.e.dentro {
            if rende > juro + CAIXA_FOLGA {
                self.moeda = melhor.0;
                self.e.troca = Some(t);
                let texto = format!(
                    "Entrou em {}: o financiamento médio de 3 dias ({} ao ano, {} sobre o dinheiro todo) passou o juro do dólar na Aave ({}). ",
                    melhor.0,
                    pct_br(ao_ano(melhor.1), 1),
                    pct_br(rende, 1),
                    pct_br(juro, 1)
                );
                self.montar(t, Montagem::Entrou, texto);
            }
        } else if rende < juro {
            let texto = format!(
                "Saiu de {}: nenhuma moeda pagava, sobre o dinheiro todo, mais que o juro do dólar na Aave ({} ao ano); o dinheiro vai para lá.",
                self.moeda,
                pct_br(juro, 1)
            );
            self.desmontar(t, Some(texto));
        } else {
            self.trocar_se_pagar_mais(t, melhor, &medias);
        }
    }

    fn compensa(&mut self, t: i64) {
        if self.e.dentro {
            let ha = t - self.e.troca.unwrap_or(t);
            let ultimas = self.d.media(self.moeda, t, 24).filter(|m| *m < 0.0 && ha >= COMPENSA_FICA);
            if let Some(m24) = ultimas {
                let texto = format!(
                    "Saiu de {} depois de {} dias: o financiamento das últimas 24 h ficou negativo ({} ao ano) e a conta passaria a pagar.",
                    self.moeda,
                    num_br(ha as f64 / DIA as f64, 1),
                    pct_br(ao_ano(m24), 1)
                );
                self.desmontar(t, Some(texto));
            }
            return;
        }
        // (dias para pagar a ida e a volta, moeda, previsto)
        let mut melhor: Option<(f64, &'static str, f64)> = None;
        for m in self.v.moedas {
            let previsto = self.d.media(m, t, COMPENSA_PREVISTO_H);
            let positiva = self.d.media(m, t, JANELA_MEDIA).is_some_and(|x| x > 0.0);
            let Some(previsto) = previsto.filter(|_| positiva && self.d.precos(m, t).is_some()) else { continue };
            if let Some(dias) = dias_para_pagar(2.0 * custo_por_lado(m), previsto)
                && dias <= COMPENSA_DIAS as f64
                && melhor.is_none_or(|x| dias < x.0)
            {
                melhor = Some((dias, m, previsto));
            }
        }
        if let Some((dias, m, previsto)) = melhor {
            self.moeda = m;
            self.e.troca = Some(t);
            let texto = format!(
                "Entrou em {m}: no financiamento previsto ({} ao ano) a entrada e a saída se pagam em {} dias. ",
                pct_br(ao_ano(previsto), 1),
                num_br(dias, 1)
            );
            self.montar(t, Montagem::Entrou, texto);
        }
    }

    fn rodizio_calmo(&mut self, t: i64) {
        let medias = self.medias(t);
        let melhor = primeiro_maior(medias.iter().copied(), |x| x.1);
        if !self.e.dentro {
            return self.abrir_na_melhor(t, melhor);
        }
        let Some((melhor, media)) = melhor else { return };
        let paga = |atual: f64| {
            let troca = custo_por_lado(self.moeda) + custo_por_lado(melhor);
            ao_ano(media - atual) >= self.limites.dif
                && dias_para_pagar(troca, media - atual).is_some_and(|d| d <= CALMO_PAGA_DIAS as f64)
        };
        if melhor == self.moeda || !da(&medias, self.moeda).is_some_and(paga) {
            (self.lider, self.e.lider_desde) = (None, None);
        } else if self.lider != Some(melhor) {
            (self.lider, self.e.lider_desde) = (Some(melhor), Some(t));
        } else if t - self.e.lider_desde.unwrap_or(t) >= CALMO_DIAS * DIA {
            (self.lider, self.e.lider_desde) = (None, None);
            self.trocar(t, melhor, &medias);
        }
    }

    // ------------------------------------------------------------------ os números próprios
    fn extra(&self) -> Value {
        let a = &self.e.acc;
        let media = |s: f64, n: f64| (n != 0.0).then(|| s / n);
        let ano = media(a.dentro_soma, a.dentro_n).or(media(a.taxa_soma, a.taxa_n)).map(|x| arred(ao_ano(x), 4));
        let mut x = json!({"recebido": arred(a.recebido, 4), "pago": arred(a.pago, 4),
            "base": media(a.base_soma, a.base_n).map(|x| arred(x, 6)), "fundingAno": ano,
            "moeda": self.moeda, "dentro": self.e.dentro, "porDentro": self.por_dentro()});
        if self.v.caixa {
            x["naAave"] = json!(self.e.na_aave);
        }
        x
    }

    /// De onde veio o resultado e em quantos dias, no ritmo da última semana, os ganhos cobrem os custos.
    fn por_dentro(&self) -> Value {
        let (a, c) = (&self.e.acc, &self.e.curva);
        let financiamento = a.recebido - a.pago;
        let ganhos = financiamento + a.aave;
        let ganhou = soma(self.e.dias.values().map(|x| x.0));
        let horas: i64 = self.e.dias.values().map(|x| x.1).sum();
        let desde = (c.t - c.inicio) as f64 / DIA as f64;
        let ritmo =
            if horas >= 24 { Some(ganhou / horas as f64 * 24.0) } else { (desde >= 1.0).then(|| ganhos / desde) };
        PorDentro {
            financiamento,
            recebido: a.recebido,
            pago: a.pago,
            juros: a.aave,
            taxas: a.taxas,
            deslize: a.deslize,
            reequilibrio: a.reequilibrio,
            ponte: a.gas,
            liquidacoes: a.liquidado,
            resultado: c.ultimo - c.capital,
            ritmo,
            na_aave: self.v.caixa.then_some(self.e.na_aave),
        }
        .json()
    }
}

/// A conta por dentro, igual em todas as versões.
pub struct PorDentro {
    pub financiamento: f64,
    pub recebido: f64,
    pub pago: f64,
    pub juros: f64,
    pub taxas: f64,
    pub deslize: f64,
    pub reequilibrio: f64,
    pub ponte: f64,
    pub liquidacoes: f64,
    pub resultado: f64,
    /// ganho por dia
    pub ritmo: Option<f64>,
    pub na_aave: Option<bool>,
}

impl PorDentro {
    pub fn json(&self) -> Value {
        let r = |x: f64| arred(x, 4);
        let custos = self.taxas + self.deslize + self.ponte;
        let ganhos = self.financiamento + self.juros;
        let falta = custos + self.liquidacoes - ganhos;
        let empate =
            if falta <= 0.0 { Some(0.0) } else { self.ritmo.filter(|x| *x > 0.0).map(|x| arred(falta / x, 1)) };
        json!({"financiamento": r(self.financiamento), "recebido": r(self.recebido), "pago": r(self.pago),
               "juros": r(self.juros), "taxas": r(self.taxas), "deslize": r(self.deslize),
               "reequilibrio": r(self.reequilibrio), "ponte": r(self.ponte), "liquidacoes": r(self.liquidacoes),
               "custos": r(custos), "resultado": r(self.resultado),
               "resto": r(self.resultado - (ganhos - custos - self.liquidacoes)),
               "ritmoDia": self.ritmo.map(r), "empateDias": empate, "naAave": self.na_aave})
    }
}
