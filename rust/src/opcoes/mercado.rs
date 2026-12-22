//! De onde saem os preços das opções: a cadeia da Deribit de uma rodada (ao vivo) ou a fórmula sobre as velas e o DVOL
//! (o passado).

use super::formula::{ANO, Contrato, Horas};
use super::sorriso::{Curvas, MEIO_SPREAD};
use super::{Lado, Moeda};
use crate::aave::Aave;
use crate::fonte::{inteiro, lista, numero, texto};
use crate::num::{crescente, maior, media};
use crate::tempo::{DIA, HORA, de_iso, iso};
use indexmap::IndexMap;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// O preço mínimo de uma opção, na moeda.
const TIQUE: f64 = 0.0001;
/// Os vencimentos são às 08h UTC.
const VENCE: i64 = 8 * HORA;
const MESES: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
/// A volatilidade de uma opção que a fonte não diz.
pub const VOL_PADRAO: f64 = 0.5;

pub type PorMoeda<T> = BTreeMap<Moeda, T>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prazo {
    Semana,
    /// o fim do mês seguinte
    Mes,
}

/// Uma opção à venda, com os preços em US$ por unidade da moeda.
#[derive(Clone, Debug)]
pub struct Aberta {
    pub inst: String,
    pub lado: Lado,
    pub venc: i64,
    pub k: f64,
    /// o preço da moeda para a fórmula (o futuro do vencimento, ao vivo)
    pub s: f64,
    pub iv: Option<f64>,
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub mark: Option<f64>,
}

/// O que é preciso saber de uma opção vendida para achar o preço dela.
pub struct Procurada<'a> {
    pub inst: &'a str,
    pub moeda: Moeda,
    pub lado: Lado,
    pub venc: i64,
    pub k: f64,
    pub iv: Option<f64>,
}

pub trait Mercado {
    fn preco(&self, m: Moeda, t: i64) -> Option<f64>;
    /// O juro do dólar na Aave, ao ano.
    fn juro(&self, t: i64) -> f64;
    /// A volatilidade implícita e a realizada em `dias`, ao ano.
    fn implicita(&self, m: Moeda, t: i64) -> Option<f64>;
    fn realizada(&self, m: Moeda, t: i64, dias: i64) -> Option<f64>;
    /// Os vencimentos depois de `t`, em ordem.
    fn vencimentos(&self, m: Moeda, t: i64) -> Vec<i64>;
    fn opcoes(&self, m: Moeda, t: i64, lado: Lado, venc: i64) -> Vec<Aberta>;
    /// (marca, oferta de venda) em US$ por unidade.
    fn marca(&self, o: &Procurada, t: i64) -> Option<(f64, f64)>;
    /// O preço de entrega de um vencimento.
    fn entrega(&self, m: Moeda, venc: i64) -> Option<f64>;
}

// ------------------------------------------------------------------------------------------------ o calendário
/// O vencimento de sexta (08h UTC) mais recente até `t`.
pub fn sexta_08(t: i64) -> i64 {
    let d = (t - VENCE).div_euclid(DIA);
    // 01/01/1970 foi quinta
    (d - (d - 1).rem_euclid(7)) * DIA + VENCE
}

fn eh_sexta(ms: i64) -> bool {
    (ms.div_euclid(DIA) - 1).rem_euclid(7) == 0
}

/// "AAAA-MM-DD" no horário UTC.
fn data_utc(ms: i64) -> String {
    iso(ms.div_euclid(DIA))
}

/// "13/11"
pub fn ddmm(ms: i64) -> String {
    let d = data_utc(ms);
    format!("{}/{}", &d[8..], &d[5..7])
}

/// A última sexta do mês: o vencimento mensal.
fn ultima_do_mes(ms: i64) -> bool {
    eh_sexta(ms) && data_utc(ms + 7 * DIA)[5..7] != data_utc(ms)[5..7]
}

/// O vencimento mais perto de 7 dias (ou de 30) entre os que servem.
pub fn escolher_vencimento(mk: &dyn Mercado, m: Moeda, t: i64, prazo: Prazo) -> Option<i64> {
    let vs = mk.vencimentos(m, t);
    let (de, ate, alvo) = match prazo {
        Prazo::Semana => (4 * DIA, 10 * DIA, 7 * DIA),
        Prazo::Mes => (21 * DIA, 50 * DIA, 30 * DIA),
    };
    let sextas: Vec<i64> = vs.into_iter().filter(|v| (de..=ate).contains(&(v - t)) && eh_sexta(*v)).collect();
    let mensais: Vec<i64> = sextas.iter().copied().filter(|v| prazo == Prazo::Mes && ultima_do_mes(*v)).collect();
    let bons = if mensais.is_empty() { sextas } else { mensais };
    bons.into_iter().min_by_key(|v| (v - t - alvo).abs())
}

