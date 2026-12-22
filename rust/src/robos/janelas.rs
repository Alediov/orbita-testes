//! O teste no passado cortado em janelas, contra o CDI do mesmo período: mostra se o resultado depende de um mês de sorte.

use crate::conta::{Cdi, CdiDoDia};
use crate::num::{arred, mediana};
use crate::tempo::{Dia, iso, ordinal};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const DIAS: i64 = 30;
pub const PASSO: i64 = 7;
const LISTA: usize = 30;

/// Janelas de 30 dias, uma começando a cada 7. None com menos de uma inteira.
pub fn janelas(serie: &[(String, f64)], cdi: &Cdi, cdi_ano: f64) -> Option<Value> {
    let pontos: BTreeMap<Dia, f64> = serie.iter().map(|(d, v)| (ordinal(d), *v)).collect();
    let (ini, fim) = (*pontos.keys().next()?, *pontos.keys().next_back()?);
    // dia sem ponto: vale o de antes
    let valor = |d: Dia| pontos.range(..=d).next_back().map_or(0.0, |x| *x.1);
    let do_dia = CdiDoDia::novo(cdi, cdi_ano);
    let lista: Vec<(String, f64, f64)> = (ini..=fim - DIAS)
        .step_by(PASSO as usize)
        .map(|a| {
            let (va, vb) = (valor(a), valor(a + DIAS));
            let indice: f64 = (a..a + DIAS).fold(1.0, |i, d| i * (1.0 + do_dia.taxa(d)));
            (iso(a), arred(if va > 0.0 { vb / va - 1.0 } else { -1.0 }, 6), arred(indice - 1.0, 6))
        })
        .collect();
    let mut pior = lista.first()?;
    let mut melhor = pior;
    for x in &lista {
        if x.1 < pior.1 {
            pior = x;
        }
        if x.1 > melhor.1 {
            melhor = x;
        }
    }
    let rets: Vec<f64> = lista.iter().map(|x| x.1).collect();
    let uma = |x: &(String, f64, f64)| json!({"de": x.0, "retorno": x.1, "cdi": x.2});
    Some(json!({"dias": DIAS, "passo": PASSO, "n": lista.len(),
        "venceCdi": lista.iter().filter(|x| 1.0 + x.1 > 1.0 + x.2).count(),
        "mediana": mediana(&rets).map(|x| arred(x, 6)), "pior": uma(pior), "melhor": uma(melhor),
        "lista": lista[lista.len().saturating_sub(LISTA)..]}))
}
