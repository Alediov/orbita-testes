//! O observatório dos cartões no intervalo (docs/regras/cartoes.md, onde o método e as fontes estão explicados): com que
//! frequência saem mais cartões, escanteios e gols no 2º tempo, pelos lances de cada jogo na ESPN. Não aposta nada; as
//! contas do intervalo usam as odds que o robô (`crate::intervalo`) guardou.

mod arbitros;
mod intervalo;
mod lances;
mod resumo;

use crate::apostas::Contada;
use crate::espn;
use crate::fonte::{Erro, Relogio, estrutura};
use crate::num::menor;
use crate::tempo::{DIA, dia_de, dia_utc, iso};
use indexmap::IndexMap;
pub use intervalo::Robo;
use lances::{Cartoes, Gols, Narracao, Narrado};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const CHAVE_FDORG: &str = "FOOTBALLDATA_KEY";

/// (chave, nome, código na ESPN) dos campeonatos que o método dele aceita.
const LIGAS: [(&str, &str, &str); 12] = [
    ("bra", "Brasileirão A", "bra.1"),
    ("bra2", "Brasileirão B", "bra.2"),
    ("cdb", "Copa do Brasil", "bra.copa_do_brazil"),
    ("lib", "Libertadores", "conmebol.libertadores"),
    ("sud", "Sul-Americana", "conmebol.sudamericana"),
    ("eng", "Premier League", "eng.1"),
    ("esp", "La Liga", "esp.1"),
    ("ita", "Série A (Itália)", "ita.1"),
    ("ger", "Bundesliga", "ger.1"),
    ("fra", "Ligue 1", "fra.1"),
    ("ucl", "Champions League", "uefa.champions"),
    ("uel", "Europa League", "uefa.europa"),
];

/// Quanto do passado se busca (aos poucos) e por quanto tempo os jogos ficam no estado.
const VOLTA_DIAS: i64 = 30;
const GUARDA_DIAS: i64 = 120;
/// Listas de jogos (um campeonato × um dia) e resumos por rodada.
const LISTAS_MAX: usize = 24;
const RESUMOS_MAX: usize = 40;
/// Segundos do observatório numa rodada, os que ficam para as formas seguintes e os que precisam sobrar para pedir.
const SEGUNDOS: f64 = 150.0;
const DEIXAR: f64 = 400.0;
const TEMPO_MIN: f64 = 40.0;
/// Um campeonato que a ESPN não reconhece: tenta de novo em 7 dias.
const FALHA_PAUSA: i64 = 7 * DIA;
const TENTATIVAS: i64 = 3;

fn da_liga(id: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    LIGAS.iter().find(|l| l.0 == id)
}

fn nome_da_liga(id: &str) -> &str {
    da_liga(id).map_or(id, |l| l.1)
}

fn codigo(id: &str) -> &str {
    da_liga(id).map_or(id, |l| l.2)
}

/// Um jogo terminado. No estado, uma lista: [início, campeonato, casa, fora, cartões no 1º tempo, no 2º, da casa, de
/// fora, árbitro, narração, gols]; as três últimas só existem nos jogos mais novos.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "Vec<Value>", into = "Vec<Value>")]
struct Jogo {
    inicio: i64,
    liga: String,
    casa: String,
    fora: String,
    cartoes: Cartoes,
    arbitro: Option<String>,
    narracao: Option<Narracao>,
    gols: Option<Gols>,
}

impl From<Vec<Value>> for Jogo {
    fn from(mut l: Vec<Value>) -> Self {
        l.resize(11, Value::Null);
        let mut l = l.into_iter();
        let mut um = || l.next().unwrap_or_default();
        fn ler<T: serde::de::DeserializeOwned + Default>(x: Value) -> T {
            serde_json::from_value(x).unwrap_or_default()
        }
        Jogo {
            inicio: ler(um()),
            liga: ler(um()),
            casa: ler(um()),
            fora: ler(um()),
            cartoes: [ler(um()), ler(um()), ler(um()), ler(um())],
            arbitro: ler::<Option<String>>(um()).filter(|a| !a.is_empty()),
            narracao: ler(um()),
            gols: ler(um()),
        }
    }
}

impl From<Jogo> for Vec<Value> {
    fn from(j: Jogo) -> Self {
        let mut out = vec![json!(j.inicio), json!(j.liga), json!(j.casa), json!(j.fora)];
        out.extend(j.cartoes.map(Value::from));
        out.extend([json!(j.arbitro), json!(j.narracao), json!(j.gols)]);
        out
    }
}

impl Jogo {
    fn no_1o(&self) -> i64 {
        self.cartoes[0]
    }

    fn no_2o(&self) -> i64 {
        self.cartoes[1]
    }

    fn total(&self) -> i64 {
        self.cartoes[0] + self.cartoes[1]
    }
}

