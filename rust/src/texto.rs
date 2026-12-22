//! Os números nos textos que o app mostra ("US$ 1.234,56").

/// 1.234,56
pub fn num_br(v: f64, casas: usize) -> String {
    let s = format!("{:.casas$}", v.abs());
    let (int, dec) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::from(if v.is_sign_negative() { "-" } else { "" });
    for (k, c) in int.chars().enumerate() {
        if k > 0 && (int.len() - k) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if casas > 0 {
        out.push(',');
        out.push_str(dec);
    }
    out
}

pub fn moeda_br(v: f64) -> String {
    moeda_casas(v, 2)
}

pub fn moeda_casas(v: f64, casas: usize) -> String {
    format!("{}US$ {}", if v < 0.0 { "−" } else { "" }, num_br(v.abs(), casas))
}

/// Um preço: sem centavos a partir de US$ 1.000.
pub fn preco_br(v: f64) -> String {
    moeda_casas(v, if v >= 1000.0 { 0 } else { 2 })
}

pub fn pct_br(v: f64, casas: usize) -> String {
    format!("{}%", num_br(v * 100.0, casas))
}

/// US$ 1,2 mi
pub fn dinheiro_curto(v: f64) -> String {
    if v >= 1e9 {
        format!("US$ {} bi", num_br(v / 1e9, 1))
    } else if v >= 1e6 {
        format!("US$ {} mi", num_br(v / 1e6, 1))
    } else if v >= 1e3 {
        format!("US$ {} mil", num_br(v / 1e3, 0))
    } else {
        moeda_br(v)
    }
}

/// 0x1234…abcd
pub fn curto(e: &str) -> String {
    let n = e.chars().count();
    if n <= 12 {
        return e.to_string();
    }
    let fim: String = e.chars().skip(n - 4).collect();
    format!("{}…{fim}", e.chars().take(6).collect::<String>())
}

/// "a, b e c"
pub fn lista_nomes<S: AsRef<str>>(nomes: &[S]) -> String {
    let n: Vec<&str> = nomes.iter().map(AsRef::as_ref).collect();
    match n.as_slice() {
        [] => String::new(),
        [um] => (*um).to_string(),
        [antes @ .., fim] => format!("{} e {fim}", antes.join(", ")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros() {
        assert_eq!(num_br(1234567.891, 2), "1.234.567,89");
        assert_eq!((num_br(999.0, 0), num_br(1000.0, 0)), ("999".into(), "1.000".into()));
        assert_eq!(moeda_br(-12.5), "−US$ 12,50");
        assert_eq!(pct_br(-0.0523, 1), "-5,2%");
        assert_eq!(dinheiro_curto(1_234_000.0), "US$ 1,2 mi");
        assert_eq!(curto("0xdfc24b077bc1425ad1dea75bcb6f8158e10df303"), "0xdfc2…f303");
        assert_eq!(lista_nomes(&["a", "b", "c"]), "a, b e c");
    }
}
