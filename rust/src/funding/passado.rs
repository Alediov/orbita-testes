//! Os testes no passado: todas as versões nos últimos 180 dias, e o teste fora da amostra dos limites.

use super::dados::{Dados, horas};
use super::textos::{VERSOES, Versao};
use super::versao::{Conta, semana_de};
use super::{Limites, PADRAO};
use crate::conta::{CAPITAL, Cdi, Resumo, cdi_ano_da_serie};
use crate::num::{arred, primeiro_maior};
use crate::partidas::{DasVersoes, Partidas};
use crate::tempo::{DIA, HORA, dia_de};
use indexmap::IndexMap;
use serde_json::{Value, json};

pub const TREINO: i64 = 56 * DIA;
const MINIMO: i64 = 28 * DIA;
const CDI_PADRAO: f64 = 0.149;
/// (entra, sai) da seletiva
pub const GRADE_SELETIVA: [(f64, f64); 6] =
    [(0.05, 0.0), (0.05, 0.02), (0.10, 0.03), (0.10, 0.05), (0.15, 0.05), (0.20, 0.08)];
/// a diferença do rodízio
pub const GRADE_RODIZIO: [f64; 4] = [0.02, 0.05, 0.10, 0.20];

/// Uma versão de `ini` a `fim`; `antes_de` muda os limites antes de cada hora.
fn andar(v: &'static Versao, d: &Dados, ini: i64, fim: i64, l: Limites, antes_de: impl Fn(i64) -> Limites) -> Resumo {
    let mut c = Conta::nova(v, d, ini, l);
    c.passo(ini);
    for t in horas(ini, fim) {
        c.limites = antes_de(t);
        c.passo(t);
    }
    c.fechar().0.curva.resumo()
}

pub fn no_passado(d: &Dados, ini: i64, fim: i64) -> IndexMap<String, Resumo> {
    let conta = |v| andar(v, d, ini, fim, PADRAO, |_| PADRAO).no_periodo(ini, fim, false);
    VERSOES.iter().map(|v| (v.id.into(), conta(v))).collect()
}

/// Cada versão começada do zero em cada dia do teste no passado.
pub fn varias_partidas(d: &Dados, ini: i64, fim: i64) -> DasVersoes {
    let conta = |v, a, b| Some(andar(v, d, a, b, PADRAO, |_| PADRAO).retorno);
    VERSOES.iter().map(|v| (v.id.into(), Partidas::jogar(ini, fim, |a, b| conta(v, a, b)))).collect()
}

/// Quanto a conta rendeu do fim do dia `a` ao fim do dia `b`.
fn rendeu(serie: &[(String, f64)], a: &str, b: &str) -> f64 {
    let em = |dia: &str| {
        let i = serie.partition_point(|p| p.0.as_str() <= dia);
        i.checked_sub(1).map_or(CAPITAL, |i| serie[i].1)
    };
    em(b) / em(a) - 1.0
}

/// Uma regra e a grade dos limites dela.
struct Grade {
    id: &'static str,
    nome: &'static str,
    limites: Vec<Limites>,
    json: fn(&Limites) -> Value,
}

fn com(mut a: Value, b: Value) -> Value {
    if let (Value::Object(a), Value::Object(b)) = (&mut a, b) {
        a.extend(b);
    }
    a
}

