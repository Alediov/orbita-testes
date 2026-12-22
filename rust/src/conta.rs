//! A conta fictícia comum a todas as formas (tools/papel/conta.py; formato em FORMATO.md): a curva diária do
//! patrimônio, a pior queda, as métricas contra o CDI e a linha do tempo de eventos.

use crate::num::{arred, limitar, maior, pot, soma};
use crate::tempo::{dia_da_semana, dia_de, dia_num, iso, ordinal};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub const CAPITAL: f64 = 1000.0;
const MAX_EVENTOS: usize = 300;
const MAX_GANHOS: usize = 500;
const MAX_LIQ: usize = 50;
const SHARPE_MAX: f64 = 10.0;

/// A série do CDI: dia → taxa do dia (fração).
pub type Cdi = BTreeMap<String, f64>;

fn capital() -> f64 {
    CAPITAL
}

/// Patrimônio de uma conta ao longo do tempo (o que fica no estado).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Curva {
    pub inicio: i64,
    #[serde(default = "capital")]
    pub capital: f64,
    #[serde(default)]
    pub serie: IndexMap<String, f64>,
    pub pico: f64,
    pub queda: f64,
    pub ultimo: f64,
    pub t: i64,
    pub ops: i64,
    pub taxas: f64,
    #[serde(default)]
    pub liq: Vec<Value>,
    #[serde(rename = "nLiq", default)]
    pub n_liq: i64,
    #[serde(default)]
    pub extra: Map<String, Value>,
    /// O resultado de cada operação fechada (as últimas 500), para o acerto e o ganho médio.
    #[serde(default)]
    pub ganhos: Vec<f64>,
}

impl Curva {
    pub fn nova(inicio: i64) -> Self {
        Curva {
            inicio,
            capital: CAPITAL,
            serie: IndexMap::new(),
            pico: CAPITAL,
            queda: 0.0,
            ultimo: CAPITAL,
            t: inicio,
            ops: 0,
            taxas: 0.0,
            liq: vec![],
            n_liq: 0,
            extra: Map::new(),
            ganhos: vec![],
        }
    }

    /// O patrimônio em `t`: o ponto do dia, o pico e a pior queda.
    pub fn marcar(&mut self, t: i64, valor: f64) {
        let v = maior(0.0, valor);
        (self.t, self.ultimo) = (t, v);
        self.serie.insert(dia_de(t), arred(v, 4));
        self.pico = maior(self.pico, v);
        if self.pico > 0.0 {
            self.queda = maior(self.queda, 1.0 - v / self.pico);
        }
    }

    pub fn operou(&mut self, taxa: f64) {
        self.operou_n(taxa, 1);
    }

    /// `n` operações que custaram `taxa` juntas.
    pub fn operou_n(&mut self, taxa: f64, n: i64) {
        self.ops += n;
        self.taxas += maior(0.0, taxa);
    }

    pub fn liquidou(&mut self, t: i64, moeda: &str, perda: f64) {
        self.n_liq += 1;
        self.liq.push(json!({"em": t, "moeda": moeda, "perda": arred(perda, 2)}));
        let sobra = self.liq.len().saturating_sub(MAX_LIQ);
        self.liq.drain(..sobra);
    }

    pub fn fechou(&mut self, resultado: f64) {
        self.ganhos.push(resultado);
        let sobra = self.ganhos.len().saturating_sub(MAX_GANHOS);
        self.ganhos.drain(..sobra);
    }

    pub fn resumo(&self) -> Resumo {
        let mut serie: Vec<(String, f64)> = self.serie.iter().map(|(d, v)| (d.clone(), *v)).collect();
        serie.sort_by(|a, b| a.0.cmp(&b.0));
        let g: Vec<f64> = self.ganhos.iter().copied().filter(|x| *x > 0.0).collect();
        let p: Vec<f64> = self.ganhos.iter().filter(|x| **x < 0.0).map(|x| -x).collect();
        let os_dois = !g.is_empty() && !p.is_empty();
        let medio = |xs: &[f64]| os_dois.then(|| arred(soma(xs.iter().copied()) / xs.len() as f64, 4));
        Resumo {
            inicio: self.inicio,
            serie,
            retorno: arred(self.ultimo / self.capital - 1.0, 6),
            pior_queda: arred(self.queda, 6),
            ops: self.ops,
            taxas: arred(self.taxas, 4),
            liquidacoes: self.liq.clone(),
            n_liq: self.n_liq,
            extra: (!self.extra.is_empty()).then(|| Value::Object(self.extra.clone())),
            acerto: (!self.ganhos.is_empty()).then(|| arred(g.len() as f64 / self.ganhos.len() as f64, 4)),
            gm: medio(&g),
            pm: medio(&p),
            ..Default::default()
        }
    }
}

