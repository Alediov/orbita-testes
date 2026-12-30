//! Os eventos do Even3 (even3.yml): os online com inscrição aberta e certificado para o participante, o de amanhã em
//! destaque. As regras em docs/regras/even3.md.

pub mod analisar;
mod certificado;
pub mod indice;
mod inscricao;
pub mod navegador;
mod nomes;
mod odonto;
mod quando;
pub mod rodada;
pub mod texto;

use crate::tempo::{Dia, FUSO, dia_num, iso_utc};
use std::time::Instant;

/// A hora do começo da rodada (ms, UTC).
pub struct Relogio(pub i64);

impl Relogio {
    /// O dia em Brasília.
    pub fn dia(&self) -> Dia {
        dia_num(self.0)
    }

    /// ms no relógio de Brasília.
    pub fn agora(&self) -> i64 {
        self.0 + FUSO
    }

    pub fn gerado_em(&self) -> String {
        iso_utc(self.0).replace('Z', "+00:00")
    }
}

/// O log da rodada, com os segundos desde o começo.
pub struct Log {
    comeco: Instant,
    pub linhas: Vec<String>,
}

impl Default for Log {
    fn default() -> Self {
        Log { comeco: Instant::now(), linhas: vec![] }
    }
}

impl Log {
    pub fn diz(&mut self, texto: impl AsRef<str>) {
        let linha = format!("[{:6.1}s] {}", self.comeco.elapsed().as_secs_f64(), texto.as_ref());
        println!("{linha}");
        self.linhas.push(linha);
    }
}

#[cfg(test)]
mod testes;
