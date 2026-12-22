//! O ao vivo das apostas pela OddsPapi (só com a chave): os campeonatos, os jogos, as odds de cada jogo que acabou, as
//! apostas que teriam sido feitas nele e os placares.

use super::concurso::Ranking;
use super::conta::{self, Aposta, Conta, Jogo, melhor_gratis, semana_de};
use super::leitura::{cheio, em_texto, instante, itens, lista_py, pega, pega_texto};
use super::mercados::{ANTES_H, Precos, ids, jogo_vivo, melhor_das_casas, mercados, no_da_casa, placar};
use super::nomes::{mesmo_time, norm};
use super::planilhas::{ainda_nao_comecou, enderecos, jogos_da_planilha, temporadas};
use super::regras::{Placar, devolve};
use super::theo::{JogoPassado, Palpites};
use super::{ANULAR_DIAS, Contada, DO_THEO, FIM_JOGO, LIGAS, LIGAS_DO_THEO, PADRAO, nome_da_liga};
use crate::conta::Eventos;
use crate::espn;
use crate::fonte::{Erro, estrutura};
use crate::num::{arred, primeiro_maior};
use crate::tempo::{DIA, HORA, ano_mes_dia, dia_de, dia_num, dia_utc, dia_valido, iso, iso_utc};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// Pedidos por mês no plano gratuito da OddsPapi; o ao vivo para em 90%.
pub const PEDIDOS_MES: i64 = 250;
pub const PARA_EM: i64 = 225;
/// Jogos acompanhados por dia, no máximo.
pub const MAX_POR_DIA: i64 = 8;
/// A lista de jogos de cada campeonato: a cada 3,5 dias, ou 1× por semana se veio vazia; cobre 4 dias à frente.
const LISTA_CADA: i64 = 84 * HORA;
const VAZIA_CADA: i64 = 7 * DIA;
const LISTA_DO_THEO_CADA: i64 = 6 * HORA;
const LISTA_ATE: i64 = 4 * DIA;
const TORNEIOS_CADA: i64 = 30 * DIA;
/// Mudaram os campeonatos procurados: subir para refazer a lista.
const TORNEIOS_V: i64 = 2;
/// O futebol na OddsPapi (conferido por /sports se a lista vier vazia).
const FUTEBOL: i64 = 10;
/// As casas comuns, em ordem de preferência: (id, nome).
const CASAS: [(&str, &str); 3] =
    [("betano.bet.br", "Betano"), ("betano", "Betano (internacional)"), ("bet365", "Bet365")];
const VAZIOS_PARA_DESCARTAR: i64 = 5;
const RETESTAR: i64 = 14 * DIA;
/// Jogos seguidos sem a Pinnacle (formato inesperado?): pausa o ao vivo 3 dias.
const SEM_PINNACLE_PAUSA: i64 = 6;
/// Pedidos ao placar da ESPN por rodada.
const ESPN_MAX: usize = 30;
/// Eventos de apostas da versão padrão por dia (o resto entra no resumo da semana).
const EVENTOS_POR_DIA: i64 = 3;
/// As temporadas do histórico dos times.
const TEMPORADAS_DOS_TIMES: i64 = 2;
/// Chave recusada, plano ou limite: para o ao vivo nesta rodada.
const PARAR: [u16; 4] = [401, 402, 403, 429];

pub fn nome_da_casa(id: &str) -> Option<&'static str> {
    CASAS.iter().find(|c| c.0 == id).map(|c| c.1)
}

/// Como reconhecer um campeonato na lista da OddsPapi.
struct Torneio {
    chave: &'static str,
    paises: &'static [&'static str],
    frases: &'static [&'static str],
    fora: &'static [&'static str],
    /// a frase que basta quando o país não vem
    sozinha: Option<&'static str>,
}

const TORNEIOS: [Torneio; 10] = [
    Torneio {
        chave: "bra",
        paises: &["brazil", "brasil"],
        frases: &["serie a", "brasileirao", "brasileiro"],
        fora: &[
            "b", "c", "d", "women", "feminino", "u20", "copa", "paulista", "carioca", "gaucho", "mineiro", "u23", "sub",
        ],
        sozinha: Some("brasileir"),
    },
    Torneio {
        chave: "eng",
        paises: &["england"],
        frases: &["premier league"],
        fora: &["2", "women", "u21", "u18", "cup", "summer", "international"],
        sozinha: None,
    },
    Torneio {
        chave: "esp",
        paises: &["spain"],
        frases: &["laliga", "la liga", "primera division"],
        fora: &["2", "women", "femenina", "f", "segunda", "rfef"],
        sozinha: None,
    },
    Torneio {
        chave: "ita",
        paises: &["italy"],
        frases: &["serie a"],
        fora: &["women", "femminile", "b", "c", "primavera"],
        sozinha: Some("ital"),
    },
    Torneio {
        chave: "ger",
        paises: &["germany"],
        frases: &["bundesliga"],
        fora: &["2", "3", "women", "frauen", "austria", "osterreich"],
        sozinha: None,
    },
    Torneio {
        chave: "fra",
        paises: &["france"],
        frases: &["ligue 1"],
        fora: &["women", "feminine", "d1"],
        sozinha: None,
    },
    Torneio {
        chave: "lib",
        paises: &[],
        frases: &["libertadores"],
        fora: &["women", "femenina", "femenino", "u20", "sub"],
        sozinha: None,
    },
    Torneio {
        chave: "ucl",
        paises: &[],
        frases: &["champions league"],
        fora: &[
            "women",
            "u19",
            "youth",
            "afc",
            "caf",
            "concacaf",
            "ofc",
            "asian",
            "african",
            "qualification",
            "qualifying",
            "arab",
        ],
        sozinha: None,
    },
    Torneio {
        chave: "uel",
        paises: &[],
        frases: &["europa league"],
        fora: &["women", "u19", "youth", "qualification", "qualifying", "conference"],
        sozinha: None,
    },
    Torneio {
        chave: "uecl",
        paises: &[],
        frases: &["conference league"],
        fora: &["women", "u19", "youth", "qualification", "qualifying", "concacaf"],
        sozinha: None,
    },
];

