//! HTML em texto, as datas dos feeds e as palavras sem acento.

use crate::tempo::{dia_valido, instante_iso, iso_utc};
use regex::Regex;
use sha1::{Digest, Sha1};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub fn rx(padrao: &str) -> Regex {
    Regex::new(padrao).expect("expressão regular do código")
}

macro_rules! regex {
    ($padrao:expr) => {{
        static R: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| crate::ideias::texto::rx($padrao));
        &*R
    }};
}
pub(super) use regex;

/// `&eacute;` → é
pub fn entidades(s: &str) -> String {
    html_escape::decode_html_entities(s).into_owned()
}

pub fn sem_tags(s: &str, no_lugar: &str) -> String {
    regex!(r"<[^>]+>").replace_all(s, no_lugar).into_owned()
}

/// Todo espaço (também o de parágrafo) vira um só.
pub fn uma_linha(s: &str) -> String {
    regex!(r"\s+").replace_all(s, " ").trim().to_string()
}

/// O HTML sem essas marcas e o que há dentro delas.
pub fn sem_marcas(html: &str, nomes: &[&str]) -> String {
    let tirar = |h: String, m: &&str| rx(&format!(r"(?is)<{m}\b[^>]*>.*?</{m}>")).replace_all(&h, " ").into_owned();
    nomes.iter().fold(html.to_string(), tirar)
}

/// HTML em texto corrido: um parágrafo por linha.
pub fn de_html(html: &str) -> String {
    let h = sem_marcas(html, &["script", "style"]);
    let h = regex!(r"(?i)<br\s*/?>|</p>|</li>|</h\d>").replace_all(&h, "\n");
    let t = entidades(&sem_tags(&h, " "));
    let t = regex!(r"\n\s*\n+").replace_all(&t, "\n");
    regex!(r"[ \t\r\x0C\x0B]+").replace_all(&t, " ").trim().to_string()
}

pub fn cortar(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// O id de um item que não é vídeo: a letra da origem e o começo do SHA-1 do link.
pub fn id_do_link(letra: char, link: &str) -> String {
    let hex: String = Sha1::digest(link).iter().map(|b| format!("{b:02x}")).collect();
    format!("{letra}{}", &hex[..10])
}

/// A data de um feed, RFC 822 ("Tue, 10 Nov 2026 12:00:00 -0300") ou ISO, em UTC.
pub fn data(s: &str) -> Option<String> {
    let s = s.trim();
    rfc822(s).or_else(|| instante_iso(s)).map(iso_utc)
}

fn rfc822(s: &str) -> Option<i64> {
    const MESES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let c = regex!(r"(?i)^(?:[a-z]+,?\s+)?(\d{1,2})\s+([a-z]{3})[a-z]*\s+(\d{4})\s+(\d{1,2}):(\d{2})(?::(\d{2}))?\s*([+-]\d{4}|[a-z]+)?")
        .captures(s)?;
    let n = |k: usize| c.get(k).map_or(Some(0), |x| x.as_str().parse::<i64>().ok());
    let mes = MESES.iter().position(|m| c[2].eq_ignore_ascii_case(m))? as i64 + 1;
    let fuso = match c.get(7).map_or("", |x| x.as_str()) {
        z if z.starts_with(['+', '-']) => {
            let v: i64 = z[1..].parse().ok()?;
            (v / 100 * 60 + v % 100) * if z.starts_with('-') { -1 } else { 1 }
        }
        "EDT" => -4 * 60,
        "EST" | "CDT" => -5 * 60,
        "CST" | "MDT" => -6 * 60,
        "MST" | "PDT" => -7 * 60,
        "PST" => -8 * 60,
        _ => 0,
    };
    let minutos = dia_valido(n(3)?, mes, n(1)?)? * 1440 + n(4)? * 60 + n(5)? - fuso;
    Some((minutos * 60 + n(6)?) * 1000)
}

/// Minúsculas, sem acento.
pub fn dobrar(s: &str) -> String {
    s.to_lowercase().nfd().filter(|c| !is_combining_mark(*c)).collect()
}

/// "1,2 mi de inscritos" → 1.200.000
pub fn numero(s: &str) -> Option<i64> {
    let t = dobrar(s).replace('.', "").replace(',', ".");
    let c = regex!(r"([\d.]+)\s*(mil|mi|k|m)?").captures(&t)?;
    let vezes = match c.get(2).map_or("", |x| x.as_str()) {
        "mi" | "m" => 1e6,
        "mil" | "k" => 1e3,
        _ => 1.0,
    };
    Some((c[1].parse::<f64>().ok()? * vezes) as i64)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn datas() {
        let d = |s: &str| data(s).unwrap_or_default();
        assert_eq!(d("Tue, 10 Nov 2026 12:00:00 -0300"), "2026-11-10T15:00:00Z");
        assert_eq!(
            (d("10 Nov 2026 12:00 GMT"), d("Tue, 10 Nov 2026 07:00:00 EST")),
            (d("2026-11-10T12:00:00Z"), d("2026-11-10T12:00:00Z"))
        );
        assert_eq!((data("ontem"), data("")), (None, None));
    }

    #[test]
    fn textos() {
        let h = "<style>x</style><p>Um <b>app</b> &amp; outro</p>\n\n<p>Pr&aacute;tica</p><SCRIPT a>y</SCRIPT>";
        assert_eq!(de_html(h), "Um app & outro\n Prática");
        assert_eq!(id_do_link('r', "https://blog.test/1").len(), 11);
        assert_eq!(
            (dobrar("Ação É"), numero("16,7 mil inscritos"), numero("1.234 vídeos")),
            ("acao e".into(), Some(16_700), Some(1234))
        );
        assert_eq!((numero("1,2 mi de inscritos"), numero("nenhum")), (Some(1_200_000), None));
    }
}
