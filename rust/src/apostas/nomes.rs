//! Os nomes dos times, que cada fonte escreve de um jeito.

use unicode_normalization::UnicodeNormalization;

const APELIDOS: [(&str, &str); 17] = [
    ("man utd", "manchester united"),
    ("man united", "manchester united"),
    ("man city", "manchester city"),
    ("nott m forest", "nottingham forest"),
    ("nottm forest", "nottingham forest"),
    ("spurs", "tottenham"),
    ("wolves", "wolverhampton"),
    ("inter", "internazionale"),
    ("psg", "paris saint germain"),
    ("paris sg", "paris saint germain"),
    ("ath madrid", "atletico madrid"),
    ("ath bilbao", "athletic bilbao"),
    ("sp lisbon", "sporting"),
    ("atletico mg", "atletico mineiro"),
    ("athletico pr", "athletico paranaense"),
    ("atletico paranaense", "athletico paranaense"),
    ("atletico pr", "athletico paranaense"),
];

const SOBRA: [&str; 31] = [
    "fc", "cf", "ec", "sc", "ac", "afc", "cr", "se", "club", "clube", "de", "da", "do", "the", "ca", "cd", "ss", "as",
    "us", "rc", "sv", "vfb", "vfl", "tsg", "fk", "sk", "esporte", "futebol", "football", "calcio", "1",
];

/// As letras que a normalização do Unicode não desmonta.
fn trocar(c: char) -> Option<&'static str> {
    Some(match c {
        'æ' | 'Æ' => "ae",
        'ø' | 'Ø' => "o",
        'ß' => "ss",
        'œ' | 'Œ' => "oe",
        'ł' | 'Ł' => "l",
        'đ' | 'Đ' | 'ð' => "d",
        'ı' => "i",
        'þ' => "th",
        _ => return None,
    })
}

/// Só as letras sem acento, em minúsculas; o que não é ASCII some.
pub fn sem_acento(s: &str) -> String {
    s.nfkd().filter(char::is_ascii).map(|c| c.to_ascii_lowercase()).collect()
}

/// As palavras (letras e números) de um texto, separadas por um espaço.
fn palavras(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// "São Paulo-SP" → "sao paulo sp"
pub fn norm(s: &str) -> String {
    let mut trocado = String::with_capacity(s.len());
    for c in s.chars() {
        match trocar(c) {
            Some(t) => trocado.push_str(t),
            None => trocado.push(c),
        }
    }
    palavras(&sem_acento(&trocado))
}

fn pedacos(nome: &str) -> Vec<String> {
    let s = norm(nome);
    let s = APELIDOS.iter().find(|a| a.0 == s).map_or(s, |a| a.1.to_string());
    let uteis: Vec<String> = s.split(' ').filter(|t| !SOBRA.contains(t)).map(Into::into).collect();
    if uteis.is_empty() { s.split(' ').filter(|t| !t.is_empty()).map(Into::into).collect() } else { uteis }
}

/// Se dois nomes são do mesmo time ("Man City" × "Manchester United" não bate).
pub fn mesmo_time(a: &str, b: &str) -> bool {
    let (a, b) = (pedacos(a), pedacos(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let casa = |x: &str, y: &str| x == y || (x.len().min(y.len()) >= 2 && (x.starts_with(y) || y.starts_with(x)));
    let batem = a.iter().filter(|x| b.iter().any(|y| casa(x, y))).count();
    let menor = a.len().min(b.len());
    batem >= menor.min(2) && batem as f64 / menor as f64 >= 0.5
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(norm(" São Paulo-SP "), "sao paulo sp");
        assert_eq!(norm("Bodø/Glimt"), "bodo glimt");
        for (a, b) in [
            ("Man City", "Manchester City FC"),
            ("Atlético-MG", "Atletico Mineiro"),
            ("Ath Madrid", "Atlético de Madrid"),
            ("CR Flamengo", "Flamengo"),
            ("Nott'm Forest", "Nottingham Forest"),
        ] {
            assert!(mesmo_time(a, b), "{a} × {b}");
        }
        for (a, b) in [("Man City", "Manchester United"), ("Atletico Mineiro", "Atletico Madrid"), ("", "Bahia")] {
            assert!(!mesmo_time(a, b), "{a} × {b}");
        }
    }
}