impl Torneio {
    fn bate(&self, nome: &str, categoria: &str) -> bool {
        let (n, c) = (norm(nome), norm(categoria));
        let do_pais = |s: &str| self.paises.iter().any(|p| s.contains(p));
        if !self.frases.iter().any(|f| n.contains(f)) || n.split(' ').any(|p| self.fora.contains(&p)) {
            false
        } else if self.paises.is_empty() {
            true
        } else if c.is_empty() {
            self.sozinha.is_some_and(|s| n.contains(s))
        } else {
            do_pais(&c) || do_pais(&n)
        }
    }
}

// ---------------------------------------------------------------------------------------------- o estado
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Andamento {
    Novo,
    /// jogo de mais de 20 dias atrás, ou de antes de as contas existirem
    Velho,
    Antes,
    /// não coube no limite da OddsPapi
    Pulado,
    Erro,
    SemOdds,
    Feito,
}

/// Um jogo acompanhado.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JogoSeguido {
    pub id: String,
    #[serde(rename = "l")]
    pub liga: String,
    #[serde(rename = "c")]
    pub casa: String,
    #[serde(rename = "f")]
    pub fora: String,
    #[serde(rename = "i")]
    pub inicio: i64,
    pub st: Andamento,
    #[serde(rename = "p")]
    pub placar: Option<Placar>,
    /// tem palpite do Theo
    #[serde(rename = "bdm", default, skip_serializing_if = "std::ops::Not::not")]
    pub do_theo: bool,
    /// pedidos das odds que falharam
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tent: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Achado {
    id: Value,
    nome: String,
}

/// Uma candidata à aposta grátis da semana e quanto ela vale.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Candidata {
    e: f64,
    ap: Aposta,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Casas {
    /// casa → jogos seguidos sem odds dela
    vazios: IndexMap<String, i64>,
    /// casa → quando foi descartada
    descartadas: IndexMap<String, i64>,
    usada: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    pub inicio: Option<i64>,
    pub contas: IndexMap<String, conta::Estado>,
    /// o mês (AAAA-MM) e os pedidos já feitos nele
    mes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usados: Option<i64>,
    fx: IndexMap<String, JogoSeguido>,
    /// campeonato → quando a lista de jogos foi pedida, até quando ela vai e se veio vazia
    fx_em: IndexMap<String, i64>,
    fx_ate: IndexMap<String, i64>,
    fx_vazio: IndexMap<String, bool>,
    por_dia: IndexMap<String, i64>,
    /// segunda-feira (ms) → as candidatas
    gratis: IndexMap<String, Vec<Candidata>>,
    soft: Casas,
    #[serde(skip_serializing_if = "Option::is_none")]
    pulados: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sem_odds: Option<i64>,
    esporte: Option<Value>,
    torneios: IndexMap<String, Achado>,
    torneios_em: Option<i64>,
    torneios_v: Option<i64>,
    viu_fixture: Option<bool>,
    viu_historico: Option<bool>,
    viu_mercados: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seguidos: Option<i64>,
    pausa_ate: Option<i64>,
    /// "dia": a OddsPapi recusou a data com hora
    fmt_data: Option<String>,
    #[serde(rename = "bdm", skip_serializing_if = "Option::is_none")]
    pub theo: Option<Palpites>,
    pub concurso: Ranking,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sem_chave: Option<bool>,
}

impl Estado {
    /// Zera o que a rodada com a chave conta: os pedidos do mês e os números que começam em zero.
    fn abrir(&mut self, agora: i64) {
        let mes = dia_de(agora)[..7].to_string();
        if self.mes.as_ref() != Some(&mes) {
            (self.mes, self.usados) = (Some(mes), Some(0));
        }
        self.pulados.get_or_insert(0);
        self.sem_odds.get_or_insert(0);
    }

    fn livre(&self) -> i64 {
        PARA_EM - self.usados.unwrap_or(0)
    }

