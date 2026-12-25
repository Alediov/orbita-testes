//! Os dados dos Robôs: as velas, o financiamento de hora em hora, os pares do à vista e a alavancagem máxima.

use super::regras::{Mercado, Regras};
use crate::fonte::{Erro, Fonte, Resposta, inteiro, lista, numero, texto};
use crate::num::{maior, menor};
use crate::tempo::{DIA, HORA};
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::BTreeMap;

pub const MIN: i64 = 60_000;
/// A corretora só guarda as 5.000 velas mais recentes de cada intervalo.
const MAX_VELAS: i64 = 5_000;
const INTERVALOS: [(&str, i64); 4] = [("1m", MIN), ("5m", 5 * MIN), ("15m", 15 * MIN), ("1h", HORA)];
/// moeda, o nome do à vista dela, o par conhecido e a alavancagem máxima
const MOEDAS: [(&str, &str, &str, i64); 4] = [
    ("BTC", "UBTC", "@142", 40),
    ("ETH", "UETH", "@151", 25),
    ("SOL", "USOL", "@156", 20),
    ("HYPE", "HYPE", "@107", 10),
];

/// Uma vela fechada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vela {
    pub t: i64,
    pub fim: i64,
    pub abre: f64,
    pub alta: f64,
    pub baixa: f64,
    pub fecho: f64,
    pub volume: f64,
}

/// As velas já fechadas, em ordem, sem as quebradas.
pub fn ler_velas(r: &[Value], intervalo: &str, agora: i64) -> Vec<Vela> {
    let passo = INTERVALOS.iter().find(|x| x.0 == intervalo).map_or(HORA, |x| x.1);
    let ler = |c: &Value| {
        let n = |k: &str| numero(&c[k]);
        let (t, abre, h, l, fecho) = (inteiro(&c["t"])?, n("o")?, n("h")?, n("l")?, n("c")?);
        let inteira = t + passo <= agora && [abre, h, l, fecho].iter().all(|x| *x > 0.0);
        inteira.then(|| Vela {
            t,
            fim: t + passo - 1,
            abre,
            alta: maior(maior(h, abre), fecho),
            baixa: menor(menor(l, abre), fecho),
            fecho,
            volume: maior(0.0, n("v").unwrap_or(0.0)),
        })
    };
    r.iter().filter_map(ler).map(|v| (v.t, v)).collect::<BTreeMap<_, _>>().into_values().collect()
}

/// O intervalo mais fino que ainda tem velas desde `ini`.
pub fn intervalo_desde(ini: i64, agora: i64) -> (&'static str, i64) {
    INTERVALOS.into_iter().find(|x| agora - ini <= x.1 * (MAX_VELAS - 50)).unwrap_or(("1h", HORA))
}

/// O financiamento de hora em hora, em ordem: (ms, taxa). Vazio no à vista.
#[derive(Clone, Debug, Default)]
pub struct Taxas(Vec<(i64, f64)>);

impl Taxas {
    pub fn ler(r: &[Value]) -> Self {
        let taxas: BTreeMap<i64, f64> =
            r.iter().filter_map(|x| Some((inteiro(&x["time"])?, numero(&x["fundingRate"])?))).collect();
        Taxas(taxas.into_iter().collect())
    }

    pub fn entre(&self, a: i64, b: i64) -> &[(i64, f64)] {
        &self.0[self.0.partition_point(|x| x.0 < a)..self.0.partition_point(|x| x.0 <= b)]
    }
}

pub type Pares = IndexMap<String, String>;

/// Uma lista lida da corretora uma vez por dia (os pares, a alavancagem) e quando.
type NoDia<'a, T> = (&'a mut IndexMap<String, T>, &'a mut Option<i64>);

fn de_hoje<T>((guardado, em): &NoDia<T>, agora: i64) -> bool {
    !guardado.is_empty() && agora - em.unwrap_or(0) < DIA
}

/// O par à vista de cada moeda contra o USDC (o token 0); na falha, os de antes ou os conhecidos.
pub fn pares(fonte: &mut dyn Fonte, guardado: NoDia<String>, agora: i64, erros: &mut Vec<String>) -> Pares {
    if de_hoje(&guardado, agora) {
        return guardado.0.clone();
    }
    let mut pares = guardado.0.clone();
    if pares.is_empty() {
        pares = MOEDAS.iter().map(|x| (x.0.into(), x.2.into())).collect();
    }
    match fonte.spot_meta_e_contextos() {
        Ok(r) => {
            let meta = if r.is_array() { &r[0] } else { &r };
            let indice = |nome: &str| {
                inteiro(&lista(&meta["tokens"]).iter().find(|t| t["name"].as_str() == Some(nome))?["index"])
            };
            for (moeda, nome, ..) in MOEDAS {
                let Some(i) = indice(nome) else { continue };
                let do_par = |u: &&Value| match lista(&u["tokens"]) {
                    [a, b] => inteiro(a) == Some(i) && inteiro(b) == Some(0) && texto(&u["name"]).is_some(),
                    _ => false,
                };
                if let Some(par) = lista(&meta["universe"]).iter().find(do_par) {
                    pares.insert(moeda.into(), par["name"].as_str().unwrap_or("").into());
                }
            }
            (*guardado.0, *guardado.1) = (pares.clone(), Some(agora));
        }
        Err(e) => {
            let usa: Vec<String> = pares.iter().map(|(k, v)| format!("{k} {v}")).collect();
            erros.push(format!("robos: pares do à vista ({e}); usando {}", usa.join(", ")));
        }
    }
    pares
}

