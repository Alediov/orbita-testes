//! A Evolução das Opções (docs/regras/opcoes_evolucao.md): a espécie "venda de prêmio", refeita pela própria conta da
//! forma sobre um banco de horas (velas e DVOL), um passo a cada 4 horas.

use super::conta::{CARO, Conta, Tipo, Versao};
use super::formula::Horas;
use super::mercado::{Mercado, Passado, PorMoeda, Prazo};
use super::sorriso::Curvas;
use super::textos::{AVISOS_EVOLUCAO, FRASE_EVOLUCAO};
use super::{CDI_PADRAO, Moeda};
use crate::aave::Aave;
use crate::conta::{CAPITAL, Cdi, Resumo, cdi_ano_da_serie};
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Estado, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, maior};
use crate::tempo::{DIA, Dia, HORA, dia_num, ms_do_dia};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const VERSAO: i64 = 1;
/// 2: o DVOL na hora em que a vela acaba.
const BANCO_V: i64 = 2;
const MAX_HORAS: usize = 200 * 24;
/// Menos que isto de banco: sem a espécie ainda.
const MIN_HORAS: usize = 45 * 24;
/// Um passo a cada 4 h, com o vencimento das 08h UTC num deles.
const PASSO: i64 = 4 * HORA;
/// Dias do banco antes do 1º dia do laboratório (a realizada de 30 dias).
const FOLGA: i64 = 31;
const ESPECIE: &str = include_str!("especie.json");

#[derive(Default, Serialize, Deserialize)]
pub struct Banco {
    v: i64,
    moedas: PorMoeda<DaMoeda>,
}

/// De hora em hora desde `h0`: o fechamento e o DVOL (0 = sem ele).
#[derive(Default, Serialize, Deserialize)]
struct DaMoeda {
    h0: Option<i64>,
    p: Vec<Option<f64>>,
    v: Vec<f64>,
}

/// 7 algarismos significativos.
fn sig(v: f64) -> f64 {
    format!("{v:.6e}").parse().unwrap_or(v)
}

impl DaMoeda {
    /// Põe as horas novas no fim e troca as que já tem (a vela da hora em curso muda); um buraco repete a de antes.
    /// Devolve quantas entraram.
    fn atualizar(&mut self, precos: Option<&Horas>, dvol: Option<&Horas>, agora: i64) -> usize {
        let mut horas: BTreeMap<i64, (Option<f64>, Option<f64>)> = BTreeMap::new();
        for (t, p) in precos.into_iter().flat_map(Horas::pontos) {
            horas.entry(t).or_default().0 = Some(sig(p));
        }
        for (t, v) in dvol.into_iter().flat_map(Horas::pontos) {
            horas.entry(t).or_default().1 = Some(arred(v, 4));
        }
        let Some((&primeira, _)) = horas.range(..=agora).next() else { return 0 };
        // sem banco, ou com um curto e a semente chegando agora (ela começa antes): recomeça com o que veio
        let h0 = match self.h0 {
            Some(h) if !self.p.is_empty() && (self.p.len() >= MIN_HORAS || primeira >= h) => h,
            _ => {
                *self = DaMoeda { h0: Some(primeira), ..Default::default() };
                primeira
            }
        };
        let mut novas = 0;
        for (t, (p, v)) in horas.range(h0..=agora) {
            let k = ((t - h0) / HORA) as usize;
            let antes = (self.p.last().copied().flatten(), self.v.last().copied().unwrap_or(0.0));
            if k > self.p.len() {
                self.p.resize(k, antes.0);
                self.v.resize(k, antes.1);
            }
            if k < self.p.len() {
                self.p[k] = p.or(self.p[k]);
                self.v[k] = v.unwrap_or(self.v[k]);
            } else {
                self.p.push(p.or(antes.0));
                self.v.push(v.unwrap_or(antes.1));
                novas += 1;
            }
        }
        let sobra = self.p.len().saturating_sub(MAX_HORAS);
        self.p.drain(..sobra);
        self.v.drain(..sobra);
        self.h0 = Some(h0 + sobra as i64 * HORA);
        novas
    }

    fn ultima(&self) -> Option<i64> {
        Some(self.h0? + (self.p.len().checked_sub(1)? as i64) * HORA)
    }
}

