//! O mesmo evento em duas casas: a Kalshi e a Manifold só como referência de preço.

use super::fontes::{Rodada, itens, na_url};
use super::leitura::{Mercado, Palavras, algum, escrito, instante};
use crate::fonte::{Casa, numero};
use serde_json::Value;
use std::cmp::Reverse;

const KALSHI_PAGINAS: usize = 3;
/// A referência só vale com a compra e a venda a até 10 pontos.
const VAO_MAX: f64 = 0.10;
pub const APOSTADORES_MIN: f64 = 20.0;
/// Perguntas da Polymarket procuradas na Manifold por rodada.
const BUSCAS: usize = 25;
const FALHAS_MAX: usize = 3;

/// Um mercado da outra casa.
pub struct Outro {
    id: String,
    pub pergunta: String,
    /// o preço do "Sim"
    pub p: f64,
    fim: Option<i64>,
}

/// Um mercado da Polymarket com o par dele na outra casa e a nota do casamento.
pub struct Par<'a> {
    pub mercado: &'a Mercado,
    pub outro: &'a Outro,
    pub nota: f64,
}

/// None se a Kalshi não respondeu.
pub fn da_kalshi(r: &mut Rodada) -> Option<Vec<Outro>> {
    let (mut out, mut cursor) = (vec![], String::new());
    for _ in 0..KALSHI_PAGINAS {
        if !r.da_tempo(100.0) {
            break;
        }
        let pagina = if cursor.is_empty() { cursor } else { format!("&cursor={}", na_url(&cursor)) };
        let q = format!("/markets?status=open&limit=1000&mve_filter=exclude{pagina}");
        let resposta = r.pedir(Casa::Kalshi, &q, "kalshi /markets", true)?;
        out.extend(itens(&resposta, &["markets"]).iter().filter_map(um_da_kalshi));
        cursor = escrito(&resposta["cursor"]);
        if cursor.is_empty() {
            break;
        }
    }
    Some(out)
}

fn um_da_kalshi(m: &Value) -> Option<Outro> {
    let preco = |dolares: &str, centavos: &str| {
        numero(&m[dolares]).or_else(|| Some(numero(&m[centavos])? / 100.0)).filter(|p| *p != 0.0)
    };
    let (compra, venda) = (preco("yes_bid_dollars", "yes_bid")?, preco("yes_ask_dollars", "yes_ask")?);
    if venda - compra > VAO_MAX || !(0.0 < compra && compra < venda && venda < 1.0) {
        return None;
    }
    let (titulo, sub) = (escrito(&m["title"]), escrito(algum(m, &["yes_sub_title", "subtitle"])));
    let repetido = titulo.to_lowercase().contains(&sub.to_lowercase());
    Some(Outro {
        id: escrito(&m["ticker"]),
        pergunta: if repetido { titulo } else { format!("{titulo} {sub}") },
        p: (compra + venda) / 2.0,
        fim: instante(algum(m, &["close_time", "expiration_time"])),
    })
}

/// Procura cada pergunta na Manifold. None se ela só falhou.
pub fn da_manifold<'p>(r: &mut Rodada, perguntas: impl Iterator<Item = &'p str>) -> Option<Vec<Outro>> {
    let (mut out, mut falhas) = (vec![], 0);
    for pergunta in perguntas.take(BUSCAS) {
        if !r.da_tempo(90.0) || falhas >= FALHAS_MAX {
            break;
        }
        // a busca casa TODAS as palavras: as 3 mais compridas e, sem nada, 2
        let mut palavras: Vec<String> = Palavras::de(pergunta).comuns.into_iter().collect();
        palavras.sort_by_key(|p| Reverse(p.len()));
        for n in [3, 2] {
            let termo = palavras[..n.min(palavras.len())].join(" ");
            if termo.is_empty() {
                break;
            }
            let q =
                format!("/search-markets?term={}&filter=open&contractType=BINARY&sort=score&limit=10", na_url(&termo));
            let Some(resposta) = r.pedir(Casa::Manifold, &q, "manifold /search-markets", true) else {
                falhas += 1;
                break;
            };
            let achados = itens(&resposta, &["markets", "data"]);
            out.extend(achados.iter().filter_map(um_da_manifold));
            if !achados.is_empty() || !r.da_tempo(90.0) {
                break;
            }
        }
    }
    (!out.is_empty() || falhas < FALHAS_MAX).then_some(out)
}

fn um_da_manifold(m: &Value) -> Option<Outro> {
    let tipo = escrito(algum(m, &["outcomeType"]));
    let serve = m["isResolved"] != Value::Bool(true)
        && (tipo.is_empty() || tipo == "BINARY")
        && numero(&m["uniqueBettorCount"]).unwrap_or(0.0) >= APOSTADORES_MIN;
    Some(Outro {
        id: escrito(&m["id"]),
        pergunta: escrito(&m["question"]),
        p: numero(&m["probability"]).filter(|p| serve && *p > 0.0 && *p < 1.0)?,
        fim: instante(&m["closeTime"]),
    })
}

/// Cada mercado com o melhor par da outra casa: só os casamentos seguros, e cada um de lá serve uma vez.
pub fn pares<'a>(mercados: &[&'a Mercado], outros: &'a [Outro]) -> Vec<Par<'a>> {
    let mut livres: Vec<(&Outro, Palavras)> = outros.iter().map(|o| (o, Palavras::de(&o.pergunta))).collect();
    let mut out = vec![];
    for m in mercados {
        let (dele, fim) = (Palavras::de(&m.pergunta), m.fim_previsto.or(m.fim));
        let notas = livres.iter().enumerate().filter_map(|(k, (o, p))| Some((k, dele.casar(fim, p, o.fim)?)));
        if let Some((k, nota)) = crate::num::primeiro_maior(notas, |x| x.1) {
            let outro = livres[k].0;
            livres.retain(|(o, _)| o.id != outro.id);
            out.push(Par { mercado: m, outro, nota });
        }
    }
    out
}