/// A opção com oferta de compra e delta mais perto do alvo, e o delta dela.
pub fn escolher_strike(ops: Vec<Aberta>, t: i64, alvo: f64) -> Option<(Aberta, f64)> {
    let com_delta = ops.into_iter().filter(|o| o.bid.is_some()).filter_map(|o| {
        let anos = (o.venc - t) as f64 / ANO;
        let d = Contrato { s: o.s, k: o.k, anos, vol: o.iv?, lado: o.lado }.delta();
        (d <= 0.5).then_some((o, d))
    });
    com_delta.min_by(|a, b| crescente((a.1 - alvo).abs(), (b.1 - alvo).abs()))
}

// ------------------------------------------------------------------------------------------------ ao vivo
/// "BTC-13NOV26-83000-P" → a moeda, o vencimento, o strike ("1d5" = 1,5) e o lado.
fn ler_instrumento(nome: &str) -> Option<(Moeda, i64, f64, Lado)> {
    let partes: Vec<&str> = nome.split('-').collect();
    let [moeda, data, strike, lado] = partes[..] else { return None };
    let moeda = Moeda::TODAS.into_iter().find(|m| m.nome() == moeda)?;
    let lado = match lado {
        "P" => Lado::Put,
        "C" => Lado::Call,
        _ => return None,
    };
    if !data.is_ascii() || !(6..=7).contains(&data.len()) {
        return None;
    }
    let (resto, ano) = data.split_at(data.len() - 2);
    let (dia, mes) = resto.split_at(resto.len() - 3);
    let mes = 1 + MESES.iter().position(|x| *x == mes)?;
    let data = format!("20{ano}-{mes:02}-{dia:0>2}");
    let d = de_iso(&data).filter(|d| iso(*d) == data)?; // 31/02 não existe
    let so_numero = strike.chars().all(|c| c.is_ascii_digit() || c == 'd');
    let k = strike.replacen('d', ".", 1).parse().ok().filter(|_| so_numero)?;
    Some((moeda, d * DIA + VENCE, k, lado))
}

/// A cadeia de uma rodada.
#[derive(Default)]
pub struct Vivo {
    cadeias: PorMoeda<IndexMap<String, Aberta>>,
    pub precos: PorMoeda<f64>,
    /// dia UTC → preço de entrega
    entregas: PorMoeda<HashMap<String, f64>>,
    dvol: PorMoeda<f64>,
    /// as velas de 1 h dos últimos 31 dias
    pub horas: PorMoeda<Horas>,
    pub aave: Option<Aave>,
}

impl Vivo {
    /// A cadeia de uma moeda (`get_book_summary_by_currency`), o índice e as entregas dela.
    pub fn por_cadeia(&mut self, m: Moeda, cadeia: &[Value], indice: Option<f64>, entregas: HashMap<String, f64>) {
        let com_valor = |x: &Value| numero(x).filter(|v| *v != 0.0);
        let mut preco = indice;
        let mut ops = IndexMap::new();
        for x in cadeia {
            let Some(inst) = texto(&x["instrument_name"]) else { continue };
            let Some((_, venc, k, lado)) = ler_instrumento(inst).filter(|x| x.0 == m) else { continue };
            let futuro = com_valor(&x["underlying_price"]);
            // os preços da Deribit vêm na moeda
            let Some(s) = com_valor(&x["estimated_delivery_price"]).or(preco).or(futuro) else { continue };
            let o = Aberta {
                inst: inst.into(),
                lado,
                venc,
                k,
                s: futuro.unwrap_or(s),
                iv: com_valor(&x["mark_iv"]).map(|v| v / 100.0),
                bid: com_valor(&x["bid_price"]).map(|v| v * s),
                ask: com_valor(&x["ask_price"]).map(|v| v * s),
                mark: numero(&x["mark_price"]).map(|v| v * s),
            };
            ops.insert(o.inst.clone(), o);
            preco.get_or_insert(s);
        }
        self.cadeias.insert(m, ops);
        self.precos.extend(preco.map(|p| (m, p)));
        self.entregas.insert(m, entregas);
    }

    pub fn por_dvol(&mut self, m: Moeda, v: f64) {
        self.dvol.insert(m, v);
    }

    pub fn moedas(&self) -> Vec<Moeda> {
        self.cadeias.keys().copied().collect()
    }

    pub fn tem(&self, m: Moeda) -> bool {
        self.cadeias.contains_key(&m)
    }

    pub fn dvol(&self, m: Moeda) -> Option<f64> {
        self.dvol.get(&m).copied()
    }

    pub fn da_moeda(&self, m: Moeda) -> impl Iterator<Item = &Aberta> {
        self.cadeias.get(&m).into_iter().flat_map(IndexMap::values)
    }