/// Um jogo que espera o resumo: [início, campeonato, casa, fora, id da casa, id de fora, tentativas].
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pendente(i64, String, String, String, String, String, i64);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    jogos: IndexMap<String, Jogo>,
    pend: IndexMap<String, Pendente>,
    /// campeonato → os dias (AAAAMMDD) já lidos
    dias: IndexMap<String, Vec<String>>,
    /// campeonato → até quando não pedir
    pausa: IndexMap<String, i64>,
    desde: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sem_lances: Option<i64>,
    viu_dia: Option<bool>,
    viu_lance: Option<bool>,
    viu_arbitro: Option<bool>,
    viu_narracao: Option<bool>,
    arb: arbitros::Estado,
    /// campeonato → os escanteios por jogo nas planilhas
    esc_hist: Option<IndexMap<String, Value>>,
    #[serde(rename = "int")]
    intervalo: intervalo::Estado,
}

/// O tempo que o observatório pode usar nesta rodada.
struct Prazo<'a> {
    relogio: &'a mut dyn Relogio,
    comeco: f64,
}

impl Prazo<'_> {
    fn da_tempo(&mut self) -> bool {
        let da_rodada = self.relogio.restante() - DEIXAR;
        menor(da_rodada, SEGUNDOS - (self.relogio.agora() - self.comeco)) >= TEMPO_MIN
    }
}

fn dia_espn(ms: i64) -> String {
    iso(dia_utc(ms)).replace('-', "")
}

/// Anda o observatório: as listas de jogos dos dias que faltam (do mais novo para trás), os resumos dos jogos
/// terminados e os árbitros.
pub fn coletar(
    est: &mut Estado,
    fonte: &mut Contada<'_>,
    (agora, tem_fdorg): (i64, bool),
    relogio: &mut dyn Relogio,
    log: &mut Vec<String>,
    erros: &mut Vec<String>,
) {
    est.desde.get_or_insert(agora);
    let comeco = relogio.agora();
    let mut prazo = Prazo { relogio, comeco };
    let listas = est.ler_listas(fonte, agora, &mut prazo, log, erros);
    let resumos = est.ler_resumos(fonte, agora, &mut prazo, log, erros);
    est.completar_arbitros(fonte, (agora, tem_fdorg), &mut prazo, log, erros);
    est.jogos.retain(|_, j| j.inicio >= agora - GUARDA_DIAS * DIA);
    let corte = dia_espn(agora - (VOLTA_DIAS + 2) * DIA);
    for dias in est.dias.values_mut() {
        dias.retain(|d| *d >= corte);
        dias.sort();
    }
    if listas + resumos > 0 {
        log.push(format!(
            "  cartões: {listas} listas de jogos e {resumos} resumos; {} jogos guardados, {} esperando o resumo",
            est.jogos.len(),
            est.pend.len()
        ));
    }
}

impl Estado {
    /// Os dias que faltam, revezando os campeonatos; hoje fica para amanhã, quando os jogos acabaram.
    fn faltam(&mut self, agora: i64) -> Vec<(&'static str, String)> {
        let mut out = vec![];
        for k in 1..=VOLTA_DIAS {
            let d = dia_espn(agora - k * DIA);
            for (liga, ..) in LIGAS {
                let parada = self.pausa.get(liga).is_some_and(|ate| agora < *ate);
                if !parada && !self.dias.entry(liga.into()).or_default().contains(&d) {
                    out.push((liga, d.clone()));
                }
            }
        }
        out
    }

    fn ler_listas(
        &mut self,
        fonte: &mut Contada<'_>,
        agora: i64,
        prazo: &mut Prazo<'_>,
        log: &mut Vec<String>,
        erros: &mut Vec<String>,
    ) -> usize {
        let ontem = dia_de(agora - DIA).replace('-', "");
        let mut feitas = 0;
        for (liga, d) in self.faltam(agora) {
            if feitas >= LISTAS_MAX || !prazo.da_tempo() {
                break;
            }
            feitas += 1;
            let (nome, cod) = (nome_da_liga(liga), codigo(liga));
            let r = match fonte.json(&espn::endereco(cod, &d), "espn") {
                Ok(r) => r,
                Err(e) if e.codigo() == Some(404) => {
                    self.pausa.insert(liga.into(), agora + FALHA_PAUSA);
                    log.push(format!("  cartões: a ESPN não reconhece {cod} ({nome}); tenta de novo em 7 dias"));
                    continue;
                }
                Err(e) => {
                    erros.push(format!("cartões: lista de jogos ({nome} {d}): {e}"));
                    continue;
                }
            };
            let mut jogos = espn::jogos(&r);
            jogos.retain(|j| !j.id.is_empty());
            if !jogos.is_empty() && self.viu_dia.is_none() {
                log.push(format!("  cartões: formato da lista de jogos: {}", estrutura(&r["events"][0], 4)));
                self.viu_dia = Some(true);
            }
            let todos_acabaram = jogos.iter().all(|j| j.terminou);
            for j in jogos.into_iter().filter(|j| j.terminou) {
                let Some(ms) = j.inicio.filter(|ms| *ms >= agora - GUARDA_DIAS * DIA) else { continue };
                if !self.jogos.contains_key(&j.id) && !self.pend.contains_key(&j.id) {
                    let p = Pendente(ms, liga.into(), j.casa.nome, j.fora.nome, j.casa.id, j.fora.id, 0);
                    self.pend.insert(j.id, p);
                }
            }
            // um dia só fica lido quando acabou, com todos os jogos terminados
            if todos_acabaram && d <= ontem {
                self.dias.entry(liga.into()).or_default().push(d);
            }
        }
        feitas
    }