    /// Quantos campeonatos de sempre têm jogos agora (os do Theo quase nunca pedem a lista).
    fn ligas_ativas(&self) -> i64 {
        let vazia = |k: &str| self.fx_vazio.get(k) == Some(&true);
        let ativas = LIGAS.iter().filter(|l| self.torneios.contains_key(l.id) && !vazia(l.id)).count();
        ativas.max(1) as i64
    }

    /// Jogos que ainda cabem por dia: o que sobra do mês, menos as listas de jogos que ainda virão, pelos dias.
    fn cota_do_dia(&self, agora: i64) -> i64 {
        let hoje = dia_num(agora);
        let (ano, mes, _) = ano_mes_dia(hoje);
        let (ano, mes) = if mes == 12 { (ano + 1, 1) } else { (ano, mes + 1) };
        let dias = dia_valido(ano, mes, 1).unwrap_or(hoje) - hoje;
        let reserva = self.ligas_ativas() * (dias * DIA + LISTA_CADA - 1).div_euclid(LISTA_CADA);
        (self.livre() - reserva).div_euclid(dias.max(1)).clamp(0, MAX_POR_DIA)
    }

    /// O nome da casa que as apostas usam.
    pub fn casa_usada(&self) -> Option<(&str, &str)> {
        let id = self.soft.usada.as_deref()?;
        Some((id, nome_da_casa(id).unwrap_or(id)))
    }

    pub fn casas_descartadas(&self) -> BTreeSet<&String> {
        self.soft.descartadas.keys().collect()
    }

    /// O bloco `orcamento` da configuração.
    pub fn orcamento(&self, agora: i64, tem_chave: bool) -> Value {
        json!({"mes": self.mes, "usados": self.usados.unwrap_or(0), "limite": PEDIDOS_MES, "paraEm": PARA_EM,
            "maxPorDia": MAX_POR_DIA, "cotaHoje": tem_chave.then(|| self.cota_do_dia(agora)),
            "puladosPeloLimite": self.pulados.unwrap_or(0), "semOdds": self.sem_odds.unwrap_or(0)})
    }

    pub fn campeonatos(&self) -> IndexMap<&str, &str> {
        self.torneios.iter().map(|(k, t)| (k.as_str(), t.nome.as_str())).collect()
    }
}

// ---------------------------------------------------------------------------------------------- a rodada
/// Por que o ao vivo parou no meio.
enum Falha {
    /// o limite do mês acabou
    Esgotado,
    Api(Erro),
}

impl From<Erro> for Falha {
    fn from(e: Erro) -> Self {
        Falha::Api(e)
    }
}

type Feito<T = ()> = Result<T, Falha>;

fn para_tudo(e: &Erro) -> bool {
    e.codigo().is_some_and(|c| PARAR.contains(&c))
}

pub struct Vivo<'a, 'f> {
    pub fonte: &'a mut Contada<'f>,
    pub v: &'a mut Estado,
    pub agora: i64,
    pub contas: &'a mut Vec<Conta>,
    pub ev: &'a mut Eventos,
    pub ev_dia: &'a mut IndexMap<String, i64>,
    pub log: &'a mut Vec<String>,
    pub erros: &'a mut Vec<String>,
    pub palpites: &'a [Value],
    pub lidos: Lidos,
}

/// O que a rodada já baixou.
#[derive(Default)]
pub struct Lidos {
    /// (campeonato na ESPN, dia) → o placar
    placares: HashMap<(&'static str, String), Vec<espn::Jogo>>,
    /// campeonato → os jogos das últimas temporadas
    dos_times: HashMap<String, Rc<Vec<JogoPassado>>>,
}

impl Lidos {
    /// Os jogos das planilhas do campeonato (vazio se ele não tem), baixados só quando um palpite precisa.
    fn dos_times(
        &mut self,
        fonte: &mut Contada<'_>,
        liga: &str,
        agora: i64,
        erros: &mut Vec<String>,
    ) -> Rc<Vec<JogoPassado>> {
        if let Some(js) = self.dos_times.get(liga) {
            return Rc::clone(js);
        }
        let mut jogos: Vec<Jogo> = vec![];
        if let Some(div) = LIGAS.iter().find(|l| l.id == liga).and_then(|l| l.planilha) {
            let (temps, ini) = temporadas(agora, TEMPORADAS_DOS_TIMES);
            for url in enderecos(div, &temps) {
                match fonte.arquivo(&url, "times") {
                    Ok(texto) => jogos.extend(jogos_da_planilha(&texto, liga, ini, agora)),
                    Err(e) if ainda_nao_comecou(&e, &url, div, &temps) => {}
                    Err(e) => erros.push(format!("histórico dos times ({}): {e}", nome_da_liga(liga))),
                }
            }
        }
        jogos.sort_by_key(|j| j.inicio);
        let mut vistos = BTreeSet::new();
        jogos.retain(|j| vistos.insert(j.id.clone()));
        let curto = |j: Jogo| JogoPassado { inicio: j.inicio, casa: j.casa, fora: j.fora, placar: j.placar };
        let js = Rc::new(jogos.into_iter().map(curto).collect::<Vec<_>>());
        self.dos_times.insert(liga.into(), Rc::clone(&js));
        js
    }

