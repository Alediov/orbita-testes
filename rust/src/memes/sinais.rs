//! Os lançamentos ouvidos e os sinais da hora de cada um: o RugCheck, os metadados e o que a rede Solana mostra.

use super::carteiras::Criador;
use super::curva::{OFERTA, TAXA_CURVA, preco_depois};
use super::fontes::{Freio, Rodada, freios_da_solana, motivo};
use super::regras::MIN;
use super::visto::{Sinais, Vendeu};
use super::{AMOSTRA, Amostra, RESERVA_ANALISE};
use crate::fonte::{lista, numero, texto};
use crate::num::{arred, arred_int, decrescente, maior, soma};
use crate::sorte::Sorte;
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Mensagens de todas as plataformas numa rodada.
const MENSAGENS_MAX: usize = 3000;
/// Os gateways do IPFS, na ordem em que são tentados: o conteúdo de um CID é o mesmo em qualquer um.
const GATEWAYS: [&str; 2] = ["https://gateway.pinata.cloud/ipfs/", "https://ipfs.io/ipfs/"];
/// Falhas seguidas de um gateway.
const FALHAS_META: usize = 4;
/// A carteira de um criador com menos transações que isso é nova.
pub const NOVA: usize = 10;
/// Páginas de assinaturas da curva até achar a criação.
const PAGINAS: usize = 3;
const ASSINATURAS: usize = 1000;
/// Segundos: quem compra até aí chegou cedo.
const CEDO: f64 = 60.0;
/// Compras do 1º minuto abertas por token.
const TRANSACOES: usize = 4;
/// Com menos que esta parte do que comprou, o criador vendeu tudo.
const SOBRA_DO_CRIADOR: f64 = 0.01;

/// Um lançamento à espera da análise de 24 h.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Token {
    pub mint: String,
    /// o endereço da curva
    pub curva: Option<String>,
    pub t: i64,
    pub p0: f64,
    /// quanto da oferta o criador comprou
    pub cr: f64,
    pub criador: Option<String>,
    /// Os metadados: só durante a rodada, o link nunca é guardado.
    #[serde(skip)]
    pub uri: Option<String>,
    #[serde(rename = "tGrad", skip_serializing_if = "Option::is_none")]
    pub graduacao: Option<i64>,
    pub rc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sg: Option<Sinais>,
    /// as carteiras que compraram no 1º minuto, e as que compraram no bloco da criação
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cedo: Vec<String>,
    #[serde(rename = "bdW", skip_serializing_if = "Vec::is_empty")]
    pub bundle: Vec<String>,
    /// o preço depois do bundle
    #[serde(rename = "pB", skip_serializing_if = "Option::is_none")]
    pub depois_do_bundle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cs: Option<Vendeu>,
    /// os minutos de vida na checagem
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chk: Option<f64>,
}

/// O PumpPortal manda também os lançamentos de outras plataformas, com outra curva.
fn do_pumpfun(m: &Value) -> bool {
    match &m["pool"] {
        Value::Null => m["mint"].as_str().is_some_and(|x| x.ends_with("pump")),
        pool => pool.as_str().is_some_and(|p| p.eq_ignore_ascii_case("pump")),
    }
}

impl Token {
    /// Uma mensagem de criação.
    fn ler(m: &Value, agora: i64) -> Option<Self> {
        let mint = texto(&m["mint"])?;
        if !(m["txType"].is_null() || m["txType"] == "create") || !do_pumpfun(m) {
            return None;
        }
        let positivo = |k: &str| numero(&m[k]).filter(|x| *x != 0.0);
        let (sol, tokens) = (positivo("vSolInBondingCurve")?, positivo("vTokensInBondingCurve")?);
        let t = positivo("timestamp").or_else(|| positivo("_t")).unwrap_or(agora as f64);
        let dono = |k: &str| texto(&m[k]).map(Into::into);
        Some(Token {
            mint: mint.into(),
            curva: dono("bondingCurveKey"),
            t: if t < 1e11 { t * 1000.0 } else { t } as i64, // em segundos
            p0: sol / tokens,
            cr: numero(&m["initialBuy"]).unwrap_or(0.0) / OFERTA,
            criador: dono("traderPublicKey"),
            uri: m["uri"].as_str().map(Into::into),
            ..Default::default()
        })
    }

    pub fn sinais(&mut self) -> &mut Sinais {
        self.sg.get_or_insert_default()
    }
}

pub struct Ouvidos {
    pub lancamentos: Vec<Token>,
    pub segundos: i64,
    /// de outras plataformas
    pub outros: i64,
}