pub fn ultima_hora(b: Option<&Banco>, m: Moeda) -> Option<i64> {
    b?.moedas.get(&m)?.ultima()
}

/// O banco do bitcoin ainda não chega: a rodada precisa baixar os 180 dias.
pub fn precisa_semear(b: Option<&Banco>) -> bool {
    b.is_none_or(|b| b.v != BANCO_V || b.moedas.get(&Moeda::Btc).is_none_or(|x| x.p.len() < MIN_HORAS))
}

struct DoBanco<'a> {
    mk: Passado<'a>,
    ultimas: PorMoeda<i64>,
    primeiro: Option<Dia>,
}

impl<'a> DoBanco<'a> {
    fn novo(b: &Banco, curvas: PorMoeda<Curvas>, aave: Option<&'a Aave>) -> Self {
        let horas = |de: &dyn Fn(&DaMoeda) -> Vec<f64>| -> PorMoeda<Horas> {
            let uma = |(m, x): (&Moeda, &DaMoeda)| Some((*m, Horas::seguidas(x.h0?, de(x))));
            b.moedas.iter().filter_map(uma).collect()
        };
        let btc = b.moedas.get(&Moeda::Btc).filter(|x| x.p.len() >= MIN_HORAS);
        DoBanco {
            mk: Passado::novo(
                horas(&|x| x.p.iter().map(|p| p.unwrap_or(0.0)).collect()),
                horas(&|x| x.v.clone()),
                curvas,
                aave,
            ),
            ultimas: b.moedas.iter().filter_map(|(m, x)| Some((*m, x.ultima()?))).collect(),
            primeiro: btc.and_then(|x| Some(dia_num(x.h0? + FOLGA * DIA))),
        }
    }
}

fn versao_de(g: &Genes) -> Versao {
    let texto = |k: &str| g.get(k).and_then(Value::as_str);
    let num = |k: &str| g.get(k).and_then(numero).filter(|v| *v != 0.0);
    let prazo = if texto("prazo") == Some("mes") { Prazo::Mes } else { Prazo::Semana };
    Versao {
        id: "evolucao",
        nome: "Evolução",
        moeda: if texto("moeda") == Some("ETH") { Moeda::Eth } else { Moeda::Btc },
        tipo: match texto("tipo") {
            Some("call") => Tipo::Call,
            Some("strangle") => Tipo::Strangle,
            Some("roda") => Tipo::Roda,
            _ => Tipo::Put,
        },
        alvo: num("delta"),
        prazo,
        recompra: num("stop").filter(|_| prazo == Prazo::Semana),
        na_aave: g.get("caixa").and_then(Value::as_bool).unwrap_or(false),
        caro: num("caro"),
        risco: "",
        grupo: "",
        frase: "",
    }
}

impl Dados for DoBanco<'_> {
    fn tem_dados(&self) -> bool {
        self.primeiro.is_some()
    }

    fn primeiro(&self) -> Option<Dia> {
        self.primeiro
    }

    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let v = versao_de(genes);
        let t0 = ms_do_dia(inicio);
        let fim = self.ultimas.get(&v.moeda).map_or(t0 - 1, |u| (*u).min(ms_do_dia(hoje) + DIA - 1));
        let mut c = Conta::nova(v, t0);
        let mut serie: Vec<(Dia, f64)> = vec![];
        let (mut valor, mut pico, mut queda) = (CAPITAL, CAPITAL, 0.0);
        let mut t = -(-t0).div_euclid(PASSO) * PASSO; // o primeiro múltiplo do passo a partir de t0
        while t <= fim {
            if self.mk.preco(v.moeda, t).is_some() {
                c.agir(&self.mk, t);
                valor = c.valor(&self.mk, t);
            }
            let ponto = (dia_num(t), arred(valor, 2));
            match serie.last_mut() {
                Some(x) if x.0 == ponto.0 => *x = ponto,
                _ => serie.push(ponto),
            }
            pico = maior(pico, valor);
            queda = maior(queda, if pico > 0.0 { 1.0 - valor / pico } else { 0.0 });
            t += PASSO;
        }
        let a = &c.e.acc;
        let extras = json!({"membros": c.membros(), "custos": arred(a.taxas(), 2), "largadas": a.recompras as i64,
                            "exercidas": a.exercidas as i64});
        ContaRefeita {
            retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 5),
            pior_queda: arred(queda, 4),
            ops: (a.vendas + a.recompras) as i64,
            montou: a.vendas > 0.0,
            extras: extras.as_object().cloned().unwrap_or_default(),
            serie,
        }
    }
}

