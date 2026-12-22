//! O resumo de um jogo na ESPN: os cartões, os gols, os escanteios, as faltas, os chutes e o árbitro.

use crate::apostas::leitura::{cheio, cheio_de, em_texto, num};
use crate::apostas::nomes::sem_acento;
use crate::fonte::lista;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

/// "Gol no fim": depois dos 75'.
pub const TARDE: i64 = 75;
/// Os chutes que contam como pressão antes do fim.
pub const JANELA_PRESSAO: (i64, i64) = (60, 75);

pub fn rx(s: &str) -> Regex {
    Regex::new(s).unwrap_or_else(|e| unreachable!("{e}"))
}

static CARTAO: LazyLock<Regex> = LazyLock::new(|| rx(r"card|cart[aã]o|amarel|vermelh|\byellow\b|\bred\b"));
static MINUTO: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*(\d+)\s*'?\s*(?:\+\s*(\d+))?"));
static GOL: LazyLock<Regex> = LazyLock::new(|| rx("goal|penalty - scored"));
static NAO_GOL: LazyLock<Regex> = LazyLock::new(|| rx("missed|saved|disallowed|no goal"));
static ARBITRO: LazyLock<Regex> = LazyLock::new(|| rx("(?i)referee|[áa]rbitro|arbitre|schiedsrichter"));
static NAO_ARBITRO: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)assist|var\b|video|fourth|quarto|reserve|linesman"));
static ESCANTEIO: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^\s*corner\b|escanteio|corner kick"));
static FALTA: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^\s*foul by\b|^\s*falta\b|^foul$"));
static CHUTE: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)^\s*(attempt (missed|saved|blocked)|goal!)|^shot (on|off) target|^(blocked )?shot$"));

/// [no 1º tempo, no 2º, da casa, de fora]
pub type Cartoes = [i64; 4];
/// [escanteios no 1º tempo, no 2º, da casa, de fora, total, faltas no 1º, no 2º, chutes no 1º, no 2º]
pub type Narracao = [Option<i64>; 9];
/// [gols no 1º tempo, no 2º, depois dos 75', empatado aos 75' (1/0), chutes entre 60' e 75', chutes no 1º]
pub type Gols = [Option<i64>; 6];

/// Os textos de alguns campos, com um espaço entre eles.
fn textos(x: &Value, campos: &[&str]) -> String {
    let de = |k: &&str| if cheio(&x[*k]) { em_texto(&x[*k]) } else { String::new() };
    campos.iter().map(de).collect::<Vec<_>>().join(" ")
}

fn tipo(ev: &Value) -> String {
    let t = &ev["type"];
    let s = if t.is_object() { textos(t, &["text", "type", "name"]) } else { em_texto(t) };
    s.to_lowercase()
}

pub fn eh_cartao(ev: &Value) -> bool {
    let t = tipo(ev);
    cheio_de(ev, &["yellowCard", "redCard"]).is_some() || (CARTAO.is_match(&t) && !t.contains("substitution"))
}

fn eh_gol(ev: &Value) -> bool {
    let t = tipo(ev);
    ev["scoringPlay"].as_bool().unwrap_or_else(|| GOL.is_match(&t) && !NAO_GOL.is_match(&t))
}

/// Os minutos escritos no relógio: (45, 2) em "45'+2'".
fn no_relogio(relogio: &Value) -> Option<(i64, i64)> {
    let s = em_texto(&relogio["displayValue"]);
    let m = MINUTO.captures(&s)?;
    Some((m[1].parse().ok()?, m.get(2).map_or(0, |x| x.as_str().parse().unwrap_or(0))))
}

