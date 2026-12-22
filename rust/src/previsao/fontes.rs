//! Os pedidos de uma rodada: o que cada casa respondeu, o que falhou e quanto tempo ainda há.

use super::leitura::{Mercado, instante};
use crate::fonte::{Casa, Fonte, Relogio, estrutura, lista, numero};
use crate::num::crescente;
use crate::tempo::HORA;
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write;

/// Segundos que a forma pode usar numa rodada.
const ORCAMENTO: f64 = 420.0;
/// A Gamma corta a página em 100, peça-se quanto pedir.
const PAGINA: usize = 100;
const PAGINAS: usize = 10;
pub const LIQUIDEZ_MIN: f64 = 5000.0;
/// Ids por pedido.
const IDS: usize = 40;
/// Segundos de histórico por pedido (a API recusa mais).
const PEDACO: i64 = 15 * 86_400;
const SEMANA_S: i64 = 7 * 86_400;
/// Mercados seguidos sem histórico para desistir dele na rodada.
const DESISTE: usize = 2;

/// Os jeitos de pedir o histórico de preços, em ordem: a API aceita o começo e o fim OU o intervalo.
const JEITOS: [fn(i64, i64, i64) -> String; 4] = [
    |a, b, min| format!("start={a}&end={b}&bucket_seconds={}", min * 60),
    |a, b, _| format!("start={a}&end={b}"),
    |a, b, min| format!("interval=max&bucket_seconds={}", 60 * min.max(if b - a > SEMANA_S { 720 } else { 60 })),
    |a, b, _| {
        if b - a <= SEMANA_S { "interval=1w&bucket_seconds=3600" } else { "interval=1m&bucket_seconds=43200" }.into()
    },
];
/// Os primeiros jeitos levam o começo e o fim, e vão em pedaços.
const COM_DATAS: usize = 2;

/// (instante, preço)
pub type Pontos = Vec<(i64, f64)>;

pub struct Rodada<'a> {
    fonte: &'a mut dyn Fonte,
    relogio: &'a mut dyn Relogio,
    pub agora: i64,
    pub log: Vec<String>,
    /// fonte → o motivo de estar sem dados
    pub sem: IndexMap<&'static str, String>,
    /// As respostas cuja estrutura já foi para o log.
    pub vistas: BTreeSet<String>,
    /// O jeito do histórico que funcionou.
    pub jeito: Option<usize>,
    /// O código do último pedido recusado.
    pub recusado: Option<u16>,
    comeco: f64,
    prazo: f64,
    livros: HashMap<String, Value>,
    sem_historico: usize,
}

/// A lista de uma resposta que pode vir dentro de um dos campos.
pub fn itens<'v>(r: &'v Value, campos: &[&str]) -> &'v [Value] {
    let dentro = campos.iter().map(|k| &r[k]).find(|v| v.is_array());
    lista(if r.is_array() { r } else { dentro.unwrap_or(&Value::Null) })
}

pub fn mercados(r: &Value) -> impl Iterator<Item = Mercado> {
    itens(r, &["data", "markets"]).iter().filter_map(Mercado::novo)
}

/// Um valor dentro da consulta de um endereço.
pub fn na_url(x: &str) -> String {
    x.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b.into());
        } else {
            let _ = write!(out, "%{b:02X}");
        }
        out
    })
}

impl<'a> Rodada<'a> {
    pub fn nova(fonte: &'a mut dyn Fonte, relogio: &'a mut dyn Relogio, agora: i64) -> Self {
        let prazo = (relogio.restante() - 60.0).clamp(30.0, ORCAMENTO);
        Rodada {
            comeco: relogio.agora(),
            prazo,
            fonte,
            relogio,
            agora,
            log: vec![],
            sem: IndexMap::new(),
            vistas: BTreeSet::new(),
            jeito: None,
            recusado: None,
            livros: HashMap::new(),
            sem_historico: 0,
        }
    }

    /// Ainda há tempo, com `sobra` segundos para o resto da rodada?
    pub fn da_tempo(&mut self, sobra: f64) -> bool {
        self.relogio.agora() - self.comeco < self.prazo - sobra
    }

    pub fn anotar(&mut self, texto: String) {
        self.log.push(format!("  previsão: {texto}"));
    }

    /// Um pedido; None se falhou (o motivo vai para o log e, se `importa`, para o app).
    pub fn pedir(&mut self, casa: Casa, caminho: &str, rotulo: &str, importa: bool) -> Option<Value> {
        self.recusado = None;
        match self.fonte.previsao(casa, caminho) {
            Ok(r) => {
                if self.vistas.insert(rotulo.into()) {
                    let e: String = estrutura(&r, 3).chars().take(700).collect();
                    self.anotar(format!("estrutura de {rotulo}: {e}"));
                }
                Some(r)
            }
            Err(e) => {
                self.recusado = e.codigo();
                if importa {
                    self.sem.entry(casa.nome()).or_insert_with(|| e.0.chars().take(160).collect());
                }
                self.anotar(format!("{rotulo}: {e}"));
                None
            }
        }
    }

