//! O estado do copy trading (o `estado.json` do ramo `mercado`). O Python lê muitos destes campos sem perguntar se
//! existem: eles vão sempre, para dar para voltar a ele.

use super::agregadas::{Agregada, NoBanco};
use super::consenso::Consenso;
use super::contrario::Contrario;
use super::filtros::Linha;
use super::jeitos::{PADRAO, com_historico};
use super::medidas::Medidas;
use super::passado::Passado;
use super::risco::{MoedaBoa, Risco};
use crate::evolucao_series;
use crate::sim::{Conta, Parada, ResumoCopia, Saidas};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// dia → patrimônio
pub type Serie = BTreeMap<String, f64>;
/// jeito de copiar → o resultado dele
pub type PorJeito<T> = IndexMap<String, T>;

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    v: i64,
    pub inicio: Option<i64>,
    pub ultima_escolha: Option<i64>,
    pub tentou_escolha: Option<i64>,
    /// moeda → a alavancagem máxima na corretora
    pub max_lev: BTreeMap<String, i64>,
    pub carteiras: IndexMap<String, Carteira>,
    pub encerradas: Vec<Encerrada>,
    /// do mercado.py: os números das rodadas e a série do CDI
    rodadas: Value,
    cdi: Value,
    /// dia → o fechamento do bitcoin
    pub btc: BTreeMap<String, f64>,
    pub funil: Option<Funil>,
    /// as recusadas dos últimos 7 dias: quando, e por quê
    pub recusadas: IndexMap<String, i64>,
    pub recusa_motivo: IndexMap<String, String>,
    pub analisadas_semana: IndexMap<String, i64>,
    pub banco: IndexMap<String, NoBanco>,
    pub consenso: Option<Consenso>,
    pub passado: Option<Passado>,
    pub agregadas: IndexMap<String, Option<Agregada>>,
    /// a série de cada jeito de copiar de toda carteira que já foi seguida (a Evolução)
    pub banco_ev: IndexMap<String, PorJeito<Serie>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contrario: Option<Contrario>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evolucao: Option<evolucao_series::Estado>,
}

/// Uma carteira seguida, com as contas fictícias que a copiam.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Carteira {
    pub endereco: String,
    pub desde: i64,
    /// as operações dela já copiadas vão até aqui (ms)
    pub cursor: i64,
    pub ranking: Option<Linha>,
    pub medidas: Option<Medidas>,
    pub papel: Option<String>,
    /// o patrimônio dela ao longo do tempo
    pub eq: Option<Vec<(i64, f64)>>,
    /// o teste no período da escolha
    pub historico: Option<PorJeito<Historico>>,
    pub hist_versao: Option<i64>,
    pub risco: Option<Risco>,
    pub nota: Option<f64>,
    pub perfil: Option<Value>,
    pub perfil_em: Option<i64>,
    pub moedas_boas: Option<Vec<MoedaBoa>>,
    #[serde(default)]
    pub motivos: Vec<String>,
    pub contas: PorJeito<Conta>,
    pub resumo: Option<PorJeito<ResumoCopia>>,
}

impl Carteira {
    /// O retorno do teste no período da escolha, no jeito padrão.
    pub fn retorno_na_escolha(&self) -> Option<f64> {
        retorno_padrao(self.historico.as_ref())
    }

    /// A cópia ao vivo num jeito.
    pub fn ao_vivo(&self, jeito: &str) -> Option<&ResumoCopia> {
        self.resumo.as_ref()?.get(jeito)
    }

    /// Robô ou pessoa: pelo perfil; sem ele, o palpite das medidas.
    pub fn selo(&self) -> Option<&'static str> {
        self.perfil.as_ref().map(super::perfil::selo).or(self.medidas.as_ref().map(super::medidas::Medidas::selo))
    }

    /// Falta o teste no período da escolha de algum jeito.
    pub fn falta_historico(&self) -> bool {
        com_historico().any(|k| self.historico.as_ref().is_none_or(|h| !h.contains_key(&k)))
    }
}

pub fn retorno_padrao(h: Option<&PorJeito<Historico>>) -> Option<f64> {
    h?.get(PADRAO).map(|x| x.retorno)
}

/// O resultado de um jeito de copiar no período da escolha.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Historico {
    pub retorno: f64,
    pub pior_queda: f64,
    pub ops: i64,
    pub acerto: Option<f64>,
    pub gm: Option<f64>,
    pub pm: Option<f64>,
    pub n_liq: usize,
    pub taxas: f64,
    pub funding: f64,
    pub serie: Vec<(String, f64)>,
    pub de: i64,
    pub ate: i64,
    pub resolucao: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saidas: Option<Saidas>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parou: Option<Parada>,
}

/// Uma carteira que saiu do teste.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Encerrada {
    pub endereco: String,
    pub desde: i64,
    pub ate: i64,
    pub motivo: String,
    pub retorno: Option<f64>,
}

/// Quantas carteiras ficaram em cada passo da última escolha.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Funil {
    pub ranking: usize,
    pub recusas: IndexMap<String, usize>,
    pub pre_filtro: usize,
    pub analisadas: usize,
    pub aprovadas: usize,
    pub seguidas: usize,
    /// analisadas em 7 dias
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semana: Option<usize>,
    pub em: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exemplos: Option<IndexMap<String, String>>,
}

impl Funil {
    pub fn recusar(&mut self, motivo: &str) {
        *self.recusas.entry(motivo.into()).or_default() += 1;
    }
}

/// Fica com os `n` últimos.
pub fn cortar<T>(l: &mut Vec<T>, n: usize) {
    l.drain(..l.len().saturating_sub(n));
}
