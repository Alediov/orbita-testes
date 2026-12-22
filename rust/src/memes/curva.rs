//! A curva do pump.fun e o pool da PumpSwap (x·y = k): quanto se recebe, quanto custa e o preço depois de uma compra.

use crate::num::maior;
use serde::{Deserialize, Serialize};

/// Tokens de cada memecoin do pump.fun.
pub const OFERTA: f64 = 1e9;
/// As reservas virtuais da curva no lançamento: 30 SOL e 1,073 bi de tokens.
pub const TOKENS_VIRTUAIS: f64 = 1_073_000_000.0;
pub const K_CURVA: f64 = 30.0 * TOKENS_VIRTUAIS;
/// SOL por token quando a curva enche (~85 SOL de verdade): a graduação.
pub const P_GRAD: f64 = 115.0 * 115.0 / K_CURVA;
/// O valor de mercado de 60 SOL (a regra "momento").
pub const P_60: f64 = 60.0 / OFERTA;
/// O pool da PumpSwap na graduação.
pub const SOL_DO_POOL: f64 = 79.0;
const K_POOL: f64 = SOL_DO_POOL * 206_900_000.0;

/// Por compra ou venda, na curva e no pool.
pub const TAXA_CURVA: f64 = 0.01;
pub const TAXA_POOL: f64 = 0.003;
/// A taxa base da Solana (5.000 lamports por assinatura).
pub const REDE_BASE: f64 = 0.000005;
/// Unidades de computação de uma compra ou venda (estimativa).
pub const UNIDADES: i64 = 100_000;
/// SOL de gorjeta da Jito quando a medida falha.
pub const GORJETA_PADRAO: f64 = 0.001;

/// Onde o token é negociado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lugar {
    Curva,
    Pool,
}

impl Lugar {
    pub fn em(t: i64, graduacao: Option<i64>) -> Self {
        if graduacao.is_some_and(|g| t >= g) { Lugar::Pool } else { Lugar::Curva }
    }

    fn k(self) -> f64 {
        if self == Lugar::Pool { K_POOL } else { K_CURVA }
    }

    fn taxa(self) -> f64 {
        if self == Lugar::Pool { TAXA_POOL } else { TAXA_CURVA }
    }

    /// Os tokens de `sol` (já sem a taxa) pelo preço `p`.
    pub fn comprar(self, sol: f64, p: f64) -> f64 {
        let k = self.k();
        let v_sol = (p * k).sqrt();
        k / v_sol - k / (v_sol + sol)
    }

    /// O SOL (sem a taxa) de `q` tokens pelo preço `p`.
    fn vender(self, q: f64, p: f64) -> f64 {
        let k = self.k();
        let v_sol = (p * k).sqrt();
        v_sol - k / (k / v_sol + q)
    }
}

/// O que uma aposta pagou.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Custos {
    pub taxa: f64,
    pub rede: f64,
    pub deslize: f64,
}

impl Custos {
    pub fn partes(&self) -> [f64; 3] {
        [self.taxa, self.rede, self.deslize]
    }
}

/// SOL de rede por operação: a taxa base, a prioridade (micro-lamports por unidade) e a gorjeta.
pub fn custo_da_rede(prioridade: Option<i64>, gorjeta: Option<f64>) -> f64 {
    let p = (prioridade.unwrap_or(0) * UNIDADES) as f64 / 1e6 / 1e9;
    REDE_BASE + p + gorjeta.unwrap_or(GORJETA_PADRAO)
}

/// Os tokens de uma compra de `sol`, com a taxa e a rede dentro.
pub fn entrar(sol: f64, p: f64, lugar: Lugar, rede: f64, custos: &mut Custos) -> f64 {
    let liquido = maior(0.0, sol - rede);
    let taxa = liquido * lugar.taxa();
    let base = liquido - taxa;
    let q = lugar.comprar(base, p);
    custos.taxa += taxa;
    custos.rede += crate::num::menor(sol, rede);
    custos.deslize += maior(0.0, base - q * p);
    q
}

/// O SOL que sobra vendendo `q` tokens, descontadas a taxa e a rede.
pub fn sair(q: f64, p: f64, lugar: Lugar, rede: f64, custos: &mut Custos) -> f64 {
    custos.rede += rede;
    if q <= 0.0 || p <= 0.0 {
        return -rede;
    }
    let bruto = lugar.vender(q, p);
    let taxa = bruto * lugar.taxa();
    custos.taxa += taxa;
    custos.deslize += maior(0.0, q * p - bruto);
    bruto - taxa - rede
}

/// O preço da curva depois de `sol` (já sem a taxa) entrar nela.
pub fn preco_depois(p: f64, sol: f64) -> f64 {
    let v_sol = (p * K_CURVA).sqrt() + sol;
    v_sol * v_sol / K_CURVA
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let p0 = 30.0 * 30.0 / K_CURVA;
        let q = Lugar::Curva.comprar(1.0, p0);
        assert!((Lugar::Curva.vender(q, preco_depois(p0, 1.0)) - 1.0).abs() < 1e-9);
        assert!((P_GRAD / p0 - (115.0f64 / 30.0).powi(2)).abs() < 1e-9);
        // as partes dos custos somam o que se perdeu
        let mut c = Custos::default();
        let q = entrar(1.0, p0, Lugar::Curva, 0.002, &mut c);
        let volta = sair(q, p0, Lugar::Curva, 0.002, &mut c);
        assert!((1.0 - volta - c.partes().iter().sum::<f64>()).abs() < 1e-9 && c.rede == 0.004);
        assert_eq!(sair(0.0, p0, Lugar::Pool, 0.002, &mut c), -0.002);
        assert!((custo_da_rede(Some(10_000), Some(0.0005)) - 0.000506).abs() < 1e-12);
    }
}