/// Os lançamentos do pump.fun em `segundos`. O que já se formou enquanto ouvíamos leva a hora.
pub fn ouvir(r: &mut Rodada, segundos: i64) -> Option<Ouvidos> {
    let mensagens = match r.ouvir(segundos, MENSAGENS_MAX) {
        Ok(m) => m,
        Err(e) => {
            r.erros.push(format!("PumpPortal: {e}"));
            r.anotar(format!("PumpPortal: {e}"));
            return None;
        }
    };
    let de_fora = |m: &&Value| m["txType"] == "create" && texto(&m["mint"]).is_some() && !do_pumpfun(m);
    let outros = mensagens.iter().filter(de_fora).count() as i64;
    let horas = || mensagens.iter().filter_map(|m| m["_t"].as_i64()).filter(|t| *t != 0);
    let durou = match (horas().min(), horas().max()) {
        (Some(a), Some(b)) if horas().count() > 1 => arred_int((b - a) as f64 / 1000.0),
        _ => segundos,
    };
    let (mut lancamentos, mut formados) = (vec![], HashMap::new());
    for m in &mensagens {
        if m["txType"].as_str().is_some_and(|x| x.to_lowercase().contains("migrat")) {
            if let Some(mint) = texto(&m["mint"]) {
                formados.insert(mint, m["_t"].as_i64().unwrap_or(r.agora));
            }
        } else {
            lancamentos.extend(Token::ler(m, r.agora));
        }
    }
    for tok in &mut lancamentos {
        tok.graduacao = formados.get(tok.mint.as_str()).copied();
    }
    Some(Ouvidos { lancamentos, segundos: durou.max(1), outros })
}

/// Os endereços seguros dos metadados: um CID do IPFS, pelos gateways, ou o arweave.net. Outro endereço não é aberto.
fn enderecos(uri: &str) -> Vec<String> {
    static CID: LazyLock<Regex> = LazyLock::new(|| {
        let r = Regex::new(r"/ipfs/([A-Za-z0-9]{40,100})(?:[/?#]|$)|^ipfs://([A-Za-z0-9]{40,100})(?:/|$)");
        r.unwrap_or_else(|e| unreachable!("{e}"))
    });
    static ARWEAVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^https://arweave\.net/[A-Za-z0-9_-]{30,64}$").unwrap_or_else(|e| unreachable!("{e}"))
    });
    let u = uri.trim();
    if let Some(cid) = CID.captures(u).and_then(|c| c.get(1).or(c.get(2))) {
        return GATEWAYS.iter().map(|g| format!("{g}{}", cid.as_str())).collect();
    }
    if ARWEAVE.is_match(u) { vec![u.into()] } else { vec![] }
}

/// Os metadados trazem site ou redes? Só o sim ou não sai daqui.
fn tem_redes(x: &Value) -> Option<bool> {
    let tem = |d: &Value| {
        let nomes = ["twitter", "x", "telegram", "website", "discord"];
        nomes.iter().any(|k| d[k].as_str().is_some_and(|v| v.trim().chars().count() > 3))
    };
    x.is_object().then(|| tem(x) || tem(&x["extensions"]))
}

/// Uma compra ou venda aberta na rede.
struct Transacao<'v> {
    quem: &'v str,
    comprou: bool,
    /// SOL
    gasto: f64,
}

impl<'v> Transacao<'v> {
    fn ler(r: &'v Value, token: &str) -> Option<Self> {
        let chave = r["transaction"]["message"]["accountKeys"].get(0)?;
        let quem = chave.as_str().or_else(|| chave["pubkey"].as_str())?;
        let meta = &r["meta"];
        if !meta["err"].is_null() {
            return None;
        }
        let saldo = |k: &str| {
            let dele = lista(&meta[k]).iter().filter(|b| b["owner"] == quem && b["mint"] == token);
            dele.fold(0.0, |s, b| s + numero(&b["uiTokenAmount"]["uiAmount"]).unwrap_or(0.0))
        };
        let em_sol = |x: &Value| numero(x).unwrap_or(0.0);
        let gasto = em_sol(&meta["preBalances"][0]) - em_sol(&meta["postBalances"][0]) - em_sol(&meta["fee"]);
        Some(Transacao {
            quem,
            comprou: saldo("postTokenBalances") > saldo("preTokenBalances"),
            gasto: maior(0.0, gasto / 1e9),
        })
    }
}

