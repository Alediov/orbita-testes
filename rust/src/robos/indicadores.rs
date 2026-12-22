//! Os indicadores de análise técnica, nas velas de 1 h (da mais velha para a mais nova).

use super::horas::Horas;
use crate::num::{arred_int, maior, menor, soma};
use crate::tempo::DIA;

/// As últimas `n`.
pub fn ultimas(xs: &[f64], n: usize) -> &[f64] {
    &xs[xs.len() - n..]
}

pub fn maxima(xs: &[f64]) -> f64 {
    xs.iter().copied().fold(f64::NEG_INFINITY, maior)
}

pub fn minima(xs: &[f64]) -> f64 {
    xs.iter().copied().fold(f64::INFINITY, menor)
}

pub fn media(xs: &[f64]) -> f64 {
    soma(xs.iter().copied()) / xs.len() as f64
}

/// A média móvel exponencial (começa pela média simples das primeiras `n`).
pub fn ema(xs: &[f64], n: usize) -> f64 {
    if xs.len() < n {
        return media(xs);
    }
    let k = 2.0 / (n + 1) as f64;
    xs[n..].iter().fold(media(&xs[..n]), |e, x| x * k + e * (1.0 - k))
}

/// O RSI de Wilder (0 a 100). Precisa de `n` + 1 velas.
pub fn rsi(xs: &[f64], n: usize) -> f64 {
    let dif: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let (mut g, mut p) = (0.0, 0.0);
    for d in &dif[..n] {
        g += maior(*d, 0.0);
        p += maior(-d, 0.0);
    }
    let nf = n as f64;
    g /= nf;
    p /= nf;
    for d in &dif[n..] {
        g = (g * (nf - 1.0) + maior(*d, 0.0)) / nf;
        p = (p * (nf - 1.0) + maior(-d, 0.0)) / nf;
    }
    if p == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + g / p) }
}

/// O meio entre a máxima e a mínima das `n` velas que terminam na vela `i`.
fn meio(altas: &[f64], baixas: &[f64], i: usize, n: usize) -> f64 {
    (maxima(&altas[i + 1 - n..=i]) + minima(&baixas[i + 1 - n..=i])) / 2.0
}

pub struct Ichimoku {
    pub tenkan: f64,
    pub kijun: f64,
    /// as duas bordas da nuvem de agora, desenhada `b` velas atrás
    pub nuvem: (f64, f64),
}

/// None sem 3 × `b` velas.
pub fn ichimoku(altas: &[f64], baixas: &[f64], a: usize, b: usize) -> Option<Ichimoku> {
    if altas.len() < 3 * b {
        return None;
    }
    let i = altas.len() - 1;
    let j = i - b;
    let m = |i, n| meio(altas, baixas, i, n);
    Some(Ichimoku { tenkan: m(i, a), kijun: m(i, b), nuvem: ((m(j, a) + m(j, b)) / 2.0, m(j, 2 * b)) })
}

/// A oscilação verdadeira da vela `i` (conta o salto desde o fechamento anterior).
fn oscilacao(altas: &[f64], baixas: &[f64], fechos: &[f64], i: usize) -> f64 {
    let antes = fechos[i - 1];
    maior(maior(altas[i] - baixas[i], (altas[i] - antes).abs()), (baixas[i] - antes).abs())
}

/// (+DI, −DI, ADX) de Wilder pelas últimas 6n velas (a suavização já esqueceu o resto). None sem 2n + 1.
pub fn dmi(altas: &[f64], baixas: &[f64], fechos: &[f64], n: usize) -> Option<(f64, f64, f64)> {
    let m = fechos.len().min(6 * n + 1);
    if m < 2 * n + 1 {
        return None;
    }
    let (hs, ls, cs) = (ultimas(altas, m), ultimas(baixas, m), ultimas(fechos, m));
    let (mut tr, mut mais, mut menos) = (vec![], vec![], vec![]);
    for i in 1..m {
        let (sobe, desce) = (hs[i] - hs[i - 1], ls[i - 1] - ls[i]);
        mais.push(if sobe > desce && sobe > 0.0 { sobe } else { 0.0 });
        menos.push(if desce > sobe && desce > 0.0 { desce } else { 0.0 });
        tr.push(oscilacao(hs, ls, cs, i));
    }
    let nf = n as f64;
    let do_comeco = |xs: &[f64]| soma(xs[..n].iter().copied());
    let (mut st, mut sp, mut sm) = (do_comeco(&tr), do_comeco(&mais), do_comeco(&menos));
    let mut dxs = vec![];
    let (mut p, mut q) = (0.0, 0.0);
    for k in n..=tr.len() {
        if k > n {
            st = st - st / nf + tr[k - 1];
            sp = sp - sp / nf + mais[k - 1];
            sm = sm - sm / nf + menos[k - 1];
        }
        (p, q) = if st <= 0.0 { (0.0, 0.0) } else { (100.0 * sp / st, 100.0 * sm / st) };
        dxs.push(if p + q > 0.0 { 100.0 * (p - q).abs() / (p + q) } else { 0.0 });
    }
    let primeiros = &dxs[..n.min(dxs.len())];
    let adx = dxs[primeiros.len()..].iter().fold(media(primeiros), |a, d| (a * (nf - 1.0) + d) / nf);
    Some((p, q, adx))
}

