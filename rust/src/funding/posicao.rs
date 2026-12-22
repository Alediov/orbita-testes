//! As duas pernas: a moeda no à vista e a mesma quantidade vendida no perpétuo.

use super::dados::Custo;
use crate::num::maior;
use serde::{Deserialize, Serialize};

/// A margem do vendido é reequilibrada fora desta faixa do que deveria ter.
pub const REEQUILIBRIO: (f64, f64) = (0.6, 2.0);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Posicao {
    /// moedas no à vista
    pub qs: f64,
    /// moedas vendidas no perpétuo, o preço da venda e a margem
    pub qp: f64,
    pub margem: f64,
    pub entrada: f64,
    pub caixa: f64,
}

/// O que custou mexer na posição.
pub struct Ajuste {
    pub custo: f64,
    /// a parte da corretora (o resto é deslize)
    pub taxa: f64,
    /// quantas pernas negociou
    pub pernas: i64,
    /// quanto o à vista mudou
    pub dq: f64,
}

impl Posicao {
    pub fn com_caixa(caixa: f64) -> Self {
        Posicao { caixa, ..Default::default() }
    }

    pub fn valor(&self, vista: f64, perp: f64) -> f64 {
        self.caixa + self.qs * vista + self.margem + self.qp * (self.entrada - perp)
    }

    /// Leva as pernas à divisão certa (a mesma quantidade nas duas; margem = vendido ÷ alavancagem) a partir de qualquer
    /// estado: só caixa, desequilibrada ou depois de uma liquidação.
    pub fn montar(&mut self, vista: f64, perp: f64, alav: f64, (cs, cp): (Custo, Custo)) -> Ajuste {
        let v = self.valor(vista, perp);
        let k = vista + perp / alav;
        let (mut q, mut custo) = (v / k, 0.0);
        for _ in 0..4 {
            custo = (q - self.qs).abs() * vista * cs.total + (q - self.qp).abs() * perp * cp.total;
            q = maior(0.0, (v - custo) / k);
        }
        let mudou = |de: f64, preco: f64| i64::from((q - de).abs() * preco > 0.01);
        let a = Ajuste {
            custo,
            taxa: (q - self.qs).abs() * vista * cs.taxa + (q - self.qp).abs() * perp * cp.taxa,
            pernas: mudou(self.qs, vista) + mudou(self.qp, perp),
            dq: q - self.qs,
        };
        *self = Posicao { qs: q, qp: q, entrada: perp, margem: q * perp / alav, caixa: maior(0.0, v - custo - q * k) };
        a
    }

    /// Vende o à vista e recompra o vendido.
    pub fn desmontar(&mut self, vista: f64, perp: f64, (cs, cp): (Custo, Custo)) -> Ajuste {
        let custo = self.qs * vista * cs.total + self.qp * perp * cp.total;
        let a = Ajuste {
            custo,
            taxa: self.qs * vista * cs.taxa + self.qp * perp * cp.taxa,
            pernas: i64::from(self.qs > 0.0) + i64::from(self.qp > 0.0),
            dq: -self.qs,
        };
        *self = Posicao::com_caixa(maior(0.0, self.valor(vista, perp) - custo));
        a
    }

    /// O vendido recebe quando a taxa é positiva e paga quando é negativa.
    pub fn financiar(&mut self, taxa: f64, perp: f64) -> f64 {
        let v = self.qp * perp * taxa;
        self.margem += v;
        v
    }

    /// Liquida o vendido se a máxima da hora alcançou o preço de liquidação. Devolve a margem perdida.
    pub fn liquidar_se(&mut self, maxima: f64, manutencao: f64) -> Option<f64> {
        let preco = (self.margem + self.qp * self.entrada) / (self.qp * (1.0 + manutencao));
        if self.qp <= 0.0 || maxima < preco {
            return None;
        }
        let perda = maior(0.0, self.margem);
        (self.qp, self.margem, self.entrada) = (0.0, 0.0, 0.0);
        Some(perda)
    }

    /// A margem saiu da faixa, ou as pernas diferem.
    pub fn fora_do_ponto(&self, perp: f64, alav: f64) -> bool {
        if self.qs <= 0.0 && self.qp <= 0.0 {
            return false;
        }
        if (self.qs - self.qp).abs() > 1e-9 * maior(1.0, self.qs) {
            return true;
        }
        let alvo = self.qp * perp / alav;
        let r = if alvo > 0.0 { (self.margem + self.qp * (self.entrada - perp)) / alvo } else { 1.0 };
        r < REEQUILIBRIO.0 || r > REEQUILIBRIO.1
    }
}

#[cfg(test)]
mod testes {
    use super::super::dados::custos;
    use super::*;

    #[test]
    fn o_preco_nao_importa() {
        let mut p = Posicao::com_caixa(1000.0);
        let a = p.montar(100.0, 100.0, 1.0, custos("BTC"));
        assert!((p.valor(100.0, 100.0) + a.custo - 1000.0).abs() < 1e-3 && p.caixa < 1e-6 && a.pernas == 2);
        assert!((p.valor(130.0, 130.0) - p.valor(100.0, 100.0)).abs() < 1e-9);
        assert!(!p.fora_do_ponto(110.0, 1.0) && p.fora_do_ponto(126.0, 1.0));
        assert!(p.financiar(0.001, 100.0) > 0.0);
        assert_eq!(p.liquidar_se(150.0, 0.0125), None);
        assert!(p.liquidar_se(200.0, 0.0125).is_some_and(|x| x > 490.0) && p.qp == 0.0 && p.qs > 0.0);
        assert!(p.fora_do_ponto(200.0, 1.0));
    }
}