/// Quem comprou no bloco da criação e no 1º minuto.
fn quem_chegou_cedo(tok: &mut Token, r: &mut Rodada, freios: &mut [Freio; 2]) {
    let Some(curva) = tok.curva.clone() else { return };
    // da mais nova para a mais velha: a última é a criação
    let (mut assinaturas, mut achou): (Vec<Value>, bool) = (vec![], false);
    for _ in 0..PAGINAS {
        let mut op = json!({"limit": ASSINATURAS});
        if let Some(ultima) = assinaturas.last() {
            op["before"] = ultima["signature"].clone();
        }
        let Some(Value::Array(pagina)) = r.solana(freios, "getSignaturesForAddress", json!([curva, op])) else { break };
        achou = pagina.len() < ASSINATURAS;
        assinaturas.extend(pagina);
        if achou {
            break;
        }
    }
    let Some(criacao) = assinaturas.pop().filter(|_| achou) else { return };
    let no_bloco = |x: &Value| x["slot"] == criacao["slot"];
    let deram_certo = || assinaturas.iter().rev().filter(|x| x["err"].is_null());
    let limite = numero(&criacao["blockTime"]).map(|t| t + CEDO);
    let cedo: Vec<&Value> =
        deram_certo().filter(|x| numero(&x["blockTime"]).zip(limite).is_some_and(|(t, l)| t <= l)).collect();
    let sg = tok.sinais();
    sg.bd = Some(deram_certo().filter(|x| no_bloco(x)).count() as i64);
    sg.c1m = Some(cedo.len() as i64);
    let mut sol = 0.0;
    for x in cedo.into_iter().take(TRANSACOES) {
        let op = json!({"encoding": "json", "maxSupportedTransactionVersion": 0, "commitment": "confirmed"});
        let lida = r.solana(freios, "getTransaction", json!([x["signature"], op])).unwrap_or_default();
        let Some(tx) = Transacao::ler(&lida, &tok.mint).filter(|tx| tx.comprou) else { continue };
        if tx.quem.is_empty() || tok.criador.as_deref() == Some(tx.quem) {
            continue;
        }
        let anotar = |quais: &mut Vec<String>| {
            if !quais.iter().any(|w| w == tx.quem) {
                quais.push(tx.quem.into());
            }
        };
        anotar(&mut tok.cedo);
        if no_bloco(x) {
            anotar(&mut tok.bundle);
            sol += tx.gasto;
        }
    }
    if sol > 0.0 {
        tok.depois_do_bundle = Some(preco_depois(tok.p0, sol * (1.0 - TAXA_CURVA)));
    }
}

/// O criador tem menos de 1% do que comprou na criação? None sem resposta.
pub fn criador_vendeu(tok: &Token, r: &mut Rodada, freios: &mut [Freio; 2]) -> Option<bool> {
    let params = json!([tok.criador, {"mint": tok.mint}, {"encoding": "jsonParsed"}]);
    let x = r.solana(freios, "getTokenAccountsByOwner", params)?;
    let saldo = |c: &Value| numero(&c["account"]["data"]["parsed"]["info"]["tokenAmount"]["uiAmount"]).unwrap_or(0.0);
    let tem = x["value"].as_array()?.iter().fold(0.0, |s, c| s + saldo(c));
    Some(tem < SOBRA_DO_CRIADOR * tok.cr * OFERTA)
}

/// O que a rede Solana mostra de um lançamento.
fn pela_rede(tok: &mut Token, r: &mut Rodada, freios: &mut [Freio; 2], agora: i64) {
    quem_chegou_cedo(tok, r, freios);
    let maiores = r.solana(freios, "getTokenLargestAccounts", json!([tok.mint])).unwrap_or_default();
    let contas = lista(&maiores["value"]);
    if !contas.is_empty() {
        let mut xs: Vec<f64> = contas.iter().map(|x| numero(&x["uiAmount"]).unwrap_or(0.0)).collect();
        xs.sort_by(|a, b| decrescente(*a, *b));
        if xs[0] >= 0.25 * OFERTA {
            xs.remove(0); // a própria curva
        }
        tok.sinais().con = Some(arred(soma(xs.into_iter().take(10)) / OFERTA, 4));
    }
    let Some(criador) = &tok.criador else { return };
    let params = json!([criador, {"limit": NOVA}]);
    if let Some(Value::Array(x)) = r.solana(freios, "getSignaturesForAddress", params) {
        tok.sinais().nv = Some(x.len() < NOVA);
    }
    if tok.cr > 0.0
        && let Some(vendeu) = criador_vendeu(tok, r, freios)
    {
        let minutos = arred((agora - tok.t).max(0) as f64 / MIN as f64, 1);
        tok.cs = Some(if vendeu { Vendeu::Com(minutos) } else { Vendeu::Nao(false) });
        tok.chk = Some(minutos);
    }
}

