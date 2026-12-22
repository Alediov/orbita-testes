//! As medidas das execuções dos últimos 30 dias de uma carteira e os filtros finos (tools/mercado/carteiras.py).

use super::filtros::{COPIAVEL_MIN, FECHADAS_MIN, OPS_DIA_MAX, OPS_MIN, POSICAO_MIN_H};
use crate::num::{arred, decrescente, maior, soma};
use crate::sim::{Execucao, operacoes};
use crate::tempo::{DIA, HORA};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Dias de execuções olhados na escolha.
pub const JANELA: i64 = 30;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Medidas {
    pub ops: usize,
    pub ops_dia: f64,
    /// posições de zero a zero (ou até virar de lado)
    pub fechadas: usize,
    pub posicao_media_h: Option<f64>,
    pub posicao_mediana_h: Option<f64>,
    /// a fração do volume com ordem limite
    pub passivo_pct: Option<f64>,
    /// a fração do volume em perpétuos da própria corretora
    pub copiavel_pct: Option<f64>,
    /// as de maior volume
    pub moedas: Vec<String>,
    pub resultado30d: f64,
    pub volume30d: f64,
    pub dias: f64,
}

impl Medidas {
    pub fn novas(fills: &[Execucao], agora: i64) -> Self {
        let fs: Vec<&Execucao> = fills.iter().filter(|f| f.t >= agora - JANELA * DIA).collect();
        let mut perp: Vec<&Execucao> = fs.iter().copied().filter(|f| f.copiavel()).collect();
        let volume = |l: &[&Execucao]| soma(l.iter().map(|f| f.valor()));
        let (total, vol_perp) = (volume(&fs), volume(&perp));
        let passivo = soma(perp.iter().filter(|f| f.passiva).map(|f| f.valor()));
        let ops = operacoes(&perp.iter().copied().cloned().collect::<Vec<_>>()).len();
        let primeira = perp.iter().map(|f| f.t).min();
        let dias = primeira.map_or(JANELA as f64, |t| maior(1.0, (agora - t) as f64 / DIA as f64));
        let resultado = soma(perp.iter().map(|f| f.lucro - f.taxa));
        perp.sort_by_key(|f| f.t);
        let (duracoes, moedas) = posicoes(&perp);
        let em_horas = |ms: f64| arred(ms / HORA as f64, 2);
        let parte = |x: f64, de: f64| (de != 0.0).then(|| arred(x / de, 3));
        let n = duracoes.len();
        Medidas {
            ops,
            ops_dia: arred(ops as f64 / dias, 2),
            fechadas: n,
            posicao_media_h: (n > 0).then(|| em_horas(duracoes.iter().sum::<i64>() as f64 / n as f64)),
            posicao_mediana_h: duracoes.get(n / 2).map(|x| em_horas(*x as f64)),
            passivo_pct: parte(passivo, vol_perp),
            copiavel_pct: parte(vol_perp, total),
            moedas,
            resultado30d: arred(resultado, 2),
            volume30d: arred(vol_perp, 2),
            dias: arred(dias, 1),
        }
    }

    /// Os filtros finos: o motivo da recusa. `papel`: o da conta na corretora.
    pub fn recusa(&self, papel: Option<&str>) -> Option<&'static str> {
        if papel == Some("vault") {
            Some("é um cofre")
        } else if self.ops < OPS_MIN {
            Some("poucas operações em 30 dias")
        } else if self.ops_dia > OPS_DIA_MAX {
            Some("operações demais por dia (robô de velocidade)")
        } else if self.copiavel_pct.is_some_and(|x| x < COPIAVEL_MIN) {
            Some("opera muito fora dos perpétuos")
        } else if self.fechadas < FECHADAS_MIN {
            Some("poucas posições fechadas para medir")
        } else if self.posicao_media_h.is_some_and(|h| h < POSICAO_MIN_H) {
            Some("posições curtas demais")
        } else {
            None
        }
    }

    /// "robo" ou "humano": só um palpite pelo jeito de operar, para o filtro do app (o do perfil é melhor).
    pub fn selo(&self) -> &'static str {
        let curtas = self.posicao_media_h.is_some_and(|h| h != 0.0 && h < 3.0);
        if self.ops_dia >= 10.0 || curtas || self.passivo_pct.unwrap_or(0.0) >= 0.7 { "robo" } else { "humano" }
    }
}

/// (as durações das posições, em ordem crescente; as 6 moedas de maior volume), pelas execuções em ordem.
fn posicoes(fs: &[&Execucao]) -> (Vec<i64>, Vec<String>) {
    let (mut duracoes, mut abertas) = (vec![], HashMap::new());
    let mut volume: IndexMap<&str, f64> = IndexMap::new();
    for f in fs {
        let m = f.moeda.as_str();
        *volume.entry(m).or_default() += f.valor();
        let (antes, depois) = (f.antes, f.depois());
        if antes == 0.0 {
            if depois != 0.0 {
                abertas.insert(m, f.t);
            }
        } else if depois == 0.0 || (depois > 0.0) != (antes > 0.0) {
            duracoes.extend(abertas.remove(m).map(|t| f.t - t));
            if depois != 0.0 {
                abertas.insert(m, f.t);
            }
        }
    }
    duracoes.sort_unstable();
    volume.sort_by(|_, a, _, b| decrescente(*a, *b));
    (duracoes, volume.keys().take(6).map(|m| (*m).into()).collect())
}
