//! As medidas contra quem "quase nunca perde" e as moedas em que a carteira ganhou (tools/mercado/carteiras.py).

use super::filtros::horas;
use crate::num::{arred, decrescente, maior, soma};
use crate::sim::{Execucao, Velas};
use crate::tempo::HORA;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

/// (recusa, alerta) de cada medida
const RAZAO: (f64, f64) = (25.0, 10.0);
const QUEDA: (f64, f64) = (0.5, 0.3);
const VERMELHO_H: (f64, f64) = (240.0, 96.0);
/// Ordens com resultado numa moeda para ela contar.
pub const MIN_OPS_MOEDA: usize = 3;

pub fn limites_json() -> Value {
    json!({"razao_recusa": RAZAO.0, "razao_alerta": RAZAO.1, "queda_recusa": QUEDA.0, "queda_alerta": QUEDA.1,
           "vermelho_recusa_h": VERMELHO_H.0, "vermelho_alerta_h": VERMELHO_H.1})
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Risco {
    /// a pior perda numa ordem ÷ o ganho médio
    pub pior_perda_razao: f64,
    /// a maior queda do lucro acumulado ÷ a conta
    pub queda_lucro: f64,
    /// as horas que a pior posição passou no vermelho
    pub vermelho_h: f64,
    pub vermelho_moeda: Option<String>,
    pub alertas: Vec<String>,
    pub recusa: Option<String>,
    /// quando foi medido de novo, nas escolhidas antes desta medida existir
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reavaliado: Option<i64>,
}

impl Risco {
    /// `lucro`: o lucro acumulado da carteira [(ms, US$)]; `ate`: até onde vão as execuções e as velas.
    pub fn medir(
        fills: &[Execucao],
        conta: f64,
        lucro: &[(i64, f64)],
        velas: &BTreeMap<String, Velas>,
        ate: i64,
    ) -> Self {
        let res = resultado_por_ordem(fills.iter().filter(|f| f.t <= ate));
        let ganhos: Vec<f64> = res.iter().copied().filter(|x| *x > 0.0).collect();
        let pior = res.iter().filter(|x| **x < 0.0).map(|x| -x).reduce(maior);
        let medio = soma(ganhos.iter().copied()) / ganhos.len() as f64;
        let razao = pior.filter(|_| !ganhos.is_empty()).map_or(0.0, |p| p / medio);
        let queda = queda_do_lucro(lucro, conta);
        let (vermelho, moeda) = tempo_no_vermelho(fills, velas, ate);
        let nome = moeda.as_deref().unwrap_or("None");
        let medidas = [
            (razao, RAZAO, format!("a pior perda é {razao:.0}× o ganho médio")),
            (queda, QUEDA, format!("o lucro caiu {:.0}% da conta do pico ao fundo", queda * 100.0)),
            (vermelho, VERMELHO_H, format!("a pior posição ({nome}) passou {} no vermelho", horas(vermelho))),
        ];
        let (mut alertas, mut recusa) = (vec![], None);
        for (valor, (recusa_em, alerta_em), frase) in medidas {
            if valor > recusa_em && recusa.is_none() {
                recusa = Some(frase);
            } else if valor > alerta_em {
                alertas.push(frase);
            }
        }
        Risco {
            pior_perda_razao: arred(razao, 1),
            queda_lucro: arred(queda, 3),
            vermelho_h: arred(vermelho, 1),
            vermelho_moeda: moeda,
            alertas,
            recusa,
            reavaliado: None,
        }
    }

    /// Numa carteira já seguida, o que recusaria vira o primeiro alerta.
    pub fn sem_recusar(&mut self) {
        if let Some(r) = &self.recusa {
            self.alertas.insert(0, r.clone());
        }
    }
}

/// O resultado de cada ordem que realizou algum.
fn resultado_por_ordem<'a>(fills: impl Iterator<Item = &'a Execucao>) -> Vec<f64> {
    #[derive(PartialEq, Eq, Hash)]
    enum Ordem<'a> {
        Numero(i64),
        NoMinuto(&'a str, i64),
    }
    let mut por: IndexMap<Ordem, f64> = IndexMap::new();
    for f in fills.filter(|f| f.copiavel()) {
        let k = f.ordem.map_or(Ordem::NoMinuto(&f.moeda, f.t.div_euclid(60_000)), Ordem::Numero);
        *por.entry(k).or_default() += f.lucro;
    }
    por.into_values().filter(|v| *v != 0.0).collect()
}

/// A maior queda do lucro acumulado, do pico ao fundo, ÷ a conta.
fn queda_do_lucro(lucro: &[(i64, f64)], conta: f64) -> f64 {
    let (mut pico, mut pior) = (f64::NEG_INFINITY, 0.0);
    for (_, v) in lucro {
        pico = maior(pico, *v);
        pior = maior(pior, pico - v);
    }
    if conta > 0.0 { pior / conta } else { 0.0 }
}

struct Aberta {
    t: i64,
    lado: f64,
    tam: f64,
    entrada: f64,
}

