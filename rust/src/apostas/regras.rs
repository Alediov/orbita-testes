//! As contas das apostas: a chance justa, o valor, o que cada seleção ganha e os textos dela.

use crate::num::{maior, pot, soma};
use crate::texto::{num_br, pct_br};
use serde::{Deserialize, Serialize};

pub const PINNACLE: &str = "Pinnacle";
pub const BET365: &str = "Bet365";
/// R$ da aposta grátis da semana, e as odds que servem para ela.
pub const GRATIS_VALOR: f64 = 5.0;
pub const GRATIS_FAIXA: (f64, f64) = (2.0, 6.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mk {
    #[serde(rename = "1x2")]
    Resultado,
    /// dupla chance, pelos preços do 1X2
    Dupla,
    /// empate anula, pelos preços do 1X2
    Dnb,
    /// mais/menos de 2,5 gols
    Ou,
    /// handicap asiático
    Ah,
    /// ambas marcam
    Btts,
    Cartoes,
    Escanteios,
    Outro,
}

/// Os lados do 1X2 que cada seleção da dupla chance cobre.
const DA_DUPLA: [[usize; 2]; 3] = [[0, 1], [0, 2], [1, 2]];

impl Mk {
    pub const TODOS: [Mk; 9] =
        [Mk::Resultado, Mk::Dupla, Mk::Dnb, Mk::Ou, Mk::Ah, Mk::Btts, Mk::Cartoes, Mk::Escanteios, Mk::Outro];

    pub fn chave(self) -> &'static str {
        match self {
            Mk::Resultado => "1x2",
            Mk::Dupla => "dupla",
            Mk::Dnb => "dnb",
            Mk::Ou => "ou",
            Mk::Ah => "ah",
            Mk::Btts => "btts",
            Mk::Cartoes => "cartoes",
            Mk::Escanteios => "escanteios",
            Mk::Outro => "outro",
        }
    }

    pub fn da_chave(k: &str) -> Option<Mk> {
        Mk::TODOS.into_iter().find(|m| m.chave() == k)
    }

    /// Se o preço sai do 1X2 (a OddsPapi grátis não traz o mercado).
    pub fn sintetico(self) -> bool {
        matches!(self, Mk::Dupla | Mk::Dnb)
    }

    /// Se a seleção `s` cobre o lado `r` do 1X2.
    pub fn cobre(self, s: usize, r: usize) -> bool {
        match self {
            Mk::Dupla => DA_DUPLA[s].contains(&r),
            Mk::Dnb => r == 2 * s,
            _ => r == s,
        }
    }
}

pub type Placar = [i64; 2];

/// O lado do 1X2 que saiu: 0 casa, 1 empate, 2 fora.
pub fn lado([h, a]: Placar) -> usize {
    match h.cmp(&a) {
        std::cmp::Ordering::Greater => 0,
        std::cmp::Ordering::Equal => 1,
        std::cmp::Ordering::Less => 2,
    }
}

pub fn ganhou(mk: Mk, s: usize, placar: Placar) -> bool {
    match mk {
        Mk::Btts => s == usize::from(placar[0] == 0 || placar[1] == 0),
        Mk::Resultado | Mk::Dupla | Mk::Dnb => mk.cobre(s, lado(placar)),
        _ => s == usize::from(placar[0] + placar[1] < 3),
    }
}

/// O empate no empate anula: a aposta volta.
pub fn devolve(mk: Mk, placar: Placar) -> bool {
    mk == Mk::Dnb && placar[0] == placar[1]
}

/// Chances justas pelo método da potência: (1/odd)^k, com k tal que a soma dê 1.
pub fn sem_margem(odds: &[f64]) -> Option<Vec<f64>> {
    let q: Vec<f64> = odds.iter().map(|o| 1.0 / o).collect();
    if q.len() < 2 || q.iter().any(|x| !(*x > 0.0 && *x < 1.0)) {
        return None;
    }
    let (mut lo, mut hi) = (1e-3, 50.0);
    for _ in 0..100 {
        let k = (lo + hi) / 2.0;
        if soma(q.iter().map(|x| pot(*x, k))) > 1.0 {
            lo = k;
        } else {
            hi = k;
        }
    }
    let k = (lo + hi) / 2.0;
    let p: Vec<f64> = q.iter().map(|x| pot(*x, k)).collect();
    let s = soma(p.iter().copied());
    Some(p.iter().map(|x| x / s).collect())
}

/// Os preços, se todos existem.
pub fn todos(precos: &[Option<f64>]) -> Option<Vec<f64>> {
    precos.iter().map(|o| o.filter(|v| *v != 0.0)).collect()
}

/// As chances justas do mercado pelos preços da Pinnacle (os do 1X2 nos mercados que saem dele).
pub fn justas(mk: Mk, precos: &[Option<f64>]) -> Option<Vec<f64>> {
    let p = sem_margem(&todos(precos)?)?;
    match mk {
        Mk::Dnb => {
            let t = p[0] + p[2];
            (t > 0.0).then(|| vec![p[0] / t, p[2] / t])
        }
        Mk::Dupla => Some(DA_DUPLA.iter().map(|g| soma(g.iter().map(|k| p[*k]))).collect()),
        _ => Some(p),
    }
}

