//! As contas da tela dos Testes sobre uma conta fictícia: o trecho ao vivo, a estimativa por mês com a faixa, o
//! semáforo contra o CDI, o risco e o cemitério.

use crate::num::{maior, pot, soma};
use crate::tempo::{dia_de, iso, ordinal};
use serde::Deserialize;

/// 80% de confiança.
const Z80: f64 = 1.2816;
const CDI_RESERVA: f64 = 0.149;

/// Dia e valor.
pub type Ponto = (String, f64);

/// Uma conta, do jeito que as rodadas gravam (só o que o resumo usa).
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Conta {
    pub serie: Vec<Ponto>,
    inicio: Option<i64>,
    pub retorno: Option<f64>,
    pior_queda: Option<f64>,
    ops: Option<i64>,
    n_liq: Option<i64>,
    pub metricas: Option<Metricas>,
    pub extra: Option<Extra>,
    pub aproximado: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Metricas {
    pub ao_mes: Option<f64>,
    pub ao_ano: Option<f64>,
    pub vence_cdi: bool,
    pub sharpe: Option<f64>,
}

/// Os números próprios das Apostas.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Extra {
    pub apostas: Option<i64>,
    pub acerto: Option<f64>,
    pub acerto_empate: Option<f64>,
    pub ganho_gratis: Option<f64>,
}

/// A conta desde o início, com os valores levados para 1.000.
pub struct Trecho {
    pub pts: Vec<Ponto>,
    pub retorno: f64,
    pub queda: f64,
    pub ops: i64,
    pub n_liq: i64,
}

pub fn pior_queda(pts: &[Ponto]) -> f64 {
    let (mut pico, mut queda) = (0.0, 0.0);
    for (_, v) in pts {
        pico = maior(pico, *v);
        queda = maior(queda, 1.0 - v / pico);
    }
    queda
}

impl Conta {
    pub fn trecho(&self) -> Trecho {
        let (ops, n_liq) = (self.ops.unwrap_or(0), self.n_liq.unwrap_or(0));
        let Some((primeiro, _)) = self.serie.first() else {
            let vale = |x: Option<f64>| x.unwrap_or(0.0);
            return Trecho { pts: vec![], retorno: vale(self.retorno), queda: vale(self.pior_queda), ops, n_liq };
        };
        // o primeiro ponto é o dinheiro do começo: no dia em que a conta nasceu, se foi antes da série
        let nasceu = self.inicio.map(dia_de).filter(|d| d < primeiro);
        let pts: Vec<Ponto> = std::iter::once((nasceu.unwrap_or_else(|| iso(ordinal(primeiro) - 1)), 1000.0))
            .chain(self.serie.iter().cloned())
            .collect();
        let queda = pior_queda(&pts);
        Trecho {
            retorno: self.retorno.unwrap_or(pts[pts.len() - 1].1 / 1000.0 - 1.0),
            queda: self.pior_queda.map_or(queda, |q| maior(q, queda)),
            pts,
            ops,
            n_liq,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Referencias {
    /// O índice (1,0 no começo), dia a dia.
    cdi: Vec<Ponto>,
    cdi_ano: Option<f64>,
    cdi_fonte: Option<String>,
    /// Reais por dólar, nos dias úteis.
    dolar: Vec<Ponto>,
}

pub struct Cdi {
    pub ano: f64,
    pub mes: f64,
}

impl Referencias {
    /// O CDI de agora: o do BC; se a taxa for a de reserva, o que os últimos 60 dias do índice mostram.
    pub fn cdi(&self) -> Cdi {
        let do_bc = self.cdi_ano.filter(|_| self.cdi_fonte.as_deref() != Some("fixa"));
        let ano = do_bc.or_else(|| self.do_indice()).or(self.cdi_ano).unwrap_or(CDI_RESERVA);
        Cdi { ano, mes: pot(1.0 + ano, 1.0 / 12.0) - 1.0 }
    }

    fn do_indice(&self) -> Option<f64> {
        let (ate, fim) = self.cdi.last()?;
        let ate = ordinal(ate);
        let (de, inicio) = self.cdi.iter().find(|x| ate - ordinal(&x.0) <= 60)?;
        let dias = ate - ordinal(de);
        (dias >= 20 && fim > inicio).then(|| pot(fim / inicio, 365.0 / dias as f64) - 1.0)
    }

    /// Quanto o CDI rendeu de um dia ao outro.
    pub fn cdi_entre(&self, de: &str, ate: &str) -> Option<f64> {
        let (primeiro, ultimo) = nos_dias(&self.cdi, de, ate)?;
        (primeiro.0 != ultimo.0).then(|| 1000.0 * ultimo.1 / primeiro.1 / 1000.0 - 1.0)
    }

    /// Quanto o dólar andou de um dia ao outro, em reais.
    pub fn dolar_entre(&self, de: &str, ate: &str) -> Option<f64> {
        let (primeiro, ultimo) = nos_dias(&self.dolar, de, ate)?;
        Some(ultimo.1 / primeiro.1 - 1.0)
    }
}

/// O último ponto até cada um dos dois dias (o 1º de todos, se a série começa depois).
fn nos_dias<'a>(serie: &'a [Ponto], de: &str, ate: &str) -> Option<(&'a Ponto, &'a Ponto)> {
    let no_dia = |d: &str| serie.iter().rev().find(|x| x.0.as_str() <= d);
    Some((no_dia(de).or(serie.first())?, no_dia(ate)?))
}

/// O que dá para esperar por mês e por ano, com a faixa de 80%.
#[derive(Clone)]
pub struct Projecao {
    pub mes: f64,
    pub ano: f64,
    pub faixa_mes: [f64; 2],
}

#[derive(Clone)]
pub struct Estimativa {
    pub dias: i64,
    pub periodo: f64,
    /// Só com uma semana de vida.
    pub projecao: Option<Projecao>,
}

impl Estimativa {
    pub fn cedo(&self) -> bool {
        self.dias < 7
    }

    pub fn nova(pts: &[Ponto], retorno: f64) -> Option<Self> {
        let (de, ate) = (pts.first()?, pts.last()?);
        let dias = ordinal(&ate.0) - ordinal(&de.0);
        let mut e = Estimativa { dias, periodo: retorno, projecao: None };
        if e.cedo() {
            return Some(e);
        }
        if retorno <= -1.0 {
            e.projecao = Some(Projecao { mes: -1.0, ano: -1.0, faixa_mes: [-1.0; 2] }); // perdeu tudo
            return Some(e);
        }
        let lr: Vec<f64> =
            pts.windows(2).filter(|p| p[0].1 > 0.0 && p[1].1 > 0.0).map(|p| (p[1].1 / p[0].1).ln()).collect();
        let n = lr.len() as f64;
        let mu = (1.0 + retorno).ln() / dias as f64;
        let erro = if lr.is_empty() { 0.0 } else { desvio(&lr) / n.sqrt() };
        let em = |k: f64, z: f64| (k * (mu + z * erro)).exp() - 1.0;
        e.projecao =
            Some(Projecao { mes: em(30.0, 0.0), ano: em(365.0, 0.0), faixa_mes: [em(30.0, -Z80), em(30.0, Z80)] });
        Some(e)
    }

    /// Com os números ao mês e ao ano que a própria conta já traz.
    pub fn com_metricas(mut self, m: &Metricas) -> Self {
        if let Some(p) = &mut self.projecao {
            p.mes = m.ao_mes.unwrap_or(p.mes);
            p.ano = m.ao_ano.unwrap_or(p.ano);
        }
        self
    }
}

/// O desvio padrão da amostra (0 com menos de dois).
fn desvio(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let m = soma(xs.iter().copied()) / xs.len() as f64;
    (soma(xs.iter().map(|x| pot(x - m, 2.0))) / (xs.len() - 1) as f64).sqrt()
}

/// A luz contra o CDI: "ganhando" ou "perdendo" só quando a faixa inteira está de um lado.
pub fn semaforo(e: Option<&Estimativa>, cdi_mes: f64, ops_bastam: bool) -> &'static str {
    match e.filter(|e| e.dias >= 14 && ops_bastam).and_then(|e| e.projecao.as_ref()) {
        Some(p) if p.faixa_mes[0] > cdi_mes => "ganhando",
        Some(p) if p.faixa_mes[1] < cdi_mes => "perdendo",
        _ => "cedo",
    }
}

pub fn nivel_risco(queda: f64, n_liq: i64, alav: f64) -> &'static str {
    if queda >= 0.3 || n_liq >= 2 || alav >= 8.0 {
        "alto"
    } else if queda >= 0.12 || n_liq >= 1 || alav >= 3.0 {
        "médio"
    } else {
        "baixo"
    }
}

