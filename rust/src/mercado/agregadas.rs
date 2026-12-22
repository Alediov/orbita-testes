//! As carteiras de carteiras (tools/mercado/agregadas.py, onde as regras estão explicadas): US$ 1.000 divididos em partes
//! iguais entre as cópias que a regra escolhe, refeitos do começo a cada rodada pelo banco de séries.

use super::estado::{Estado, Serie};
use super::jeitos::PADRAO;
use crate::conta::CAPITAL;
use crate::num::{arred, decrescente, maior, ou, pot, soma};
use crate::tempo::{DIA, Dia, HORA, dia_de, dia_num, iso, ordinal};
use crate::texto::curto;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// De cada dólar que sai de uma carteira e de cada um que entra noutra.
pub const CUSTO_LADO: f64 = 0.0015;
const SEMANA: Dia = 7;
const TOP: usize = 5;
const MIN_DIAS_TOP: Dia = 7;
const MAX_TROCAS: usize = 12;

#[derive(Clone, Copy, PartialEq)]
pub enum Regra {
    Melhores,
    Robos,
    Pessoas,
    Todas,
}

/// (id, regra, nome, como funciona)
pub const REGRAS: [(&str, Regra, &str, &str); 3] = [
    (
        "top5",
        Regra::Melhores,
        "As 5 melhores",
        "Toda semana, as 5 carteiras com o maior % ao mês ao vivo (3× e 1 min, com 7 dias ou mais), em partes iguais.",
    ),
    (
        "robos",
        Regra::Robos,
        "Só robôs",
        "Toda semana, todas as carteiras com o selo de robô, em partes iguais (3× e 1 min).",
    ),
    (
        "humanos",
        Regra::Pessoas,
        "Só pessoas",
        "Toda semana, todas as carteiras com o selo de pessoa, em partes iguais (3× e 1 min).",
    ),
];

// ---------------------------------------------------------------------------------------------- o banco
/// A cópia de uma carteira que já passou pelo teste.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoBanco {
    pub desde: i64,
    pub serie: Serie,
    pub selo: Option<String>,
    /// quando saiu do teste
    pub ate: Option<i64>,
}

impl NoBanco {
    pub fn novo(desde: i64) -> Self {
        NoBanco { desde, serie: Serie::new(), selo: None, ate: None }
    }
}

/// Põe no `banco` a `serie` da cópia que começou em `desde`. Se já havia uma cópia anterior da mesma carteira, a nova (que
/// começa em US$ 1.000) continua do último valor dela.
pub fn emendar(banco: &mut Serie, serie: &[(String, f64)], desde: i64) {
    let base = banco.range(..dia_de(desde)).next_back().map(|x| *x.1).filter(|b| *b != 0.0);
    for (d, v) in serie {
        banco.insert(d.clone(), base.map_or(*v, |b| arred(v * b / CAPITAL, 2)));
    }
}

/// O valor da cópia de uma carteira em cada dia.
#[derive(Clone, Debug, Default)]
pub struct Valores {
    dias: Vec<Dia>,
    valores: Vec<f64>,
}

impl From<&Serie> for Valores {
    fn from(s: &Serie) -> Self {
        Valores { dias: s.keys().map(|d| ordinal(d)).collect(), valores: s.values().copied().collect() }
    }
}

impl Valores {
    /// O último valor até `dia`; US$ 1.000 antes do primeiro.
    pub fn em(&self, dia: Dia) -> f64 {
        self.dias.partition_point(|d| *d <= dia).checked_sub(1).map_or(CAPITAL, |i| self.valores[i])
    }

    /// Se `dia` não cai num buraco: a carteira esteve fora do teste e voltou depois.
    pub fn dentro(&self, dia: Dia) -> bool {
        let i = self.dias.partition_point(|d| *d <= dia);
        i == 0 || i == self.dias.len() || self.dias[i - 1] == dia
    }
}

/// O tempo de uma carteira no teste.
#[derive(Clone, Copy, Debug)]
pub struct Periodo {
    pub ini: Dia,
    pub fim: Option<Dia>,
}

impl Periodo {
    pub fn novo(b: &NoBanco) -> Self {
        Periodo { ini: dia_num(b.desde), fim: b.ate.map(dia_num) }
    }

    pub fn ativa(&self, v: &Valores, dia: Dia) -> bool {
        dia >= self.ini && self.fim.is_none_or(|f| dia < f) && v.dentro(dia)
    }
}

struct Copiada<'a> {
    periodo: Periodo,
    selo: Option<&'a str>,
    valores: Valores,
}

