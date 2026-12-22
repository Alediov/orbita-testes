//! As velas de 1 h dos últimos dias que o robô guarda: para os sinais, a oscilação de um dia e a calma das últimas 24 h.

use crate::num::{arred, maior, menor, pot, soma};
use crate::tempo::{DIA, HORA};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// Os dias guardados (o rompimento de 7 dias precisa de um pouco mais).
const DIAS: i64 = 9;
/// Os dias da oscilação diária.
pub const OSCILACAO_DIAS: i64 = 7;
/// A oscilação de um dia sem 24 h de dados.
pub const OSCILACAO_PADRAO: f64 = 0.025;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hora {
    pub alta: f64,
    pub baixa: f64,
    pub fecho: f64,
    /// None nas guardadas antes de o volume entrar
    pub volume: Option<f64>,
}

/// O começo da hora (ms) → a vela.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Horas(pub BTreeMap<i64, Hora>);

pub fn hora_de(t: i64) -> i64 {
    t.div_euclid(HORA) * HORA
}

impl Horas {
    /// Junta uma vela (de 1 h ou menos) na hora dela.
    pub fn guardar(&mut self, t: i64, alta: f64, baixa: f64, fecho: f64, volume: f64) {
        let nova = |antes: Option<&Hora>| Hora {
            alta: antes.map_or(alta, |x| maior(x.alta, alta)),
            baixa: antes.map_or(baixa, |x| menor(x.baixa, baixa)),
            fecho,
            volume: Some(arred(antes.and_then(|x| x.volume).unwrap_or(0.0) + volume, 6)),
        };
        let h = hora_de(t);
        let v = nova(self.0.get(&h));
        self.0.insert(h, v);
        if self.0.len() as i64 > DIAS * 24 + 4 {
            self.0 = self.0.split_off(&(t - DIAS * DIA));
        }
    }

    /// O desvio dos retornos de hora em hora dos últimos 7 dias × √24.
    pub fn oscilacao_do_dia(&self, t: i64) -> Option<f64> {
        let cs: Vec<f64> = self.0.range(t - OSCILACAO_DIAS * DIA..).map(|x| x.1.fecho).collect();
        let rs: Vec<f64> = cs.windows(2).filter(|w| w[0] > 0.0 && w[1] > 0.0).map(|w| (w[1] / w[0]).ln()).collect();
        if rs.len() < 24 {
            return None;
        }
        let m = soma(rs.iter().copied()) / rs.len() as f64;
        Some((soma(rs.iter().map(|r| pot(r - m, 2.0))) / (rs.len() - 1) as f64).sqrt() * 24f64.sqrt())
    }

    /// O vai e vem das últimas 24 h (máxima − mínima), sobre o preço.
    pub fn vai_e_vem(&self, t: i64, px: f64) -> Option<f64> {
        let mut dia = self.0.range(t - DIA + HORA..).map(|x| x.1).peekable();
        if dia.peek().is_none() || px <= 0.0 {
            return None;
        }
        let (alta, baixa) =
            dia.fold((f64::NEG_INFINITY, f64::INFINITY), |(a, b), x| (maior(a, x.alta), menor(b, x.baixa)));
        Some((alta - baixa) / px)
    }
}

impl Serialize for Hora {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let Hora { alta, baixa, fecho, volume } = *self;
        match volume {
            Some(v) => [alta, baixa, fecho, v].serialize(s),
            None => [alta, baixa, fecho].serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Hora {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match Vec::<f64>::deserialize(d)?[..] {
            [alta, baixa, fecho] => Ok(Hora { alta, baixa, fecho, volume: None }),
            [alta, baixa, fecho, v] => Ok(Hora { alta, baixa, fecho, volume: Some(v) }),
            _ => Err(serde::de::Error::custom("uma hora tem 3 ou 4 números")),
        }
    }
}

/// Um mapa por instante. As chaves vão como texto, e à mão: o `flatten` do serde não lê chaves de número.
pub mod por_instante {
    use super::*;

    pub fn serialize<S: Serializer, T: Serialize>(m: &BTreeMap<i64, T>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(m.iter().map(|(k, v)| (k.to_string(), v)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<BTreeMap<i64, T>, D::Error> {
        let m = BTreeMap::<String, T>::deserialize(d)?;
        m.into_iter().map(|(k, v)| Ok((k.parse().map_err(serde::de::Error::custom)?, v))).collect()
    }
}

impl Serialize for Horas {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        por_instante::serialize(&self.0, s)
    }
}

impl<'de> Deserialize<'de> for Horas {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        por_instante::deserialize(d).map(Horas)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn junta_os_minutos_na_hora() {
        let mut h = Horas::default();
        h.guardar(HORA, 10.0, 9.0, 9.5, 1.0);
        h.guardar(HORA + 60_000, 11.0, 9.2, 10.5, 2.0);
        assert_eq!(h.0[&HORA], Hora { alta: 11.0, baixa: 9.0, fecho: 10.5, volume: Some(3.0) });
        assert_eq!((h.vai_e_vem(2 * HORA, 10.0), h.oscilacao_do_dia(2 * HORA)), (Some(0.2), None));
        let texto = serde_json::to_string(&h).unwrap();
        assert_eq!(texto, r#"{"3600000":[11.0,9.0,10.5,3.0]}"#);
        assert_eq!(serde_json::from_str::<Horas>(&texto).unwrap(), h);
        for k in 0..300 {
            h.guardar(k * HORA, 10.0, 9.0, 9.5, 0.0);
        }
        assert!(h.0.len() <= 220);
    }
}