/// O CDI por dia corrido.
fn cdi_ao_dia(ano: f64) -> f64 {
    pot(1.0 + ano, 1.0 / 365.0) - 1.0
}

pub fn sharpe(pts: &[Ponto], cdi_ano: f64) -> Option<f64> {
    if pts.len() < 15 {
        return None;
    }
    let cd = cdi_ao_dia(cdi_ano);
    let r: Vec<f64> = pts.windows(2).map(|p| p[1].1 / p[0].1 - 1.0 - cd).collect();
    let dp = desvio(&r);
    (dp > 1e-9).then(|| soma(r.iter().copied()) / r.len() as f64 / dp * 365f64.sqrt())
}

/// Por que uma versão está no cemitério: liquidada, quebrou ou (com 21 dias ou mais) nunca passou do CDI.
pub fn cemiterio(t: &Trecho, cdi_ano: f64) -> Option<(&'static str, String)> {
    let (de, v0) = t.pts.first()?;
    if t.n_liq > 0 {
        return Some(("liquidada", format!("Liquidada {} {}", t.n_liq, if t.n_liq == 1 { "vez" } else { "vezes" })));
    }
    if t.retorno <= -0.5 {
        return Some(("quebrou", format!("Perdeu {:.0}%", t.retorno.abs() * 100.0)));
    }
    let de = ordinal(de);
    let dias = ordinal(&t.pts.last()?.0) - de;
    let cd = cdi_ao_dia(cdi_ano);
    let passou = |(d, v): &Ponto| {
        let k = ordinal(d) - de;
        k >= 7 && v / v0 - 1.0 >= pot(1.0 + cd, k as f64) - 1.0
    };
    (dias >= 21 && !t.pts.iter().any(passou)).then(|| ("atras", format!("Em {dias} dias, nunca passou do CDI")))
}

/// Quanto andou na última semana.
pub fn semana(pts: &[Ponto]) -> Option<f64> {
    let [primeiro, .., ultimo] = pts else { return None };
    let corte = iso(ordinal(&ultimo.0) - 7);
    let base = pts.iter().take_while(|p| p.0 <= corte).last().unwrap_or(primeiro).1;
    (base > 0.0).then(|| ultimo.1 / base - 1.0)
}
