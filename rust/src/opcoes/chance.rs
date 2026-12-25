//! A chance que as opções dão de a moeda terminar acima de um preço, num instante.

use super::formula::{ANO, Contrato};
use super::mercado::{Mercado, Vivo};
use super::{Lado, Moeda};
use crate::fonte::{Erro, Fonte, Resposta, numero};
use crate::num::{limitar, media};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// O pedaço do preço, para cada lado do alvo, em que a chance é medida.
const PASSO: f64 = 0.0025;

/// A cadeia de opções de agora de uma moeda.
pub fn cadeia(fonte: &mut dyn Fonte, m: Moeda) -> Resposta<Vivo> {
    let r = fonte.deribit("get_book_summary_by_currency", json!({"currency": m.nome(), "kind": "option"}))?;
    let Some(l) = r.as_array().filter(|l| !l.is_empty()) else {
        return Err(Erro(format!("cadeia de {} vazia", m.nome())));
    };
    let indice = fonte.deribit("get_index_price", json!({"index_name": m.indice()})).unwrap_or(Value::Null);
    let mut mk = Vivo::default();
    mk.por_cadeia(m, l, numero(&indice["index_price"]), Default::default());
    Ok(mk)
}

/// A chance de `m` estar em `alvo` ou acima em `fim`, vista em `t`, pelo primeiro vencimento a partir dali.
///
/// É a inclinação do preço da call em volta do alvo, com a volatilidade de cada strike: a fórmula com uma volatilidade
/// só erraria quando o mercado cobra mais caro pela queda do que pela alta.
pub fn acima_de(mk: &Vivo, m: Moeda, t: i64, fim: i64, alvo: f64) -> Option<f64> {
    if fim <= t || alvo <= 0.0 {
        return None;
    }
    let venc = mk.vencimentos(m, t).into_iter().find(|v| *v >= fim)?;
    let (mut futuro, mut ivs) = (None, BTreeMap::<u64, Vec<f64>>::new());
    for o in mk.da_moeda(m).filter(|o| o.venc == venc) {
        if let Some(iv) = o.iv {
            futuro.get_or_insert(o.s);
            ivs.entry((o.k * 100.0) as u64).or_default().push(iv);
        }
    }
    // a média da put e da call de cada strike
    let curva: Vec<(f64, f64)> = ivs.iter().map(|(k, v)| (*k as f64 / 100.0, media(v))).collect();
    if curva.len() < 3 {
        return None;
    }
    let anos = (fim - t) as f64 / ANO;
    let call = |k: f64| Some(Contrato { s: futuro?, k, anos, vol: na_curva(&curva, k), lado: Lado::Call }.preco());
    let h = alvo * PASSO;
    Some(limitar((call(alvo - h)? - call(alvo + h)?) / (2.0 * h), 0.0, 1.0))
}

/// Em linha reta entre os dois strikes vizinhos; fora deles, a do último.
fn na_curva(curva: &[(f64, f64)], k: f64) -> f64 {
    let i = curva.partition_point(|x| x.0 < k);
    if i == 0 || i == curva.len() {
        return curva[i.min(curva.len() - 1)].1;
    }
    let ((a, va), (b, vb)) = (curva[i - 1], curva[i]);
    va + (vb - va) * (k - a) / (b - a)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::{DIA, HORA};

    /// Vencimento de 26/12/2026 às 08h UTC, com o futuro a 100 mil e a volatilidade de cada strike.
    fn cadeia_de(iv: impl Fn(f64) -> f64) -> Vivo {
        let l: Vec<Value> = (90..=110)
            .flat_map(|k| ["P", "C"].map(|lado| (k as f64 * 1000.0, lado)))
            .map(|(k, lado)| {
                json!({"instrument_name": format!("BTC-26DEC26-{k:.0}-{lado}"), "underlying_price": 100_000.0,
                       "estimated_delivery_price": 100_000.0, "mark_iv": iv(k) * 100.0, "mark_price": 0.01})
            })
            .collect();
        let mut mk = Vivo::default();
        mk.por_cadeia(Moeda::Btc, &l, Some(100_000.0), Default::default());
        mk
    }

    #[test]
    fn a_chance_pelas_opcoes() {
        let fim = crate::tempo::instante_iso("2026-12-26T06:00:00Z").unwrap();
        let em = |mk: &Vivo, t, alvo| acima_de(mk, Moeda::Btc, t, fim, alvo);
        let reta = cadeia_de(|_| 0.5);
        let t = fim - DIA;
        let meio = em(&reta, t, 100_000.0).unwrap();
        assert!((meio - 0.49478).abs() < 1e-3, "{meio}");
        // um desvio de um dia (2,6%) acima: 16%
        assert!((em(&reta, t, 102_650.0).unwrap() - 0.157).abs() < 0.005);
        assert!(em(&reta, fim - HORA, 103_000.0).unwrap() < 1e-6 && em(&reta, fim - HORA, 97_000.0).unwrap() > 0.99);
        // a queda mais cara que a alta: a chance de ficar acima do meio sobe
        let torta = cadeia_de(|k| 0.5 - (k - 100_000.0) / 100_000.0);
        assert!(em(&torta, t, 100_000.0).unwrap() > meio + 0.01);
        assert_eq!((em(&reta, fim, 1.0), em(&Vivo::default(), t, 1.0)), (None, None));
    }
}