/// O resumo de uma conta, como o app lê.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Resumo {
    pub inicio: i64,
    pub serie: Vec<(String, f64)>,
    pub retorno: f64,
    pub pior_queda: f64,
    pub ops: i64,
    pub taxas: f64,
    pub liquidacoes: Vec<Value>,
    pub n_liq: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acerto: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub de: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aproximado: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nota: Option<String>,
    /// Refeitas a cada rodada (o CDI muda): nunca lidas do estado.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub metricas: Option<Metricas>,
}

impl Resumo {
    /// A mesma conta com as métricas contra o CDI (sem série, fica como está).
    pub fn com_metricas(mut self, cdi: &Cdi, cdi_ano: f64) -> Self {
        self.metricas = metricas(&self.serie, self.inicio, self.pior_queda, cdi, cdi_ano);
        self
    }

    pub fn no_periodo(self, de: i64, ate: i64, aproximado: bool) -> Self {
        Resumo { de: Some(dia_de(de)), ate: Some(dia_de(ate)), aproximado: Some(aproximado), ..self }
    }

    /// Só o que é comum a toda conta (sem o acerto, os números próprios e as datas).
    pub fn so_o_comum(self) -> Self {
        Resumo { extra: None, ..self.sem_acerto() }
    }

    pub fn sem_acerto(self) -> Self {
        Resumo { acerto: None, gm: None, pm: None, de: None, ate: None, aproximado: None, metricas: None, ..self }
    }
}

/// Números para decidir, iguais em todas as formas (a explicação de cada um está no FORMATO.md).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metricas {
    pub dias: i64,
    pub retorno: f64,
    pub cdi: f64,
    pub excesso: f64,
    pub vence_cdi: bool,
    pub ao_mes: Option<f64>,
    pub ao_ano: Option<f64>,
    pub vol_ano: Option<f64>,
    pub sharpe: Option<f64>,
    pub retorno_por_queda: Option<f64>,
    pub pior_dia: Option<f64>,
    pub dias_positivos: Option<f64>,
}

/// A taxa ao ano do CDI pelos últimos 20 dias úteis da série; com menos de 5, `padrao`.
pub fn cdi_ano_da_serie(cdi: &Cdi, padrao: f64) -> f64 {
    let mut ult: Vec<f64> = cdi.values().rev().take(20).copied().collect();
    ult.reverse();
    if ult.len() < 5 {
        return padrao;
    }
    arred(pot(1.0 + soma(ult.iter().copied()) / ult.len() as f64, 252.0) - 1.0, 4)
}

/// O CDI de um dia: o da série; fora dela, a taxa de agora nos dias úteis; dentro dela, dia útil sem valor é feriado.
pub struct CdiDoDia<'a> {
    cdi: &'a Cdi,
    primeiro: &'a str,
    ultimo: &'a str,
    diaria: f64,
}

impl<'a> CdiDoDia<'a> {
    pub fn novo(cdi: &'a Cdi, cdi_ano: f64) -> Self {
        let borda = |k: Option<&'a String>| k.map_or("", String::as_str);
        CdiDoDia {
            cdi,
            primeiro: borda(cdi.keys().next()),
            ultimo: borda(cdi.keys().next_back()),
            diaria: pot(1.0 + cdi_ano, 1.0 / 252.0) - 1.0,
        }
    }

    pub fn taxa(&self, d: i64) -> f64 {
        let k = iso(d);
        match self.cdi.get(&k) {
            Some(v) => *v,
            None if (k.as_str() > self.ultimo || k.as_str() < self.primeiro) && dia_da_semana(d) < 5 => self.diaria,
            None => 0.0,
        }
    }
}