    /// A volatilidade do strike da semana mais perto do preço (a média da put e da call).
    pub fn no_dinheiro(&self, m: Moeda, t: i64) -> Option<f64> {
        let (venc, s) = (escolher_vencimento(self, m, t, Prazo::Semana)?, self.preco(m, t)?);
        let com_iv: Vec<(f64, f64)> =
            self.da_moeda(m).filter(|o| o.venc == venc).filter_map(|o| Some((o.k, o.iv?))).collect();
        let k = com_iv.iter().map(|x| x.0).min_by(|a, b| crescente((a - s).abs(), (b - s).abs()))?;
        Some(media(&com_iv.iter().filter(|x| x.0 == k).map(|x| x.1).collect::<Vec<_>>()))
    }
}

/// O juro da Aave em `t`; sem ele, o dólar parado não rende.
fn juro(aave: Option<&Aave>, t: i64) -> f64 {
    aave.map_or(0.0, |a| a.juro(t))
}

impl Mercado for Vivo {
    fn preco(&self, m: Moeda, _: i64) -> Option<f64> {
        self.precos.get(&m).copied()
    }

    fn juro(&self, t: i64) -> f64 {
        juro(self.aave.as_ref(), t)
    }

    fn implicita(&self, m: Moeda, t: i64) -> Option<f64> {
        self.dvol(m).or_else(|| self.no_dinheiro(m, t))
    }

    fn realizada(&self, m: Moeda, t: i64, dias: i64) -> Option<f64> {
        self.horas.get(&m)?.volatilidade(t, dias)
    }

    fn vencimentos(&self, m: Moeda, t: i64) -> Vec<i64> {
        let mut vs: Vec<i64> = self.da_moeda(m).map(|o| o.venc).filter(|v| *v > t).collect();
        vs.sort_unstable();
        vs.dedup();
        vs
    }

    fn opcoes(&self, m: Moeda, _: i64, lado: Lado, venc: i64) -> Vec<Aberta> {
        self.da_moeda(m).filter(|o| o.venc == venc && o.lado == lado).cloned().collect()
    }

    /// Sem a opção na cadeia, a fórmula com a volatilidade da venda.
    fn marca(&self, o: &Procurada, t: i64) -> Option<(f64, f64)> {
        let na_cadeia = self.cadeias.get(&o.moeda).and_then(|c| c.get(o.inst));
        if let Some(x) = na_cadeia
            && let Some(mark) = x.mark
        {
            return Some((mark, x.ask.unwrap_or(mark * (1.0 + MEIO_SPREAD))));
        }
        let s = self.preco(o.moeda, t)?;
        let anos = (o.venc - t) as f64 / ANO;
        let v = Contrato { s, k: o.k, anos, vol: o.iv.unwrap_or(VOL_PADRAO), lado: o.lado }.preco();
        Some((v, v * (1.0 + MEIO_SPREAD)))
    }

    fn entrega(&self, m: Moeda, venc: i64) -> Option<f64> {
        self.entregas.get(&m)?.get(&data_utc(venc)).copied()
    }
}

/// As entregas da resposta de `get_delivery_prices`.
pub fn ler_entregas(r: &Value) -> HashMap<String, f64> {
    let uma = |x: &Value| Some((texto(&x["date"])?.to_string(), numero(&x["delivery_price"]).filter(|v| *v != 0.0)?));
    lista(&r["data"]).iter().filter_map(uma).collect()
}

/// (o fim da hora, o DVOL em fração) de cada vela da resposta de `get_volatility_index_data`, que vem com o começo dela.
pub fn ler_dvol(r: &Value) -> impl Iterator<Item = (i64, f64)> {
    lista(&r["data"]).iter().filter_map(|x| {
        let fecha = numero(&x[4]).filter(|v| *v != 0.0)?;
        Some((inteiro(&x[0])?.div_euclid(HORA) * HORA + HORA, fecha / 100.0))
    })
}

// ------------------------------------------------------------------------------------------------ o passado
/// As velas de 1 h e o DVOL no lugar da cadeia: a fórmula com o sorriso e o spread.
pub struct Passado<'a> {
    precos: PorMoeda<Horas>,
    dvol: PorMoeda<Horas>,
    curvas: PorMoeda<Curvas>,
    aave: Option<&'a Aave>,
    /// a volatilidade realizada de cada dia, para as horas sem o DVOL
    estimadas: RefCell<HashMap<(Moeda, i64), f64>>,
}

/// O que se cotou de um strike.
struct Cotada {
    bid: Option<f64>,
    ask: f64,
    mark: f64,
    iv: f64,
}

impl<'a> Passado<'a> {
    pub fn novo(
        precos: PorMoeda<Horas>,
        dvol: PorMoeda<Horas>,
        curvas: PorMoeda<Curvas>,
        aave: Option<&'a Aave>,
    ) -> Self {
        Passado { precos, dvol, curvas, aave, estimadas: RefCell::default() }
    }

