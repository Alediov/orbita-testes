//! Compara dois JSON campo a campo: o gravado e o de agora.

use serde_json::Value;

/// Diferença relativa que ainda conta como arredondamento (é relatada à parte, nunca escondida).
const QUASE: f64 = 1e-9;
const MAX: usize = 200;

#[derive(Debug, Default)]
pub struct Diferencas {
    pub iguais: usize,
    pub quase: usize,
    pub total: usize,
    /// As primeiras diferenças, com o caminho do campo.
    pub linhas: Vec<String>,
    frouxo: bool,
}

/// `frouxo` (só o estado): campo ausente (ou no fim de uma lista), nulo, lista vazia e objeto só com vazios são a mesma
/// coisa, e as `metricas` ficam de fora: o código antigo as deixava no estado sem querer (elas são refeitas a cada
/// rodada) e o de agora não as guarda.
pub fn comparar(onde: &str, antes: &Value, agora: &Value, frouxo: bool) -> Diferencas {
    let mut d = Diferencas { frouxo, ..Default::default() };
    d.andar(onde, antes, agora);
    d
}

fn vazio(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.values().all(vazio),
        _ => false,
    }
}

/// A chave de um item (um endereço, o id de um jogo ou de uma aposta), e não o nome de um campo. Os dias e os instantes
/// ficam de fora: o estado os guarda sempre em ordem.
fn de_item(k: &str) -> bool {
    let quantos = |de: fn(&u8) -> bool| k.bytes().filter(de).count();
    k.starts_with("0x") || (quantos(u8::is_ascii_digit) >= 4 && quantos(u8::is_ascii_alphabetic) > 0)
}

fn mostrar(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 90 { s.chars().take(90).collect::<String>() + "…" } else { s }
}

impl Diferencas {
    /// Junta as de outra comparação.
    pub fn somar(&mut self, outra: Diferencas) {
        self.iguais += outra.iguais;
        self.quase += outra.quase;
        self.total += outra.total;
        self.linhas.extend(outra.linhas);
    }

    fn anotar(&mut self, onde: &str, a: &str, b: &str) {
        self.total += 1;
        if self.linhas.len() < MAX {
            self.linhas.push(format!("{onde}: era {a}, agora {b}"));
        }
    }

    fn andar(&mut self, onde: &str, a: &Value, b: &Value) {
        if self.frouxo && vazio(a) && vazio(b) {
            self.iguais += 1;
            return;
        }
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                for (k, v) in x {
                    if self.frouxo && k == "metricas" {
                        continue;
                    }
                    match y.get(k) {
                        Some(w) => self.andar(&format!("{onde}.{k}"), v, w),
                        None if self.frouxo && vazio(v) => {}
                        None => self.anotar(&format!("{onde}.{k}"), &mostrar(v), "(não tem)"),
                    }
                }
                for (k, w) in y {
                    if !x.contains_key(k) && !(self.frouxo && vazio(w)) {
                        self.anotar(&format!("{onde}.{k}"), "(não tem)", &mostrar(w));
                    }
                }
                // a ordem também conta: ela desempata as escolhas da rodada seguinte
                let comuns = |p: &serde_json::Map<String, Value>, q: &serde_json::Map<String, Value>| -> Vec<String> {
                    p.keys().filter(|k| de_item(k) && q.contains_key(*k)).cloned().collect()
                };
                if comuns(x, y) != comuns(y, x) {
                    self.anotar(onde, "(ordem das chaves)", "(outra ordem)");
                }
            }
            (Value::Array(x), Value::Array(y)) => {
                let cheios = |l: &[Value]| l.iter().rposition(|v| !vazio(v)).map_or(0, |k| k + 1);
                let (x, y) = if self.frouxo { (&x[..cheios(x)], &y[..cheios(y)]) } else { (&x[..], &y[..]) };
                if x.len() != y.len() {
                    self.anotar(onde, &format!("{} itens", x.len()), &format!("{} itens: {}", y.len(), mostrar(b)));
                }
                for (k, (v, w)) in x.iter().zip(y).enumerate() {
                    self.andar(&format!("{onde}[{k}]"), v, w);
                }
            }
            (Value::Number(x), Value::Number(y)) => {
                let (p, q) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
                if p == q {
                    self.iguais += 1;
                } else if (p - q).abs() <= QUASE * p.abs().max(q.abs()) {
                    self.quase += 1;
                } else {
                    self.anotar(onde, &x.to_string(), &y.to_string());
                }
            }
            _ if a == b => self.iguais += 1,
            _ => self.anotar(onde, &mostrar(a), &mostrar(b)),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn acha_as_diferencas() {
        let a = json!({"x": 1.0, "y": [1, 2], "z": null, "metricas": {"a": 1}});
        let b = json!({"x": 1, "y": [1, 3, 4]});
        assert_eq!(comparar("", &a, &b, false).total, 4); // o valor, o tamanho, z e metricas
        assert_eq!(comparar("", &a, &b, true).total, 2);
        let d = comparar("", &json!([1.0]), &json!([1.0 + 1e-12]), false);
        assert_eq!((d.total, d.quase), (0, 1));
        assert_eq!(comparar("", &json!({"0xa": 1, "0xb": 1}), &json!({"0xb": 1, "0xa": 1}), false).total, 1);
    }
}
