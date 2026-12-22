//! O teste no passado cortado em janelas, cada uma contra a referência do MESMO período: mostra se o resultado depende
//! de um mês de sorte.

use crate::conta::{Cdi, CdiDoDia};
use crate::num::{arred, mediana};
use crate::tempo::{Dia, iso, ordinal};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const DIAS: i64 = 30;
pub const PASSO: i64 = 7;
const LISTA: usize = 30;

/// Contra o que uma conta é comparada.
pub enum Contra<'a> {
    /// a série do BC e a taxa ao ano para os dias fora dela
    Cdi(&'a Cdi, f64),
    /// a moeda parada, com a conta medida nela
    Parada,
    /// a série de outra conta
    Regua(&'a [(String, f64)]),
}

/// O dia em que a janela começa, o retorno da conta e o da referência.
type Janela = (String, f64, f64);

pub struct Janelas {
    lista: Vec<Janela>,
    pior: Janela,
    melhor: Janela,
    vence: usize,
    mediana: Option<f64>,
}

fn por_dia(serie: &[(String, f64)]) -> BTreeMap<Dia, f64> {
    serie.iter().map(|(d, v)| (ordinal(d), *v)).collect()
}

/// Janelas de 30 dias, uma começando a cada 7. None com menos de uma inteira.
pub fn janelas(serie: &[(String, f64)], contra: &Contra) -> Option<Janelas> {
    let pontos = por_dia(serie);
    let (ini, fim) = (*pontos.keys().next()?, *pontos.keys().next_back()?);
    let regua = if let Contra::Regua(r) = contra { por_dia(r) } else { BTreeMap::new() };
    // dia sem ponto: vale o de antes
    let valor = |p: &BTreeMap<Dia, f64>, d: Dia| p.range(ini..=d).next_back().map(|x| *x.1);
    let referencia: Box<dyn Fn(Dia, Dia) -> Option<f64>> = match contra {
        Contra::Cdi(cdi, ano) => {
            let do_dia = CdiDoDia::novo(cdi, *ano);
            Box::new(move |a, b| Some((a..b).fold(1.0, |i, d| i * (1.0 + do_dia.taxa(d))) - 1.0))
        }
        Contra::Parada => Box::new(|_, _| Some(0.0)),
        Contra::Regua(_) => Box::new(|a, b| {
            let vale = |d| valor(&regua, d).filter(|v| *v != 0.0);
            Some(vale(b)? / vale(a)? - 1.0)
        }),
    };
    let lista: Vec<Janela> = (ini..=fim - DIAS)
        .step_by(PASSO as usize)
        .filter_map(|a| {
            let (va, vb) = (valor(&pontos, a)?, valor(&pontos, a + DIAS)?);
            let retorno = if va > 0.0 { vb / va - 1.0 } else { -1.0 };
            Some((iso(a), arred(retorno, 6), arred(referencia(a, a + DIAS)?, 6)))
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
    Some(Janelas {
        pior: pior.clone(),
        melhor: melhor.clone(),
        vence: lista.iter().filter(|x| x.1 > x.2).count(),
        mediana: mediana(&rets).map(|x| arred(x, 6)),
        lista,
    })
}

impl Janelas {
    fn json(&self, uma: impl Fn(&Janela) -> Value) -> Value {
        json!({"dias": DIAS, "passo": PASSO, "n": self.lista.len(), "mediana": self.mediana,
               "pior": uma(&self.pior), "melhor": uma(&self.melhor),
               "lista": self.lista[self.lista.len().saturating_sub(LISTA)..]})
    }

    /// Contra o CDI.
    pub fn contra_cdi(&self) -> Value {
        let mut out = self.json(|x| json!({"de": x.0, "retorno": x.1, "cdi": x.2}));
        out["venceCdi"] = json!(self.vence);
        out
    }

    /// Contra a referência `id` ("cdi" leva também os nomes de campo do [`Self::contra_cdi`]).
    pub fn contra(&self, id: &str, nome: &str) -> Value {
        let cdi = id == "cdi";
        let mut out = self.json(|x| {
            let mut j = json!({"de": x.0, "retorno": x.1, "ref": x.2});
            if cdi {
                j["cdi"] = json!(x.2);
            }
            j
        });
        out["contra"] = json!({"id": id, "nome": nome});
        out["vence"] = json!(self.vence);
        if cdi {
            out["venceCdi"] = json!(self.vence);
        }
        out
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contra_outra_conta() {
        let serie = |r: f64, de: Dia| -> Vec<(String, f64)> {
            (de..45).map(|d| (iso(d), 1000.0 * (1.0 + r * d as f64))).collect()
        };
        let (conta, regua) = (serie(0.002, 0), serie(0.001, 0));
        let j = janelas(&conta, &Contra::Regua(&regua)).unwrap().contra("x", "X");
        assert_eq!((&j["n"], &j["vence"], &j["pior"]["ref"]), (&json!(3), &json!(3), &json!(0.029586)));
        // sem a referência no começo da janela, ela não conta
        let j = janelas(&conta, &Contra::Regua(&serie(0.001, 5))).unwrap();
        assert_eq!(j.lista.len(), 2);
        assert!(janelas(&conta, &Contra::Regua(&[])).is_none() && janelas(&conta[..30], &Contra::Parada).is_none());
    }
}