/// O que a aposta rende em média: também o CLV, com a chance do fechamento.
pub fn valor(odd: f64, p: f64) -> f64 {
    odd * p - 1.0
}

/// A fração da banca do critério de Kelly (0 sem vantagem).
pub fn kelly(odd: f64, p: f64) -> f64 {
    if odd <= 1.0 { 0.0 } else { maior(0.0, (odd * p - 1.0) / (odd - 1.0)) }
}

/// O valor esperado de uma aposta grátis (o valor apostado não volta).
pub fn ev_gratis(aposta: f64, odd: f64, p: f64) -> f64 {
    aposta * p * (odd - 1.0)
}

pub fn nome_sel(casa: &str, fora: &str, mk: Mk, s: usize) -> String {
    match (mk, s) {
        (Mk::Resultado, 0) => format!("{casa} vence"),
        (Mk::Resultado, 1) => "empate".into(),
        (Mk::Resultado, _) => format!("{fora} vence"),
        (Mk::Dupla, 0) => format!("{casa} ou empate"),
        (Mk::Dupla, 1) => format!("{casa} ou {fora}"),
        (Mk::Dupla, _) => format!("empate ou {fora}"),
        (Mk::Dnb, 0) => format!("{casa} (empate anula)"),
        (Mk::Dnb, _) => format!("{fora} (empate anula)"),
        (Mk::Btts, 0) => "ambas marcam".into(),
        (Mk::Btts, _) => "não ambas marcam".into(),
        (_, 0) => "mais de 2,5 gols".into(),
        _ => "menos de 2,5 gols".into(),
    }
}

/// O nome de um tipo de seleção, nos recortes.
pub fn tipo_da_selecao(chave: &str) -> Option<&'static str> {
    Some(match chave {
        "1x2:0" => "Vitória do mandante",
        "1x2:1" => "Empate",
        "1x2:2" => "Vitória do visitante",
        "ou:0" => "Mais de 2,5 gols",
        "ou:1" => "Menos de 2,5 gols",
        "dupla:0" => "Mandante ou empate",
        "dupla:1" => "Sem empate",
        "dupla:2" => "Empate ou visitante",
        "dnb:0" => "Mandante (empate anula)",
        "dnb:1" => "Visitante (empate anula)",
        "btts:0" => "Ambas marcam",
        "btts:1" => "Não ambas marcam",
        _ => return None,
    })
}

pub fn reais(v: f64) -> String {
    format!("{}R$ {}", if v < 0.0 { "−" } else { "" }, num_br(v.abs(), 2))
}

fn sinal(v: f64) -> &'static str {
    if v >= 0.0 { "+" } else { "−" }
}

pub fn reais_sinal(v: f64) -> String {
    format!("{}R$ {}", sinal(v), num_br(v.abs(), 2))
}

pub fn pct_sinal(v: f64) -> String {
    format!("{}{}", sinal(v), pct_br(v.abs(), 1))
}

pub fn odd_txt(o: f64) -> String {
    num_br(o, 2)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chances_justas() {
        let p = sem_margem(&[2.0, 3.5, 4.2]).unwrap();
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-12 && p[0] < 0.5 && p[0] > p[1]);
        assert!(sem_margem(&[1.0, 3.0]).is_none() && sem_margem(&[2.0]).is_none() && sem_margem(&[0.0, 2.0]).is_none());
        let po = [Some(2.0), Some(3.5), Some(4.2)];
        let dupla = justas(Mk::Dupla, &po).unwrap();
        assert!((dupla[0] - p[0] - p[1]).abs() < 1e-12);
        assert!((justas(Mk::Dnb, &po).unwrap()[1] - p[2] / (p[0] + p[2])).abs() < 1e-12);
        assert!(justas(Mk::Resultado, &[Some(2.0), None, Some(4.0)]).is_none());
    }

    #[test]
    fn quem_ganha() {
        for (mk, s, placar, sim) in [
            (Mk::Resultado, 0, [2, 1], true),
            (Mk::Dupla, 1, [1, 1], false),
            (Mk::Dupla, 2, [1, 1], true),
            (Mk::Dnb, 1, [0, 1], true),
            (Mk::Ou, 0, [2, 1], true),
            (Mk::Ou, 1, [1, 1], true),
            (Mk::Btts, 0, [1, 1], true),
            (Mk::Btts, 1, [3, 0], true),
        ] {
            assert_eq!(ganhou(mk, s, placar), sim, "{mk:?} {s} {placar:?}");
        }
        assert!(devolve(Mk::Dnb, [1, 1]) && !devolve(Mk::Dupla, [1, 1]));
        assert_eq!(
            (reais(-3.0), reais_sinal(3.0), pct_sinal(-0.012)),
            ("−R$ 3,00".into(), "+R$ 3,00".into(), "−1,2%".into())
        );
    }
}
