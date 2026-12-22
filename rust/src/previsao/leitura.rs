//! Um mercado da Polymarket como a API o descreve, a categoria dele e o casamento com o de outra casa.

use crate::fonte::{lista, numero};
use crate::tempo::{DIA, instante_iso};
use regex::Regex;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// A taxa dos mercados que cobram sem dizer quanto (a mais comum da tabela da Polymarket).
pub const TAXA_PADRAO: f64 = 0.05;
/// O fim dos dois mercados a até tantos dias, e quantas das palavras em comum.
pub const FIM_DIAS: i64 = 3;
pub const EM_COMUM: f64 = 0.70;

pub const ESPORTES: &str = "Esportes";
/// (categoria, palavras), em ordem de prioridade.
#[rustfmt::skip]
const PALAVRAS: [(&str, &[&str]); 6] = [
    ("Esportes", &["sports", "sport", "nba", "nfl", "mlb", "nhl", "soccer", "football", "tennis", "ufc", "f1", "formula 1", "premier league", "champions league", "la liga", "serie a", "bundesliga", "world cup", "match", "vs", "vs.", "game", "golf", "cricket", "boxing", "olympics", "esports", "grand prix", "super bowl", "playoffs", "finals", "beat", "brasileirao", "copa"]),
    ("Cripto", &["crypto", "bitcoin", "btc", "ethereum", "eth", "solana", "sol", "token", "coin", "airdrop", "fdv", "memecoin", "stablecoin", "binance", "xrp", "doge", "nft", "etf"]),
    ("Economia", &["fed", "interest rate", "interest rates", "rates", "inflation", "cpi", "gdp", "recession", "stocks", "s&p", "nasdaq", "dow", "unemployment", "earnings", "tariff", "tariffs", "central bank", "economy", "economics", "oil", "gold", "treasury", "ipo", "market cap"]),
    ("Política", &["politics", "election", "elections", "president", "presidential", "senate", "congress", "governor", "prime minister", "parliament", "vote", "nominee", "primary", "mayor", "government", "minister", "geopolitics", "war", "ceasefire", "nato", "party", "impeach", "supreme court", "referendum", "trump", "putin", "zelensky", "candidate"]),
    ("Cultura", &["culture", "pop culture", "oscar", "oscars", "grammy", "grammys", "movie", "film", "album", "box office", "award", "awards", "tv", "song", "spotify", "youtube", "celebrity", "netflix", "music", "billboard", "emmy", "tweet", "tweets", "best picture"]),
    ("Ciência e tecnologia", &["science", "tech", "technology", "ai", "openai", "gpt", "spacex", "launch", "nasa", "apple", "google", "climate", "temperature", "weather", "hurricane", "earthquake", "pandemic", "vaccine", "rocket", "mars"]),
];
#[rustfmt::skip]
const VAZIAS: [&str; 41] = [
    "a", "after", "an", "and", "any", "are", "as", "at", "be", "before", "by", "do", "does", "end", "for", "from", "get",
    "happen", "has", "have", "hit", "in", "is", "it", "its", "occur", "of", "on", "or", "reach", "than", "that", "the",
    "there", "this", "to", "what", "which", "who", "will", "with",
];
const NEGACOES: [&str; 12] =
    ["below", "fail", "fails", "less", "lose", "loses", "nao", "never", "no", "not", "under", "without"];

/// O primeiro campo que diz alguma coisa (nem nulo, nem vazio, nem zero).
pub fn algum<'a>(m: &'a Value, campos: &[&str]) -> &'a Value {
    let diz = |v: &&Value| match v {
        Value::Null | Value::Bool(false) => false,
        Value::String(s) => !s.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
        _ => true,
    };
    campos.iter().map(|k| &m[k]).find(diz).unwrap_or(&Value::Null)
}

/// Um texto, ou um número por extenso.
pub fn escrito(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

/// O instante (ms) de uma data ISO, de segundos ou de milissegundos.
pub fn instante(v: &Value) -> Option<i64> {
    let de_numero = |x: f64| (if x > 1e11 { x } else { x * 1000.0 }) as i64;
    let Value::String(s) = v else { return v.as_f64().map(de_numero) };
    let s = s.trim();
    if s.starts_with(|c: char| c.is_ascii_digit()) && s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return s.parse().ok().map(de_numero);
    }
    instante_iso(s).or_else(|| instante_iso(s.get(..19)?))
}

/// Os campos que vêm como lista ou como o texto JSON dela ('["Yes","No"]').
fn lista_ou_texto(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(l) => l.clone(),
        Value::String(s) => serde_json::from_str(s).unwrap_or_default(),
        _ => vec![],
    }
}

