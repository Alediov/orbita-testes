//! Quem apitou: o resumo da ESPN não traz o árbitro, então o nome vem da API core dela, das planilhas do football-data
//! (que também dão o histórico dele) e da football-data.org.

use super::lances::{chave_arbitro, principal};
use super::{GUARDA_DIAS, Jogo, Prazo, codigo};
use crate::apostas::Contada;
use crate::apostas::leitura::{cheio, cheio_de, em_texto, instante};
use crate::apostas::nomes::mesmo_time;
use crate::apostas::planilhas::{Planilha, endereco, temporadas};
use crate::fonte::{estrutura, lista};
use crate::num::{arred, soma};
use crate::tempo::{DIA, Dia, HORA, dia_utc, iso};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Jogos seguidos sem árbitro na API core: para por 14 dias.
const CORE_DESISTE: i64 = 12;
const CORE_PAUSA: i64 = 14 * DIA;
/// As competições que a chave grátis da football-data.org traz.
const NA_FDORG: [(&str, &str); 7] =
    [("bra", "BSA"), ("eng", "PL"), ("esp", "PD"), ("ita", "SA"), ("ger", "BL1"), ("fra", "FL1"), ("ucl", "CL")];
/// O máximo de dias por pedido, e de pedidos por rodada.
const FDORG_DIAS: i64 = 10;
const FDORG_RODADA: usize = 3;
/// A chave recusada: tenta de novo em 7 dias.
const FDORG_PAUSA: i64 = 7 * DIA;
/// O jogo é o mesmo se os inícios estão a até 36 h um do outro.
const JANELA: i64 = 36 * HORA;
const PLANILHAS: [(&str, &str); 5] = [("eng", "E0"), ("esp", "SP1"), ("ita", "I1"), ("ger", "D1"), ("fra", "F1")];
/// Os totais de escanteios no jogo que as casas oferecem.
pub const LINHAS_ESCANTEIOS: [(f64, &str); 3] = [(8.5, "e85"), (9.5, "e95"), (10.5, "e105")];

/// O que se guarda de uma fonte de árbitros.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Fonte {
    #[serde(skip_serializing_if = "Option::is_none")]
    tentou: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    achou: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seguidos: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preencheu: Option<i64>,
    viu: Option<bool>,
    pausa: Option<i64>,
    em: Option<i64>,
    /// os dias já pedidos
    tentados: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    fontes: IndexMap<String, Fonte>,
    /// chave do árbitro → [início, cartões] de cada jogo nas planilhas
    pub hist: IndexMap<String, Vec<(i64, i64)>>,
}

/// Um jogo de fora, com o árbitro.
struct Achado<'a> {
    inicio: i64,
    casa: &'a str,
    fora: &'a str,
    arbitro: &'a str,
}

impl Estado {
    fn fonte(&mut self, nome: &str) -> &mut Fonte {
        self.fontes.entry(nome.into()).or_default()
    }

    /// Quantos jogos cada fonte preencheu.
    pub fn quantos(&self) -> IndexMap<&str, i64> {
        let de_fora = self.fontes.iter().filter(|x| x.0 != "espnCore");
        let mut out: IndexMap<&str, i64> = de_fora.map(|(k, f)| (k.as_str(), f.preencheu.unwrap_or(0))).collect();
        out.insert("espnCore", self.fontes.get("espnCore").and_then(|f| f.achou).unwrap_or(0));
        out
    }

    /// O árbitro de um jogo (campeonato, id) pela API core da ESPN.
    pub fn na_api_core(
        &mut self,
        fonte: &mut Contada<'_>,
        (liga, id): (&str, &str),
        agora: i64,
        log: &mut Vec<String>,
    ) -> Option<String> {
        let f = self.fonte("espnCore");
        let (tentou, achou, seguidos) =
            (f.tentou.get_or_insert(0), f.achou.get_or_insert(0), f.seguidos.get_or_insert(0));
        if agora < f.pausa.unwrap_or(0) {
            return None;
        }
        *tentou += 1;
        let cod = codigo(liga);
        let url = format!(
            "https://sports.core.api.espn.com/v2/sports/soccer/leagues/{cod}/events/{id}/competitions/{id}/officials"
        );
        let nome = fonte.json(&url, "espn").ok().and_then(|r| {
            if f.viu.is_none() {
                log.push(format!("  cartões: formato dos oficiais (ESPN core): {}", estrutura(&r, 4)));
                f.viu = Some(true);
            }
            let itens = lista(&r["items"]);
            let inteiros: Vec<Value> =
                itens.iter().filter(|x| cheio_de(x, &["displayName", "fullName"]).is_some()).cloned().collect();
            if !inteiros.is_empty() {
                return principal(&inteiros);
            }
            // só os endereços de cada um: vale o 1º
            let um = itens.iter().find_map(|x| cheio_de(x, &["$ref"])).map(em_texto)?;
            principal(&[fonte.json(&um.replace("http://", "https://"), "espn").ok()?])
        });
        if nome.is_some() {
            *achou += 1;
            *seguidos = 0;
            return nome;
        }
        *seguidos += 1;
        if *seguidos >= CORE_DESISTE && *achou == 0 {
            f.pausa = Some(agora + CORE_PAUSA);
            *seguidos = 0;
            log.push(format!(
                "  cartões: a API core da ESPN não trouxe o árbitro em {CORE_DESISTE} jogos seguidos; para por 14 dias"
            ));
        }
        None
    }
}