/// O tempo do lance (1 ou 2); None na prorrogação, nos pênaltis ou sem minuto.
fn tempo(periodo: &Value, relogio: &Value) -> Option<usize> {
    let pelo_minuto = |m: f64, fim: f64| if m <= 45.0 { Some(1) } else { (m <= fim).then_some(2) };
    let n = if periodo.is_object() { &periodo["number"] } else { periodo };
    if let Some(n) = n.as_f64() {
        return [1, 2].into_iter().find(|t| *t as f64 == n.trunc());
    }
    match no_relogio(relogio) {
        Some((m, _)) => pelo_minuto(m as f64, 90.0),
        None => pelo_minuto(relogio["value"].as_f64()? / 60.0, 95.0),
    }
}

/// O minuto do lance (90'+3' = 93).
fn minuto(relogio: &Value) -> Option<i64> {
    let pelo_valor = || relogio["value"].as_f64().map(|v| (v / 60.0).floor() as i64);
    no_relogio(relogio).map(|(m, mais)| m + mais).or_else(pelo_valor)
}

/// Os lances de um resumo.
pub fn lances(r: &Value) -> Option<&Vec<Value>> {
    r["keyEvents"].as_array().or_else(|| r["header"]["competitions"][0]["details"].as_array())
}

fn do_time(ev: &Value) -> String {
    if cheio(&ev["team"]["id"]) { em_texto(&ev["team"]["id"]) } else { String::new() }
}

/// Os cartões de cada tempo e de cada time (id da casa, id de fora). None sem a lista de lances.
pub fn contar(r: &Value, ids: (&str, &str)) -> Option<Cartoes> {
    let mut n = Cartoes::default();
    for ev in lances(r)?.iter().filter(|ev| ev.is_object() && eh_cartao(ev)) {
        let Some(t) = tempo(&ev["period"], &ev["clock"]) else { continue };
        n[t - 1] += 1;
        let time = do_time(ev);
        if time.is_empty() {
            continue;
        }
        if time == ids.0 {
            n[2] += 1;
        } else if time == ids.1 {
            n[3] += 1;
        }
    }
    Some(n)
}

// ---------------------------------------------------------------------------------------------- a narração
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Narrado {
    Escanteio,
    Falta,
    Chute,
}

/// O que um item da narração conta, pelo tipo do lance ou pelo começo do texto.
pub fn narrado(it: &Value) -> Option<Narrado> {
    let t = if it["play"].is_object() { tipo(&it["play"]) } else { String::new() };
    let texto = em_texto(&it["text"]);
    let de = [(Narrado::Escanteio, &ESCANTEIO), (Narrado::Falta, &FALTA), (Narrado::Chute, &CHUTE)];
    de.into_iter().find(|(_, rx)| rx.is_match(t.trim()) || rx.is_match(&texto)).map(|x| x.0)
}

/// O período de um item da narração.
fn periodo(it: &Value) -> &Value {
    cheio_de(it, &["period"]).unwrap_or(&it["play"]["period"])
}

fn itens(r: &Value) -> Option<&Vec<Value>> {
    r["commentary"].as_array().filter(|l| !l.is_empty())
}

/// As palavras do nome de um time que servem para achá-lo num texto.
fn palavras(nome: &str) -> Vec<String> {
    let s = sem_acento(nome);
    let uteis = |t: &&str| t.len() >= 3 && !["fc", "club", "clube", "esporte"].contains(t);
    s.split(|c: char| !c.is_ascii_alphanumeric()).filter(uteis).map(Into::into).collect()
}

fn cita(texto: &str, palavras: &[String]) -> bool {
    let s = sem_acento(texto);
    !palavras.is_empty() && palavras.iter().take(2).all(|p| s.contains(p.as_str()))
}

/// Os escanteios da casa e de fora nas estatísticas do resumo.
fn nas_estatisticas(r: &Value, ids: (&str, &str)) -> Option<(i64, i64)> {
    let mut por_time: HashMap<String, i64> = HashMap::new();
    for t in lista(&r["boxscore"]["teams"]) {
        for st in lista(&t["statistics"]) {
            if st["name"] == "wonCorners" || em_texto(&st["label"]).to_lowercase() == "corner kicks" {
                let n = cheio_de(st, &["displayValue"]).or(Some(&st["value"])).and_then(num);
                por_time.extend(n.map(|n| (do_time(t), n as i64)));
            }
        }
    }
    Some((*por_time.get(ids.0)?, *por_time.get(ids.1)?))
}