/// A alavancagem máxima de cada moeda na corretora; na falha, a de antes ou a conhecida.
pub fn alavancagens(
    fonte: &mut dyn Fonte,
    guardado: NoDia<i64>,
    agora: i64,
    erros: &mut Vec<String>,
) -> IndexMap<String, i64> {
    if de_hoje(&guardado, agora) {
        return guardado.0.clone();
    }
    let mut lev = guardado.0.clone();
    if lev.is_empty() {
        lev = MOEDAS.iter().map(|x| (x.0.into(), x.3)).collect();
    }
    match fonte.meta_e_contextos() {
        Ok(r) => {
            for u in lista(&r[0]["universe"]) {
                let nome = MOEDAS.iter().find(|x| u["name"].as_str() == Some(x.0));
                let maxima = numero(&u["maxLeverage"]).filter(|x| *x != 0.0);
                if let Some((nome, maxima)) = nome.zip(maxima) {
                    lev.insert(nome.0.into(), maxima as i64);
                }
            }
            (*guardado.0, *guardado.1) = (lev.clone(), Some(agora));
        }
        Err(e) => erros.push(format!("robos: alavancagem máxima ({e}); usando a padrão")),
    }
    lev
}

/// A alavancagem máxima conhecida de uma moeda.
pub fn alavancagem_conhecida(moeda: &str) -> i64 {
    MOEDAS.iter().find(|x| x.0 == moeda).map_or(10, |x| x.3)
}

/// O nome de uma das moedas dos Robôs; o bitcoin, se for outra.
pub fn moeda_conhecida(moeda: &str) -> &'static str {
    MOEDAS.iter().find(|x| x.0 == moeda).map_or(MOEDAS[0].0, |x| x.0)
}

/// Cada mercado em que os Robôs operam: as moedas, no à vista e no perpétuo.
pub fn todos() -> impl Iterator<Item = (Mercado, &'static str)> {
    MOEDAS.iter().flat_map(|x| [(Mercado::Vista, x.0), (Mercado::Perpetuo, x.0)])
}

/// O nome da moeda na corretora neste mercado.
pub fn na_corretora<'a>(mercado: Mercado, moeda: &'a str, pares: &'a Pares) -> &'a str {
    let conhecido = || MOEDAS.iter().find(|x| x.0 == moeda).map_or("", |x| x.2);
    match mercado {
        Mercado::Perpetuo => moeda,
        Mercado::Vista => pares.get(moeda).map_or_else(conhecido, String::as_str),
    }
}

/// Os pedidos à corretora, contando os que falharam: a rodada só para se todos falharem.
pub struct Leitor<'a> {
    /// a forma que lê, para os textos dos erros
    pub forma: &'static str,
    pub fonte: &'a mut dyn Fonte,
    pub log: Vec<String>,
    pub erros: Vec<String>,
    pub falhas: Vec<String>,
    pub sucessos: usize,
}

impl Leitor<'_> {
    pub fn velas(&mut self, coin: &str, intervalo: &str, ini: i64, agora: i64) -> Option<Vec<Vela>> {
        let r = self.fonte.velas(coin, intervalo, ini, agora);
        let r = self.contar(r, || format!("velas {coin} {intervalo}"), || format!("velas {coin} {intervalo}"));
        r.map(|r| ler_velas(&r, intervalo, agora))
    }

    pub fn taxas(&mut self, moeda: &str, ini: i64, agora: i64) -> Option<Taxas> {
        let r = self.fonte.financiamento(moeda, ini, agora);
        self.contar(r, || format!("funding {moeda}"), || format!("financiamento {moeda}")).map(|r| Taxas::ler(&r))
    }

    /// O financiamento, se o mercado for o perpétuo. None na falha.
    pub fn taxas_de(&mut self, r: &Regras, ini: i64, agora: i64) -> Option<Taxas> {
        match r.mercado {
            Mercado::Vista => Some(Taxas::default()),
            Mercado::Perpetuo => self.taxas(r.moeda, ini, agora),
        }
    }

    /// Um erro, se nenhum pedido deu certo.
    pub fn conferir(&self) -> Resposta<()> {
        if self.sucessos > 0 || self.falhas.is_empty() {
            return Ok(());
        }
        let n = self.falhas.len().min(3);
        Err(Erro(format!("sem dados da Hyperliquid: {}", self.falhas[..n].join("; "))))
    }

    fn contar<T>(&mut self, r: Resposta<T>, na_falha: impl Fn() -> String, no_erro: impl Fn() -> String) -> Option<T> {
        match r {
            Ok(x) => {
                self.sucessos += 1;
                Some(x)
            }
            Err(e) => {
                self.falhas.push(format!("{}: {e}", na_falha()));
                self.erros.push(format!("{}: {} ({e})", self.forma, no_erro()));
                None
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn velas_da_api() {
        let v = |t: i64, o: &str, h: &str, l: &str, c: &str| json!({"t": t, "o": o, "h": h, "l": l, "c": c, "v": "2"});
        let r = [
            v(HORA, "10", "9", "8", "12"),
            v(0, "10", "11", "9", "10"),
            v(2 * HORA, "10", "11", "9", "10"),
            v(3, "x", "1", "1", "1"),
        ];
        let velas = ler_velas(&r, "1h", 2 * HORA + 5);
        assert_eq!(velas.iter().map(|v| (v.t, v.alta)).collect::<Vec<_>>(), [(0, 11.0), (HORA, 12.0)]);
        assert_eq!((intervalo_desde(0, DIA).0, intervalo_desde(0, 10 * DIA).0), ("1m", "5m"));
        assert_eq!(intervalo_desde(0, 900 * DIA).0, "1h");
        let t = Taxas::ler(&[json!({"time": 5, "fundingRate": "0.1"}), json!({"time": 9, "fundingRate": "0.2"})]);
        assert_eq!((t.entre(5, 8), t.entre(6, 8).len()), (&[(5, 0.1)][..], 0));
    }
}