    /// Os jogos do placar da ESPN no dia (UTC e de Brasília) do início.
    fn placares(
        &mut self,
        fonte: &mut Contada<'_>,
        liga: &str,
        inicio: i64,
        erros: &mut Vec<String>,
    ) -> Vec<espn::Jogo> {
        let Some(cod) = LIGAS.iter().chain(&LIGAS_DO_THEO).find(|l| l.id == liga).map(|l| l.espn) else {
            return vec![];
        };
        let dias = BTreeSet::from([iso(dia_utc(inicio)), dia_de(inicio)]);
        let mut out = vec![];
        for dia in dias.iter().map(|d| d.replace('-', "")) {
            let k = (cod, dia);
            if !self.placares.contains_key(&k) {
                if self.placares.len() >= ESPN_MAX {
                    continue;
                }
                let r = fonte.json(&espn::endereco(cod, &k.1), "espn");
                let jogos = r.map(|r| espn::jogos(&r)).unwrap_or_else(|e| {
                    erros.push(format!("placar da ESPN ({cod} {}): {e}", k.1));
                    vec![]
                });
                self.placares.insert(k.clone(), jogos);
            }
            out.extend(self.placares[&k].iter().cloned());
        }
        out
    }
}

const DE_INICIO: [&str; 6] = ["startTime", "start_time", "startDate", "commence_time", "date", "kickoff"];
const DE_CASA: [&str; 5] = ["participant1Name", "homeTeam", "home", "homeName", "participant1"];
const DE_FORA: [&str; 5] = ["participant2Name", "awayTeam", "away", "awayName", "participant2"];

impl Vivo<'_, '_> {
    pub fn rodar(&mut self) {
        self.v.abrir(self.agora);
        let listas = self.listas();
        self.contar(listas);
        let jogos = self.processar();
        self.contar(jogos);
        self.gratis_da_semana();
        self.liquidar();
        self.liquidar_ranking();
        if let Some(theo) = &mut self.v.theo {
            theo.fechar(&self.v.fx, self.agora);
        }
        self.limpar();
    }

    /// O limite da OddsPapi ou um erro param o passo, não a rodada.
    fn contar(&mut self, passo: Feito) {
        let e = match passo {
            Ok(()) => return,
            Err(Falha::Esgotado) => {
                self.log.push(format!(
                    "  apostas: limite do mês da OddsPapi alcançado ({} de {PEDIDOS_MES}); o ao vivo espera o mês que vem",
                    self.v.usados.unwrap_or(0)
                ));
                return;
            }
            Err(Falha::Api(e)) => e,
        };
        let msg = match e.codigo() {
            Some(401..=403) => format!("OddsPapi recusou a chave ({e}); confira o segredo ODDSPAPI_KEY"),
            Some(429) => format!("OddsPapi pediu para esperar ({e}); o ao vivo continua na próxima rodada"),
            _ => format!("OddsPapi: {e}"),
        };
        self.log.push(format!("  apostas: {msg}"));
        self.erros.push(msg);
    }

    fn pedir(&mut self, caminho: &str, params: &[(&str, Value)]) -> Feito<Value> {
        if self.v.livre() <= 0 {
            return Err(Falha::Esgotado);
        }
        let (r, gasto) = self.fonte.oddspapi(caminho, params);
        *self.v.usados.get_or_insert(0) += gasto.max(1);
        Ok(r?)
    }

