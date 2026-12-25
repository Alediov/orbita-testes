//! O robô do intervalo (docs/regras/intervalo.md e theodds.md): de 5 em 5 minutos, guarda as odds AO VIVO de cartões,
//! escanteios e gols dos jogos que chegaram ao intervalo ou, empatados, perto dos 75'. O placar vem da ESPN (grátis) e
//! as odds da The Odds API (500 créditos por mês). Só leitura; quem usa são as contas do intervalo (`cartoes`).

use crate::apostas::leitura::{em_texto, instante, lista_py, num};
use crate::apostas::nomes::mesmo_time;
use crate::espn;
use crate::fonte::{ComCreditos, Fonte, lista};
use crate::tempo::{DIA, HORA, dia_utc, iso};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

const MIN: i64 = 60_000;
/// O minuto do jogo que vale como "perto dos 75'".
const MIN_75: std::ops::RangeInclusive<i64> = 70..=86;
const GUARDA: i64 = 30 * DIA;
/// Créditos por dia; abaixo de `FOLGA` no mês, não pede.
const POR_DIA: i64 = 14;
const FOLGA: i64 = 25;
/// De quanto em quanto tempo a agenda de um campeonato sem jogo rolando é lida.
const AGENDA_CADA: i64 = 60 * MIN;
const EVENTOS_CADA: i64 = 5 * MIN;
const TENTATIVAS: i64 = 3;

/// (campeonato, a chave dele na The Odds API, o código na ESPN)
const LIGAS: [(&str, &str, &str); 10] = [
    ("bra", "soccer_brazil_campeonato", "bra.1"),
    ("lib", "soccer_conmebol_copa_libertadores", "conmebol.libertadores"),
    ("eng", "soccer_epl", "eng.1"),
    ("esp", "soccer_spain_la_liga", "esp.1"),
    ("ita", "soccer_italy_serie_a", "ita.1"),
    ("ger", "soccer_germany_bundesliga", "ger.1"),
    ("fra", "soccer_france_ligue_one", "fra.1"),
    ("ucl", "soccer_uefa_champs_league", "uefa.champions"),
    ("uel", "soccer_uefa_europa_league", "uefa.europa"),
    ("uecl", "soccer_uefa_europa_conference_league", "uefa.europa.conf"),
];
const CARTOES: &str = "alternate_totals_cards";
const ESCANTEIOS: &str = "alternate_totals_corners";
const GOLS: &str = "alternate_totals";
/// As casas mais confiáveis primeiro: as contas do intervalo usam a 1ª que tem a linha.
const PREFERIDAS: [&str; 8] =
    ["pinnacle", "leovegas", "betano_uk", "marathonbet", "coolbet", "ladbrokes_uk", "coral", "williamhill"];

fn nome_do_mercado(chave: &str) -> Option<&'static str> {
    Some(match chave {
        CARTOES => "Cards Over/Under",
        ESCANTEIOS => "Corners Over/Under",
        GOLS | "totals" => "Goals Over/Under",
        _ => return None,
    })
}

/// mercado → ["over" ou "under", linha, odd]
type Mercados = IndexMap<String, Vec<(String, Option<f64>, Option<f64>)>>;

/// As odds ao vivo de um jogo num momento.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Foto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<i64>,
    pub gols: Vec<Option<i64>>,
    pub m: Mercados,
}

/// O que o robô guardou de um jogo.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Captura {
    pub ms: i64,
    #[serde(default)]
    liga: String,
    #[serde(default)]
    pub c: String,
    #[serde(default)]
    pub f: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fonte: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ht: Option<Foto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m75: Option<Foto>,
}

/// Um jogo da ESPN, como fica na agenda.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Jogo {
    id: String,
    ms: i64,
    casa: String,
    fora: String,
    gols: [Option<i64>; 2],
    st: String,
    ht: bool,
    periodo: Value,
    min: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Agenda {
    em: i64,
    j: Vec<Jogo>,
}

/// Um jogo da The Odds API.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Evento {
    id: String,
    ms: i64,
    casa: String,
    fora: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Eventos {
    em: i64,
    l: Vec<Evento>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct TheOdds {
    agenda: IndexMap<String, Agenda>,
    ev: IndexMap<String, Eventos>,
    /// "jogo:fase" → quantas vezes já tentou
    tent: IndexMap<String, i64>,
    /// os créditos gastos no dia, e os que restam no mês
    uso: IndexMap<String, i64>,
    resto: Option<i64>,
    mes: Option<String>,
    viu: Option<bool>,
    avisou: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    cap: IndexMap<String, Captura>,
    toa: TheOdds,
}

#[derive(Clone, Copy, PartialEq)]
enum Fase {
    Intervalo,
    PertoDos75,
}

/// Quanto o jogo já tem, se ele pode estar rolando (o que se olha a cada volta).
fn rolando(agora: i64, inicio: i64) -> bool {
    (40 * MIN..=125 * MIN).contains(&(agora - inicio))
}

fn placar([c, f]: [Option<i64>; 2]) -> String {
    let g = |x: Option<i64>| x.map_or("?".into(), |x| x.to_string());
    format!("{} × {}", g(c), g(f))
}

struct Volta<'a> {
    toa: &'a mut TheOdds,
    fonte: &'a mut dyn Fonte,
    agora: i64,
    hoje: String,
    /// os créditos gastos nesta volta
    gastos: i64,
    log: Vec<String>,
}