/// Um mercado de sim ou não. O lado 0 é o "Sim" (ou o primeiro nome) e o 1 é o outro.
#[derive(Clone, Debug)]
pub struct Mercado {
    pub id: String,
    pub pergunta: String,
    pub condicao: String,
    pub nomes: [String; 2],
    pub tokens: [String; 2],
    pub precos: [Option<f64>; 2],
    /// A melhor compra e a melhor venda do lado 0.
    compra: Option<f64>,
    venda: Option<f64>,
    pub vol24: f64,
    pub volume: f64,
    pub liquidez: f64,
    pub fechou: Option<i64>,
    pub inicio: Option<i64>,
    pub fim: Option<i64>,
    pub fim_previsto: Option<i64>,
    /// 1 = o lado 0 venceu; 0 = perdeu; 0,5 = anulado.
    pub resultado: Option<f64>,
    pub categoria: &'static str,
    pub evento: String,
    pub taxa: f64,
    pub aberto: bool,
    pub tem_livro: bool,
}

impl Mercado {
    /// None se não for de dois lados ou faltar o essencial.
    pub fn novo(m: &Value) -> Option<Self> {
        let textos = |campo: &str| -> Option<[String; 2]> {
            lista_ou_texto(&m[campo]).iter().map(escrito).collect::<Vec<_>>().try_into().ok()
        };
        let (mut nomes, mut tokens) = (textos("outcomes")?, textos("clobTokenIds")?);
        let precos: Vec<Option<f64>> = lista_ou_texto(&m["outcomePrices"]).iter().map(numero).collect();
        let mut precos: [Option<f64>; 2] = precos.try_into().unwrap_or_default();
        let e = |k: usize, x: &str| nomes[k].trim().eq_ignore_ascii_case(x);
        if e(0, "no") && e(1, "yes") {
            nomes.reverse();
            tokens.reverse();
            precos.reverse();
        }
        let id = escrito(algum(m, &["id", "conditionId"]));
        if id.is_empty() {
            return None;
        }
        let fim_previsto = instante(algum(m, &["endDate", "end_date_iso", "endDateIso"])).filter(|t| *t != 0);
        let fechou = instante(algum(m, &["closedTime", "closed_time"])).filter(|t| *t != 0);
        let num = |a: &str, b: &str| numero(&m[a]).or_else(|| numero(&m[b])).unwrap_or(0.0);
        let sim = |campo: &str| m[campo] != Value::Bool(false);
        let fechado = m["closed"] == Value::Bool(true);
        Some(Mercado {
            id,
            pergunta: escrito(algum(m, &["question", "title"])),
            condicao: escrito(&m["conditionId"]),
            resultado: if fechado { resultado(precos, &m["umaResolutionStatus"]) } else { None },
            nomes,
            tokens,
            precos,
            compra: numero(&m["bestBid"]),
            venda: numero(&m["bestAsk"]),
            vol24: num("volume24hr", "volume24hrClob"),
            volume: num("volumeNum", "volume"),
            liquidez: num("liquidityNum", "liquidity"),
            fechou,
            inicio: instante(algum(m, &["startDate", "createdAt", "start_date_iso"])),
            fim: [fim_previsto, fechou].into_iter().flatten().min(),
            fim_previsto,
            categoria: categoria(m),
            evento: evento(m),
            taxa: taxa_de(m),
            aberto: !fechado && sim("active") && sim("acceptingOrders"),
            tem_livro: sim("enableOrderBook"),
        })
    }

    /// A melhor oferta de venda de um lado (a do lado 1 é o que falta da melhor compra do lado 0).
    pub fn oferta(&self, lado: usize) -> Option<f64> {
        if lado == 0 { self.venda } else { self.compra.map(|c| 1.0 - c) }
    }

    /// O que uma cota do lado vale agora: o que se recebe vendendo; sem oferta, o preço exibido.
    pub fn marca(&self, lado: usize) -> f64 {
        if let Some(r) = self.resultado {
            return do_lado(r, lado);
        }
        let recebe = if lado == 0 { self.compra } else { self.venda.map(|v| 1.0 - v) };
        recebe.or(self.precos[lado]).unwrap_or(0.0)
    }
}

/// O preço (ou o resultado) de um lado, dado o do lado 0.
pub fn do_lado(p: f64, lado: usize) -> f64 {
    if lado == 0 { p } else { 1.0 - p }
}

fn resultado(precos: [Option<f64>; 2], situacao: &Value) -> Option<f64> {
    if ["proposed", "disputed", "challenged"].contains(&escrito(situacao).to_lowercase().as_str()) {
        return None; // ainda pode mudar
    }
    let [Some(a), Some(b)] = precos else { return None };
    match () {
        _ if a >= 0.99 && b <= 0.01 => Some(1.0),
        _ if b >= 0.99 && a <= 0.01 => Some(0.0),
        _ if (a - 0.5).abs() < 0.01 && (b - 0.5).abs() < 0.01 => Some(0.5),
        _ => None,
    }
}