    /// Os mercados abertos com mais volume nas últimas 24 h.
    pub fn abertos(&mut self) -> Vec<Mercado> {
        let (mut out, mut vistos): (Vec<Mercado>, _) = (vec![], HashSet::new());
        for pagina in 0..PAGINAS {
            if !self.da_tempo(120.0) {
                break;
            }
            let q = format!(
                "/markets?active=true&closed=false&limit={PAGINA}&offset={}&order=volume24hr&ascending=false&liquidity_num_min={LIQUIDEZ_MIN}",
                pagina * PAGINA
            );
            let r = self.pedir(Casa::Gamma, &q, "gamma /markets (abertos)", true).unwrap_or_default();
            out.extend(mercados(&r).filter(|m| m.aberto && m.tem_livro && vistos.insert(m.id.clone())));
            if itens(&r, &["data", "markets"]).len() < PAGINA {
                break;
            }
        }
        out
    }

    /// Mercados pelo id, abertos ou encerrados.
    pub fn por_ids(&mut self, ids: &[&String]) -> HashMap<String, Mercado> {
        let mut out = HashMap::new();
        for parte in ids.chunks(IDS) {
            for extra in ["", "&closed=true"] {
                let falta: Vec<String> =
                    parte.iter().filter(|x| !out.contains_key(**x)).map(|x| format!("id={}", na_url(x))).collect();
                if falta.is_empty() {
                    break;
                }
                let q = format!("/markets?{}&limit={}{extra}", falta.join("&"), falta.len());
                let r = self.pedir(Casa::Gamma, &q, "gamma /markets (por id)", true).unwrap_or_default();
                out.extend(mercados(&r).map(|m| (m.id.clone(), m)));
            }
        }
        out
    }

    pub fn por_condicao(&mut self, condicao: &str) -> Option<Mercado> {
        let q = format!("/markets?condition_ids={}&limit=5", na_url(condicao));
        let r = self.pedir(Casa::Gamma, &q, "gamma /markets (condição)", true)?;
        let so_um = lista(&r).len() == 1;
        mercados(&r).find(|m| so_um || m.condicao.eq_ignore_ascii_case(condicao))
    }

    /// As ofertas de venda de um token agora (cada livro é pedido uma vez por rodada).
    pub fn livro(&mut self, token: &str) -> &Value {
        if !self.livros.contains_key(token) {
            let q = format!("/book?token_id={}", na_url(token));
            let mut r = self.pedir(Casa::Clob, &q, "clob /book", true).unwrap_or_default();
            self.livros.insert(token.into(), r.get_mut("asks").map(Value::take).unwrap_or_default());
        }
        &self.livros[token]
    }

    /// O histórico de preços não responde nesta rodada.
    pub fn desistiu_do_historico(&self) -> bool {
        self.sem_historico >= DESISTE
    }

    /// Os preços de um token entre dois instantes, com um ponto a cada `minutos`. None se nenhum jeito respondeu.
    pub fn historico(&mut self, token: &str, ini: i64, fim: i64, minutos: i64) -> Option<Pontos> {
        if self.desistiu_do_historico() {
            return None;
        }
        let fim = fim.min(self.agora).max(ini + 60_000); // nunca pede o futuro
        let (a, b) = (ini.div_euclid(1000), -(-fim).div_euclid(1000));
        let guardado = self.jeito.filter(|j| *j < JEITOS.len());
        let ordem = guardado.into_iter().chain((0..JEITOS.len()).filter(|j| Some(*j) != guardado));
        let mut partes = None;
        for j in ordem {
            let passo = if j < COM_DATAS { PEDACO } else { b - a };
            let pedacos = (a..b).step_by(passo as usize).map(|x| JEITOS[j](x, (x + passo).min(b), minutos));
            partes = self.pedacos(token, pedacos.collect());
            if partes.is_some() {
                if self.jeito != Some(j) {
                    self.anotar(format!("prices-history respondeu do jeito {j}"));
                }
                self.jeito = Some(j);
                break;
            }
            if self.recusado != Some(400) {
                break;
            }
        }
        let Some(partes) = partes else {
            self.sem_historico += 1;
            if self.desistiu_do_historico() {
                let motivo = "o histórico de preços (prices-history) não respondeu em nenhum jeito";
                self.sem.entry(Casa::PmData.nome()).or_insert_with(|| motivo.into());
            }
            return None;
        };
        self.sem_historico = 0;
        let mut pts: Pontos = partes
            .iter()
            .filter_map(|x| {
                let (t, p) = if x.is_array() { (&x[0], &x[1]) } else { (&x["timestamp"], &x["price"]) };
                Some((instante(t)?, numero(p)?))
            })
            .filter(|(t, _)| (ini - HORA..=fim + HORA).contains(t))
            .collect();
        pts.sort_by(|x, y| x.0.cmp(&y.0).then(crescente(x.1, y.1)));
        Some(pts)
    }

    fn pedacos(&mut self, token: &str, consultas: Vec<String>) -> Option<Vec<Value>> {
        let mut out = vec![];
        for q in consultas {
            let q = format!("/v2/prices-history?token_id={}&{q}", na_url(token));
            let r = self.pedir(Casa::PmData, &q, "pmdata /prices-history", false)?;
            out.extend_from_slice(itens(&r, &["data"]));
        }
        Some(out)
    }
}
