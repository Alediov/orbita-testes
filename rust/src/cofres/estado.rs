//! O estado dos Cofres no `estado.json`.

use super::carteira::DadosCarteira;
use super::dados::Pontos;
use super::evolucao::Banco;
use super::regra::Lista;
use crate::conta::{Curva, Evento, Resumo};
use crate::partidas::DasVersoes;
use crate::{evolucao_series, sim};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    #[serde(rename = "_v")]
    pub versao: i64,
    /// Os cofres acompanhados: a cota e a conta própria de cada um.
    pub cofres: IndexMap<String, Acompanhado>,
    pub seguidos: Lista,
    pub versoes: IndexMap<String, DadosCarteira>,
    pub fixos: Vec<String>,
    pub saidos: Vec<Item>,
    pub semana_alvo: Option<String>,
    pub selecao_em: Option<i64>,
    pub candidatos: Vec<Candidato>,
    pub funil: Option<Value>,
    pub hist: Option<HistoricoVersoes>,
    pub motivo_saida: IndexMap<String, String>,
    pub eventos: Vec<Evento>,
    /// "grandes" e "constancia"
    pub listas: IndexMap<String, Lista>,
    pub lider: IndexMap<String, Copia>,
    pub lider_saidos: Vec<CopiaSaiu>,
    pub passado: Option<ForaDaAmostra>,
    pub banco_ev_pedido: Option<bool>,
    pub banco_ev: Option<Banco>,
    pub evolucao: Option<evolucao_series::Estado>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partidas: Option<PartidasDoDia>,
}

/// As várias partidas, refeitas uma vez por dia.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PartidasDoDia {
    pub dia: String,
    pub versoes: DasVersoes,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Acompanhado {
    /// até onde a cota andou (ms) e a cota
    pub t: i64,
    pub i: f64,
    /// quantas cotas tem a conta própria dele
    pub q: f64,
    pub desde: i64,
    pub nome: String,
    pub com: f64,
    pub lf: Option<f64>,
    pub aceita: bool,
    pub fechado: bool,
    pub tvl: Option<f64>,
    pub apr: Option<f64>,
    pub max_saque: Option<f64>,
    pub seguidores: Option<i64>,
    #[serde(rename = "filhoHLP", default)]
    pub filho_hlp: bool,
    pub criado: Option<i64>,
    pub lucro_mes: Option<f64>,
    pub lucro_total: Option<f64>,
    pub pior_queda: Option<f64>,
    pub motivo: Option<String>,
    pub curva: Curva,
    pub tvl_queda7: Option<f64>,
    pub lider: Option<String>,
    pub sumiu: Option<i64>,
    pub hist: Option<Resumo>,
    pub hist_em: Option<i64>,
}

impl Acompanhado {
    /// Fechou ou sumiu da corretora: o dinheiro sai já.
    pub fn motivo_acabou(&self) -> Option<&'static str> {
        if self.fechado { Some("o cofre fechou") } else { self.sumiu.map(|_| "o cofre sumiu da corretora") }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NaLista {
    pub desde: i64,
    pub nota: Option<f64>,
    #[serde(default)]
    pub motivo: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoricoVersoes {
    pub em: i64,
    pub versoes: IndexMap<String, Resumo>,
}

/// Um cofre na saída (e, os que saíram, no estado).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub endereco: String,
    pub nome: String,
    pub tvl: f64,
    pub apr: Option<f64>,
    pub idade_dias: Option<i64>,
    pub comissao: Option<f64>,
    pub seguidores_max: Option<i64>,
    pub seguidores: Option<i64>,
    pub fixo: bool,
    pub motivo: String,
    pub desde: Option<i64>,
    pub ao_vivo: Option<Resumo>,
    pub historico: Option<Resumo>,
    pub saiu: Option<Saiu>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listas: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Saiu {
    pub em: i64,
    pub motivo: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidato {
    pub endereco: String,
    pub nome: String,
    pub tvl: f64,
    pub apr: Option<f64>,
    pub idade_dias: Option<i64>,
    pub lucro_mes: Option<f64>,
    pub lucro_total: Option<f64>,
    pub pior_queda: Option<f64>,
    pub comissao: Option<f64>,
    pub passou: bool,
    pub motivo: String,
}

/// A conta que copia as operações de um cofre (cofre × copiar o líder).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Copia {
    pub desde: i64,
    /// até onde as execuções dele já foram copiadas
    pub cursor: i64,
    pub nome: Option<String>,
    pub lider: Option<String>,
    pub conta: sim::Conta,
    pub muitas: Option<bool>,
    pub resumo: Option<Resumo>,
    pub ops: Option<i64>,
    pub em: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopiaSaiu {
    pub endereco: String,
    pub nome: Option<String>,
    pub desde: i64,
    pub saiu: i64,
    pub copia: Resumo,
    pub cofre: Option<Resumo>,
}

/// O teste fora da amostra, que anda aos poucos.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForaDaAmostra {
    pub v: i64,
    pub fase: Fase,
    pub criado: i64,
    pub ini: i64,
    pub fim: i64,
    pub fila: Vec<String>,
    pub meta: IndexMap<String, MetaDaLista>,
    pub i: usize,
    pub dados: IndexMap<String, DadosDoCofre>,
    pub recusas: IndexMap<String, i64>,
    pub lista: usize,
    pub candidatos: Tamanho,
    pub resultado: Option<ResultadoFora>,
    #[serde(default)]
    pub rodadas: Vec<RodadaFora>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fase {
    Detalhar,
    Simular,
    Pronto,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Tamanho {
    pub abertos: usize,
    pub fechados: usize,
}

/// O que a lista do site diz do cofre (nome, criação, fechado).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MetaDaLista {
    pub n: String,
    pub c: Option<i64>,
    pub f: bool,
}

/// A cota e o patrimônio de um cofre do universo, resumidos.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DadosDoCofre {
    pub n: String,
    pub com: f64,
    pub lf: Option<f64>,
    pub c: Option<i64>,
    /// quando os dados acabam (cofre que fechou)
    pub f: Option<i64>,
    pub s: Pontos,
    pub av: Pontos,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoFora {
    pub de: i64,
    pub ate: i64,
    pub feito_em: i64,
    pub semanas: usize,
    pub aproximado: bool,
    pub funil: Value,
    pub contas: IndexMap<String, Resumo>,
    pub escolhas: Vec<Escolha>,
    pub previsto: IndexMap<String, f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Escolha {
    pub semana: String,
    pub top5: Vec<Nomeado>,
    pub passaram: usize,
    pub com_dados: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nomeado {
    pub endereco: String,
    pub nome: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RodadaFora {
    pub de: i64,
    pub ate: i64,
    pub retorno: Option<f64>,
    pub previsto: Option<f64>,
    pub com_dados: usize,
}