/// Os escanteios, as faltas e os chutes de cada tempo. None sem a narração e sem as estatísticas.
pub fn narracao(r: &Value, ids: (&str, &str), nomes: (&str, &str)) -> Option<Narracao> {
    let da_estatistica = nas_estatisticas(r, ids);
    let mut out = Narracao::default();
    if let Some(itens) = itens(r) {
        let (mut esc, mut faltas, mut chutes, mut lado) = ([0; 2], [0; 2], [0; 2], [0; 2]);
        let (casa, fora) = (palavras(nomes.0), palavras(nomes.1));
        for it in itens {
            let Some(o_que) = narrado(it) else { continue };
            let play = &it["play"];
            let relogio =
                cheio_de(it, &["time", "clock"]).or_else(|| cheio_de(play, &["clock"])).unwrap_or(&Value::Null);
            let Some(t) = tempo(periodo(it), relogio) else { continue };
            match o_que {
                Narrado::Falta => faltas[t - 1] += 1,
                Narrado::Chute => chutes[t - 1] += 1,
                Narrado::Escanteio => {
                    esc[t - 1] += 1;
                    let time = cheio_de(play, &["team"]).unwrap_or(&it["team"]);
                    let id = if cheio(&time["id"]) { em_texto(&time["id"]) } else { String::new() };
                    let quem = em_texto(cheio_de(time, &["displayName"]).unwrap_or(&it["text"]));
                    let (cita_casa, cita_fora) = (cita(&quem, &casa), cita(&quem, &fora));
                    if !id.is_empty() && id == ids.0 {
                        lado[0] += 1;
                    } else if !id.is_empty() && id == ids.1 {
                        lado[1] += 1;
                    } else if cita_casa != cita_fora {
                        lado[usize::from(cita_fora)] += 1;
                    }
                }
            }
        }
        // uma narração sem nada disso: a liga não tem narração de verdade
        if esc[0] + esc[1] + faltas[0] + faltas[1] > 0 {
            let total = esc[0] + esc[1];
            let lados = if lado[0] + lado[1] == total { lado.map(Some) } else { [None; 2] };
            let [e1, e2, f1, f2, c1, c2] = [esc[0], esc[1], faltas[0], faltas[1], chutes[0], chutes[1]].map(Some);
            out = [e1, e2, lados[0], lados[1], Some(total), f1, f2, c1, c2];
        }
    } else if da_estatistica.is_none() {
        return None;
    }
    if let Some((casa, fora)) = da_estatistica {
        (out[2], out[3], out[4]) = (Some(casa), Some(fora), Some(casa + fora));
        if out[0].zip(out[1]).is_some_and(|(a, b)| a + b != casa + fora) {
            // a narração perdeu algum: os tempos ficam de fora e o total vale
            (out[0], out[1]) = (None, None);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------------- os gols
fn placar_final(r: &Value, ids: (&str, &str)) -> Option<[i64; 2]> {
    let lados = lista(&r["header"]["competitions"][0]["competitors"]);
    let gols = |id: &str| {
        let do_lado = |c: &&Value| {
            let dele = cheio_de(&c["team"], &["id"]).or_else(|| cheio_de(c, &["id"])).map(em_texto);
            dele.unwrap_or_default() == id
        };
        lados.iter().rfind(do_lado).and_then(|c| num(&c["score"])).map(|g| g as i64)
    };
    Some([gols(ids.0)?, gols(ids.1)?])
}

/// Os gols de cada tempo e a pressão dos chutes. None se os gols dos lances não batem com o placar final.
pub fn gols(r: &Value, ids: (&str, &str)) -> Option<Gols> {
    let (evs, fim) = (lances(r)?, placar_final(r, ids)?);
    let (mut por_tempo, mut lado, mut ate_75, mut tarde) = ([0; 2], [0; 2], [0; 2], 0);
    for ev in evs.iter().filter(|ev| ev.is_object() && eh_gol(ev)) {
        let quando = tempo(&ev["period"], &ev["clock"]);
        let relogio = cheio_de(ev, &["clock", "time"]).unwrap_or(&Value::Null);
        let (Some(t), Some(m)) = (quando, minuto(relogio)) else { continue }; // prorrogação
        por_tempo[t - 1] += 1;
        let time = do_time(ev);
        if let Some(k) = [ids.0, ids.1].iter().position(|x| *x == time) {
            lado[k] += 1;
            ate_75[k] += i64::from(m <= TARDE);
        }
        tarde += i64::from(t == 2 && m > TARDE);
    }
    if lado != fim || por_tempo[0] + por_tempo[1] != fim[0] + fim[1] {
        return None;
    }
    let chutes = itens(r).map(|itens| {
        let (mut na_janela, mut no_1o) = (0, 0);
        for it in itens.iter().filter(|it| narrado(it) == Some(Narrado::Chute)) {
            let relogio = cheio_de(it, &["time"]).or_else(|| cheio_de(&it["play"], &["clock"])).unwrap_or(&Value::Null);
            let t = tempo(periodo(it), relogio);
            no_1o += i64::from(t == Some(1));
            let pressao = minuto(relogio).is_some_and(|m| m > JANELA_PRESSAO.0 && m <= JANELA_PRESSAO.1);
            na_janela += i64::from(t == Some(2) && pressao);
        }
        (na_janela, no_1o)
    });
    let empatado = i64::from(ate_75[0] == ate_75[1]);
    let [g1, g2] = por_tempo.map(Some);
    Some([g1, g2, Some(tarde), Some(empatado), chutes.map(|c| c.0), chutes.map(|c| c.1)])
}

// ---------------------------------------------------------------------------------------------- o árbitro
fn cargo(o: &Value) -> String {
    let de = |x: &Value| {
        if x.is_object() { textos(x, &["name", "displayName", "abbreviation", "text", "type"]) } else { em_texto(x) }
    };
    format!("{} {}", de(&o["position"]), de(&o["type"]))
}

/// O árbitro principal de uma lista de oficiais.
pub fn principal(oficiais: &[Value]) -> Option<String> {
    let com_nome = oficiais.iter().filter_map(|o| {
        let nome = em_texto(cheio_de(o, &["displayName", "fullName", "name"])?);
        Some((nome, cargo(o), o["order"] == 1 || o["order"] == "1"))
    });
    let nomes: Vec<_> = com_nome.collect();
    let escrito = nomes.iter().find(|x| ARBITRO.is_match(&x.1) && !NAO_ARBITRO.is_match(&x.1));
    // sem o cargo escrito: o 1º da lista (a ESPN põe o principal primeiro), se nada diz que é assistente
    let primeiro = || nomes.iter().find(|x| x.2).or(nomes.first()).filter(|x| !NAO_ARBITRO.is_match(&x.1));
    escrito.or_else(primeiro).map(|x| x.0.clone())
}

/// O árbitro do resumo do jogo, se a ESPN o trouxer.
pub fn arbitro(r: &Value) -> Option<String> {
    let oficiais = cheio_de(&r["gameInfo"], &["officials"]).unwrap_or(&r["officials"]);
    principal(lista(oficiais))
}

/// "Anthony Taylor", "A Taylor" e "A. Taylor, England" → "a taylor" (a inicial e o último sobrenome).
pub fn chave_arbitro(nome: &str) -> Option<String> {
    let s = sem_acento(nome.split(',').next()?);
    let sobra = ["", "jr", "junior", "filho", "neto", "de", "da", "do", "dos"];
    let nomes: Vec<&str> = s.split(|c: char| !c.is_ascii_lowercase()).filter(|t| !sobra.contains(t)).collect();
    match nomes[..] {
        [] => None,
        [um] => Some(um.into()),
        [primeiro, .., ultimo] => Some(format!("{} {ultimo}", &primeiro[..1])),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    const IDS: (&str, &str) = ("1", "2");

    fn lance(tipo: &str, relogio: &str, time: &str) -> Value {
        json!({"type": {"text": tipo}, "clock": {"displayValue": relogio}, "team": {"id": time}})
    }

    #[test]
    fn conta_os_cartoes() {
        let evs = [
            lance("Yellow Card", "45'+2'", "1"),
            lance("Red Card", "60'", "2"),
            lance("Penalty - Scored", "70'", "2"),
            lance("Yellow Card", "105'", "2"),
        ];
        let r = json!({"keyEvents": evs});
        assert_eq!(contar(&r, IDS), Some([1, 1, 1, 1]));
        assert_eq!(contar(&json!({}), IDS), None);
    }

    #[test]
    fn os_gols_batem_com_o_placar() {
        let placar = |a: i64, b: i64| {
            let lado = |id: &str, g: i64| json!({"team": {"id": id}, "score": g.to_string()});
            json!({"competitions": [{"competitors": [lado("1", a), lado("2", b)]}]})
        };
        let evs =
            [lance("Goal", "10'", "1"), lance("Penalty - Scored", "80'", "2"), lance("Goal disallowed", "85'", "2")];
        let chute = |m: &str| json!({"text": "Attempt missed. X", "time": {"displayValue": m}});
        let mut r =
            json!({"keyEvents": evs, "header": placar(1, 1), "commentary": [chute("30'"), chute("70'"), chute("80'")]});
        assert_eq!(gols(&r, IDS), Some([1, 1, 1, 0, 1, 1].map(Some)));
        r["header"] = placar(2, 1);
        assert_eq!(gols(&r, IDS), None);
    }

    #[test]
    fn le_a_narracao() {
        let it = |t: &str, m: &str| json!({"text": t, "time": {"displayValue": m}});
        let mut r = json!({"commentary": [it("Corner, Bahia. Conceded by X.", "10'"), it("Corner, Vasco da Gama.", "50'"),
            it("Foul by Y (Bahia).", "20'")]});
        let nomes = ("Bahia", "Vasco da Gama");
        assert_eq!(narracao(&r, IDS, nomes), Some([1, 1, 1, 1, 2, 1, 0, 0, 0].map(Some)));
        let time =
            |id: &str, n: &str| json!({"team": {"id": id}, "statistics": [{"name": "wonCorners", "displayValue": n}]});
        r["boxscore"] = json!({"teams": [time("1", "3"), time("2", "1")]});
        let com_o_total = narracao(&r, IDS, nomes).unwrap();
        assert_eq!(com_o_total[..5], [None, None, Some(3), Some(1), Some(4)]);
        assert_eq!(narracao(&json!({}), IDS, nomes), None);
    }

    #[test]
    fn os_arbitros() {
        let o = json!([{"displayName": "Ana", "position": {"name": "Assistant Referee"}},
            {"displayName": "Bia", "position": {"name": "Referee"}}]);
        assert_eq!(principal(lista(&o)), Some("Bia".into()));
        assert_eq!(principal(&lista(&o)[..1]), None);
        for (nome, chave) in [
            ("Anthony Taylor", Some("a taylor")),
            ("A. Taylor, England", Some("a taylor")),
            ("Paulo Zanovelli da Silva", Some("p silva")),
            ("José Jr", Some("jose")),
            ("", None),
        ] {
            assert_eq!(chave_arbitro(nome).as_deref(), chave, "{nome}");
        }
    }
}