/// Os sinais de todos os da amostra. Devolve o que ficou sem dados: a fonte e o motivo.
fn anotar_sinais(escolha: &mut [Token], r: &mut Rodada) -> IndexMap<String, String> {
    let (mut rede, mut gateways) = (freios_da_solana(), GATEWAYS.map(|_| Freio::novo(FALHAS_META)));
    let mut sem = IndexMap::new();
    let mut ordem: Vec<&mut Token> = escolha.iter_mut().collect();
    ordem.sort_by_key(|x| x.t);
    for tok in ordem {
        if r.restante() < RESERVA_ANALISE {
            sem.insert("tempo".into(), "o tempo da rodada acabou antes dos sinais de todos".into());
            break;
        }
        tok.rc = r.rugcheck(&tok.mint);
        let onde = enderecos(tok.uri.as_deref().unwrap_or_default());
        tok.sinais().rd = r.metadados(&onde, &mut gateways).and_then(|x| tem_redes(&x));
        let agora = r.agora_mesmo();
        pela_rede(tok, r, &mut rede, agora);
    }
    for (nome, freios) in [("rpc", &rede), ("metadados", &gateways)] {
        sem.extend(motivo(freios).map(|m| (nome.into(), m)));
    }
    if escolha.iter().any(|t| t.rc.is_none()) {
        sem.insert("rugcheck".into(), erro_de(r, "RugCheck"));
    }
    sem
}

/// O 1º erro de uma fonte na rodada.
fn erro_de(r: &Rodada, fonte: &str) -> String {
    r.erros.iter().find(|e| e.starts_with(fonte)).cloned().unwrap_or_else(|| "sem resposta".into())
}

/// Uma amostra nova dos lançamentos ouvidos, com os sinais e os custos da hora, e o percentil 75 das gorjetas.
pub fn amostrar(
    ouvidos: &mut Ouvidos,
    criadores: &mut IndexMap<String, Criador>,
    sem: &mut IndexMap<String, String>,
    r: &mut Rodada,
) -> (Amostra, Option<f64>) {
    super::carteiras::anotar_criadores(&mut ouvidos.lancamentos, criadores);
    let n = ouvidos.lancamentos.len();
    let mut tokens = Sorte::nova(r.agora as u64).amostra(&ouvidos.lancamentos, n.min(AMOSTRA));
    sem.extend(anotar_sinais(&mut tokens, r));
    let prioridade = r.prioridade();
    let (gorjeta, p75) = r.gorjetas();
    if gorjeta.is_none() {
        sem.insert("jito".into(), erro_de(r, "Jito"));
    }
    let sol = r.preco_do_sol(r.agora);
    let segundos = ouvidos.segundos;
    (Amostra { t: r.agora, tokens, lancamentos: n, segundos, sol, prioridade, gorjeta }, p75)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_abre_enderecos_seguros() {
        let cid = "Qm".to_string() + &"a1".repeat(22);
        let dois = [format!("{}{cid}", GATEWAYS[0]), format!("{}{cid}", GATEWAYS[1])];
        assert_eq!(enderecos(&format!("https://qualquer.site/ipfs/{cid}?x=1")), dois);
        assert_eq!(enderecos(&format!(" ipfs://{cid}/meta.json")), dois);
        assert!(enderecos("https://mau.site/meta.json").is_empty() && enderecos("").is_empty());
        let ar = format!("https://arweave.net/{}", "x".repeat(43));
        assert_eq!(enderecos(&ar), std::slice::from_ref(&ar));
        assert!(enderecos(&format!("{ar}/../y")).is_empty());
    }

    #[test]
    fn as_mensagens() {
        let m = json!({"txType": "create", "mint": "abcpump", "traderPublicKey": "dono", "initialBuy": 5e7,
                       "vSolInBondingCurve": 30, "vTokensInBondingCurve": 1.073e9, "_t": 1_797_552_000_000_i64});
        let t = Token::ler(&m, 0).unwrap();
        assert_eq!((t.t, t.cr, t.criador.as_deref()), (1_797_552_000_000, 0.05, Some("dono")));
        let mut outra = m.clone();
        outra["pool"] = "bonk".into();
        assert!(Token::ler(&outra, 0).is_none());
        outra["pool"] = "pump".into();
        outra["timestamp"] = 1_797_552_000.into();
        assert_eq!(Token::ler(&outra, 0).unwrap().t, 1_797_552_000_000);
        outra["vSolInBondingCurve"] = 0.into();
        assert!(Token::ler(&outra, 0).is_none());
        assert_eq!(tem_redes(&json!({"extensions": {"telegram": "t.me/x"}, "x": " "})), Some(true));
        assert_eq!((tem_redes(&json!({"x": "ab"})), tem_redes(&json!([1]))), (Some(false), None));
    }
}
