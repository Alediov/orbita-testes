//! O que vai para o app mais magro (tools/papel/publicar.py), se um dia precisar de novo: o interruptor é o
//! `publicar.json`, desligado desde 19/11/2026.

use serde::Deserialize;
use serde_json::{Value, json};

const CONFIG: &str = "tools/papel/publicar.json";

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Dieta {
    /// tira o teste no passado (`historico`) de cada versão e de cada carteira
    sem_passado: bool,
    /// deixa só as últimas operações de cada conta do copy trading (0 = todas)
    ultimas: usize,
}

impl Dieta {
    pub fn ler() -> Self {
        std::fs::read_to_string(CONFIG).ok().and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default()
    }

    /// `lista`: "versoes" numa forma, "carteiras" no copy trading.
    pub fn emagrecer(self, saida: &mut Value, lista: &str) {
        if saida["exemplo"] == json!(true) {
            return;
        }
        let mut tirou = false;
        for x in saida[lista].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
            tirou |= self.sem_passado && x.shift_remove("historico").is_some_and(|h| !h.is_null());
            if self.ultimas == 0 || lista != "carteiras" {
                continue;
            }
            for conta in x.get_mut("aoVivo").and_then(Value::as_object_mut).into_iter().flat_map(|c| c.values_mut()) {
                if let Some(ultimas) = conta.get_mut("ultimas").and_then(Value::as_array_mut) {
                    ultimas.truncate(self.ultimas);
                }
            }
        }
        if tirou {
            saida["semPassado"] = json!(true);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn desligada_nada_muda_e_ligada_emagrece() {
        let cheio = json!({"carteiras": [{"historico": {"a": 1}, "aoVivo": {"3x1": {"ultimas": [1, 2, 3]}}}]});
        let com = |d: Dieta| {
            let mut x = cheio.clone();
            d.emagrecer(&mut x, "carteiras");
            x
        };
        assert_eq!(com(Dieta::default()), cheio);
        let magro = json!({"carteiras": [{"aoVivo": {"3x1": {"ultimas": [1, 2]}}}], "semPassado": true});
        assert_eq!(com(Dieta { sem_passado: true, ultimas: 2 }), magro);
    }
}
