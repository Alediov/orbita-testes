//! Robôs no papel (docs/regras/robos.md, onde as regras e as suposições estão explicadas): grades, DCA, tendência, compra
//! na baixa e indicadores. Ao vivo nas velas de 1 minuto; no passado, nas de 1 hora.

pub mod conta;
mod dca;
pub mod evolucao;
mod grade;
mod horas;
mod indicadores;
pub mod mercado;
pub mod regras;
mod sinal;
pub mod textos;
mod vela;

use crate::aave::{self, Aave};
use crate::conta::{CAPITAL, Cdi, Curva, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::fonte::{Fonte, Relogio, Resposta};
use crate::janelas::{self, Contra};
use crate::partidas::{self, DasVersoes, Partidas};
use crate::tempo::{DIA, HORA, dia_de};
use crate::texto::{moeda_br, num_br};
use conta::{Conta, NaBolsa, Robo};
use indexmap::IndexMap;
use mercado::{Leitor, MIN, Pares, Taxas, Vela};
use regras::{AQUECER_SINAL, Mercado};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use textos::{NOTA_HIST, VERSOES, Versao};

pub const HIST_DIAS: i64 = 180;
const HIST_REFAZER: i64 = 7 * DIA;
/// Mudou o teste no passado (versões, regras): subir para refazer na próxima rodada.
const HIST_V: i64 = 5;
/// Segundos que precisam sobrar na rodada para refazer o teste no passado.
const HIST_TEMPO_MIN: f64 = 240.0;
const CDI_PADRAO: f64 = 0.149;

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que a rodada confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    pares: Pares,
    #[serde(skip_serializing_if = "Option::is_none")]
    pares_em: Option<i64>,
    lev_max: IndexMap<String, i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lev_em: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aave: Option<Aave>,
    vivo: Vivo,
    #[serde(skip_serializing_if = "Historico::vazio")]
    hist: Historico,
    eventos: Vec<Evento>,
}

/// As contas ao vivo, pela versão.
pub type Vivo = IndexMap<String, NoEstado>;

#[derive(Serialize, Deserialize)]
pub struct NoEstado {
    pub curva: Curva,
    bot: Conta,
}