/// Põe o árbitro nos jogos guardados que não têm. Devolve quantos preencheu.
fn casar<'a>(jogos: impl Iterator<Item = &'a mut Jogo>, achados: &[Achado<'_>]) -> i64 {
    let mut n = 0;
    for j in jogos.filter(|j| j.arbitro.is_none()) {
        let e_ele = |a: &&Achado<'_>| {
            (a.inicio - j.inicio).abs() <= JANELA && mesmo_time(&j.casa, a.casa) && mesmo_time(&j.fora, a.fora)
        };
        if let Some(a) = achados.iter().find(e_ele) {
            j.arbitro = Some(a.arbitro.into());
            n += 1;
        }
    }
    n
}

fn historico_escanteios(totais: &[i64]) -> Value {
    let n = totais.len() as f64;
    let mut out = json!({"jogos": totais.len(), "media": arred(totais.iter().sum::<i64>() as f64 / n, 2)});
    for (linha, id) in LINHAS_ESCANTEIOS {
        out[id] = json!(arred(totais.iter().filter(|t| **t as f64 > linha).count() as f64 / n, 4));
    }
    out
}

impl super::Estado {
    pub(super) fn completar_arbitros(
        &mut self,
        fonte: &mut Contada<'_>,
        (agora, tem_fdorg): (i64, bool),
        prazo: &mut Prazo<'_>,
        log: &mut Vec<String>,
        erros: &mut Vec<String>,
    ) {
        let em = self.arb.fonte("planilha").em.unwrap_or(0);
        if (agora - em >= DIA || self.esc_hist.is_none()) && prazo.da_tempo() {
            self.pelas_planilhas(fonte, agora, log, erros);
        }
        let pausa = self.arb.fonte("fdorg").pausa.unwrap_or(0);
        if tem_fdorg && agora >= pausa {
            self.pela_fdorg(fonte, agora, prazo, log, erros);
        }
    }

    /// Uma vez por dia: o árbitro e o histórico dele (só as inglesas têm) e os escanteios de cada campeonato.
    fn pelas_planilhas(&mut self, fonte: &mut Contada<'_>, agora: i64, log: &mut Vec<String>, erros: &mut Vec<String>) {
        let (temps, _) = temporadas(agora, 2);
        let mut planilhas = vec![];
        for (liga, div) in PLANILHAS {
            for t in &temps {
                match fonte.arquivo(&endereco(div, t), "arbitros") {
                    Ok(texto) => planilhas.push((liga, Planilha::abrir(&texto))),
                    Err(e) if e.codigo() == Some(404) => {} // a temporada que não começou
                    Err(e) => erros.push(format!("cartões: planilha ({div} {t}): {e}")),
                }
            }
        }
        self.arb.fonte("planilha").em = Some(agora);
        let mut hist: IndexMap<String, Vec<(i64, i64)>> = IndexMap::new();
        let mut escanteios: IndexMap<String, Vec<i64>> = IndexMap::new();
        let (mut achados, mut linhas) = (vec![], 0);
        for (liga, p) in &planilhas {
            for ln in p.linhas() {
                let time = |nomes: &[&str]| ln.campo(nomes).filter(|x| !x.is_empty());
                let times = time(&["HomeTeam", "Home"]).zip(time(&["AwayTeam", "Away"]));
                let (Some((casa, fora)), Some(dia)) = (times, ln.dia()) else { continue };
                linhas += 1;
                let inicio = ln.inicio(dia);
                let somar =
                    |cs: &[&str]| cs.iter().map(|c| ln.num(c)).collect::<Option<Vec<_>>>().map(|v| soma(v) as i64);
                let cartoes = somar(&["HY", "AY", "HR", "AR"]);
                if let Some(arbitro) = time(&["Referee"]) {
                    achados.push(Achado { inicio, casa, fora, arbitro });
                    if let (Some(k), Some(n)) = (chave_arbitro(arbitro), cartoes) {
                        hist.entry(k).or_default().push((inicio, n));
                    }
                }
                if let Some(n) = somar(&["HC", "AC"]) {
                    escanteios.entry((*liga).into()).or_default().push(n);
                }
            }
        }
        if linhas == 0 {
            return;
        }
        let n = casar(self.jogos.values_mut(), &achados);
        hist.values_mut().for_each(|v| v.sort_unstable());
        log.push(format!(
            "  cartões: planilha dos árbitros: {} jogos, {} árbitros, {n} jogos daqui preenchidos; escanteios de {} jogos em {} ligas",
            achados.len(),
            hist.len(),
            escanteios.values().map(Vec::len).sum::<usize>(),
            escanteios.len()
        ));
        *self.arb.fonte("planilha").preencheu.get_or_insert(0) += n;
        self.arb.hist = hist;
        self.esc_hist = Some(escanteios.into_iter().map(|(k, v)| (k, historico_escanteios(&v))).collect());
    }

