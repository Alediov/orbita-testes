//! As contas que precisam dar o MESMO número do Python: a soma, a potência, o arredondamento e a estatística.

use std::hint::black_box;

/// `sum()` do Python 3.12 em diante: soma compensada (Neumaier). Uma soma simples difere na última casa.
pub fn soma(xs: impl IntoIterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0_f64, 0.0_f64);
    for x in xs {
        let t = s + x;
        c += if s.abs() >= x.abs() { (s - t) + x } else { (x - t) + s };
        s = t;
    }
    if c != 0.0 && c.is_finite() { s + c } else { s }
}

/// `x ** y`: sempre a `pow` da libm (o compilador troca `x.powf(2.0)` por `x * x`, que às vezes difere na última casa).
pub fn pot(x: f64, y: f64) -> f64 {
    x.powf(black_box(y))
}

/// `round(v, casas)`: arredonda o valor exato, com o empate para o par.
pub fn arred(v: f64, casas: usize) -> f64 {
    if !v.is_finite() {
        return v;
    }
    format!("{v:.casas$}").parse().unwrap_or(v)
}

/// `int(round(v))`
pub fn arred_int(v: f64) -> i64 {
    v.round_ties_even() as i64
}

/// `max(a, b)` e `min(a, b)` do Python: no empate (ou NaN) fica o primeiro.
pub fn maior(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

pub fn menor(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

pub fn limitar(v: f64, min: f64, max: f64) -> f64 {
    maior(min, menor(max, v))
}

/// `x or outro`: None e zero são falsos.
pub fn ou(x: Option<f64>, outro: f64) -> f64 {
    match x {
        Some(v) if v != 0.0 => v,
        _ => outro,
    }
}

/// O texto de um número como o Python escreve (`repr`): os menores que 0,0001 em notação científica.
pub fn repr(v: f64) -> String {
    if v == 0.0 || v.abs() >= 1e-4 {
        return format!("{v:?}");
    }
    let s = format!("{v:e}");
    match s.split_once("e-") {
        Some((m, e)) => format!("{m}e-{e:0>2}"),
        None => s,
    }
}

pub fn media(xs: &[f64]) -> f64 {
    soma(xs.iter().copied()) / xs.len() as f64
}

/// `statistics.pstdev`
pub fn desvio_pop(xs: &[f64]) -> f64 {
    let m = media(xs);
    (soma(xs.iter().map(|x| (x - m) * (x - m))) / xs.len() as f64).sqrt()
}

/// `statistics.median`
pub fn mediana(xs: &[f64]) -> Option<f64> {
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(v[n / 2]),
        _ => Some((v[n / 2 - 1] + v[n / 2]) / 2.0),
    }
}

/// A faixa de Wilson (95%) da fração `k` em `n`.
pub fn wilson(k: usize, n: usize) -> Option<(f64, f64)> {
    if n == 0 {
        return None;
    }
    let (z, n) = (1.96, n as f64);
    let p = k as f64 / n;
    let den = 1.0 + z * z / n;
    let centro = (p + z * z / (2.0 * n)) / den;
    let meia = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / den;
    Some((maior(0.0, centro - meia), menor(1.0, centro + meia)))
}

/// A mesma, com 4 casas.
pub fn wilson_4(k: usize, n: usize) -> Option<[f64; 2]> {
    wilson(k, n).map(|(lo, hi)| [arred(lo, 4), arred(hi, 4)])
}

/// O primeiro item com a maior nota (o `max(xs, key=…)` do Python).
pub fn primeiro_maior<T>(xs: impl IntoIterator<Item = T>, nota: impl Fn(&T) -> f64) -> Option<T> {
    let mut melhor: Option<(f64, T)> = None;
    for x in xs {
        let n = nota(&x);
        if melhor.as_ref().is_none_or(|(m, _)| n > *m) {
            melhor = Some((n, x));
        }
    }
    melhor.map(|(_, x)| x)
}

/// Ordem crescente de números sem NaN, para `sort_by` (estável, como o do Python).
pub fn crescente(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

pub fn decrescente(a: f64, b: f64) -> std::cmp::Ordering {
    crescente(b, a)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn soma_e_arredondamento_do_python() {
        assert_eq!(soma([0.1; 10]), 1.0); // a soma simples dá 0,9999999999999999
        assert_eq!(soma([1e16, 1.0, -1e16]), 1.0);
        assert_eq!((arred(0.5, 0), arred(1.5, 0), arred(2.5, 0)), (0.0, 2.0, 2.0));
        assert_eq!((arred(2.675, 2), arred(0.125, 2), arred(0.375, 2)), (2.67, 0.12, 0.38));
        assert_eq!((arred_int(2.5), arred_int(3.5), arred_int(-2.5)), (2, 4, -2));
        assert_eq!((repr(0.05), repr(2.0), repr(-0.000015)), ("0.05".into(), "2.0".into(), "-1.5e-05".into()));
        assert_eq!(mediana(&[3.0, 1.0, 2.0, 10.0]), Some(2.5));
        assert_eq!(primeiro_maior([(1, 2.0), (2, 3.0), (3, 3.0)], |x| x.1), Some((2, 3.0)));
    }
}