fn descrever(g: &Genes) -> String {
    let v = versao_de(g);
    let curto = |x: f64| x.to_string().replace('.', ",");
    let nome = match v.tipo {
        Tipo::Call => "Call coberta",
        Tipo::Strangle => "Strangle",
        Tipo::Roda => "A roda",
        _ => "Put",
    };
    let mut out = vec![
        format!("{} · {nome} {}", v.moeda.nome(), curto(v.alvo.unwrap_or(0.0))),
        if v.prazo == Prazo::Mes { "do mês" } else { "da semana" }.into(),
    ];
    out.extend(v.recompra.map(|x| format!("recompra a {}×", curto(x))));
    out.extend(v.caro.map(|x| format!("só caro (≥ {}×)", curto(x))));
    out.extend(v.na_aave.then(|| "Aave".into()));
    out.join(" · ")
}

/// O banco anda com o que a rodada baixou, o laboratório e a liga rodam. Null sem banco que chegue.
pub fn avancar(
    banco: &mut Option<Banco>,
    evolucao: &mut Option<Estado>,
    (precos, dvol): (&PorMoeda<Horas>, &PorMoeda<Horas>),
    (curvas, aave): (PorMoeda<Curvas>, Option<&Aave>),
    (agora, exemplo): (i64, bool),
    cdi: &Cdi,
    log: &mut Vec<String>,
) -> Value {
    let b = banco.take().filter(|b| b.v == BANCO_V).unwrap_or(Banco { v: BANCO_V, ..Default::default() });
    let b = banco.insert(b);
    let novas: usize = Moeda::TODAS
        .map(|m| b.moedas.entry(m).or_default().atualizar(precos.get(&m), dvol.get(&m), agora))
        .iter()
        .sum();
    if novas > 24 * 10 {
        let horas = b.moedas[&Moeda::Btc].p.len();
        log.push(format!("  evolução (opções): banco com {horas} horas de BTC ({novas} horas novas nesta rodada)"));
    }
    let d = DoBanco::novo(b, curvas, aave);
    if !d.tem_dados() {
        return Value::Null;
    }
    let genes_json: Value = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let esp: Especie = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let delta = |d: f64| ("delta", json!(d));
    let tipo = |x: &str| ("tipo", json!(x));
    let na_aave = ("caixa", json!(true));
    let df = Definicao {
        versao: VERSAO,
        especie: &esp,
        genes_json: &genes_json["genes"],
        nome_controle: "Put 0,15",
        da_liga: "da venda de prêmio",
        rotulo: "opções",
        controle: esp.com(&[]),
        sementes: vec![
            ("put30", esp.com(&[delta(0.3)])),
            ("call15", esp.com(&[tipo("call")])),
            ("strangle", esp.com(&[tipo("strangle")])),
            ("putmes", esp.com(&[delta(0.2), ("prazo", json!("mes"))])),
            ("putstop", esp.com(&[("stop", json!(3))])),
            ("eth_put15", esp.com(&[("moeda", json!("ETH"))])),
            ("put30C", esp.com(&[delta(0.3), na_aave.clone()])),
            ("put30vrp", esp.com(&[delta(0.3), ("caro", json!(CARO)), na_aave])),
            ("roda", esp.com(&[tipo("roda"), delta(0.3)])),
        ],
        descrever: &descrever,
    };
    let p = if exemplo { Parametros::de_exemplo() } else { Parametros::reais() };
    let mut ev = Evolucao::nova(evolucao.take(), &df, agora, p);
    ev.rodar(&d, &mut |x| log.push(x));
    let metricas = |r: Resumo| r.com_metricas(cdi, cdi_ano_da_serie(cdi, CDI_PADRAO));
    let mut saida = ev.resumo(&d, ("opcoes", "Opções"), FRASE_EVOLUCAO, &AVISOS_EVOLUCAO, &metricas);
    saida["regras"]["passoHoras"] = json!(PASSO / HORA);
    *evolucao = Some(ev.estado());
    saida
}
