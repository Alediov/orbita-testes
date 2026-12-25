//! Várias partidas: a mesma versão começada do zero em cada dia do passado, 30 dias de cada vez. O teste ao vivo é uma
//! partida só, e o dia em que ela começou pesa muito (docs/regras/partidas.md).

use crate::conta::{Cdi, CdiDoDia};
use crate::num::{arred, mediana, primeiro_maior};
use crate::tempo::{DIA, dia_num, iso};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const DIAS: i64 = 30;
/// Com menos partidas que isso, não há o que dizer.
const MINIMO: usize = 10;

/// O retorno de cada partida, uma por dia a partir de `de` (None: a versão não tinha como começar naquele dia).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Partidas {
    de: i64,
    r: Vec<Option<f64>>,
}

/// versão → as partidas dela
pub type DasVersoes = IndexMap<String, Partidas>;

/// Contra o que as partidas são comparadas.
pub enum Contra<'a> {
    /// a série do BC e a taxa ao ano para os dias fora dela
    Cdi(&'a Cdi, f64),
    /// a moeda parada, com a conta medida nela
    Parada,
    /// as partidas de outra versão, começadas nos mesmos dias
    Regua(&'a Partidas),
}

/// Os começos entre `ini` e `fim` (ms): um por dia, com os 30 dias inteiros antes de `fim`.
pub fn comecos(ini: i64, fim: i64) -> impl Iterator<Item = (i64, i64)> {
    (ini..=fim - DIAS * DIA).step_by(DIA as usize).map(|a| (a, a + DIAS * DIA))
}

impl Partidas {
    /// `conta` devolve o retorno da versão começada do zero no 1º instante e parada no 2º.
    pub fn jogar(ini: i64, fim: i64, conta: impl Fn(i64, i64) -> Option<f64>) -> Self {
        let r = comecos(ini, fim).map(|(a, b)| conta(a, b));
        Partidas::de_retornos(ini, r)
    }

    pub fn de_retornos(ini: i64, r: impl Iterator<Item = Option<f64>>) -> Self {
        Partidas { de: dia_num(ini), r: r.map(|x| x.map(|x| arred(x, 5))).collect() }
    }

    fn no_dia(&self, d: i64) -> Option<f64> {
        *self.r.get(usize::try_from(d - self.de).ok()?)?
    }

    /// A mediana, a pior, a melhor e quantas venceram a referência `id`. None com poucas partidas.
    pub fn contra(&self, contra: &Contra, id: &str, nome: &str) -> Option<Value> {
        let da_referencia: Box<dyn Fn(i64) -> Option<f64>> = match contra {
            Contra::Cdi(cdi, ano) => {
                let do_dia = CdiDoDia::novo(cdi, *ano);
                Box::new(move |d| Some((d..d + DIAS).fold(1.0, |i, x| i * (1.0 + do_dia.taxa(x))) - 1.0))
            }
            Contra::Parada => Box::new(|_| Some(0.0)),
            Contra::Regua(p) => Box::new(|d| p.no_dia(d)),
        };
        let dias = self.de..self.de + self.r.len() as i64;
        let lista: Vec<(i64, f64, f64)> = dias.filter_map(|d| Some((d, self.no_dia(d)?, da_referencia(d)?))).collect();
        if lista.len() < MINIMO {
            return None;
        }
        let retornos: Vec<f64> = lista.iter().map(|x| x.1).collect();
        let uma = |x: &(i64, f64, f64)| json!({"de": iso(x.0), "retorno": x.1, "ref": arred(x.2, 5)});
        let melhor = primeiro_maior(&lista, |x| x.1)?;
        let pior = primeiro_maior(&lista, |x| -x.1)?;
        Some(json!({
            "dias": DIAS, "n": lista.len(), "de": iso(lista[0].0), "ate": iso(lista[lista.len() - 1].0),
            "mediana": mediana(&retornos).map(|x| arred(x, 5)), "vence": lista.iter().filter(|x| x.1 > x.2).count(),
            "pior": uma(pior), "melhor": uma(melhor), "contra": {"id": id, "nome": nome},
            "inicio": iso(self.de), "retornos": self.r,
        }))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn uma_partida_por_dia_com_os_30_dias_inteiros() {
        let p = Partidas::jogar(DIA / 2, 49 * DIA + DIA / 2, |a, b| {
            assert_eq!(b - a, DIAS * DIA);
            Some((a / DIA) as f64 / 100.0)
        });
        assert_eq!((p.r.len(), p.no_dia(19), p.no_dia(20)), (20, Some(0.19), None));
        let j = p.contra(&Contra::Parada, "ether", "Só o ether").unwrap();
        // a do dia 0 empata com a moeda parada e não conta como vitória
        assert_eq!((&j["n"], &j["vence"], &j["mediana"]), (&json!(20), &json!(19), &json!(0.095)));
        assert_eq!((&j["pior"]["de"], &j["melhor"]["retorno"]), (&json!("1970-01-01"), &json!(0.19)));
    }

    #[test]
    fn a_regua_e_comparada_no_mesmo_dia_e_os_buracos_ficam_de_fora() {
        let p = Partidas { de: 10, r: (0..15).map(|k| (k != 3).then_some(0.02)).collect() };
        let regua = Partidas { de: 12, r: vec![Some(0.01); 11] };
        let j = p.contra(&Contra::Regua(&regua), "x", "X").unwrap();
        assert_eq!((&j["n"], &j["vence"]), (&json!(10), &json!(10)));
        assert!(p.contra(&Contra::Regua(&Partidas { de: 12, r: vec![Some(0.01); 5] }), "x", "X").is_none());
    }

    #[test]
    fn contra_o_cdi_do_mesmo_periodo() {
        let p = Partidas { de: 20_000, r: vec![Some(0.005); 12] };
        let j = p.contra(&Contra::Cdi(&Cdi::new(), 0.149), "cdi", "CDI").unwrap();
        assert_eq!(j["vence"], json!(0)); // ~1,1% em 30 dias
        assert!(j["pior"]["ref"].as_f64().unwrap() > 0.01);
    }
}