/// Uma volta do robô. Devolve o `intervalo.json` e o log.
pub fn rodar(est: &mut Estado, agora: i64, fonte: &mut dyn Fonte) -> (Value, Vec<String>) {
    let hoje = iso(dia_utc(agora));
    let toa = &mut est.toa;
    toa.uso.retain(|d, _| *d == hoje);
    toa.uso.entry(hoje.clone()).or_insert(0);
    // os créditos voltam no dia 1º: o que restava no mês passado não vale mais
    if toa.mes.as_deref() != Some(&hoje[..7]) {
        toa.resto = toa.resto.filter(|_| toa.mes.is_none());
        toa.mes = Some(hoje[..7].into());
    }
    let mut v = Volta { toa, fonte, agora, hoje, gastos: 0, log: vec![] };
    let n = v.ao_vivo(&mut est.cap);
    est.cap.retain(|_, c| c.ms >= agora - GUARDA);
    if n > 0 || v.gastos > 0 {
        let (uso, restam) = (v.toa.uso[&v.hoje], v.restam());
        v.log.push(format!("rodada: {n} capturas, {uso} créditos hoje, restam {restam} na The Odds API"));
    }
    let log = v.log;
    (json!({"v": 1, "agora": agora, "cap": est.cap}), log)
}

impl Volta<'_> {
    fn restam(&self) -> String {
        self.toa.resto.map_or("não sei quantos".into(), |r| r.to_string())
    }

    /// Dá para gastar `n` créditos?
    fn tem_creditos(&self, n: i64) -> bool {
        self.toa.uso[&self.hoje] + n <= POR_DIA && self.toa.resto.is_none_or(|r| r - n >= FOLGA)
    }

    fn pedir(&mut self, caminho: &str, params: &[(&str, &str)]) -> Option<Value> {
        let ComCreditos(r, resto, gastou) = match self.fonte.theodds(caminho, params) {
            Ok(r) => r,
            Err(e) => {
                let de = caminho.split("/odds").next().unwrap_or(caminho);
                self.log.push(format!("The Odds API, erro em {de}: {e}"));
                return None;
            }
        };
        let pela_conta = || Some((self.toa.resto? - resto?).max(0));
        let gastou = gastou.or_else(pela_conta).unwrap_or(0);
        self.toa.resto = resto.or(self.toa.resto);
        *self.toa.uso.entry(self.hoje.clone()).or_insert(0) += gastou;
        self.gastos += gastou;
        Some(r)
    }

    /// Os jogos de hoje e de ontem (UTC) de um campeonato, lidos de novo a cada volta se algum está rolando.
    fn agenda(&mut self, liga: &str, cod: &str) -> Vec<Jogo> {
        let guardada = self.toa.agenda.get(liga);
        let agora = self.agora;
        if let Some(a) = guardada
            && !a.j.iter().any(|j| rolando(agora, j.ms))
            && agora - a.em < AGENDA_CADA
        {
            return a.j.clone();
        }
        let de_antes = guardada.map(|a| a.j.clone()).unwrap_or_default();
        let mut jogos: IndexMap<String, Jogo> = IndexMap::new();
        for d in BTreeSet::from([iso(dia_utc(agora - 6 * HORA)), self.hoje.clone()]) {
            let r = match self.fonte.json(&espn::endereco(cod, &d.replace('-', ""))) {
                Ok(r) => r,
                Err(e) => {
                    let e: String = e.0.chars().take(120).collect();
                    self.log.push(format!("ESPN {cod} {d}: {e}"));
                    return de_antes;
                }
            };
            for j in espn::jogos(&r) {
                let Some(ms) = j.inicio else { continue };
                let gols = [j.casa.gols, j.fora.gols].map(|g| g.map(|g| g as i64));
                let (casa, fora) = (j.casa.nome, j.fora.nome);
                let (id, st, ht) = (j.id, j.estado, j.intervalo);
                jogos.insert(id.clone(), Jogo { id, ms, casa, fora, gols, st, ht, periodo: j.periodo, min: j.minuto });
            }
        }
        let mut j: Vec<Jogo> = jogos.into_values().collect();
        j.sort_by_key(|j| j.ms);
        self.toa.agenda.insert(liga.into(), Agenda { em: agora, j: j.clone() });
        j
    }

    /// O jogo da ESPN na The Odds API, pela lista de eventos (não gasta crédito).
    fn evento(&mut self, esporte: &str, j: &Jogo) -> Option<String> {
        let achar = |l: &[Evento]| {
            let e_ele = |e: &&Evento| {
                (e.ms - j.ms).abs() <= 3 * HORA && mesmo_time(&e.casa, &j.casa) && mesmo_time(&e.fora, &j.fora)
            };
            l.iter().find(e_ele).map(|e| e.id.clone())
        };
        if let Some(ev) = self.toa.ev.get(esporte) {
            let achado = achar(&ev.l);
            if achado.is_some() || self.agora - ev.em < EVENTOS_CADA {
                return achado;
            }
        }
        let r = self.pedir(&format!("/sports/{esporte}/events"), &[])?;
        let l = eventos(&r);
        let achado = achar(&l);
        if achado.is_none() {
            let (casa, fora, n) = (&j.casa, &j.fora, l.len());
            self.log.push(format!("sem o evento da The Odds API de {casa} × {fora} ({n} eventos em {esporte})"));
        }
        self.toa.ev.insert(esporte.into(), Eventos { em: self.agora, l });
        achado
    }

    fn odds(&mut self, esporte: &str, evento: &str, mercados: &[&str]) -> Option<Mercados> {
        let caminho = format!("/sports/{esporte}/events/{evento}/odds");
        let params = [("regions", "eu"), ("markets", &mercados.join(",")), ("oddsFormat", "decimal")];
        let r = self.pedir(&caminho, &params)?;
        let m = linhas(&r);
        if self.toa.viu.is_none() {
            let casas: BTreeSet<String> = lista(&r["bookmakers"]).iter().map(|b| em_texto(&b["key"])).collect();
            let nomes: BTreeSet<String> = m.keys().cloned().collect();
            let doze = |x: BTreeSet<String>| lista_py(&x.into_iter().take(12).collect::<Vec<_>>());
            let (casas, nomes) = (doze(casas), doze(nomes));
            self.log.push(format!("The Odds API ao vivo, 1ª resposta: casas {casas}, mercados {nomes}"));
            self.toa.viu = Some(true);
        }
        Some(m).filter(|m| !m.is_empty())
    }

    /// Guarda as odds dos jogos no intervalo e perto dos 75'. Devolve quantas capturas fez.
    fn ao_vivo(&mut self, cap: &mut IndexMap<String, Captura>) -> usize {
        let mut n = 0;
        let mut vivos = HashSet::new();
        for (liga, esporte, cod) in LIGAS {
            for j in self.agenda(liga, cod) {
                if !rolando(self.agora, j.ms) || (j.st != "in" && !j.ht) {
                    continue;
                }
                let k = format!("e{}", j.id);
                vivos.insert(k.clone());
                let Some(fase) = fase(&j, cap.get(&k)) else { continue };
                let tentativa = format!("{k}:{}", if fase == Fase::Intervalo { "ht" } else { "m75" });
                if self.toa.tent.get(&tentativa).is_some_and(|t| *t >= TENTATIVAS) {
                    continue;
                }
                let mercados: &[&str] = match fase {
                    Fase::Intervalo if j.gols == [Some(0); 2] => &[CARTOES, ESCANTEIOS, GOLS],
                    Fase::Intervalo => &[CARTOES, ESCANTEIOS],
                    Fase::PertoDos75 => &[GOLS],
                };
                if !self.tem_creditos(mercados.len() as i64) {
                    self.avisar_sem_creditos(&j);
                    continue;
                }
                *self.toa.tent.entry(tentativa).or_insert(0) += 1;
                let Some(evento) = self.evento(esporte, &j) else { continue };
                let Some(m) = self.odds(esporte, &evento, mercados) else { continue };
                let (jogo, placar) = (format!("{} × {}", j.casa, j.fora), placar(j.gols));
                let c = cap.entry(k).or_insert_with(|| Captura {
                    ms: j.ms,
                    liga: liga.into(),
                    c: j.casa,
                    f: j.fora,
                    fonte: Some("theodds".into()),
                    ht: None,
                    m75: None,
                });
                let foto = Foto { t: Some(self.agora), min: None, gols: j.gols.to_vec(), m };
                if fase == Fase::Intervalo {
                    self.log.push(format!("intervalo: {jogo} ({placar}), {} mercados", foto.m.len()));
                    c.ht = Some(foto);
                } else {
                    self.log.push(format!("75': {jogo} ({placar}, {}')", j.min.unwrap_or(0)));
                    c.m75 = Some(Foto { min: j.min, ..foto });
                }
                n += 1;
            }
        }
        self.toa.tent.retain(|k, _| vivos.contains(k.split(':').next().unwrap_or(k)));
        n
    }

    /// Uma vez por dia.
    fn avisar_sem_creditos(&mut self, j: &Jogo) {
        if self.toa.avisou.as_ref() != Some(&self.hoje) {
            let (uso, restam) = (self.toa.uso[&self.hoje], self.restam());
            self.log.push(format!("sem créditos para {} × {} ({uso} hoje, restam {restam})", j.casa, j.fora));
            self.toa.avisou = Some(self.hoje.clone());
        }
    }
}

