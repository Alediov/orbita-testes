//! O que as ligas da Evolução têm em comum: as notas de cada semana, a campeã e as contas da nota.

use crate::genetica::Genes;
use crate::num::{arred, maior, media};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A nota (retorno − ½ pior queda), o retorno e a pior queda de uma semana.
pub type Nota = (f64, f64, f64);

/// As notas de uma versão, pela semana.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Notas(IndexMap<String, Nota>);

impl Notas {
    pub fn por(&mut self, semana: i64, nota: Nota) {
        self.0.insert(semana.to_string(), nota);
    }

    pub fn vazias(&self) -> bool {
        self.0.is_empty()
    }

    pub fn da_semana(&self, w: i64) -> Option<f64> {
        self.0.get(&w.to_string()).map(|x| x.0)
    }

    pub fn em_ordem(&self) -> Vec<(i64, Nota)> {
        let mut v: Vec<_> = self.0.iter().filter_map(|(w, x)| Some((w.parse().ok()?, *x))).collect();
        v.sort_by_key(|x| x.0);
        v
    }

    /// Fica com as últimas `quantas`.
    pub fn cortar(&mut self, quantas: usize) {
        let v = self.em_ordem();
        self.0 = v[v.len().saturating_sub(quantas)..].iter().map(|(w, x)| (w.to_string(), *x)).collect();
    }

    /// A média das últimas `quantas`.
    pub fn media(&self, quantas: usize) -> Option<f64> {
        let ns: Vec<f64> = self.em_ordem().iter().map(|x| x.1.0).collect();
        let ult = &ns[ns.len().saturating_sub(quantas)..];
        (!ult.is_empty()).then(|| arred(media(ult), 5))
    }

    /// 1 = venceu o controle em todas as semanas; −1 = perdeu em todas; 0 = nem uma coisa nem outra; None = falta nota.
    pub fn venceu(&self, controle: &Notas, semanas: &[i64]) -> Option<i8> {
        let pares: Vec<(f64, f64)> =
            semanas.iter().map(|w| self.da_semana(*w).zip(controle.da_semana(*w))).collect::<Option<_>>()?;
        if pares.is_empty() {
            None
        } else if pares.iter().all(|(a, b)| a > b) {
            Some(1)
        } else if pares.iter().all(|(a, b)| a < b) {
            Some(-1)
        } else {
            Some(0)
        }
    }

    /// `[[semana, nota, retorno, queda]…]`, como o app lê.
    pub fn json(&self) -> Value {
        self.em_ordem().iter().map(|(w, (a, b, c))| json!([w, a, b, c])).collect()
    }

    /// `[[semana, nota, nota do controle]…]`
    pub fn contra(&self, controle: &Notas) -> Value {
        self.em_ordem().iter().map(|(w, v)| json!([w, v.0, controle.da_semana(*w)])).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Campea {
    pub id: String,
    pub nome: String,
    pub desde: i64,
    pub genes: Genes,
    pub semana: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ate: Option<i64>,
}

/// O que a versão fez no laboratório, antes de entrar na liga.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ProvaDoLab {
    pub nota: Option<f64>,
    pub val: Option<f64>,
}

/// Sem nota = a pior de todas.
pub fn n(x: Option<f64>) -> f64 {
    x.unwrap_or(f64::NEG_INFINITY)
}

pub fn pior_queda(vals: &[f64]) -> f64 {
    let (mut pico, mut q) = (vals[0], 0.0);
    for &v in vals {
        pico = maior(pico, v);
        q = maior(q, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
    }
    q
}

/// Deixa só os últimos `max`.
pub fn cortar<T>(v: &mut Vec<T>, max: usize) {
    let sobra = v.len().saturating_sub(max);
    v.drain(..sobra);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn notas_da_semana() {
        let de = |xs: &[(i64, f64)]| {
            let mut n = Notas::default();
            xs.iter().for_each(|(w, x)| n.por(*w, (*x, 0.0, 0.0)));
            n
        };
        let (a, c) = (de(&[(11, 0.3), (9, 0.1), (10, 0.2)]), de(&[(9, 0.0), (10, 0.1), (11, 0.4)]));
        assert_eq!((a.media(2), a.media(9), Notas::default().media(4)), (Some(0.25), Some(0.2), None));
        assert_eq!(
            (a.venceu(&c, &[9, 10]), a.venceu(&c, &[10, 11]), a.venceu(&c, &[11])),
            (Some(1), Some(0), Some(-1))
        );
        assert_eq!((a.venceu(&c, &[8]), a.venceu(&c, &[])), (None, None));
        assert_eq!(pior_queda(&[10.0, 12.0, 9.0, 13.0]), 0.25);
    }
}
