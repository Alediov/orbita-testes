//! As palavras das páginas: sem acento, em frases, cortadas.

use fancy_regex::{Regex, RegexBuilder};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Uma expressão regular do código, compilada uma vez. É a `fancy-regex` porque várias olham o que vem antes ou depois.
macro_rules! regex {
    ($padrao:expr) => {{
        static R: std::sync::LazyLock<$crate::even3::texto::Rx> =
            std::sync::LazyLock::new(|| $crate::even3::texto::Rx::nova($padrao));
        &*R
    }};
}
pub(crate) use regex;

/// A `Regex` sem o limite de voltas (uma página longa passava dele): os padrões são os do código, nenhum explode.
pub struct Rx(Regex);

impl Rx {
    pub fn nova(padrao: &str) -> Self {
        Rx(RegexBuilder::new(padrao).backtrack_limit(usize::MAX).build().expect("expressão regular do código"))
    }

    pub fn is_match(&self, t: &str) -> bool {
        self.0.is_match(t).unwrap_or(false)
    }

    pub fn find<'t>(&self, t: &'t str) -> Option<fancy_regex::Match<'t>> {
        self.0.find(t).ok().flatten()
    }

    pub fn find_iter<'t>(&self, t: &'t str) -> impl Iterator<Item = fancy_regex::Match<'t>> {
        self.0.find_iter(t).map_while(Result::ok)
    }

    pub fn captures<'t>(&self, t: &'t str) -> Option<fancy_regex::Captures<'t>> {
        self.0.captures(t).ok().flatten()
    }

    pub fn captures_iter<'t>(&self, t: &'t str) -> impl Iterator<Item = fancy_regex::Captures<'t>> {
        self.0.captures_iter(t).map_while(Result::ok)
    }

    pub fn replace_all(&self, t: &str, por: impl fancy_regex::Replacer) -> String {
        self.0.replace_all(t, por).into_owned()
    }

    /// Os pedaços entre um achado e outro.
    pub fn split<'t>(&self, t: &'t str) -> Vec<&'t str> {
        let (mut partes, mut de) = (vec![], 0);
        for m in self.find_iter(t) {
            partes.push(&t[de..m.start()]);
            de = m.end();
        }
        partes.push(&t[de..]);
        partes
    }
}

/// Uma lista de padrões, compilada uma vez.
pub type Padroes = LazyLock<Vec<Rx>>;

pub fn algum(padroes: &[Rx], t: &str) -> bool {
    padroes.iter().any(|r| r.is_match(t))
}

pub fn sem_acento(t: &str) -> String {
    t.nfd().filter(|c| !is_combining_mark(*c)).collect()
}

/// Minúsculas, sem acento, espaços simples: só para procurar.
pub fn norm(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for c in sem_acento(t).to_lowercase().chars() {
        let espaco = matches!(c, ' ' | '\t' | '\u{a0}');
        if !espaco {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

/// As linhas, também as separadas por marcas que não são "\n" (as páginas trazem U+2028).
pub fn linhas(t: &str) -> impl Iterator<Item = &str> {
    t.split(['\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}'])
}

/// As frases e linhas curtas: o trecho que prova algo.
pub fn frases(texto: &str) -> Vec<&str> {
    let fim_de_frase = regex!(r"(?<=[.!?;])\s+(?=[A-ZÁÉÍÓÚÂÊÔÃÕÇ0-9•\-–])");
    let partes = linhas(texto).flat_map(|l| fim_de_frase.split(l.trim()));
    partes.map(|p| p.trim_matches([' ', '•', '-', '–', '\t'])).filter(|p| !p.is_empty()).collect()
}

/// Numa linha só, com reticências se passar de `n` letras.
pub fn curto(t: &str, n: usize) -> String {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= n {
        return t;
    }
    let cortado: String = t.chars().take(n - 1).collect();
    format!("{}…", cortado.trim_end())
}

/// As `n` letras antes desse ponto.
pub fn volta_de(t: &str, ponto: usize, n: usize) -> &str {
    let de = t[..ponto].char_indices().rev().nth(n - 1).map_or(0, |(i, _)| i);
    &t[de..ponto]
}

/// As `n` letras a partir desse ponto.
pub fn depois_de(t: &str, ponto: usize, n: usize) -> &str {
    let ate = t[ponto..].char_indices().nth(n).map_or(t.len(), |(i, _)| ponto + i);
    &t[ponto..ate]
}