/// O teste no passado, refeito uma vez por semana.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Historico {
    #[serde(skip_serializing_if = "Option::is_none")]
    em: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hv: Option<i64>,
    pub contas: IndexMap<String, Resumo>,
    #[serde(skip_serializing_if = "DasVersoes::is_empty")]
    partidas: DasVersoes,
    /// por que uma versão não tem o teste
    sem_dados: IndexMap<String, String>,
    /// as que ficaram velhas porque a moeda delas não respondeu quando as outras foram refeitas
    atrasadas: BTreeSet<String>,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `robos.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

/// O que uma rodada sabe do mercado antes de andar.
pub struct Mundo {
    /// o nome nas linhas do log: "robos" ou "bolsa"
    pub forma: &'static str,
    pub versoes: &'static [Versao],
    pub agora: i64,
    pub pares: Pares,
    pub alav_max: IndexMap<String, i64>,
    /// None: o caixa na Aave rende 0
    pub aave: Option<Aave>,
    /// as versões que operam nos mercados da bolsa, e com que custos
    pub bolsa: IndexMap<&'static str, NaBolsa>,
    /// o aviso do teste no passado
    pub nota: &'static str,
}

impl Mundo {
    fn robo(&self, v: &'static Versao) -> Robo<'_> {
        let alav_max = self.alav_max.get(v.regras.moeda).copied().unwrap_or(40);
        let robo = Robo::novo(v.nome, v.regras, alav_max, self.aave.as_ref(), true);
        robo.na_bolsa(self.bolsa.get(v.id).copied())
    }

    fn coin(&self, v: &'static Versao) -> &str {
        mercado::na_corretora(v.regras.mercado, v.regras.moeda, &self.pares)
    }

    /// As versões do mesmo mercado e moeda, que usam as mesmas velas.
    fn grupos(&self) -> Vec<Vec<&'static Versao>> {
        let mut g: IndexMap<(Mercado, &str), Vec<&'static Versao>> = IndexMap::new();
        for v in self.versoes {
            g.entry((v.regras.mercado, v.regras.moeda)).or_default().push(v);
        }
        g.into_values().collect()
    }

    /// Começa as versões novas e leva todas até agora.
    pub fn andar(&self, vivo: &mut Vivo, l: &mut Leitor, ev: &mut Eventos) {
        comecar_as_novas(vivo, self, l, ev);
        for grupo in self.grupos() {
            andar_ao_vivo(vivo, &grupo, self, l, ev);
        }
    }
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, cdi } = entrada;
    let mut l = Leitor { forma: "robos", fonte, log: vec![], erros: vec![], falhas: vec![], sucessos: 0 };
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    let pares = mercado::pares(l.fonte, (&mut est.pares, &mut est.pares_em), agora, &mut l.erros);
    let alav_max = mercado::alavancagens(l.fonte, (&mut est.lev_max, &mut est.lev_em), agora, &mut l.erros);
    est.aave = aave::ler(l.fonte, est.aave.take(), agora, &mut l.erros, &mut l.log);
    let aave = est.aave.clone().filter(|a| !a.serie.is_empty());
    let m = Mundo {
        forma: "robos",
        versoes: &VERSOES,
        agora,
        pares,
        alav_max,
        aave,
        bolsa: IndexMap::new(),
        nota: NOTA_HIST,
    };

    m.andar(&mut est.vivo, &mut l, &mut ev);
    est.hist.atualizar(&m, &mut l, relogio);
    l.conferir()?;

    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let versoes: Vec<Value> = VERSOES.iter().map(|v| versao_json(v, &mut est.vivo, &est.hist, &m, cdi, ano)).collect();
    est.eventos = ev.em_ordem();
    let saida = json!({"frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": "gbtc10",
        "versoes": versoes, "eventos": est.eventos, "itens": [], "avisos": textos::AVISOS, "config": config(&m),
        "erros": l.erros});
    Ok(Resultado { saida, estado: est, log: l.log })
}

fn comecar_as_novas(vivo: &mut Vivo, m: &Mundo, l: &mut Leitor, ev: &mut Eventos) {
    for v in m.versoes {
        if vivo.contains_key(v.id) {
            continue;
        }
        let robo = m.robo(v);
        let mut bot = Conta::nova(&v.regras, m.agora.div_euclid(MIN) * MIN);
        let mut curva = Curva::nova(m.agora);
        curva.marcar(m.agora, CAPITAL);
        if v.regras.aquece() {
            let ini = m.agora - v.regras.dias_de_aquecer() * DIA;
            robo.aquecer(&mut bot, &l.velas(m.coin(v), "1h", ini, m.agora).unwrap_or_default());
        }
        vivo.insert(v.id.into(), NoEstado { curva, bot });
        let texto = format!("{}: começou ao vivo com {} fictícios.", v.nome, moeda_br(CAPITAL));
        ev.add(m.agora, "abriu", texto, Some(v.id));
        l.log.push(format!("  {}: {} começou ao vivo", m.forma, v.id));
    }
}

/// Leva as versões de um mercado de onde pararam até agora.
fn andar_ao_vivo(vivo: &mut Vivo, grupo: &[&'static Versao], m: &Mundo, l: &mut Leitor, ev: &mut Eventos) {
    let vivas = grupo.iter().map(|v| &vivo[v.id].bot).filter(|b| !b.morta);
    let Some(ini) = vivas.map(|b| b.ate).min().filter(|ini| m.agora - ini >= MIN) else { return };
    let coin = m.coin(grupo[0]);
    let (intervalo, passo) = mercado::intervalo_desde(ini, m.agora);
    let Some(velas) = l.velas(coin, intervalo, ini, m.agora) else { return };
    // sem o financiamento, o perpétuo espera a próxima rodada
    let Some(taxas) = l.taxas_de(&grupo[0].regras, ini - HORA, m.agora) else { return };
    if let Some(v) = velas.first().filter(|v| v.t > ini + passo) {
        let (de, ate) = (dia_de(ini), dia_de(v.t));
        l.log.push(format!("  {}: {coin} sem velas de {de} até {ate} (a API não guarda mais que isso)", m.forma));
    }
    if intervalo != "1m" {
        l.log.push(format!("  {}: {coin} alcançou o atraso com velas de {intervalo}", m.forma));
    }
    for v in grupo {
        let robo = m.robo(v);
        let Some(NoEstado { curva, bot }) = vivo.get_mut(v.id) else { continue };
        let n = robo.processar(bot, curva, &velas, &taxas, Some((ev, v.id)));
        l.log.push(format!("  {}: {} {n} velas de {intervalo}, patrimônio {}", m.forma, v.id, num_br(curva.ultimo, 2)));
    }
}

impl Historico {
    pub fn vazio(&self) -> bool {
        self.hv.is_none() && self.contas.is_empty() && self.sem_dados.is_empty()
    }

    /// Refaz o teste no passado (uma vez por semana, ou só as versões que faltam).
    pub fn atualizar(&mut self, m: &Mundo, l: &mut Leitor, relogio: &mut dyn Relogio) {
        let velho = m.agora - self.em.unwrap_or(0) >= HIST_REFAZER || self.hv != Some(HIST_V);
        let falta = |h: &Self, v: &Versao| !h.contas.contains_key(v.id) || h.atrasadas.contains(v.id);
        if !velho && !m.versoes.iter().any(|v| falta(self, v)) {
            return;
        }
        if relogio.restante() <= HIST_TEMPO_MIN {
            l.log.push(format!("  {}: pouco tempo na rodada; o teste no passado fica para a próxima", m.forma));
            return;
        }
        let ini = m.agora - HIST_DIAS * DIA;
        let mut sem_dados = self.sem_dados.clone();
        let mut dados = vec![];
        for grupo in m.grupos() {
            if !velho && !grupo.iter().any(|v| falta(self, v)) {
                continue;
            }
            let r = &grupo[0].regras;
            let Some(velas) = l.velas(m.coin(grupo[0]), "1h", ini - AQUECER_SINAL * DIA, m.agora) else { continue };
            let taxas = if velas.is_empty() { None } else { l.taxas_de(r, ini - HORA, m.agora) };
            let corte = velas.partition_point(|v| v.t < ini);
            if corte == velas.len() {
                let onde = if r.mercado == Mercado::Perpetuo { "no perpétuo" } else { "no à vista" };
                let texto = format!(
                    "A Hyperliquid não devolveu velas de 1 h de {} {onde} nos últimos {HIST_DIAS} dias.",
                    r.moeda
                );
                sem_dados.extend(grupo.iter().map(|v| (v.id.to_string(), texto.clone())));
            } else if let Some(taxas) = taxas {
                dados.push((grupo, velas, corte, taxas));
            }
        }
        let mut refeitas = BTreeSet::new();
        for (grupo, velas, corte, taxas) in &dados {
            let (antes, depois) = velas.split_at(*corte);
            for v in grupo {
                self.contas.insert(v.id.into(), no_passado(&m.robo(v), antes, depois, taxas, m.nota));
                self.partidas.insert(v.id.into(), varias_partidas(&m.robo(v), velas, *corte, taxas));
                sem_dados.shift_remove(v.id);
                refeitas.insert(v.id.to_string());
            }
        }
        if refeitas.is_empty() && sem_dados == self.sem_dados {
            return;
        }
        if !refeitas.is_empty() {
            let atrasou = |i: &&String| !refeitas.contains(*i) && (velho || self.atrasadas.contains(*i));
            self.atrasadas = self.contas.keys().filter(atrasou).cloned().collect();
            self.hv = Some(HIST_V);
        }
        if (velho && !refeitas.is_empty()) || self.em.is_none() {
            self.em = Some(m.agora);
        }
        self.sem_dados = sem_dados;
        l.log.push(format!("  {}: teste no passado refeito ({} versões)", m.forma, refeitas.len()));
    }
}

fn no_passado(robo: &Robo, antes: &[Vela], depois: &[Vela], taxas: &Taxas, nota: &str) -> Resumo {
    let (ini, fim) = (depois[0].t, depois[depois.len() - 1].fim);
    let mut s = Conta::nova(&robo.r, ini);
    robo.aquecer(&mut s, antes);
    let mut curva = Curva::nova(ini);
    robo.processar(&mut s, &mut curva, depois, taxas, None);
    curva.extra = como_mapa(robo.extra(&s));
    let mut nota = nota.to_string();
    let dias = (fim - ini) as f64 / DIA as f64;
    if dias < (HIST_DIAS - 10) as f64 {
        nota += &format!(
            " Só há {dias:.0} dias de velas de {} na Hyperliquid: o teste no passado é mais curto que os {HIST_DIAS} dias das outras versões.",
            robo.r.moeda
        );
    }
    Resumo { nota: Some(nota), ..curva.resumo().no_periodo(ini, fim, false) }
}

/// A versão começada do zero em cada dia do teste no passado.
fn varias_partidas(robo: &Robo, velas: &[Vela], corte: usize, taxas: &Taxas) -> Partidas {
    let em = |t: i64| velas.partition_point(|v| v.t < t);
    Partidas::jogar(velas[corte].t, velas[velas.len() - 1].fim, |a, b| {
        let das_30 = velas.get(em(a)..em(b)).filter(|x| !x.is_empty())?;
        let mut s = Conta::nova(&robo.r, a);
        robo.aquecer(&mut s, &velas[em(a - AQUECER_SINAL * DIA)..em(a)]);
        let mut curva = Curva::nova(a);
        robo.processar(&mut s, &mut curva, das_30, taxas, None);
        Some(curva.ultimo / CAPITAL - 1.0)
    })
}

fn como_mapa(v: Value) -> serde_json::Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Default::default(),
    }
}

/// Uma versão como o app lê.
pub fn versao_json(v: &'static Versao, vivo: &mut Vivo, hist: &Historico, m: &Mundo, cdi: &Cdi, ano: f64) -> Value {
    let NoEstado { curva, bot } = &mut vivo[v.id];
    curva.extra = como_mapa(m.robo(v).extra(bot));
    let historico = hist.contas.get(v.id).map(|h| {
        let mut x = json!(h.clone().com_metricas(cdi, ano));
        x["janelas"] = json!(janelas::janelas(&h.serie, &Contra::Cdi(cdi, ano)).map(|j| j.contra_cdi()));
        x
    });
    let calada = bot.ate <= curva.inicio.div_euclid(MIN) * MIN && m.agora - curva.inicio > DIA;
    let sem_dados = match hist.sem_dados.get(v.id) {
        Some(texto) if historico.is_none() => Some(texto.clone()),
        _ if calada => {
            Some(format!("Ainda sem velas de {} ao vivo: a Hyperliquid não respondeu desde o começo.", v.regras.moeda))
        }
        _ => None,
    };
    let mut out = json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": v.risco, "alav": v.regras.alav,
        "grupo": v.grupo, "moeda": v.regras.moeda, "aoVivo": curva.resumo().com_metricas(cdi, ano),
        "historico": historico});
    if let Some(texto) = sem_dados {
        out["semDados"] = texto.into();
    }
    if let Some(p) = hist.partidas.get(v.id) {
        out["partidas"] = json!(p.contra(&partidas::Contra::Cdi(cdi, ano), "cdi", "CDI"));
    }
    out
}

/// Os números das regras, que o app mostra.
fn config(m: &Mundo) -> Value {
    let taxas = |x| {
        let (limite, mercado) = conta::taxas(x);
        json!({"limite": limite, "mercado": mercado})
    };
    json!({"frequencia": "a cada 6 h", "moedas": ["BTC", "ETH", "SOL", "HYPE"], "alavMax": regras::ALAV_MAX,
           "velas": {"aoVivo": "1m", "historico": "1h"}, "historicoDias": HIST_DIAS,
           "taxas": {"perp": taxas(Mercado::Perpetuo), "spot": taxas(Mercado::Vista)}, "deslize": conta::DESLIZE,
           "tique": vela::TIQUE, "pares": {"BTC": m.pares.get("BTC"), "ETH": m.pares.get("ETH")},
           "janelas": {"dias": janelas::DIAS, "passo": janelas::PASSO},
           "saida": {"alemDegraus": grade::SAIDA_ALEM, "queda": regras::SAIDA_QUEDA, "calma": grade::SAIDA_CALMA,
                     "esperaHoras": grade::SAIDA_ESPERA / HORA},
           "vol": {"dias": horas::OSCILACAO_DIAS, "padrao": horas::OSCILACAO_PADRAO, "min": grade::VOL_MIN,
                   "max": grade::VOL_MAX},
           "caixa": {"ida": aave::IDA, "volta": aave::VOLTA, "ponte": aave::PONTE,
                     "juroAgora": m.aave.as_ref().and_then(|a| a.atual)}})
}