    /// Os resumos dos jogos que esperam, do mais antigo ao mais novo.
    fn ler_resumos(
        &mut self,
        fonte: &mut Contada<'_>,
        agora: i64,
        prazo: &mut Prazo<'_>,
        log: &mut Vec<String>,
        erros: &mut Vec<String>,
    ) -> usize {
        let mut fila: Vec<(i64, String)> = self.pend.iter().map(|(id, p)| (p.0, id.clone())).collect();
        fila.sort_by_key(|x| x.0);
        let mut feitos = 0;
        for (_, id) in fila {
            if feitos >= RESUMOS_MAX || !prazo.da_tempo() {
                break;
            }
            feitos += 1;
            let Pendente(inicio, liga, casa, fora, id_casa, id_fora, tent) = self.pend[&id].clone();
            let cod = codigo(&liga);
            let url = format!("https://site.api.espn.com/apis/site/v2/sports/soccer/{cod}/summary?event={id}");
            let r = match fonte.json(&url, "espn") {
                Ok(r) => r,
                Err(e) => {
                    self.nao_veio(&id, tent + 1, &e, erros);
                    continue;
                }
            };
            self.mostrar_formatos(&r, log);
            self.pend.shift_remove(&id);
            let ids = (id_casa.as_str(), id_fora.as_str());
            let Some(cartoes) = lances::contar(&r, ids) else {
                *self.sem_lances.get_or_insert(0) += 1;
                continue;
            };
            self.mostrar_narracao(&r, log);
            let arbitro = lances::arbitro(&r).or_else(|| self.arb.na_api_core(fonte, (&liga, &id), agora, log));
            let narracao = lances::narracao(&r, ids, (&casa, &fora));
            let gols = lances::gols(&r, ids);
            self.jogos.insert(id, Jogo { inicio, liga, casa, fora, cartoes, arbitro, narracao, gols });
        }
        feitos
    }

    fn nao_veio(&mut self, id: &str, tentativas: i64, e: &Erro, erros: &mut Vec<String>) {
        if tentativas >= TENTATIVAS {
            self.pend.shift_remove(id);
            *self.sem_lances.get_or_insert(0) += 1;
        } else if let Some(p) = self.pend.get_mut(id) {
            p.6 = tentativas;
        }
        if e.codigo() != Some(404) {
            erros.push(format!("cartões: resumo do jogo {id}: {e}"));
        }
    }

    /// Na 1ª vez, os formatos que o papel recebe vão para o log.
    fn mostrar_formatos(&mut self, r: &Value, log: &mut Vec<String>) {
        use crate::apostas::leitura::cheio;
        let evs = lances::lances(r).filter(|l| !l.is_empty());
        if let Some(evs) = evs.filter(|_| self.viu_lance.is_none()) {
            let um = evs.iter().find(|x| x.is_object() && lances::eh_cartao(x)).unwrap_or(&evs[0]);
            log.push(format!("  cartões: formato de um lance: {}", estrutura(um, 3)));
            self.viu_lance = Some(true);
        }
        let (info, oficiais) = (&r["gameInfo"], &r["officials"]);
        if self.viu_arbitro.is_none() && (cheio(info) || cheio(oficiais)) {
            let formato = if cheio(info) { estrutura(info, 4) } else { estrutura(&json!({"officials": oficiais}), 4) };
            log.push(format!("  cartões: formato do gameInfo: {formato}"));
            self.viu_arbitro = Some(true);
        }
    }

    fn mostrar_narracao(&mut self, r: &Value, log: &mut Vec<String>) {
        use crate::apostas::leitura::cheio;
        if self.viu_narracao.is_some() || !(cheio(&r["commentary"]) || cheio(&r["boxscore"])) {
            return;
        }
        let itens = crate::fonte::lista(&r["commentary"]);
        let um = itens.iter().find(|x| lances::narrado(x) == Some(Narrado::Escanteio)).or(itens.first());
        let narracao = um.filter(|x| cheio(x)).map_or("sem".into(), |x| estrutura(x, 4));
        let time = r["boxscore"]["teams"].get(0).cloned().unwrap_or_else(|| json!({}));
        let times = estrutura(&time, 3);
        log.push(format!("  cartões: formato da narração: {narracao}; das estatísticas: {times}"));
        self.viu_narracao = Some(true);
    }
}