/// O que identifica o evento: as linhas de um mesmo jogo têm o mesmo.
fn evento(m: &Value) -> String {
    let Value::Array(eventos) = &m["events"] else { return escrito(algum(m, &["eventSlug"])) };
    let dele = eventos.first().map_or(&Value::Null, |e| algum(e, &["id", "slug"]));
    escrito(if dele.is_null() { algum(m, &["eventSlug", "groupItemTitle"]) } else { dele })
}

/// A taxa de quem negocia na hora (0 = não cobra). O `takerBaseFee` é só o teto que a ordem aceita, não o que se paga.
fn taxa_de(m: &Value) -> f64 {
    if m["feesEnabled"] == Value::Bool(false) {
        return 0.0;
    }
    let cobra = numero(&m["takerBaseFee"]).is_some_and(|x| x != 0.0);
    numero(&m["feeSchedule"]["rate"]).unwrap_or(if cobra { TAXA_PADRAO } else { 0.0 })
}

/// O que a Polymarket cobra de quem negocia na hora, em US$.
pub fn taxa(preco: f64, cotas: f64, tx: f64) -> f64 {
    cotas * tx * preco * (1.0 - preco)
}

// ---------------------------------------------------------------------------------------------- os textos
fn sem_acento(s: &str) -> String {
    s.nfd().filter(|c| !is_combining_mark(*c)).map(|c| c.to_ascii_lowercase()).collect()
}

/// O texto sem espaços repetidos, até `n` letras.
pub fn curta(texto: &str, n: usize) -> String {
    let t = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= n {
        return t;
    }
    let comeco: String = t.chars().take(n - 1).collect();
    format!("{}…", comeco.trim_end())
}

/// A categoria que a própria Polymarket diz (o campo, o evento ou as etiquetas), senão a das palavras da pergunta.
fn categoria(m: &Value) -> &'static str {
    let mut ditas: Vec<String> = vec![];
    let mut dizer = |v: &Value| {
        if !v.is_null() {
            ditas.push(escrito(v));
        }
    };
    dizer(algum(m, &["category"]));
    for e in lista(&m["events"]) {
        dizer(algum(e, &["category"]));
        lista(&e["tags"]).iter().for_each(|t| dizer(algum(t, &["label", "slug"])));
    }
    for t in lista(&m["tags"]) {
        dizer(if t.is_string() { t } else { algum(t, &["label", "slug"]) });
    }
    [ditas.join(" | "), escrito(algum(m, &["question", "title"]))]
        .iter()
        .find_map(|t| das_palavras(t))
        .unwrap_or("Outros")
}

fn das_palavras(texto: &str) -> Option<&'static str> {
    let fica = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "&.+".contains(c);
    let limpo = sem_acento(texto).replace(|c| !fica(c), " ");
    let alvo = format!(" {} ", limpo.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" "));
    PALAVRAS.iter().find(|(_, ps)| ps.iter().any(|p| alvo.contains(&format!(" {p} ")))).map(|x| x.0)
}

/// Uma pergunta em palavras, com os números e as negações à parte.
#[derive(Debug)]
pub struct Palavras {
    pub comuns: BTreeSet<String>,
    numeros: BTreeSet<String>,
    negacoes: BTreeSet<String>,
}

