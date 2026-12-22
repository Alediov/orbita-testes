//! O teste no passado (aproximado) do Favorito e do Azarão: os mercados que o observatório leu, com o preço de cada dia
//! antes do fim e 1 centavo de deslize.

use super::calibracao::{DIAS, Encerrado};
use super::conta::{APOSTA, Conta, Posicao, Preco};
use super::leitura::do_lado;
use super::{AZ_DIAS, AZ_MAX, AZ_MIN, FAV_DIAS, FAV_MAX};
use crate::conta::{Cdi, Resumo};
use crate::janelas::{Contra, janelas};
use crate::num::{arred_int, menor};
use crate::tempo::DIA;
use indexmap::IndexMap;
use serde_json::{Value, json};

const DESLIZE: f64 = 0.01;

/// O que cada versão com teste no passado compra: a faixa de preço e quantos dias antes do fim.
#[derive(Clone, Copy)]
pub struct Regra {
    de: f64,
    ate: f64,
    dias: i64,
}

impl Regra {
    pub fn da_versao(id: &str) -> Option<Self> {
        let favorito = |de| Some(Regra { de, ate: FAV_MAX, dias: FAV_DIAS });
        match id {
            "fav90" => favorito(0.90),
            "fav95" => favorito(0.95),
            "azarao" => Some(Regra { de: AZ_MIN, ate: AZ_MAX, dias: AZ_DIAS }),
            _ => None,
        }
    }

    /// (quando, o lado, o preço pago) do primeiro dia em que um lado está na faixa.
    fn entrada(&self, m: &Encerrado) -> Option<(i64, usize, f64)> {
        (1..=self.dias).rev().find_map(|k| {
            let p = m.preco(k)?;
            let lado = [0, 1].into_iter().find(|l| (self.de..=self.ate).contains(&do_lado(p, *l)))?;
            Some((m.fim - k * DIA, lado, menor(0.999, do_lado(p, lado) + DESLIZE)))
        })
    }
}

pub fn simular(unicos: &IndexMap<&str, &Encerrado>, regra: Regra, cdi: &Cdi, ano: f64) -> Value {
    let uma = |(id, m): (&&str, &&Encerrado)| regra.entrada(m).map(|(t, lado, pago)| (t, id.to_string(), lado, pago));
    let mut entradas: Vec<(i64, String, usize, f64)> = unicos.iter().filter_map(uma).collect();
    entradas.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let Some(primeira) = entradas.first() else { return Value::Null };
    let ini = primeira.0;
    let fim = entradas.iter().map(|e| unicos[e.1.as_str()].fim).max().unwrap_or(ini);
    let mut c = Conta::nova(ini);
    let mut pendentes = entradas.into_iter().peekable();
    for dia in (ini..=fim + DIA).step_by(DIA as usize) {
        let acabou = |p: &Posicao| unicos[p.mid.as_str()].fim <= dia;
        let (acabadas, abertas) = std::mem::take(&mut c.pos).into_iter().partition(|x| acabou(&x.1));
        c.pos = abertas;
        let acabadas: IndexMap<String, Posicao> = acabadas;
        for p in acabadas.values() {
            c.resolver(p, do_lado(unicos[p.mid.as_str()].o as f64, p.lado));
        }
        while let Some((t, mid, lado, pago)) = pendentes.next_if(|e| e.0 <= dia) {
            if c.caixa >= APOSTA {
                let cat = unicos[mid.as_str()].cat.clone();
                let preco = Preco { cotas: APOSTA / pago, medio: pago, melhor: pago - DESLIZE };
                c.comprar(Posicao { mid, lado, cat, ..Default::default() }, preco, t, 0.0);
            }
        }
        for p in c.pos.values_mut() {
            let m = unicos[p.mid.as_str()];
            if let Some(preco) = m.preco(arred_int((m.fim - dia) as f64 / DIA as f64)) {
                p.marcar(do_lado(preco, p.lado));
            }
        }
        c.curva.marcar(dia, c.valor());
    }
    let nota = format!(
        "Aproximado: {} mercados encerrados dos últimos {DIAS} dias que o observatório já leu, o preço de cada dia (histórico de 12 em 12 h) e 1 centavo de deslize; sem taxas.",
        unicos.len()
    );
    let r = Resumo { nota: Some(nota), extra: Some(c.extra()), ..c.curva.resumo().no_periodo(ini, fim, true) };
    let contra_o_cdi = janelas(&r.serie, &Contra::Cdi(cdi, ano)).map(|j| j.contra_cdi());
    let mut out = json!(r.com_metricas(cdi, ano));
    out["janelas"] = contra_o_cdi.unwrap_or_default();
    out
}

#[cfg(test)]
mod testes {
    use super::super::calibracao::testes::encerrado;
    use super::*;

    #[test]
    fn o_favorito_ganha_pouco_e_perde_a_aposta() {
        let fim = 1_795_000_000_000;
        let ms = [
            encerrado(fim, 920, 1, "Esportes", 1, "a"),
            encerrado(fim + DIA, 60, 0, "Política", 1, "b"), // o "Não" a 94%
            encerrado(fim + 2 * DIA, 910, 0, "Cripto", 1, "c"),
            encerrado(fim, 500, 1, "Cripto", 1, "d"),
        ];
        let unicos: IndexMap<&str, &Encerrado> = ["a", "b", "c", "d"].into_iter().zip(&ms).collect();
        let r = simular(&unicos, Regra::da_versao("fav90").unwrap(), &Cdi::new(), 0.1);
        let ganho = 20.0 / 0.93 + 20.0 / 0.95 - 60.0;
        assert!((r["retorno"].as_f64().unwrap() - ganho / 1000.0).abs() < 1e-6, "{r}");
        assert_eq!((&r["extra"]["ganhas"], &r["extra"]["posicoes"]), (&json!(2), &json!(3)));
        assert!(Regra::da_versao("seguir").is_none());
        assert_eq!(simular(&IndexMap::new(), Regra::da_versao("azarao").unwrap(), &Cdi::new(), 0.1), Value::Null);
    }
}
