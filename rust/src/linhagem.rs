//! Quem nasce na Evolução: o número, o nome com os sobrenomes da família e a árvore dos antepassados.

use crate::genetica::{NOMES, SOBRENOMES, romano};
use crate::sorte::Sorte;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const NIVEIS: usize = 4;

/// Um antepassado (ou uma versão viva) na árvore.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct No {
    n: String,
    s: Vec<String>,
    t: String,
    p: Vec<String>,
    g: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Linhagem {
    contador: i64,
    arvore: IndexMap<String, No>,
    /// os nomes já dados
    #[serde(skip)]
    nomes: HashSet<String>,
}

pub struct Nascida {
    pub id: String,
    pub nome: String,
    pub sobrenomes: Vec<String>,
}

impl Linhagem {
    /// Uma versão nova, já na árvore. `g`: a geração do laboratório (None na liga).
    pub fn nascer(&mut self, r: &mut Sorte, prefixo: &str, tipo: &str, pais: &[String], g: Option<i64>) -> Nascida {
        if self.nomes.is_empty() {
            self.nomes = self.arvore.values().map(|a| a.n.clone()).collect();
        }
        self.contador += 1;
        let id = format!("{prefixo}{}", self.contador);
        let (nome, sobrenomes) = self.batizar(r, tipo, pais);
        let no = No { n: nome.clone(), s: sobrenomes.clone(), t: tipo.into(), p: pais.to_vec(), g };
        self.arvore.insert(id.clone(), no);
        self.nomes.insert(nome.clone());
        Nascida { id, nome, sobrenomes }
    }

    /// A filha leva o último sobrenome da mãe e o do pai; a mutante, os de quem veio; as outras fundam uma família.
    fn batizar(&self, r: &mut Sorte, tipo: &str, pais: &[String]) -> (String, Vec<String>) {
        let sob_de = |k: usize| pais.get(k).and_then(|i| self.arvore.get(i)).map_or(&[][..], |a| &a.s);
        let sob: Vec<String> = match (tipo, sob_de(0), sob_de(1)) {
            ("filha", [.., pai], [.., mae]) if pai != mae => vec![mae.clone(), pai.clone()],
            ("filha", [.., pai], [.., _]) => vec![pai.clone()],
            ("mutante", s @ [_, ..], _) => s.to_vec(),
            _ => {
                let usados: HashSet<&str> = self.arvore.values().flat_map(|a| &a.s).map(String::as_str).collect();
                let todos: Vec<&str> = SOBRENOMES.split(' ').collect();
                let livres: Vec<&str> = todos.iter().copied().filter(|s| !usados.contains(s)).collect();
                vec![(*r.escolher(if livres.is_empty() { &todos } else { &livres })).to_string()]
            }
        };
        let (familia, prenomes) = (sob.join(" "), NOMES.split(' ').collect::<Vec<_>>());
        let mut nome = String::new();
        for _ in 0..12 {
            nome = format!("{} {familia}", r.escolher(&prenomes));
            if !self.nomes.contains(&nome) {
                return (nome, sob);
            }
        }
        let livre = (2..).map(|k| format!("{nome} {}", romano(k))).find(|x| !self.nomes.contains(x));
        (livre.unwrap_or(nome), sob)
    }

    /// Só as versões que ainda contam e os antepassados próximos delas.
    pub fn podar(&mut self, contam: impl IntoIterator<Item = String>) {
        let mut manter: HashSet<String> = contam.into_iter().collect();
        let mut borda = manter.clone();
        for _ in 0..NIVEIS {
            let pais = borda.iter().filter_map(|i| self.arvore.get(i)).flat_map(|a| a.p.clone());
            borda = pais.filter(|p| !manter.contains(p)).collect();
            manter.extend(borda.iter().cloned());
        }
        self.arvore.retain(|k, _| manter.contains(k));
    }

    /// A árvore, como o app lê.
    pub fn arvore(&self) -> serde_json::Value {
        serde_json::json!(self.arvore)
    }
}