/// (KST, linha de sinal) de Pring: as variações de 10, 15, 20 e 30 velas, suavizadas por médias de 10, 10, 10 e 15, com
/// pesos de 1 a 4; o sinal é a média de 9. `x` estica os prazos. None sem velas.
pub fn kst(cs: &[f64], x: f64) -> Option<(f64, f64)> {
    const SINAL: usize = 9;
    let esticar = |n: f64| arred_int(n * x).max(2) as usize;
    let prazos = [(10.0, 10.0), (15.0, 10.0), (20.0, 10.0), (30.0, 15.0)].map(|(r, m)| (esticar(r), esticar(m)));
    if cs.len() < prazos.iter().map(|(r, m)| r + m).max()? + SINAL {
        return None;
    }
    let valor = |i: usize| {
        let mut tot = 0.0;
        for (w, (r, m)) in (1..).zip(prazos) {
            tot += f64::from(w) * soma((i + 1 - m..=i).map(|j| (cs[j] / cs[j - r] - 1.0) * 100.0)) / m as f64;
        }
        tot
    };
    let serie: Vec<f64> = (cs.len() - SINAL..cs.len()).map(valor).collect();
    Some((serie[SINAL - 1], media(&serie)))
}

/// (linha do stop dos vendidos, linha do stop dos comprados) de Chande e Kroll: a maior das últimas `q` (máxima de `p`
/// velas − x × a oscilação média de `p`) e a menor das últimas `q` (mínima de `p` + x × a oscilação média). None sem
/// p + q + 1 velas.
pub fn chande_kroll(altas: &[f64], baixas: &[f64], fechos: &[f64], p: usize, x: f64, q: usize) -> Option<(f64, f64)> {
    let n = fechos.len();
    if n < p + q + 1 {
        return None;
    }
    let (mut cima, mut baixo) = (f64::NEG_INFINITY, f64::INFINITY);
    for j in n - q..n {
        let atr = soma((j + 1 - p..=j).map(|i| oscilacao(altas, baixas, fechos, i))) / p as f64;
        cima = maior(cima, maxima(&altas[j + 1 - p..=j]) - x * atr);
        baixo = menor(baixo, minima(&baixas[j + 1 - p..=j]) + x * atr);
    }
    Some((cima, baixo))
}

pub struct Pivos {
    pub p: f64,
    pub r1: f64,
    pub s1: f64,
    pub r2: f64,
    pub s2: f64,
}

/// Os pivôs clássicos do dia anterior (UTC, o dia do mercado cripto). `t` é o fim da vela que acabou de fechar. None com
/// menos de 20 horas daquele dia.
pub fn pivos(horas: &Horas, t: i64) -> Option<Pivos> {
    let hoje = (t + 1).div_euclid(DIA) * DIA;
    let ontem: Vec<_> = horas.0.range(hoje - DIA..hoje).map(|x| x.1).collect();
    if ontem.len() < 20 {
        return None;
    }
    let h = ontem.iter().map(|x| x.alta).fold(f64::NEG_INFINITY, maior);
    let l = ontem.iter().map(|x| x.baixa).fold(f64::INFINITY, menor);
    let p = (h + l + ontem[ontem.len() - 1].fecho) / 3.0;
    Some(Pivos { p, r1: 2.0 * p - l, s1: 2.0 * p - h, r2: p + (h - l), s2: p - (h - l) })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn medias_e_rsi() {
        assert_eq!((ema(&[1.0, 3.0], 5), ema(&[2.0; 30], 9)), (2.0, 2.0));
        let sobe: Vec<f64> = (0..40).map(f64::from).collect();
        assert_eq!(rsi(&sobe, 14), 100.0);
        let vaivem: Vec<f64> = (0..41).map(|i| f64::from(i % 2)).collect();
        assert!((rsi(&vaivem, 14) - 50.0).abs() < 4.0);
    }

    #[test]
    fn na_subida_os_indicadores_apontam_para_cima() {
        let cs: Vec<f64> = (0..200).map(|i| 100.0 * 1.001f64.powi(i)).collect();
        let (hs, ls): (Vec<f64>, Vec<f64>) = cs.iter().map(|c| (c * 1.002, c * 0.998)).unzip();
        let i = ichimoku(&hs, &ls, 9, 26).unwrap();
        assert!(i.tenkan > i.kijun && cs[199] > maior(i.nuvem.0, i.nuvem.1));
        let (mais, menos, adx) = dmi(&hs, &ls, &cs, 14).unwrap();
        assert!(mais > menos && adx > 90.0);
        assert!(kst(&cs, 1.0).unwrap().0 > 0.0);
        let (a, b) = chande_kroll(&hs, &ls, &cs, 10, 1.0, 9).unwrap();
        assert!(cs[199] > maior(a, b));
        assert!(ichimoku(&hs[..77], &ls[..77], 9, 26).is_none() && dmi(&hs[..28], &ls[..28], &cs[..28], 14).is_none());
        assert!(kst(&cs[..53], 1.0).is_none() && chande_kroll(&hs[..19], &ls[..19], &cs[..19], 10, 1.0, 9).is_none());
    }
}
