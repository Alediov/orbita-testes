//! As respostas de fora, que mudam de formato sem aviso: um campo pode vir como número, texto ou objeto, com um nome ou
//! outro.

use crate::tempo::instante_iso;
use serde_json::{Map, Value};

/// O valor como texto (`str(x)`); nulo vira vazio.
pub fn em_texto(x: &Value) -> String {
    match x {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        _ => x.to_string(),
    }
}

/// Se o Python daria o valor como verdadeiro.
pub fn cheio(x: &Value) -> bool {
    match x {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(l) => !l.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// O primeiro campo cheio de um objeto.
pub fn cheio_de<'a>(x: &'a Value, nomes: &[&str]) -> Option<&'a Value> {
    nomes.iter().map(|k| &x[*k]).find(|v| cheio(v))
}

/// Um número que pode vir com vírgula ou como texto.
pub fn num_texto(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

pub fn num(x: &Value) -> Option<f64> {
    match x {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => num_texto(s),
        _ => None,
    }
}

/// Um instante em ms, de um número (s, ms ou µs) ou de uma data ISO.
pub fn instante(x: &Value) -> Option<i64> {
    match x {
        Value::Number(n) => n.as_f64().map(do_numero),
        Value::String(s) => {
            let s = s.trim();
            let (inteiro, fracao) = s.split_once('.').unwrap_or((s, "0"));
            let so_numeros = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            if so_numeros(inteiro) && so_numeros(fracao) {
                return s.parse().ok().map(do_numero);
            }
            instante_iso(s)
        }
        _ => None,
    }
}

fn do_numero(v: f64) -> i64 {
    if v > 1e14 {
        (v / 1000.0) as i64
    } else if v > 1e11 {
        v as i64
    } else {
        (v * 1000.0) as i64
    }
}

/// Os itens de uma resposta: a lista pura, a de um dos campos de costume ou os valores de um objeto de objetos.
pub fn itens(r: &Value) -> Vec<&Value> {
    if let Value::Object(o) = r {
        for k in ["data", "items", "results", "response", "fixtures", "tournaments", "sports"] {
            if let Value::Array(l) = &r[k] {
                return l.iter().collect();
            }
        }
        if o.values().all(Value::is_object) {
            return o.values().collect();
        }
    }
    r.as_array().map_or(vec![], |l| l.iter().collect())
}

/// O primeiro campo presente (de um objeto, o nome dele).
pub fn pega<'a>(d: &'a Value, nomes: &[&str]) -> Option<&'a Value> {
    nomes.iter().find_map(|k| {
        let mut v = d.get(k)?;
        if v.is_object() {
            v = cheio_de(v, &["name", "slug"]).unwrap_or(&v["id"]);
        }
        (!v.is_null() && v != "").then_some(v)
    })
}

/// O texto do primeiro campo presente (vazio se nenhum está).
pub fn pega_texto(d: &Value, nomes: &[&str]) -> String {
    pega(d, nomes).map(em_texto).unwrap_or_default()
}

/// Um texto sem espaços repetidos, até `n` letras; None se vazio.
pub fn curto(x: &Value, n: usize) -> Option<String> {
    let s = if cheio(x) { em_texto(x) } else { return None };
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    (!s.is_empty()).then(|| s.chars().take(n).collect())
}

/// Os textos como o Python mostra uma lista.
pub fn lista_py(xs: &[String]) -> String {
    let xs: Vec<String> = xs.iter().map(|x| format!("'{x}'")).collect();
    format!("[{}]", xs.join(", "))
}

pub fn objeto(x: Value) -> Map<String, Value> {
    match x {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn campos_soltos() {
        assert_eq!(
            (num(&json!("1,85")), num(&json!(2)), num(&json!("nan")), num(&json!(true))),
            (Some(1.85), Some(2.0), None, None)
        );
        let base = 1_795_370_400_000;
        for x in [json!(base), json!(base / 1000), json!(base * 1000), json!((base / 1000).to_string())] {
            assert_eq!(instante(&x), Some(base), "{x}");
        }
        let d = json!({"a": null, "b": "", "c": {"slug": "x"}, "d": 0});
        assert_eq!(pega(&d, &["a", "b", "c"]), Some(&json!("x")));
        assert_eq!(pega(&d, &["d", "c"]), Some(&json!(0)));
        assert_eq!(itens(&json!({"data": [1, 2]})).len(), 2);
        assert_eq!(itens(&json!({"x": {"id": 1}})), vec![&json!({"id": 1})]);
        assert!(itens(&json!({"x": 1})).is_empty() && itens(&json!(null)).is_empty());
        assert_eq!(curto(&json!("  um \n dois "), 5), Some("um do".into()));
    }
}