/// A cada segunda escolhe na grade os limites que mais renderam nas 8 semanas anteriores (só com dados de antes) e anda a
/// semana com eles.
pub fn fora_da_amostra(d: &Dados, ini: i64, fim: i64, cdi: &Cdi) -> Value {
    let w0 = semana_de(ini + MINIMO) + 7 * DIA;
    if w0 >= fim - DIA {
        return Value::Null;
    }
    let semanas: Vec<i64> = (w0..fim).step_by((7 * DIA) as usize).collect();
    let grades = [
        Grade {
            id: "seletiva",
            nome: "Seletiva",
            limites: GRADE_SELETIVA.iter().map(|(entra, sai)| Limites { entra: *entra, sai: *sai, ..PADRAO }).collect(),
            json: |l| json!({"entra": l.entra, "sai": l.sai}),
        },
        Grade {
            id: "rodizio",
            nome: "Rodízio",
            limites: GRADE_RODIZIO.iter().map(|dif| Limites { dif: *dif, ..PADRAO }).collect(),
            json: |l| json!({"dif": l.dif}),
        },
    ];
    let regras: Vec<Value> = grades.iter().filter_map(|g| g.testar(d, ini, fim, &semanas, cdi)).collect();
    json!({"aproximado": true, "de": dia_de(w0), "ate": dia_de(fim), "semanas": semanas.len(),
           "treinoDias": TREINO / DIA, "minimoDias": MINIMO / DIA, "regras": regras,
           "nota": "A cada segunda, a regra escolhe na grade os limites que mais renderam nas 8 semanas anteriores (só com dados de antes) e anda a semana com eles. A regra fixa e a melhor da grade são medidas no mesmo período; a melhor da grade foi escolhida olhando para trás (otimista)."})
}

impl Grade {
    fn testar(&self, d: &Dados, ini: i64, fim: i64, semanas: &[i64], cdi: &Cdi) -> Option<Value> {
        let v = VERSOES.iter().find(|v| v.id == self.id)?;
        let padrao = self.limites.iter().position(|l| *l == PADRAO)?;
        let series: Vec<_> = self.limites.iter().map(|l| andar(v, d, ini, fim, *l, |_| *l).serie).collect();
        // (o começo da semana, a escolha, quanto ela rendeu no treino)
        let escolhas: Vec<(i64, usize, f64)> = semanas
            .iter()
            .filter_map(|w| {
                let (a, b) = (dia_de(ini.max(w - TREINO)), dia_de(w - HORA));
                let rets: Vec<f64> = series.iter().map(|s| arred(rendeu(s, &a, &b), 6)).collect();
                // no empate, os limites da regra fixa
                let ordem = std::iter::once(padrao).chain(0..rets.len());
                primeiro_maior(ordem, |i| rets[*i]).map(|i| (*w, i, rets[i]))
            })
            .collect();
        let da_hora = |t: i64| {
            let k = escolhas.iter().rposition(|e| e.0 <= t).unwrap_or(0);
            self.limites[escolhas[k].1]
        };
        let w0 = semanas[0];
        let conta = andar(v, d, w0, fim, self.limites[escolhas[0].1], da_hora)
            .no_periodo(w0, fim, true)
            .com_metricas(cdi, cdi_ano_da_serie(cdi, CDI_PADRAO));
        let (a, b) = (dia_de(w0 - HORA), dia_de(fim));
        let no_periodo: Vec<f64> = series.iter().map(|s| arred(rendeu(s, &a, &b), 6)).collect();
        let exatos: Vec<f64> = series.iter().map(|s| rendeu(s, &a, &b)).collect();
        let melhor = primeiro_maior(0..exatos.len(), |i| exatos[*i])?;
        let json = |i: usize| (self.json)(&self.limites[i]);
        let lista_escolhas: Vec<Value> =
            escolhas.iter().map(|(w, i, r)| com(json!({"de": dia_de(*w), "treino": r}), json(*i))).collect();
        Some(json!({"id": self.id, "nome": self.nome, "grade": (0..self.limites.len()).map(json).collect::<Vec<_>>(),
            "fixa": json(padrao), "conta": conta, "escolhas": lista_escolhas,
            "trocas": escolhas.iter().filter(|e| e.1 != padrao).count(), "fixaNoPeriodo": no_periodo[padrao],
            "melhorNoPeriodo": com(json(melhor), json!({"retorno": no_periodo[melhor]})), "gradeNoPeriodo": no_periodo}))
    }
}