    /// Os jogos sem árbitro, até 10 dias por pedido, do mais antigo para cá.
    fn pela_fdorg(
        &mut self,
        fonte: &mut Contada<'_>,
        agora: i64,
        prazo: &mut Prazo<'_>,
        log: &mut Vec<String>,
        erros: &mut Vec<String>,
    ) {
        let na_fdorg = |j: &&mut Jogo| NA_FDORG.iter().any(|x| x.0 == j.liga);
        let comps: BTreeSet<&str> = NA_FDORG.iter().map(|x| x.1).collect();
        let comps = comps.into_iter().collect::<Vec<_>>().join(",");
        let f = self.arb.fonte("fdorg");
        let mut tentados: BTreeSet<String> = std::mem::take(&mut f.tentados).into_iter().collect();
        let sem_arbitro = self.jogos.values_mut().filter(|j| j.arbitro.is_none()).filter(na_fdorg);
        let mut faltam: Vec<Dia> = sem_arbitro.map(|j| dia_utc(j.inicio)).collect();
        faltam.retain(|d| !tentados.contains(&iso(*d)));
        faltam.sort_unstable();
        // o plano grátis chega com atraso: só os dias de 2 dias atrás para trás são pedidos uma vez só
        let recente = dia_utc(agora) - 2;
        let mut feitos = 0;
        while let Some(de) = faltam.first().copied() {
            if feitos >= FDORG_RODADA || !prazo.da_tempo() {
                break;
            }
            feitos += 1;
            let ate = de + FDORG_DIAS - 1;
            tentados.extend((de..=ate.min(recente)).map(iso));
            let (d1, d2) = (iso(de), iso(ate));
            let url = format!(
                "https://api.football-data.org/v4/matches?competitions={comps}&dateFrom={d1}&dateTo={d2}&status=FINISHED"
            );
            let r = match fonte.fdorg(&url) {
                Ok(r) => r,
                Err(e) => {
                    if matches!(e.codigo(), Some(400 | 401 | 403)) {
                        f.pausa = Some(agora + FDORG_PAUSA);
                        log.push(format!("  cartões: a football-data.org recusou ({e}); tenta de novo em 7 dias"));
                    } else {
                        erros.push(format!("cartões: football-data.org: {e}"));
                    }
                    break;
                }
            };
            if f.viu.is_none() {
                let um = r["matches"].get(0).cloned().unwrap_or_else(|| json!({}));
                log.push(format!("  cartões: formato da football-data.org: {}", estrutura(&um, 3)));
                f.viu = Some(true);
            }
            let lidos: Vec<_> = lista(&r["matches"]).iter().filter_map(da_fdorg).collect();
            let achados: Vec<Achado<'_>> = lidos
                .iter()
                .map(|(inicio, x)| Achado { inicio: *inicio, casa: &x[0], fora: &x[1], arbitro: &x[2] })
                .collect();
            let n = casar(self.jogos.values_mut().filter(na_fdorg), &achados);
            *f.preencheu.get_or_insert(0) += n;
            log.push(format!("  cartões: football-data.org {d1}–{d2}: {n} árbitros"));
            faltam.retain(|d| *d > ate);
        }
        let corte = iso(dia_utc(agora) - (GUARDA_DIAS + 2));
        f.tentados = tentados.into_iter().filter(|d| *d >= corte).collect();
    }
}

/// O início e [casa, fora, árbitro principal] de um jogo da football-data.org.
fn da_fdorg(m: &Value) -> Option<(i64, [String; 3])> {
    let principal = |x: &&Value| em_texto(&x["type"]).to_uppercase() == "REFEREE" && cheio(&x["name"]);
    let arbitro = em_texto(&lista(&m["referees"]).iter().find(principal)?["name"]);
    let time = |k: &str| cheio_de(&m[k], &["name", "shortName"]).map(em_texto);
    Some((instante(&m["utcDate"])?, [time("homeTeam")?, time("awayTeam")?, arbitro]))
}
