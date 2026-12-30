//! Testes de mercado do Órbita, no papel (as regras de cada um em docs/regras).
//!
//! Cada forma é uma função pura do que recebe (estado, respostas da rede, relógio): a rede e o relógio entram por
//! `fonte::Fonte` e `fonte::Relogio`. Assim uma rodada gravada se repete a partir da fita (`fita`) e o
//! resultado é comparado campo a campo (`comparar`).

pub mod aave;
pub mod amanha;
pub mod apostas;
pub mod app;
pub mod bolsa;
pub mod cartoes;
pub mod cofres;
pub mod comparar;
pub mod concursos;
pub mod conta;
pub mod espn;
pub mod even3;
pub mod evolucao_series;
pub mod fita;
pub mod fonte;
pub mod formas;
pub mod funding;
pub mod genetica;
pub mod hl;
pub mod ideias;
pub mod intervalo;
pub mod janelas;
pub mod liga;
pub mod linhagem;
pub mod looping;
pub mod memes;
pub mod mercado;
pub mod num;
pub mod opcoes;
pub mod opcoes_da_linha;
pub mod partidas;
pub mod pools;
pub mod previsao;
pub mod robos;
pub mod rodada;
pub mod sim;
pub mod sorte;
pub mod tempo;
pub mod texto;
pub mod vigia;

pub use indexmap::IndexMap;
