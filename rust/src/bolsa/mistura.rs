//! A conta que divide o dinheiro em partes iguais entre outras contas e volta às partes iguais toda segunda.

use crate::conta::{CAPITAL, Curva};
use crate::num::soma;
use crate::tempo::{DIA, Dia, dia_da_semana, dia_num, ms_do_dia, ordinal};
use std::collections::BTreeMap;

/// Uma parte: o patrimônio dela no fim de cada dia e quanto custa trocar um dólar dela.
pub struct Parte {
    pub dias: BTreeMap<Dia, f64>,
    pub custo: f64,
}

impl Parte {
    pub fn nova(serie: impl IntoIterator<Item = (impl AsRef<str>, f64)>, custo: f64) -> Self {
        Parte { dias: serie.into_iter().map(|(d, v)| (ordinal(d.as_ref()), v)).collect(), custo }
    }

    /// No fim do dia (sem ponto, vale o de antes).
    fn em(&self, d: Dia) -> Option<f64> {
        self.dias.range(..=d).next_back().map(|x| *x.1)
    }

    /// O patrimônio antes do dia `d`: no primeiro dia, o dinheiro do começo.
    fn antes(&self, d: Dia) -> Option<f64> {
        self.dias.range(..d).next_back().map(|x| *x.1).or_else(|| self.dias.contains_key(&d).then_some(CAPITAL))
    }
}

/// A conta de `ini` a `fim` (ms). None se alguma parte ainda não existia.
pub fn misturar(partes: &[Parte], ini: i64, fim: i64) -> Option<Curva> {
    let (de, ate) = (dia_num(ini), dia_num(fim));
    let mut antes: Vec<f64> = partes.iter().map(|p| p.antes(de)).collect::<Option<_>>()?;
    let n = partes.len() as f64;
    let mut tem = vec![CAPITAL / n; partes.len()];
    let mut curva = Curva::nova(ini);
    for d in de..=ate {
        for ((v, antes), p) in tem.iter_mut().zip(&mut antes).zip(partes) {
            let agora = p.em(d)?;
            if *antes > 0.0 {
                *v *= agora / *antes;
            }
            *antes = agora;
        }
        // a troca é no fim da segunda; a de hoje, com o dia ainda aberto, fica para quando ele fechar
        if dia_da_semana(d) == 0 && d > de && d < ate {
            let alvo = soma(tem.iter().copied()) / n;
            let custos: Vec<f64> = tem.iter().zip(partes).map(|(v, p)| (alvo - v).abs() * p.custo).collect();
            custos.iter().for_each(|c| curva.operou(*c));
            let alvo = alvo - soma(custos) / n;
            tem.fill(alvo);
        }
        curva.marcar((ms_do_dia(d) + DIA - 1).min(fim), soma(tem.iter().copied()));
    }
    Some(curva)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::iso;

    fn parte(de: Dia, valores: &[f64], custo: f64) -> Parte {
        Parte::nova(valores.iter().zip(de..).map(|(v, d)| (iso(d), *v)), custo)
    }

    #[test]
    fn volta_a_partes_iguais_na_segunda() {
        // 21/12/2026 é uma segunda
        let sabado = ordinal("2026-12-19");
        assert_eq!(dia_da_semana(sabado), 5);
        let sobe = parte(sabado, &[1000.0, 1000.0, 2000.0, 4000.0], 0.001);
        let fica = parte(sabado, &[1000.0; 4], 0.001);
        let fim = ms_do_dia(sabado + 3) + 1000;
        let c = misturar(&[sobe, fica], ms_do_dia(sabado) + 1000, fim).unwrap();
        // na segunda: 1.000 e 500; trocou 250 em cada, a 0,1%; na terça a metade dobrou
        let depois = 1500.0 - 0.5;
        assert!((c.ultimo - depois * 1.5).abs() < 1e-9, "{}", c.ultimo);
        assert_eq!((c.ops, c.taxas, c.serie.len()), (2, 0.5, 4));
    }

    #[test]
    fn comeca_no_meio_e_nao_inventa_o_que_nao_existia() {
        let a = parte(100, &[1000.0, 1100.0, 1210.0], 0.0);
        let c = misturar(&[a], ms_do_dia(101), ms_do_dia(102) + 1).unwrap();
        assert!((c.ultimo - 1210.0).abs() < 1e-9);
        assert!(misturar(&[parte(100, &[1000.0], 0.0)], ms_do_dia(99), ms_do_dia(100)).is_none());
    }
}