impl Aberta {
    /// As horas em que o fechamento da vela ficou contra a entrada média.
    fn horas_contra(&self, velas: Option<&Velas>, fim: i64) -> f64 {
        let contra = velas.into_iter().flat_map(|v| v.trechos(self.t, fim));
        let ms: i64 = contra
            .filter(|v| (v.fecha - self.entrada) * self.lado < 0.0)
            .map(|v| (v.fim + 1).min(fim) - v.ini.max(self.t))
            .sum();
        ms.max(0) as f64 / HORA as f64
    }
}

/// A posição (de zero a zero, por moeda) que passou mais tempo no vermelho, também a que ainda está aberta: (horas,
/// moeda).
fn tempo_no_vermelho(fills: &[Execucao], velas: &BTreeMap<String, Velas>, ate: i64) -> (f64, Option<String>) {
    let mut pior = (0.0, None);
    let mut conferir = |m: &str, e: &Aberta, fim: i64| {
        let h = e.horas_contra(velas.get(m), fim);
        if h > pior.0 {
            pior = (h, Some(m.to_string()));
        }
    };
    let mut fs: Vec<&Execucao> = fills.iter().filter(|f| f.copiavel()).collect();
    fs.sort_by_key(|f| f.t);
    let mut abertas: IndexMap<&str, Aberta> = IndexMap::new();
    for f in fs {
        let (m, depois) = (f.moeda.as_str(), f.depois());
        let nova = || Aberta { t: f.t, lado: depois.signum(), tam: depois.abs(), entrada: f.px };
        let Some(e) = abertas.get_mut(m).filter(|_| f.antes != 0.0) else {
            if depois != 0.0 {
                abertas.insert(m, nova());
            }
            continue;
        };
        let mesmo_lado = depois != 0.0 && (depois > 0.0) == (e.lado > 0.0);
        if mesmo_lado {
            if depois.abs() > e.tam {
                e.entrada = (e.tam * e.entrada + (depois.abs() - e.tam) * f.px) / depois.abs();
            }
            e.tam = depois.abs();
            continue;
        }
        conferir(m, e, f.t);
        abertas.shift_remove(m);
        if depois != 0.0 {
            abertas.insert(m, nova());
        }
    }
    for (m, e) in &abertas {
        conferir(m, e, ate);
    }
    pior
}

/// Uma moeda em que a carteira ganhou: (moeda, ordens com resultado, resultado).
pub type MoedaBoa = (String, usize, f64);

/// As moedas em que a carteira ganhou ANTES de `ate`, da melhor para a pior.
pub fn moedas_boas(fills: &[Execucao], ate: i64) -> Vec<MoedaBoa> {
    let mut por: IndexMap<&str, (f64, HashSet<i64>)> = IndexMap::new();
    for f in fills.iter().filter(|f| f.t < ate && f.copiavel()) {
        let (res, ordens) = por.entry(&f.moeda).or_default();
        *res += f.lucro - f.taxa;
        if f.lucro != 0.0 {
            ordens.insert(f.ordem.unwrap_or(f.tid));
        }
    }
    let boa = |(m, (res, ordens)): (&str, (f64, HashSet<i64>))| {
        (ordens.len() >= MIN_OPS_MOEDA && res > 0.0).then(|| (m.to_string(), ordens.len(), arred(res, 2)))
    };
    let mut boas: Vec<MoedaBoa> = por.into_iter().filter_map(boa).collect();
    boas.sort_by(|a, b| decrescente(a.2, b.2));
    boas
}

pub fn so_os_nomes(boas: &[MoedaBoa]) -> Vec<String> {
    boas.iter().map(|b| b.0.clone()).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exec(t: i64, compra: bool, tam: f64, px: f64, antes: f64, lucro: f64) -> Execucao {
        let (moeda, hash) = ("BTC".into(), String::new());
        Execucao {
            t,
            moeda,
            tid: t,
            ordem: Some(t + 1),
            hash,
            compra,
            tam,
            px,
            antes,
            passiva: false,
            lucro,
            taxa: 0.0,
        }
    }

    #[test]
    fn a_pior_perda_e_o_vermelho() {
        let velas = json!([{"t": 0, "T": 3_599_999, "o": 100, "h": 100, "l": 90, "c": 90},
                           {"t": 3_600_000, "T": 7_199_999, "o": 90, "h": 120, "l": 90, "c": 120}]);
        let velas = BTreeMap::from([("BTC".to_string(), Velas::da_api(velas.as_array().unwrap()).unwrap())]);
        let fs = [
            exec(0, true, 1.0, 100.0, 0.0, 0.0),
            exec(5_000_000, false, 0.5, 110.0, 1.0, 5.0),
            exec(7_000_000, false, 0.5, 110.0, 0.5, -200.0),
        ];
        let r = Risco::medir(&fs, 1000.0, &[(0, 10.0), (1, 500.0), (2, 100.0)], &velas, 7_200_000);
        assert_eq!((r.pior_perda_razao, r.queda_lucro, r.vermelho_h), (40.0, 0.4, 1.0));
        assert_eq!(r.recusa.as_deref(), Some("a pior perda é 40× o ganho médio"));
        assert_eq!(r.alertas, ["o lucro caiu 40% da conta do pico ao fundo"]);
        assert!(moedas_boas(&fs, 8_000_000).is_empty());
    }
}
