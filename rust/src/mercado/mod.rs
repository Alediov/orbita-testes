//! O copy trading no papel (tools/mercado/, com as regras explicadas no LEIA-ME.md): carteiras públicas da Hyperliquid
//! copiadas com saldo fictício, cada uma por 18 contas.

mod agregadas;
mod consenso;
mod contrario;
mod dados;
mod escolha;
mod estado;
mod evolucao;
mod filtros;
mod imitador;
mod jeitos;
mod medidas;
mod passado;
mod perfil;
mod risco;
mod rodada;
mod saida;
mod vivo;

pub use estado::Estado;
pub use rodada::{Entrada, Resultado, rodar};

/// Quantas carteiras seguir.
const ALVO: usize = 30;
/// Com menos que isso, tenta escolher de novo (uma vez por dia).
const MINIMO: usize = 20;
/// Candidatas novas analisadas por escolha.
const ANALISAR: usize = 80;
/// Dias do teste no período da escolha.
const JANELA_HIST: i64 = 30;
/// Execuções olhadas de cada carteira na escolha.
const FILLS_ESCOLHA: usize = 2000;
/// O CDI ao ano enquanto a série não chega.
const CDI_PADRAO: f64 = 0.149;
