//! O Consenso (tools/mercado/agregadas.py): uma conta de US$ 1.000, 3× e 1 min, que só fica posicionada numa moeda quando
//! 2 ou mais carteiras seguidas estão do mesmo lado nela.

use super::estado::Estado;
use crate::conta::CAPITAL;
use crate::num::ou;
use crate::sim::{Conta, Mercado, Operacao, Patrimonio, ResumoCopia, simular};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A parte do patrimônio em cada posição.
pub const FRACAO: f64 = 0.3;
pub const MINIMO: usize = 2;
const ATRASO: i64 = 60_000;
/// Restos menores que isso (em dólares) contam como zero.
const POS_MIN: f64 = 10.0;

#[derive(Serialize, Deserialize)]
pub struct Consenso {
    pub conta: Conta,
    /// carteira → moeda → o lado dela (1 ou −1)
    lados: IndexMap<String, IndexMap<String, i64>>,
    /// moeda → o lado do consenso
    alvo: IndexMap<String, i64>,
    desde: i64,
    pub resumo: Option<ResumoConsenso>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ResumoConsenso {
    #[serde(flatten)]
    pub conta: ResumoCopia,
    #[serde(rename = "consensoAgora")]
    agora: BTreeMap<String, Value>,
    #[serde(rename = "carteirasComPosicao")]
    com_posicao: usize,
}

impl Consenso {
    pub fn novo(inicio: i64) -> Self {
        Consenso {
            conta: Conta::nova(3, ATRASO, CAPITAL, inicio),
            lados: IndexMap::new(),
            alvo: IndexMap::new(),
            desde: inicio,
            resumo: None,
        }
    }

    /// (o lado do consenso numa moeda ou 0, quantas carteiras no lado mais cheio)
    fn lado(&self, moeda: &str) -> (i64, usize) {
        let n = |s: i64| self.lados.values().filter(|por| por.get(moeda) == Some(&s)).count();
        let (compradas, vendidas) = (n(1), n(-1));
        if compradas >= MINIMO && compradas > vendidas {
            (1, compradas)
        } else if vendidas >= MINIMO && vendidas > compradas {
            (-1, vendidas)
        } else {
            (0, compradas.max(vendidas))
        }
    }

    /// Se o consenso numa moeda mudou, a operação da conta.
    fn mudou(&mut self, t: i64, moeda: &str) -> Option<Operacao> {
        let (lado, _) = self.lado(moeda);
        let antes = self.alvo.get(moeda).copied().unwrap_or(0);
        if lado == antes {
            return None;
        }
        if lado == 0 {
            self.alvo.shift_remove(moeda);
        } else {
            self.alvo.insert(moeda.into(), lado);
        }
        let fracao = |s: i64| FRACAO * s as f64;
        Some(Operacao { t, moeda: moeda.into(), pos: fracao(lado), antes: fracao(antes), px: 1.0, passiva: false })
    }

    /// As operações novas de todas as carteiras, em ordem, mudam os lados; cada mudança do consenso vira uma operação.
    fn andar(
        &mut self,
        seguida: impl Fn(&str) -> bool,
        novas: &IndexMap<String, Vec<Operacao>>,
        merc: &Mercado,
        ate: i64,
    ) {
        let mut ops = vec![];
        for e in self.lados.keys().filter(|e| !seguida(e)).cloned().collect::<Vec<_>>() {
            let t = (self.conta.t - ATRASO).max(self.desde);
            for m in self.lados.shift_remove(&e).unwrap_or_default().keys() {
                ops.extend(self.mudou(t, m));
            }
        }
        let mut eventos: Vec<(&str, &Operacao)> =
            novas.iter().flat_map(|(e, ops)| ops.iter().map(|op| (e.as_str(), op))).collect();
        eventos.sort_by_key(|(e, op)| (op.t, *e));
        for (e, op) in eventos {
            let px = ou(merc.preco(&op.moeda, op.t), op.px);
            let por = self.lados.entry(e.into()).or_default();
            if op.pos.abs() * px < POS_MIN {
                por.shift_remove(&op.moeda);
            } else {
                por.insert(op.moeda.clone(), if op.pos > 0.0 { 1 } else { -1 });
            }
            ops.extend(self.mudou(op.t, &op.moeda));
        }
        ops.sort_by_key(|o| o.t);
        simular(&ops, &Patrimonio(vec![(0, 1.0)]), merc, &mut self.conta, ate);
        let de_agora = |(m, s): (&String, &i64)| {
            (m.clone(), json!({"lado": if *s > 0 { "compra" } else { "venda" }, "n": self.lado(m).1}))
        };
        self.resumo = Some(ResumoConsenso {
            conta: self.conta.resumo(Some(merc), ate),
            agora: self.alvo.iter().map(de_agora).collect(),
            com_posicao: self.lados.values().filter(|x| !x.is_empty()).count(),
        });
    }
}

/// Uma rodada da conta do consenso.
pub fn andar(est: &mut Estado, novas: &IndexMap<String, Vec<Operacao>>, merc: &Mercado, ate: i64) {
    let carteiras = &est.carteiras;
    if let Some(c) = &mut est.consenso {
        c.andar(|e| carteiras.contains_key(e), novas, merc, ate);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_com_duas_do_mesmo_lado() {
        let mut c = Consenso::novo(0);
        let op = |t, pos| Operacao { t, moeda: "BTC".into(), pos, px: 100.0, ..Default::default() };
        let novas = IndexMap::from([
            ("0xa".to_string(), vec![op(1, 1.0), op(9, 0.0)]),
            ("0xb".to_string(), vec![op(2, 2.0)]),
            ("0xc".to_string(), vec![op(3, -2.0)]),
        ]);
        let (mut um, mut dois) = (novas.clone(), novas);
        um.values_mut().for_each(|ops| ops.retain(|o| o.t < 9));
        dois.values_mut().for_each(|ops| ops.retain(|o| o.t >= 9));
        c.andar(|_| true, &um, &Mercado::default(), 10);
        assert_eq!((c.lado("BTC"), c.alvo["BTC"]), ((1, 2), 1));
        c.andar(|_| true, &dois, &Mercado::default(), 20);
        assert_eq!((c.lado("BTC"), c.alvo.len()), ((0, 1), 0));
        c.andar(|e| e != "0xb", &IndexMap::new(), &Mercado::default(), 30);
        assert_eq!(c.resumo.unwrap().com_posicao, 1);
    }
}
