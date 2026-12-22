//! O preço e o delta de uma opção pela fórmula de Black-Scholes, sem juros. O tempo em anos; a volatilidade em fração
//! ao ano.

use super::Lado;
use crate::num::{maior, pot, soma};
use crate::tempo::{DIA, HORA};

pub const ANO: f64 = (365 * DIA) as f64;

unsafe extern "C" {
    /// A da libm do sistema, a mesma do Python: a biblioteca do Rust ainda não tem uma estável.
    safe fn erf(x: f64) -> f64;
}

/// A chance de uma normal padrão ficar abaixo de `x`.
fn normal(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / 2f64.sqrt()))
}

/// Uma opção como a fórmula a vê: o preço da moeda, o strike, o tempo, a volatilidade e o lado.
#[derive(Clone, Copy, Debug)]
pub struct Contrato {
    pub s: f64,
    pub k: f64,
    pub anos: f64,
    pub vol: f64,
    pub lado: Lado,
}

impl Contrato {
    fn vencido(&self) -> bool {
        self.anos <= 0.0 || self.vol <= 0.0 || self.s <= 0.0 || self.k <= 0.0
    }

    fn d1(&self) -> f64 {
        ((self.s / self.k).ln() + 0.5 * self.vol * self.vol * self.anos) / (self.vol * self.anos.sqrt())
    }

    /// O preço por unidade da moeda (US$).
    pub fn preco(&self) -> f64 {
        let (s, k) = (self.s, self.k);
        if self.vencido() {
            return maior(if self.lado == Lado::Put { k - s } else { s - k }, 0.0);
        }
        let d1 = self.d1();
        let call = s * normal(d1) - k * normal(d1 - self.vol * self.anos.sqrt());
        maior(0.0, if self.lado == Lado::Put { call - s + k } else { call })
    }

    /// O delta sem o sinal: mais ou menos a chance de terminar valendo alguma coisa.
    pub fn delta(&self) -> f64 {
        let put = self.lado == Lado::Put;
        if self.vencido() {
            let dentro = if put { self.s < self.k } else { self.s > self.k };
            return f64::from(u8::from(dentro));
        }
        let n = normal(self.d1());
        if put { (n - 1.0).abs() } else { n.abs() }
    }
}

/// Um número por hora, sem buraco na lista (0 = sem dado): os preços de fechamento ou o DVOL.
#[derive(Clone, Debug, Default)]
pub struct Horas {
    primeira: i64,
    valores: Vec<f64>,
}

impl Horas {
    /// De (instante, valor) em qualquer ordem; no instante repetido vale o último.
    pub fn novas(pontos: &[(i64, f64)]) -> Self {
        let hora = |t: i64| t.div_euclid(HORA);
        let Some(primeira) = pontos.iter().map(|x| hora(x.0)).min() else { return Horas::default() };
        let mut valores = vec![];
        for (t, v) in pontos {
            let i = (hora(*t) - primeira) as usize;
            if i >= valores.len() {
                valores.resize(i + 1, 0.0);
            }
            valores[i] = *v;
        }
        Horas { primeira, valores }
    }

    /// Uma por hora desde `inicio`.
    pub fn seguidas(inicio: i64, valores: Vec<f64>) -> Self {
        Horas { primeira: inicio.div_euclid(HORA), valores }
    }

    /// O valor da hora em que `t` cai.
    pub fn em(&self, t: i64) -> Option<f64> {
        let i = usize::try_from(t.div_euclid(HORA) - self.primeira).ok()?;
        self.valores.get(i).copied().filter(|v| *v != 0.0)
    }

    /// (instante, valor) das horas com dado.
    pub fn pontos(&self) -> impl Iterator<Item = (i64, f64)> {
        let com_hora = self.valores.iter().enumerate().map(|(i, v)| ((self.primeira + i as i64) * HORA, *v));
        com_hora.filter(|x| x.1 != 0.0)
    }

    pub fn vazia(&self) -> bool {
        self.valores.is_empty()
    }

    pub fn inicio(&self) -> Option<i64> {
        (!self.vazia()).then_some(self.primeira * HORA)
    }

    pub fn ultimo(&self) -> Option<f64> {
        self.pontos().last().map(|x| x.1)
    }

    /// As duas juntas; na hora repetida vale a `outra`.
    pub fn com(&self, outra: &Horas) -> Horas {
        Horas::novas(&self.pontos().chain(outra.pontos()).collect::<Vec<_>>())
    }

    /// A volatilidade ao ano dos últimos `dias` até `t`, de hora em hora; None com poucas horas.
    pub fn volatilidade(&self, t: i64, dias: i64) -> Option<f64> {
        /// uma semana
        const MIN_HORAS: f64 = 168.0;
        let precos: Vec<Option<f64>> = (0..=dias * 24).rev().map(|i| self.em(t - i * HORA)).collect();
        let retornos: Vec<f64> = precos.windows(2).filter_map(|x| Some((x[1]? / x[0]?).ln())).collect();
        let n = retornos.len() as f64;
        if n < MIN_HORAS.min((dias * 24) as f64 * 0.8) {
            return None;
        }
        let media = soma(retornos.iter().copied()) / n;
        let v = (soma(retornos.iter().map(|x| pot(x - media, 2.0))) / (n - 1.0) * 24.0 * 365.0).sqrt();
        (v > 0.0).then_some(v)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn preco_e_delta() {
        let c = |lado| Contrato { s: 100.0, k: 90.0, anos: 0.25, vol: 0.5, lado };
        let (put, call) = (c(Lado::Put), c(Lado::Call));
        assert!((call.preco() - put.preco() - 10.0).abs() < 1e-9); // paridade
        assert!((call.delta() + put.delta() - 1.0).abs() < 1e-12);
        let vencida = Contrato { anos: 0.0, s: 80.0, ..put };
        assert_eq!((vencida.preco(), vencida.delta()), (10.0, 1.0));
        assert_eq!(Contrato { s: 95.0, ..vencida }.preco(), 0.0);
    }

    #[test]
    fn de_hora_em_hora() {
        let h = Horas::novas(&[(5 * HORA, 5.0), (3 * HORA, 3.0)]);
        assert_eq!([2, 3, 4, 5, 6].map(|i| h.em(i * HORA + 1)), [None, Some(3.0), None, Some(5.0), None]);
        let junta = h.com(&Horas::novas(&[(2 * HORA, 2.0), (5 * HORA, 9.0)]));
        assert_eq!((junta.inicio(), junta.ultimo(), junta.pontos().count()), (Some(2 * HORA), Some(9.0), 3));
        let zigue: Vec<_> = (0..200).map(|i| (i * HORA, if i % 2 == 0 { 100.0 } else { 101.0 })).collect();
        let v = Horas::novas(&zigue).volatilidade(199 * HORA, 7).unwrap();
        assert!((v - 1.01f64.ln() * (24.0f64 * 365.0).sqrt()).abs() < 0.01);
        assert!(Horas::novas(&zigue[..100]).volatilidade(99 * HORA, 7).is_none());
    }
}