    /// Os palpites novos, os campeonatos, as listas de jogos e o jogo de cada palpite.
    fn listas(&mut self) -> Feito {
        self.v.theo.get_or_insert_default().ver(self.palpites, self.agora);
        self.torneios()?;
        for l in LIGAS.iter().chain(&LIGAS_DO_THEO) {
            self.jogos_da_liga(l.id)?;
        }
        if let Some(theo) = &mut self.v.theo {
            theo.casar(&mut self.v.fx);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------------------------ os campeonatos
    fn torneios(&mut self) -> Feito {
        let cada = if self.v.torneios.is_empty() { DIA } else { TORNEIOS_CADA };
        if self.agora - self.v.torneios_em.unwrap_or(0) < cada && self.v.torneios_v == Some(TORNEIOS_V) {
            return Ok(());
        }
        self.v.torneios_v = Some(TORNEIOS_V);
        let conhecido = self.v.esporte.clone().filter(cheio);
        let mut esporte = conhecido.clone().unwrap_or_else(|| json!(FUTEBOL));
        let mut r = self.pedir("/tournaments", &[("sportId", esporte.clone())])?;
        if itens(&r).is_empty() && conhecido.is_none() {
            let esportes = self.pedir("/sports", &[])?;
            let futebol = itens(&esportes).into_iter().find(|s| {
                let nome = norm(&pega_texto(s, &["sportName", "name", "slug"]));
                nome == "football" || nome == "futebol" || nome.starts_with("soccer")
            });
            if let Some(id) = futebol.and_then(|s| pega(s, &["sportId", "id"])) {
                esporte = id.clone();
            }
            if esporte != json!(FUTEBOL) {
                r = self.pedir("/tournaments", &[("sportId", esporte.clone())])?;
            }
        }
        let lista = itens(&r);
        if let Some(t) = lista.first() {
            self.log.push(format!("  apostas: formato de /tournaments: {}", estrutura(t, 2)));
        }
        let mut achados: IndexMap<String, Achado> = IndexMap::new();
        for t in lista {
            let nome = pega_texto(t, &["tournamentName", "name", "slug"]);
            let pais = pega_texto(t, &["categoryName", "category", "countryName", "country", "categorySlug"]);
            let Some(id) = pega(t, &["tournamentId", "id"]) else { continue };
            for x in &TORNEIOS {
                if !achados.contains_key(x.chave) && x.bate(&nome, &pais) {
                    achados.insert(x.chave.into(), Achado { id: id.clone(), nome: nome.clone() });
                }
            }
        }
        let faltam: Vec<&str> =
            TORNEIOS.iter().filter(|x| !achados.contains_key(x.chave)).map(|x| nome_da_liga(x.chave)).collect();
        (self.v.esporte, self.v.torneios, self.v.torneios_em) = (Some(esporte), achados, Some(self.agora));
        if !faltam.is_empty() {
            self.log.push(format!("  apostas: campeonatos não achados na OddsPapi: {}", faltam.join(", ")));
        }
        Ok(())
    }

    // ------------------------------------------------------------------------------------------ as listas de jogos
    fn jogos_da_liga(&mut self, liga: &'static str) -> Feito {
        let Some(torneio) = self.v.torneios.get(liga).map(|t| t.id.clone()) else { return Ok(()) };
        let (agora, ate) = (self.agora, self.agora + LISTA_ATE);
        // numa competição do Theo, só os jogos dos palpites que esperam por ela (o limite do mês é curto)
        let do_theo = LIGAS_DO_THEO.iter().any(|l| l.id == liga);
        let esperam = match &self.v.theo {
            Some(t) if do_theo => t.esperando_jogo(liga, agora, ate),
            _ => vec![],
        };
        if do_theo && esperam.is_empty() {
            return Ok(());
        }
        let cada = match self.v.fx_vazio.get(liga) {
            _ if do_theo => LISTA_DO_THEO_CADA,
            Some(true) => VAZIA_CADA,
            _ => LISTA_CADA,
        };
        if agora - self.v.fx_em.get(liga).unwrap_or(&0) < cada {
            return Ok(());
        }
        let ultima = self.v.fx_ate.get(liga).copied().filter(|t| *t != 0).unwrap_or(agora - DIA);
        let de = ultima.min(agora - DIA).max(agora - 7 * DIA);
        let r = match self.pedir_lista(&torneio, de, ate) {
            Err(Falha::Api(e)) if !para_tudo(&e) => {
                if e.codigo() == Some(404) {
                    // a OddsPapi responde 404 quando o campeonato não tem jogos no período
                    self.v.fx_em.insert(liga.into(), agora);
                    self.v.fx_vazio.insert(liga.into(), true);
                    self.log.push(format!("  apostas: {}: nenhum jogo nos próximos dias", nome_da_liga(liga)));
                } else {
                    self.v.fx_em.insert(liga.into(), agora - cada + 6 * HORA); // de novo daqui a ~6 h
                    self.erros.push(format!("lista de jogos ({}): {e}", nome_da_liga(liga)));
                }
                return Ok(());
            }
            r => r?,
        };
        let lista: Vec<&Value> = itens(&r).into_iter().filter(|x| x.is_object()).collect();
        if let Some(x) = lista.first().filter(|_| self.v.viu_fixture.is_none()) {
            self.log.push(format!("  apostas: formato de /fixtures: {}", estrutura(x, 2)));
            self.v.viu_fixture = Some(true);
        }
        let antes = self.v.fx.len();
        for x in &lista {
            let inicio = pega(x, &DE_INICIO).and_then(instante);
            let (casa, fora) = (pega_texto(x, &DE_CASA), pega_texto(x, &DE_FORA));
            let (Some(id), Some(inicio)) = (pega(x, &["fixtureId", "id"]).map(em_texto), inicio) else { continue };
            let serve = !do_theo || esperam.iter().any(|pk| pk.eh_do_jogo(&casa, &fora, inicio));
            if casa.is_empty() || fora.is_empty() || !serve {
                continue;
            }
            let f = self.v.fx.entry(id.clone()).or_insert_with(|| JogoSeguido {
                id,
                liga: liga.into(),
                casa,
                fora,
                inicio,
                st: Andamento::Novo,
                placar: None,
                do_theo: false,
                tent: None,
            });
            f.inicio = inicio;
            if inicio + 2 * HORA <= agora && f.placar.is_none() {
                f.placar = placar(x);
            }
        }
        self.v.fx_em.insert(liga.into(), agora);
        self.v.fx_ate.insert(liga.into(), ate);
        self.v.fx_vazio.insert(liga.into(), lista.is_empty());
        let (n, novos) = (lista.len(), self.v.fx.len() - antes);
        self.log.push(format!("  apostas: {}: {n} jogos na lista ({novos} novos)", nome_da_liga(liga)));
        Ok(())
    }

    /// Se a data com hora for recusada, pede só com o dia (e fica assim).
    fn pedir_lista(&mut self, torneio: &Value, de: i64, ate: i64) -> Feito<Value> {
        let params = |so_dia: bool| {
            let data = |t| if so_dia { iso(dia_utc(t)) } else { iso_utc(t) };
            [("tournamentId", torneio.clone()), ("from", json!(data(de))), ("to", json!(data(ate)))]
        };
        let so_dia = self.v.fmt_data.as_deref() == Some("dia");
        match self.pedir("/fixtures", &params(so_dia)) {
            Err(Falha::Api(e)) if !so_dia && matches!(e.codigo(), Some(400 | 422)) => {
                self.v.fmt_data = Some("dia".into());
                self.pedir("/fixtures", &params(true))
            }
            r => r,
        }
    }

    // ------------------------------------------------------------------------------------------ as casas
    /// As duas casas comuns que valem a pena pedir agora.
    fn casas(&mut self) -> Vec<&'static str> {
        let s = &mut self.v.soft;
        let mut out = vec![];
        for (id, _) in CASAS {
            if let Some(desde) = s.descartadas.get(id) {
                if self.agora - desde < RETESTAR {
                    continue;
                }
                s.descartadas.shift_remove(id); // volta a testar
                s.vazios.insert(id.into(), VAZIOS_PARA_DESCARTAR - 2);
            }
            out.push(id);
            if out.len() == 2 {
                break;
            }
        }
        if out.is_empty() { vec!["betano"] } else { out }
    }

    /// Conta as casas que vieram sem odds; depois de alguns jogos seguidos, a casa é descartada por uns dias.
    fn anotar_casas(&mut self, dados: &IndexMap<&'static str, Precos>) {
        let s = &mut self.v.soft;
        for (id, precos) in dados {
            let n = if precos.vazio() { s.vazios.get(*id).unwrap_or(&0) + 1 } else { 0 };
            s.vazios.insert((*id).into(), n);
            if n < VAZIOS_PARA_DESCARTAR || s.descartadas.contains_key(*id) {
                continue;
            }
            s.descartadas.insert((*id).into(), self.agora);
            let proxima = CASAS.iter().find(|c| !s.descartadas.contains_key(c.0));
            let texto = format!(
                "A {} ({id}) veio sem odds em {VAZIOS_PARA_DESCARTAR} jogos seguidos{}{}",
                nome_da_casa(id).unwrap_or(id),
                if id.ends_with(".br") { " (as apostas estão suspensas no Brasil)" } else { "" },
                proxima.map_or(".".into(), |(id, nome)| format!("; o papel passa a usar a {nome} ({id})."))
            );
            self.log.push(format!("  apostas: {texto}"));
            self.ev.add(self.agora, "aviso", texto, None);
        }
    }

    // ------------------------------------------------------------------------------------------ os jogos que acabaram
    fn processar(&mut self) -> Feito {
        let agora = self.agora;
        let comeco = self.v.inicio.unwrap_or(0);
        // de cada dia, os jogos com palpite do Theo primeiro (o limite do dia pode não chegar a todos)
        let mut dias: BTreeMap<String, Vec<(bool, usize, i64, String)>> = BTreeMap::new();
        for f in self.v.fx.values_mut().filter(|f| f.st == Andamento::Novo && f.inicio + FIM_JOGO <= agora) {
            if f.inicio < agora - 20 * DIA {
                f.st = Andamento::Velho;
            } else if f.inicio - ANTES_H * HORA < comeco {
                f.st = Andamento::Antes;
            } else {
                let prioridade = LIGAS.iter().position(|l| l.id == f.liga).unwrap_or(99);
                let na_fila = (!f.do_theo, prioridade, f.inicio, f.id.clone());
                dias.entry(dia_de(f.inicio)).or_default().push(na_fila);
            }
        }
        if agora < self.v.pausa_ate.unwrap_or(0) {
            return Ok(());
        }
        for (dia, mut fila) in dias {
            fila.sort_by_key(|x| (x.0, x.1, x.2));
            for (.., id) in fila {
                let feitos = self.v.por_dia.get(&dia).copied().unwrap_or(0);
                if feitos >= self.v.cota_do_dia(agora) {
                    self.v.fx[&id].st = Andamento::Pulado;
                    *self.v.pulados.get_or_insert(0) += 1;
                    continue;
                }
                let casas = self.casas();
                let todas = [&["pinnacle"][..], &casas].concat().join(",");
                let params = [("fixtureId", json!(id)), ("bookmakers", json!(todas))];
                let r = match self.pedir("/historical-odds", &params) {
                    Err(Falha::Api(e)) if !para_tudo(&e) => {
                        let f = &mut self.v.fx[&id];
                        let tent = f.tent.unwrap_or(0) + 1;
                        f.tent = Some(tent);
                        if tent >= 2 {
                            f.st = Andamento::Erro;
                        }
                        self.erros.push(format!("odds de {} × {}: {e}", f.casa, f.fora));
                        continue;
                    }
                    r => r?,
                };
                self.v.por_dia.insert(dia.clone(), feitos + 1);
                let mut f = self.v.fx[&id].clone();
                let segue = self.do_jogo(&mut f, &casas, &r);
                self.v.fx[&id].st = f.st;
                if !segue {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// As apostas que cada conta teria feito num jogo que acabou, pelas odds dele. `false`: pausa o ao vivo.
    fn do_jogo(&mut self, f: &mut JogoSeguido, casas: &[&'static str], r: &Value) -> bool {
        if self.v.viu_historico.is_none() {
            self.log.push(format!("  apostas: formato de /historical-odds: {}", estrutura(r, 8)));
            self.v.viu_historico = Some(true);
        }
        let da_pinnacle = no_da_casa(r, "pinnacle");
        if f.do_theo && self.v.viu_mercados.is_none() {
            let mut xs = ids(da_pinnacle);
            xs.truncate(60);
            self.log.push(format!("  apostas: mercados da Pinnacle num jogo do Theo: {}", lista_py(&xs)));
            self.v.viu_mercados = Some(true);
        }
        let pinnacle = mercados(da_pinnacle);
        let dados: IndexMap<&'static str, Precos> = casas.iter().map(|c| (*c, mercados(no_da_casa(r, c)))).collect();
        self.anotar_casas(&dados);
        f.st = Andamento::Feito;
        let seguidos = if pinnacle.resultado.is_some() { 0 } else { self.v.seguidos.unwrap_or(0) + 1 };
        self.v.seguidos = Some(seguidos);
        if seguidos >= SEM_PINNACLE_PAUSA {
            // provavelmente o formato da resposta não é o que o papel entende: para de gastar o limite
            (self.v.pausa_ate, self.v.seguidos) = (Some(self.agora + 3 * DIA), Some(0));
            let msg = format!(
                "{SEM_PINNACLE_PAUSA} jogos seguidos sem odds da Pinnacle que o papel entenda; o ao vivo pausa 3 dias (formato recebido: {})",
                estrutura(r, 8)
            );
            self.erros.push(msg.chars().take(900).collect());
            self.log.push(format!("  apostas: {msg}"));
            let aviso = "O ao vivo pausou 3 dias: as odds chegaram num formato que o papel não entendeu.";
            self.ev.add(self.agora, "aviso", aviso.into(), None);
            return false;
        }
        // no ranking de palpites entra todo jogo com a Pinnacle, mesmo sem a casa comum
        let lado = self.v.theo.as_ref().and_then(|t| t.lado_no_jogo(&f.id));
        self.v.concurso.anotar(f, &pinnacle, lado);
        // as casas com o 1X2 inteiro; a primeira é a das apostas
        let com_preco = dados.iter().filter(|x| x.1.resultado.is_some());
        let vieram: IndexMap<&str, &Precos> = com_preco.map(|(id, p)| (nome_da_casa(id).unwrap_or(id), p)).collect();
        let usada = dados.iter().find(|x| x.1.resultado.is_some()).filter(|_| pinnacle.resultado.is_some());
        let Some((usada, precos)) = usada else {
            self.sem_odds(f);
            return true;
        };
        self.v.soft.usada = Some((*usada).into());
        let rotulo = nome_da_casa(usada).unwrap_or(usada);
        if let Some(theo) = self.v.theo.as_mut().filter(|_| f.do_theo) {
            let (lidos, fonte, erros, agora) = (&mut self.lidos, &mut *self.fonte, &mut *self.erros, self.agora);
            let mut passado = || lidos.dos_times(fonte, &f.liga, agora, erros);
            theo.apostar(self.contas, f, (&pinnacle, precos, rotulo), &mut passado);
        }
        let base = |casa: String| Jogo {
            id: f.id.clone(),
            liga: f.liga.clone(),
            casa: f.casa.clone(),
            fora: f.fora.clone(),
            inicio: f.inicio,
            placar: [0, 0],
            resultado: None,
            gols: None,
            comum: Some(casa),
            da_justa: None,
            do_fechamento: None,
        };
        let Some(j) = jogo_vivo(base(rotulo.into()), &pinnacle, precos) else {
            self.sem_odds(f);
            return true;
        };
        let nomes: Vec<&str> = vieram.keys().copied().collect();
        let (melhores, quem) = melhor_das_casas(&vieram);
        let na_melhor = jogo_vivo(base(nomes.join(" ou ")), &pinnacle, &melhores);
        for c in self.contas.iter_mut() {
            if !c.v.melhor_casa() {
                for ap in c.decidir(&j) {
                    c.abrir(ap);
                }
            } else if let Some(j) = &na_melhor {
                for mut ap in c.decidir(j) {
                    let quando = j.mercados().find(|m| m.0 == ap.mk).map_or(0, |m| m.1.em);
                    if let Some(casa) = quem.em(ap.mk, ap.s, quando) {
                        ap.c = casa.into();
                    }
                    c.abrir(ap);
                }
            }
        }
        if let Some((vale, ap)) = melhor_gratis([&j]) {
            let semana = semana_de(j.inicio).to_string();
            self.v.gratis.entry(semana).or_default().push(Candidata { e: arred(vale, 5), ap });
        }
        true
    }

    fn sem_odds(&mut self, f: &mut JogoSeguido) {
        *self.v.sem_odds.get_or_insert(0) += 1;
        f.st = Andamento::SemOdds;
    }

    /// Meio dia depois de a semana acabar, a melhor candidata dela vira a aposta grátis.
    fn gratis_da_semana(&mut self) {
        let mut semanas: Vec<i64> = self.v.gratis.keys().filter_map(|s| s.parse().ok()).collect();
        semanas.sort_unstable();
        for ini in semanas {
            let fim = ini + 7 * DIA;
            if self.agora < fim + 12 * HORA {
                continue;
            }
            let candidatas = self.v.gratis.shift_remove(&ini.to_string()).unwrap_or_default();
            let Some(c) = self.contas.iter_mut().find(|c| c.gratis() && fim > c.e.curva.inicio) else { continue };
            if let Some(melhor) = primeiro_maior(candidatas, |x| x.e) {
                c.abrir(melhor.ap);
            }
        }
    }

    // ------------------------------------------------------------------------------------------ os placares
    /// O placar dos 90 minutos do jogo `nomes` ("casa × fora"), se já se sabe.
    fn placar(&mut self, id: &str, liga: &str, inicio: i64, nomes: &str) -> Option<Placar> {
        if let Some(p) = self.v.fx.get(id).and_then(|f| f.placar) {
            return Some(p);
        }
        if inicio + FIM_JOGO > self.agora {
            return None;
        }
        let jogos = self.lidos.placares(self.fonte, liga, inicio, self.erros);
        let [casa, fora] = nomes.split(" × ").collect::<Vec<_>>()[..] else { return None };
        let p = jogos.iter().find_map(|x| {
            let na_hora = x.inicio.is_some_and(|t| (t - inicio).abs() <= 6 * HORA);
            let gols = x.casa.gols_90.zip(x.fora.gols_90).filter(|_| x.terminou && na_hora)?;
            let e_ele = mesmo_time(casa, &x.casa.nome) && mesmo_time(fora, &x.fora.nome);
            e_ele.then_some([gols.0 as i64, gols.1 as i64])
        })?;
        if let Some(f) = self.v.fx.get_mut(id) {
            f.placar = Some(p);
        }
        Some(p)
    }

    fn liquidar(&mut self) {
        let abertas =
            self.contas.iter().enumerate().flat_map(|(k, c)| c.e.abertas.iter().map(move |ap| (k, ap.clone())));
        let mut pendentes: Vec<(usize, Aposta)> = abertas.collect();
        pendentes.sort_by_key(|x| x.1.i);
        for (k, ap) in pendentes {
            let placar = self.placar(&ap.j, &ap.l, ap.i, &ap.jogo);
            let c = &mut self.contas[k];
            let t = (ap.i + 2 * HORA).max(c.e.curva.t);
            let Some(pl) = placar else {
                if ap.i < self.agora - ANULAR_DIAS * DIA {
                    c.anular(&ap, t, self.ev);
                    if let Some(theo) = self.v.theo.as_mut().filter(|_| c.v.id == DO_THEO) {
                        theo.anulou(&ap);
                    }
                }
                continue;
            };
            let res = c.liquidar(&ap, pl, t, Some(self.ev));
            let tipo = if res > 0.0 { "ganhou" } else { "perdeu" };
            if c.v.do_theo() {
                if let Some(theo) = self.v.theo.as_mut().filter(|_| c.v.id == DO_THEO) {
                    theo.liquidou(&ap, res, pl);
                }
                let tipo = if devolve(ap.mk, pl) { "devolveu" } else { tipo };
                self.ev.add(t, tipo, ap.texto_do_theo(c.v.nome, res, pl), Some(c.v.id));
            } else if c.gratis() {
                self.ev.add(t, tipo, ap.texto(res, pl), Some(c.v.id));
            } else if c.v.id == PADRAO {
                let n = self.ev_dia.entry(dia_de(ap.i)).or_default();
                if *n < EVENTOS_POR_DIA {
                    *n += 1;
                    self.ev.add(t, tipo, ap.texto(res, pl), Some(c.v.id));
                }
            }
        }
    }

    fn liquidar_ranking(&mut self) {
        let mut ranking = std::mem::take(&mut self.v.concurso);
        ranking.liquidar(self.agora, &mut |id, liga, inicio, jogo| self.placar(id, liga, inicio, jogo));
        self.v.concurso = ranking;
    }

    fn limpar(&mut self) {
        let corte = self.agora - 25 * DIA;
        let abertas: BTreeSet<&str> = self.contas.iter().flat_map(|c| &c.e.abertas).map(|ap| ap.j.as_str()).collect();
        self.v.fx.retain(|k, f| f.inicio >= corte || abertas.contains(k.as_str()));
        let d0 = dia_de(self.agora - 40 * DIA);
        self.v.por_dia.retain(|d, _| *d >= d0);
        if let Some(theo) = &mut self.v.theo {
            theo.limpar(&self.v.fx, self.agora);
        }
    }
}