/// As carteiras da regra num dia.
fn escolher<'a>(copias: &IndexMap<&'a str, Copiada>, regra: Regra, dia: Dia) -> Vec<&'a str> {
    let ativas = copias.iter().filter(|(_, c)| c.periodo.ativa(&c.valores, dia));
    if regra == Regra::Melhores {
        let nota = |(e, c): (&&'a str, &Copiada)| {
            let (n, v) = (dia - c.periodo.ini, c.valores.em(dia));
            (n >= MIN_DIAS_TOP && v > 0.0).then(|| (pot(v / CAPITAL, 30.0 / n as f64) - 1.0, *e))
        };
        let mut notas: Vec<(f64, &str)> = ativas.filter_map(nota).collect();
        notas.sort_by(|a, b| decrescente(a.0, b.0).then(b.1.cmp(a.1)));
        return notas.into_iter().take(TOP).map(|x| x.1).collect();
    }
    let serve = |c: &Copiada| match regra {
        Regra::Robos => c.selo == Some("robo"),
        Regra::Pessoas => c.selo == Some("humano"),
        _ => true,
    };
    let mut out: Vec<&str> = ativas.filter(|(_, c)| serve(c)).map(|(e, _)| *e).collect();
    out.sort_unstable();
    out
}

/// A conta de uma regra.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agregada {
    pub serie: Vec<(String, f64)>,
    pub retorno: f64,
    pub pior_queda: f64,
    pub inicio: i64,
    membros: Vec<String>,
    n: usize,
    trocas: Vec<Troca>,
    n_trocas: usize,
    custos: f64,
    proxima_troca: Option<String>,
    ops: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Troca {
    dia: String,
    entraram: Vec<String>,
    sairam: Vec<String>,
    custo: f64,
    n: usize,
}

struct Fatia {
    v0: f64,
    base: f64,
}

/// O que as trocas mexem: a soma das diferenças entre as partes novas e as de agora.
pub fn quanto_mexe(novas: &IndexMap<&str, f64>, atuais: &IndexMap<&str, f64>) -> f64 {
    let todas: BTreeSet<&str> = novas.keys().chain(atuais.keys()).copied().collect();
    let parte = |l: &IndexMap<&str, f64>, e: &str| l.get(e).copied().unwrap_or(0.0);
    soma(todas.into_iter().map(|e| (parte(novas, e) - parte(atuais, e)).abs()))
}

fn os_curtos(so_em: &IndexMap<&str, f64>, fora_de: &IndexMap<&str, f64>) -> Vec<String> {
    let nomes: BTreeSet<&str> = so_em.keys().copied().filter(|e| !fora_de.contains_key(e)).collect();
    nomes.into_iter().map(curto).collect()
}

/// A conta da `regra` refeita do começo do banco até `hoje`; None se ela nunca achou carteira nenhuma.
pub fn agregada<'a>(banco: &'a IndexMap<String, NoBanco>, hoje: Dia, regra: Regra) -> Option<Agregada> {
    let copia = |(e, b): (&'a String, &'a NoBanco)| {
        let c = Copiada { periodo: Periodo::novo(b), selo: b.selo.as_deref(), valores: Valores::from(&b.serie) };
        (e.as_str(), c)
    };
    let copias: IndexMap<&str, Copiada> = banco.iter().map(copia).collect();
    let comeco = copias.values().map(|c| c.periodo.ini).min()?;
    let vale = |e: &str, f: &Fatia, dia: Dia| f.v0 * ou(Some(copias[e].valores.em(dia)), f.base) / f.base;
    let mut fatias: IndexMap<&str, Fatia> = IndexMap::new();
    let (mut caixa, mut inicio, mut proxima) = (CAPITAL, None, None);
    let (mut serie, mut trocas, mut custos) = (vec![], vec![], 0.0);
    let (mut pico, mut queda) = (CAPITAL, 0.0);
    for dia in comeco..=hoje {
        let mut total = caixa + soma(fatias.iter().map(|(e, f)| vale(e, f, dia)));
        let na_hora = proxima.is_none_or(|p| dia >= p);
        let alvo = if na_hora { escolher(&copias, regra, dia) } else { vec![] };
        if na_hora && (inicio.is_some() || !alvo.is_empty()) {
            let novas: IndexMap<&str, f64> = alvo.iter().map(|e| (*e, total / alvo.len() as f64)).collect();
            let atuais: IndexMap<&str, f64> = fatias.iter().map(|(e, f)| (*e, vale(e, f, dia))).collect();
            let custo = quanto_mexe(&novas, &atuais) * CUSTO_LADO;
            custos += custo;
            total -= custo;
            let v0 = total / alvo.len() as f64;
            let fatia = |e: &&str| Fatia { v0, base: ou(Some(copias[*e].valores.em(dia)), CAPITAL) };
            fatias = alvo.iter().map(|e| (*e, fatia(e))).collect();
            caixa = if alvo.is_empty() { total } else { 0.0 };
            let (entraram, sairam) = (os_curtos(&novas, &atuais), os_curtos(&atuais, &novas));
            if inicio.is_none() || !entraram.is_empty() || !sairam.is_empty() {
                trocas.push(Troca { dia: iso(dia), entraram, sairam, custo: arred(custo, 2), n: alvo.len() });
            }
            inicio = inicio.or(Some(dia));
            proxima = Some(dia + SEMANA);
        }
        if inicio.is_some() {
            serie.push((iso(dia), arred(total, 2)));
            pico = maior(pico, total);
            queda = maior(queda, if pico > 0.0 { 1.0 - total / pico } else { 0.0 });
        }
    }
    let ultimo = serie.last()?.1;
    let mut membros: Vec<String> = fatias.keys().map(|e| curto(e)).collect();
    membros.sort();
    let n_trocas = trocas.len();
    super::estado::cortar(&mut trocas, MAX_TROCAS);
    Some(Agregada {
        serie,
        retorno: arred(ultimo / CAPITAL - 1.0, 4),
        pior_queda: arred(queda, 4),
        inicio: inicio? * DIA + 12 * HORA,
        membros,
        n: fatias.len(),
        trocas,
        n_trocas,
        custos: arred(custos, 2),
        proxima_troca: proxima.map(iso),
        ops: n_trocas,
    })
}

