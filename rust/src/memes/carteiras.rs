//! Quem lança e quem chega cedo: as contagens dos criadores e das carteiras que compram no 1º minuto.

use super::sinais::Token;
use super::visto::curto;
use crate::num::{arred, decrescente};
use crate::tempo::{Dia, ano_mes_dia, dia_utc, dia_valido, segunda_feira};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

pub const COPIADAS: usize = 10;
/// Compras cedo numa semana para entrar no ranking.
pub const MIN_COMPRAS: i64 = 3;
const CARTEIRAS_MAX: usize = 3000;
const CRIADORES_MAX: usize = 4000;
/// Semanas guardadas de cada carteira, e seleções guardadas.
const SEMANAS: usize = 3;
const SELECOES: usize = 4;

/// O que o observatório já viu de quem lança: lançamentos, analisados, mortos, os que dobraram e o último (ms).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Criador {
    pub l: i64,
    pub a: i64,
    pub m: i64,
    pub d: i64,
    pub u: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Carteira {
    /// por semana: as compras cedo e quantas delas dobraram
    s: BTreeMap<String, (i64, i64)>,
    /// já lançou algum token visto aqui
    cr: i64,
    /// compras no bloco da criação
    bd: i64,
    u: i64,
}

/// As carteiras escolhidas para copiar em cada semana.
pub type Selecoes = BTreeMap<String, Vec<String>>;

/// "2026-W46": a semana ISO de um dia (de segunda a domingo).
fn semana(d: Dia) -> String {
    let quinta = segunda_feira(d) + 3;
    let ano = ano_mes_dia(quinta).0;
    let comeco = dia_valido(ano, 1, 1).unwrap_or(quinta);
    format!("{ano}-W{:02}", (quinta - comeco) / 7 + 1)
}

/// Deixa os `maximo` vistos por último, na ordem em que estavam.
fn podar<T>(d: &mut IndexMap<String, T>, maximo: usize, visto: impl Fn(&T) -> i64) {
    let sobram = d.len().saturating_sub(maximo);
    if sobram > 0 {
        let mut ordem: Vec<(i64, usize)> = d.values().enumerate().map(|(i, x)| (visto(x), i)).collect();
        ordem.sort_unstable();
        let saem: HashSet<usize> = ordem.into_iter().take(sobram).map(|x| x.1).collect();
        let mut i = 0..;
        d.retain(|_, _| !i.next().is_some_and(|i| saem.contains(&i)));
    }
}

/// Conta cada lançamento ouvido e anota nele o que o criador já tinha feito antes.
pub fn anotar_criadores(lancamentos: &mut [Token], criadores: &mut IndexMap<String, Criador>) {
    let mut ordem: Vec<&mut Token> = lancamentos.iter_mut().collect();
    ordem.sort_by_key(|x| x.t);
    for tok in ordem {
        let Some(quem) = tok.criador.clone() else { continue };
        let c = criadores.entry(quem).or_default();
        let sg = tok.sinais();
        (sg.cr_n, sg.cr_m) = (Some(c.l), Some(c.m));
        c.l += 1;
        c.u = tok.t;
    }
    podar(criadores, CRIADORES_MAX, |c| c.u);
}

/// As mais certeiras da semana anterior à do dia `d`: as com mais compras cedo em tokens que depois dobraram.
fn escolher(carteiras: &IndexMap<String, Carteira>, d: Dia) -> Vec<String> {
    let antes = semana(d - 7);
    let certeira = |(w, c): (&String, &Carteira)| {
        let (n, bons) = c.s.get(&antes).copied().unwrap_or_default();
        (n >= MIN_COMPRAS && bons >= 1).then(|| (bons, bons as f64 / n as f64, n, w.clone()))
    };
    let mut xs: Vec<_> = carteiras.iter().filter_map(certeira).collect();
    xs.sort_by(|a, b| b.0.cmp(&a.0).then(decrescente(a.1, b.1)).then(b.2.cmp(&a.2)).then_with(|| a.3.cmp(&b.3)));
    xs.into_iter().take(COPIADAS).map(|x| x.3).collect()
}

/// As carteiras a copiar num token lançado em `t`, escolhidas uma vez por semana, antes de ela contar.
pub fn a_copiar<'a>(selecoes: &'a mut Selecoes, carteiras: &IndexMap<String, Carteira>, t: i64) -> &'a [String] {
    let d = dia_utc(t);
    let sem = semana(d);
    if !selecoes.contains_key(&sem) {
        selecoes.insert(sem.clone(), escolher(carteiras, d));
        while selecoes.len() > SELECOES {
            selecoes.pop_first();
        }
    }
    selecoes.get(&sem).map_or(&[], Vec::as_slice)
}