pub fn metricas(serie: &[(String, f64)], inicio: i64, pior_queda: f64, cdi: &Cdi, cdi_ano: f64) -> Option<Metricas> {
    let pontos: BTreeMap<i64, f64> = serie.iter().map(|(d, v)| (ordinal(d), *v)).collect();
    let fim = *pontos.keys().next_back()?;
    let ini = dia_num(inicio).min(*pontos.keys().next()?);
    let do_dia = CdiDoDia::novo(cdi, cdi_ano);
    let (mut rets, mut livres, mut ind_cdi) = (vec![], vec![], 1.0);
    let (mut v, mut anterior) = (CAPITAL, CAPITAL);
    for d in ini..=fim {
        v = pontos.get(&d).copied().unwrap_or(v); // dia sem ponto: a conta ficou parada
        if d > ini {
            let rf = do_dia.taxa(d - 1);
            ind_cdi *= 1.0 + rf;
            if anterior > 0.0 {
                rets.push(v / anterior - 1.0);
                livres.push(rf);
            }
        }
        anterior = v;
    }
    let dias = fim - ini;
    let ret = v / CAPITAL - 1.0;
    let n = rets.len() as f64;
    let mut m = Metricas {
        dias,
        retorno: arred(ret, 6),
        cdi: arred(ind_cdi - 1.0, 6),
        excesso: arred((1.0 + ret) / ind_cdi - 1.0, 6),
        vence_cdi: 1.0 + ret > ind_cdi,
        ao_mes: None,
        ao_ano: None,
        vol_ano: None,
        sharpe: None,
        retorno_por_queda: None,
        pior_dia: rets.iter().copied().reduce(crate::num::menor).map(|x| arred(x, 6)),
        dias_positivos: (!rets.is_empty()).then(|| arred(rets.iter().filter(|r| **r > 0.0).count() as f64 / n, 4)),
    };
    // extrapolar poucos dias engana: ao mês só com uma semana; ao ano, com um mês
    if dias >= 7 {
        m.ao_mes = Some(arred(pot(maior(0.0, 1.0 + ret), 30.0 / dias as f64) - 1.0, 6));
    }
    if dias >= 30 {
        let ano = arred(pot(maior(0.0, 1.0 + ret), 365.0 / dias as f64) - 1.0, 6);
        m.ao_ano = Some(ano);
        if pior_queda >= 0.005 {
            m.retorno_por_queda = Some(arred(ano / pior_queda, 3));
        }
    }
    if rets.len() >= 2 {
        let med = soma(rets.iter().copied()) / n;
        let dp = (soma(rets.iter().map(|r| pot(r - med, 2.0))) / (n - 1.0)).sqrt();
        m.vol_ano = Some(arred(dp * 365f64.sqrt(), 6));
        if dias >= 14 && dp > 1e-9 {
            let ex = soma(rets.iter().zip(&livres).map(|(r, f)| r - f)) / n;
            m.sharpe = Some(arred(limitar(ex / dp * 365f64.sqrt(), -SHARPE_MAX, SHARPE_MAX), 3));
        }
    }
    Some(m)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evento {
    pub em: i64,
    pub versao: Option<String>,
    pub tipo: String,
    pub texto: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
}

/// A linha do tempo da forma (a mais nova primeiro, no JSON).
#[derive(Clone, Debug, Default)]
pub struct Eventos(pub Vec<Evento>);

impl Eventos {
    pub fn add(&mut self, em: i64, tipo: &str, texto: String, versao: Option<&str>) {
        self.com_motivo(em, tipo, texto, versao, None);
    }

    pub fn com_motivo(&mut self, em: i64, tipo: &str, texto: String, versao: Option<&str>, motivo: Option<&str>) {
        self.0.push(Evento {
            em,
            versao: versao.map(Into::into),
            tipo: tipo.into(),
            texto,
            motivo: motivo.map(Into::into),
        });
    }

    pub fn em_ordem(mut self) -> Vec<Evento> {
        self.0.sort_by_key(|e| -e.em);
        self.0.truncate(MAX_EVENTOS);
        self.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::DIA;

    #[test]
    fn metricas_contra_o_cdi() {
        let cdi: Cdi = (2..30).map(|d| (format!("2026-11-{d:02}"), 0.0005)).collect();
        let ini = 1_793_707_200_000; // 03/11/2026, 9h em Brasília
        let serie: Vec<_> = (3..24).map(|d| (format!("2026-11-{d:02}"), 1000.0 * 1.001f64.powi(d - 3))).collect();
        let m = metricas(&serie, ini, 0.0, &cdi, 0.149).unwrap();
        assert_eq!((m.dias, m.vence_cdi, m.ao_ano, m.sharpe), (20, true, None, None));
        assert!((m.cdi - (1.0005f64.powi(20) - 1.0)).abs() < 1e-6 && m.ao_mes.is_some());
        let m = metricas(&serie[..3], ini, 0.0, &cdi, 0.149).unwrap();
        assert_eq!(m.ao_mes, None);
        assert_eq!(cdi_ano_da_serie(&Cdi::new(), 0.1), 0.1);
        assert!(metricas(&[], ini, 0.0, &cdi, 0.149).is_none());
    }

    #[test]
    fn curva() {
        let mut c = Curva::nova(0);
        c.marcar(DIA, 1100.0);
        c.marcar(2 * DIA, 990.0);
        c.operou(-1.0);
        c.fechou(10.0);
        c.fechou(-4.0);
        let r = c.resumo();
        assert_eq!((r.retorno, r.pior_queda, r.taxas, r.acerto, r.pm), (-0.01, 0.1, 0.0, Some(0.5), Some(4.0)));
    }
}