impl Palavras {
    pub fn de(pergunta: &str) -> Self {
        // um número solto e a grandeza dele ("$5 million" = "5m"; o "m" de "5 medals" não é grandeza)
        static NUMERO: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(^|[^a-z0-9])\$?([0-9][0-9,]*(?:\.[0-9]+)?)(?:[ \t-\r]*(%|(?:thousand|million|billion|k|m|b)(?-u:\b)))?")
                .unwrap_or_else(|e| unreachable!("{e}"))
        });
        let texto = sem_acento(pergunta);
        let marcado: Cow<str> = NUMERO.replace_all(&texto, |c: &regex::Captures| {
            let grandeza = match c.get(3).map_or("", |g| g.as_str()) {
                "thousand" => "k",
                g => g.get(..1).unwrap_or(""),
            };
            format!("{} #{}{grandeza} ", &c[1], c[2].replace(',', "").replace('.', "_"))
        });
        let fora = |c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '#' || c == '_');
        let mut out = Palavras { comuns: BTreeSet::new(), numeros: BTreeSet::new(), negacoes: BTreeSet::new() };
        for p in marcado.split(fora).filter(|p| !p.is_empty()) {
            if let Some(n) = p.strip_prefix('#') {
                out.numeros.insert(n.into());
                continue;
            }
            if NEGACOES.contains(&p) {
                out.negacoes.insert(p.into());
            }
            if p.len() > 1 && !VAZIAS.contains(&p) {
                out.comuns.insert(p.into());
            }
        }
        out
    }

    /// O quanto duas perguntas são a mesma (0 a 1), se forem o MESMO evento: os mesmos números, as mesmas negações, 70%
    /// das palavras em comum e o fim a até 3 dias (quando as duas dizem). Na dúvida, None.
    pub fn casar(&self, fim: Option<i64>, outra: &Palavras, fim_da_outra: Option<i64>) -> Option<f64> {
        if self.numeros != outra.numeros || self.negacoes != outra.negacoes {
            return None;
        }
        let juntas = self.comuns.intersection(&outra.comuns).count();
        let todas = self.comuns.len() + outra.comuns.len() - juntas;
        let nota = juntas as f64 / todas.max(1) as f64;
        let longe = |(a, b): (i64, i64)| (a - b).abs() > FIM_DIAS * DIA;
        let serve = !self.comuns.is_empty() && !outra.comuns.is_empty() && nota >= EM_COMUM;
        (serve && !fim.zip(fim_da_outra).is_some_and(longe)).then(|| crate::num::arred(nota, 3))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn casar(a: &str, fim_a: i64, b: &str, fim_b: i64) -> Option<f64> {
        Palavras::de(a).casar(Some(fim_a * DIA), &Palavras::de(b), Some(fim_b * DIA))
    }

    #[test]
    fn casa_so_o_mesmo_evento() {
        let q = "Will Bitcoin reach $100k by December?";
        assert!(casar(q, 10, "Bitcoin reach $100k by December?", 11) > Some(0.9));
        assert_eq!(casar(q, 10, "Will Bitcoin reach $120k by December?", 10), None);
        assert_eq!(casar(q, 10, "Will Bitcoin not reach $100k by December?", 10), None);
        assert_eq!(casar(q, 10, "Bitcoin reach $100k by December?", 20), None);
        assert_eq!(casar("Will TESTCOIN12 hit $5k?", 1, "Will TESTCOIN13 hit $5k?", 1), None);
        assert_eq!(casar("Will gas hit $1.25 in March?", 1, "Will gas hit $1.50 in March?", 1), None);
        assert_eq!(Palavras::de("reach $5 million").numeros, Palavras::de("reach $5m").numeros);
        let p = Palavras::de("win 5 medals, 1,000 fans");
        assert_eq!((p.comuns.contains("medals"), p.numeros.len(), p.numeros.contains("1000")), (true, 2, true));
    }

    #[test]
    fn le_os_dois_lados() {
        let base = json!({"id": 9, "question": "Q?", "clobTokenIds": "[\"111\", \"222\"]", "closed": true,
            "endDate": "2026-11-01T00:00:00Z", "closedTime": "2026-10-30 12:00:00+00", "events": [{"id": "77"}],
            "outcomes": "[\"No\", \"Yes\"]", "outcomePrices": "[\"1\", \"0\"]"});
        let m = Mercado::novo(&base).unwrap();
        assert_eq!((m.nomes[0].as_str(), m.tokens[0].as_str(), m.resultado), ("Yes", "222", Some(0.0)));
        assert_eq!((m.marca(1), m.fim, m.evento.as_str()), (1.0, instante(&json!("2026-10-30T12:00Z")), "77"));
        let mut outro = base.clone();
        outro["umaResolutionStatus"] = json!("disputed");
        assert_eq!(Mercado::novo(&outro).unwrap().resultado, None);
        outro["outcomes"] = json!(["A", "B", "C"]);
        assert!(Mercado::novo(&outro).is_none());
        assert_eq!(instante(&json!(1793000000)), Some(1_793_000_000_000));
        assert_eq!(instante(&json!("2026-11-01")), instante(&json!("2026-11-01T00:00:00Z")));
    }

    #[test]
    fn categorias_e_taxas() {
        let da = |q: &str| categoria(&json!({"question": q}));
        assert_eq!(da("Will Flamengo beat Vasco in the match?"), ESPORTES);
        assert_eq!((da("Will Bitcoin reach $150k?"), da("Will it rain?")), ("Cripto", "Outros"));
        assert_eq!(categoria(&json!({"question": "?", "events": [{"tags": [{"label": "Politics"}]}]})), "Política");
        assert_eq!(taxa_de(&json!({"takerBaseFee": 1000, "feeSchedule": {"rate": 0.04}})), 0.04);
        assert_eq!(taxa_de(&json!({"takerBaseFee": 1000, "feesEnabled": false})), 0.0);
        assert_eq!((taxa_de(&json!({"takerBaseFee": 1000})), taxa_de(&json!({}))), (TAXA_PADRAO, 0.0));
        assert_eq!(curta("  a  bc   def ", 6), "a bc…");
    }
}
