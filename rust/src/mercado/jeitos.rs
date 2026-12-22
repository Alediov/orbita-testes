//! Os jeitos de copiar: cada carteira tem uma conta fictícia por jeito, com a chave "3x1s" (3×, 1 min de atraso, a
//! variante "s").

use crate::conta::CAPITAL;
use crate::sim::Conta;
use serde_json::{Value, json};

pub const PADRAO: &str = "3x1";
pub const ALAVANCAGENS: [i64; 3] = [1, 3, 5];
pub const ATRASOS_MIN: [i64; 2] = [1, 5];
/// O único com 5 min de atraso, para ver se o atraso pesa.
pub const CONTROLE_ATRASO: &str = "3x5";

/// (a variante, as alavancagens dela, o nome no app), todas com 1 min de atraso.
const VARIANTES: [(&str, &[i64], &str); 9] = [
    ("s", &[3, 5], "saídas de segurança"),
    ("l", &[3, 5], "ordem limite"),
    ("m", &[3, 5], "só as moedas boas"),
    ("a2", &[5], "amplificada × 2"),
    ("a3", &[5], "amplificada × 3"),
    ("f", &[2, 5], "entrada fixa de US$ 50"),
    ("p20", &[3], "para ao cair 20%"),
    ("p25", &[3, 5], "para ao cair 25%"),
    ("p30", &[3], "para ao cair 30%"),
];

/// Todos os jeitos, na ordem do app.
pub fn todos() -> Vec<String> {
    let mut out: Vec<String> = ALAVANCAGENS.iter().map(|a| format!("{a}x1")).collect();
    out.push(CONTROLE_ATRASO.into());
    out.extend(VARIANTES.iter().flat_map(|(v, alavs, _)| alavs.iter().map(move |a| format!("{a}x1{v}"))));
    out
}

/// Os que têm teste no período da escolha: sem o "m", porque as moedas boas saem desse mesmo período.
pub fn com_historico() -> impl Iterator<Item = String> {
    todos().into_iter().filter(|k| !k.ends_with('m'))
}

/// (alavancagem, atraso em minutos, variante)
fn partes(chave: &str) -> Option<(i64, i64, &str)> {
    let (alav, resto) = chave.split_once('x')?;
    let n = resto.find(|c: char| !c.is_ascii_digit()).unwrap_or(resto.len());
    Some((alav.parse().ok()?, resto[..n].parse().ok()?, &resto[n..]))
}

/// A conta de um dos `todos()`, que começa em `inicio`; `boas`: as moedas que a variante "m" copia.
pub fn nova_conta(chave: &str, inicio: i64, boas: &[String]) -> Conta {
    let (alav, atraso, v) = partes(chave).unwrap_or_else(|| unreachable!("jeito de copiar {chave:?}"));
    Conta::nova(alav, atraso * 60_000, CAPITAL, inicio).com_variante(v, (v == "m").then(|| boas.to_vec()))
}

/// As variantes como o app lê.
pub fn variantes_json() -> Value {
    VARIANTES
        .iter()
        .map(|(v, alavs, nome)| ((*v).to_string(), json!({"nome": nome, "alavancagens": alavs})))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_contas_de_cada_jeito() {
        assert_eq!(todos().len(), 18);
        assert_eq!(partes("5x1p25"), Some((5, 1, "p25")));
        let c = nova_conta("3x5", 7, &[]);
        assert_eq!((c.alav, c.atraso, c.inicio, c.variante.as_str(), c.moedas), (3, 300_000, 7, "", None));
        assert_eq!(nova_conta("3x1m", 0, &["BTC".into()]).moedas, Some(vec!["BTC".into()]));
    }
}