/// A foto que falta tirar agora.
fn fase(j: &Jogo, c: Option<&Captura>) -> Option<Fase> {
    if j.ht && c.is_none_or(|c| c.ht.is_none()) {
        return Some(Fase::Intervalo);
    }
    let na_hora = j.periodo == 2 && j.min.is_some_and(|m| MIN_75.contains(&m));
    let empatado = j.gols[0].is_some() && j.gols[0] == j.gols[1];
    (na_hora && empatado && c.is_none_or(|c| c.m75.is_none())).then_some(Fase::PertoDos75)
}

fn eventos(r: &Value) -> Vec<Evento> {
    let ler = |e: &Value| {
        let id = Some(em_texto(&e["id"])).filter(|x| !x.is_empty())?;
        let (ms, casa, fora) = (instante(&e["commence_time"])?, em_texto(&e["home_team"]), em_texto(&e["away_team"]));
        Some(Evento { id, ms, casa, fora })
    };
    lista(r).iter().filter_map(ler).collect()
}

/// As linhas de cada mercado e casa ("Cards Over/Under · pinnacle"), sem repetir.
fn linhas(r: &Value) -> Mercados {
    let mut casas: Vec<(String, &Value)> =
        lista(&r["bookmakers"]).iter().map(|b| (em_texto(&b["key"]), &b["markets"])).collect();
    casas.sort_by_key(|x| PREFERIDAS.iter().position(|p| *p == x.0).unwrap_or(99));
    let mut out = Mercados::new();
    for (casa, mercados) in casas {
        for m in lista(mercados) {
            let Some(nome) = nome_do_mercado(&em_texto(&m["key"])) else { continue };
            let ler = |o: &Value| {
                let lado = em_texto(&o["name"]).trim().to_lowercase();
                let (linha, odd) = (num(&o["point"])?, num(&o["price"])?);
                (["over", "under"].contains(&lado.as_str()) && odd > 1.0).then_some((lado, Some(linha), Some(odd)))
            };
            let xs: Vec<_> = lista(&m["outcomes"]).iter().filter_map(ler).collect();
            if xs.is_empty() {
                continue;
            }
            let guardadas = out.entry(format!("{nome} · {casa}")).or_default();
            let novas: Vec<_> =
                xs.into_iter().filter(|x| !guardadas.iter().any(|g| (&g.0, g.1) == (&x.0, x.1))).collect();
            guardadas.extend(novas);
        }
    }
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_pinnacle_primeiro() {
        let casa = |k: &str, odd: f64| {
            json!({"key": k, "markets": [{"key": GOLS, "outcomes": [{"name": "Over", "point": 0.5, "price": odd},
                {"name": "Draw", "price": 3}]}, {"key": "h2h", "outcomes": []}]})
        };
        let m = linhas(&json!({"bookmakers": [casa("betway", 1.3), casa("pinnacle", 1.4), casa("betway", 1.5)]}));
        assert_eq!(m.keys().collect::<Vec<_>>(), ["Goals Over/Under · pinnacle", "Goals Over/Under · betway"]);
        assert_eq!(m["Goals Over/Under · betway"], [("over".to_string(), Some(0.5), Some(1.3))]);
    }

    #[test]
    fn qual_foto() {
        let j = |ht, periodo: i64, min, gols: [i64; 2]| Jogo {
            id: "1".into(),
            ms: 0,
            casa: String::new(),
            fora: String::new(),
            gols: gols.map(Some),
            st: "in".into(),
            ht,
            periodo: periodo.into(),
            min: Some(min),
        };
        assert!(fase(&j(true, 1, 45, [2, 0]), None) == Some(Fase::Intervalo));
        assert!(fase(&j(false, 2, 76, [1, 1]), None) == Some(Fase::PertoDos75));
        assert!(fase(&j(false, 2, 76, [2, 0]), None).is_none() && fase(&j(false, 2, 60, [1, 1]), None).is_none());
    }
}