/// Mais uma compra cedo para cada carteira que comprou o token no 1º minuto, e um acerto se ele dobrou.
pub fn anotar(
    tok: &Token,
    dobrou: bool,
    carteiras: &mut IndexMap<String, Carteira>,
    criadores: &IndexMap<String, Criador>,
) {
    let sem = semana(dia_utc(tok.t));
    for w in &tok.cedo {
        let c = carteiras.entry(w.clone()).or_default();
        let da_semana = c.s.entry(sem.clone()).or_default();
        da_semana.0 += 1;
        da_semana.1 += i64::from(dobrou);
        while c.s.len() > SEMANAS {
            c.s.pop_first();
        }
        c.bd += i64::from(tok.bundle.contains(w));
        if criadores.contains_key(w) {
            c.cr = 1;
        }
        c.u = tok.t;
    }
    podar(carteiras, CARTEIRAS_MAX, |c| c.u);
}

/// O bloco `cedo` da saída: as carteiras que mais compraram cedo nas duas últimas semanas.
pub fn json(carteiras: &IndexMap<String, Carteira>, selecoes: &Selecoes, agora: i64) -> Value {
    let d = dia_utc(agora);
    let (sem, antes) = (semana(d), semana(d - 7));
    let mut copiando = selecoes.get(&sem).cloned().unwrap_or_else(|| escolher(carteiras, d));
    copiando.sort_unstable();
    let (mut linhas, mut total) = (vec![], 0);
    for (w, c) in carteiras {
        let duas = [&sem, &antes].map(|s| c.s.get(s).copied().unwrap_or_default());
        let (n, bons) = (duas[0].0 + duas[1].0, duas[0].1 + duas[1].1);
        total += n;
        if n >= 2 {
            linhas.push((bons, arred(bons as f64 / n as f64, 4), n, w, c));
        }
    }
    linhas.sort_by(|a, b| b.0.cmp(&a.0).then(decrescente(a.1, b.1)).then(b.2.cmp(&a.2)));
    let linha = |(bons, taxa, n, w, c): &(i64, f64, i64, &String, &Carteira)| {
        json!({"carteira": curto(w), "compras": n, "acertos": bons, "taxa": taxa, "criador": c.cr != 0,
               "bundle": c.bd > 0, "copiando": copiando.contains(w)})
    };
    json!({"semana": sem, "observadas": carteiras.len(), "comprasCedo": total,
           "selecao": copiando.iter().map(|w| curto(w)).collect::<Vec<_>>(),
           "carteiras": linhas.iter().take(15).map(linha).collect::<Vec<_>>(),
           "criadoras": carteiras.values().filter(|c| c.cr != 0).count(),
           "bundle": carteiras.values().filter(|c| c.bd != 0).count()})
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::{DIA, de_iso};

    #[test]
    fn semanas_iso() {
        let s = |x: &str| semana(de_iso(x).unwrap());
        assert_eq!((s("2026-11-09"), s("2026-11-15")), ("2026-W46".into(), "2026-W46".into()));
        assert_eq!(
            (s("2026-12-31"), s("2027-01-03"), s("2027-01-04")),
            ("2026-W53".into(), "2026-W53".into(), "2027-W01".into())
        );
        assert_eq!(s("2024-12-30"), "2025-W01");
    }

    #[test]
    fn copia_as_da_semana_anterior() {
        let (mut carteiras, mut selecoes, criadores) = (IndexMap::new(), Selecoes::new(), IndexMap::new());
        let t = de_iso("2026-11-10").unwrap() * DIA;
        for k in 0..4 {
            let tok = Token { t: t + k, cedo: vec!["boa".into(), "ruim".into()], ..Default::default() };
            anotar(&Token { cedo: vec!["boa".into()], ..tok.clone() }, k < 2, &mut carteiras, &criadores);
            anotar(&Token { cedo: vec!["ruim".into()], ..tok }, false, &mut carteiras, &criadores);
        }
        assert!(a_copiar(&mut selecoes, &carteiras, t).is_empty()); // nada da semana anterior
        assert_eq!(a_copiar(&mut selecoes, &carteiras, t + 7 * DIA), ["boa"]);
        carteiras.clear();
        assert_eq!(a_copiar(&mut selecoes, &carteiras, t + 8 * DIA), ["boa"]); // a mesma a semana inteira
        podar(&mut carteiras, 0, |c| c.u);
    }
}