    /// O DVOL da hora (ou o último até 2 dias antes); sem ele, a realizada de 30 dias × 1,1.
    fn vol(&self, m: Moeda, t: i64) -> f64 {
        if let Some(v) = self.dvol.get(&m).and_then(|d| (0..48).find_map(|k| d.em(t - k * HORA))) {
            return v;
        }
        let dia = t.div_euclid(DIA);
        *self.estimadas.borrow_mut().entry((m, dia)).or_insert_with(|| {
            let realizada = self.precos.get(&m).and_then(|p| p.volatilidade(dia * DIA, 30));
            realizada.map_or(0.55, |r| 1.1 * r)
        })
    }

    fn cotar(&self, m: Moeda, t: i64, s: f64, (k, venc, lado): (f64, i64, Lado)) -> Cotada {
        let padrao = Curvas::default();
        let curvas = self.curvas.get(&m).unwrap_or(&padrao);
        let base = self.vol(m, t);
        let no_indice = Contrato { s, k, anos: (venc - t) as f64 / ANO, vol: base, lado };
        let d = no_indice.delta();
        let iv = base * curvas.razao(lado, d);
        let mark = Contrato { vol: iv, ..no_indice }.preco();
        let tique = TIQUE * s;
        let meio = maior(curvas.meio_spread(lado, d) * mark, tique / 2.0);
        let bid = ((mark - meio) / tique + 1e-9).floor() * tique; // a oferta de compra fica no tique, para baixo
        Cotada { bid: (bid >= tique).then_some(bid), ask: mark + meio, mark, iv }
    }
}

impl Mercado for Passado<'_> {
    fn preco(&self, m: Moeda, t: i64) -> Option<f64> {
        self.precos.get(&m)?.em(t)
    }

    fn juro(&self, t: i64) -> f64 {
        juro(self.aave, t)
    }

    fn implicita(&self, m: Moeda, t: i64) -> Option<f64> {
        Some(self.vol(m, t))
    }

    fn realizada(&self, m: Moeda, t: i64, dias: i64) -> Option<f64> {
        self.precos.get(&m)?.volatilidade(t, dias)
    }

    /// As 8 sextas seguintes.
    fn vencimentos(&self, _: Moeda, t: i64) -> Vec<i64> {
        (1..9).map(|k| sexta_08(t) + k * 7 * DIA).collect()
    }

    /// Os strikes até 40% do preço para cada lado.
    fn opcoes(&self, m: Moeda, t: i64, lado: Lado, venc: i64) -> Vec<Aberta> {
        let Some(s) = self.preco(m, t) else { return vec![] };
        let passo = m.passo_do_strike();
        let centro = (s / passo).round_ties_even();
        let lados = (0.4 * s / passo).trunc() as i64;
        let strikes = (-lados..=lados).map(|i| (centro + i as f64) * passo).filter(|k| *k > 0.0);
        strikes
            .map(|k| {
                let c = self.cotar(m, t, s, (k, venc, lado));
                Aberta {
                    inst: String::new(), // só ao vivo a opção é procurada pelo nome
                    lado,
                    venc,
                    k,
                    s,
                    iv: Some(c.iv),
                    bid: c.bid,
                    ask: Some(c.ask),
                    mark: Some(c.mark),
                }
            })
            .collect()
    }

    fn marca(&self, o: &Procurada, t: i64) -> Option<(f64, f64)> {
        let c = self.cotar(o.moeda, t, self.preco(o.moeda, t)?, (o.k, o.venc, o.lado));
        Some((c.mark, c.ask))
    }

    /// O fechamento da hora que acaba no vencimento.
    fn entrega(&self, m: Moeda, venc: i64) -> Option<f64> {
        self.preco(m, venc)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn instrumentos() {
        let sexta = 1_794_556_800_000; // 13/11/2026 08h UTC
        assert_eq!(ler_instrumento("BTC-13NOV26-83000-P"), Some((Moeda::Btc, sexta, 83000.0, Lado::Put)));
        assert_eq!(ler_instrumento("ETH-4DEC26-1d5-C").map(|x| (x.0, x.2, x.3)), Some((Moeda::Eth, 1.5, Lado::Call)));
        for ruim in ["BTC-31FEB26-83000-P", "BTC-PERPETUAL", "SOL-13NOV26-100-P", "BTC-13NOV26-x-P", "BTC-13NOV26-9-X"]
        {
            assert_eq!(ler_instrumento(ruim), None, "{ruim}");
        }
        assert_eq!((sexta_08(sexta), sexta_08(sexta - 1)), (sexta, sexta - 7 * DIA));
        assert_eq!(ddmm(sexta), "13/11");
        assert!(ultima_do_mes(sexta + 14 * DIA) && !ultima_do_mes(sexta));
    }
}