/// O banco e as carteiras de carteiras.
pub fn atualizar(est: &mut Estado, agora: i64) {
    for (e, c) in &est.carteiras {
        let b = est.banco.entry(e.clone()).or_insert_with(|| NoBanco::novo(c.desde));
        b.desde = b.desde.min(c.desde);
        emendar(&mut b.serie, c.ao_vivo(PADRAO).map_or(&[], |r| &r.serie), c.desde);
        b.selo = c.selo().map(Into::into);
        b.ate = None;
    }
    for (e, b) in &mut est.banco {
        if !est.carteiras.contains_key(e) {
            b.ate = b.ate.or(Some(agora));
        }
    }
    let hoje = dia_num(agora);
    est.agregadas = REGRAS.iter().map(|(id, regra, ..)| ((*id).into(), agregada(&est.banco, hoje, *regra))).collect();
}

#[cfg(test)]
mod testes {
    use super::*;

    fn serie(pontos: &[(&str, f64)]) -> Vec<(String, f64)> {
        pontos.iter().map(|(d, v)| (d.to_string(), *v)).collect()
    }

    #[test]
    fn a_carteira_que_volta_continua_de_onde_parou() {
        let mut b = NoBanco::novo(ordinal("2026-12-01") * DIA + 12 * HORA);
        emendar(&mut b.serie, &serie(&[("2026-12-01", 1000.0), ("2026-12-02", 2000.0)]), b.desde);
        emendar(&mut b.serie, &serie(&[("2026-12-05", 1100.0)]), ordinal("2026-12-05") * DIA + 12 * HORA);
        assert_eq!(b.serie["2026-12-05"], 2200.0);
        let v = Valores::from(&b.serie);
        let ativa = |d: &str| Periodo::novo(&b).ativa(&v, ordinal(d));
        assert_eq!((ativa("2026-12-02"), ativa("2026-12-03"), ativa("2026-12-05")), (true, false, true));
    }

    #[test]
    fn as_partes_iguais() {
        let desde = ordinal("2026-12-01") * DIA + 12 * HORA;
        let com = |v: f64| NoBanco {
            serie: serie(&[("2026-12-01", 1000.0), ("2026-12-02", v)]).into_iter().collect(),
            ..NoBanco::novo(desde)
        };
        let banco = IndexMap::from([("0xa".to_string(), com(1100.0)), ("0xb".to_string(), com(900.0))]);
        let a = agregada(&banco, ordinal("2026-12-02"), Regra::Todas).unwrap();
        assert_eq!((a.serie.len(), a.n, a.custos), (2, 2, 1.5));
        assert_eq!(a.serie[1].1, 998.5);
        assert!(agregada(&banco, ordinal("2026-12-02"), Regra::Robos).is_none());
    }
}
