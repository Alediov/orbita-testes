//! Seguir os melhores: toda segunda, as 10 carteiras que mais lucraram nos mercados resolvidos na semana anterior; na
//! semana seguinte, cada compra delas é copiada 5 minutos depois, e a venda delas fecha a nossa.

use super::conta::{APOSTA, Conta, Posicao, Preco};
use super::fontes::{Pontos, Rodada, itens, mercados, na_url};
use super::leitura::{Mercado, algum, curta, do_lado, escrito, instante};
use super::{Novidades, cent};
use crate::conta::Eventos;
use crate::fonte::{Casa, numero};
use crate::num::{arred, decrescente, maior, menor};
use crate::tempo::{DIA, HORA, dia_de, dia_num, iso, iso_utc, ms_do_dia, segunda_feira};
use crate::texto::{curto, moeda_br};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

const CARTEIRAS: usize = 10;
const ATRASO: i64 = 5 * 60_000;
/// 1 centavo estimado: o livro daquela hora não existe mais.
const DESLIZE: f64 = 0.01;
/// A compra mínima da carteira para ser copiada, em US$.
const MINIMO: f64 = 50.0;
const POR_RODADA: usize = 30;
/// Cópias novas por carteira por dia (as de muito giro não tomam a conta inteira).
const POR_DIA: i64 = 3;
/// Mercados resolvidos lidos para montar o ranking, e negócios que a carteira precisa ter neles.
const MERCADOS: usize = 15;
const NEGOCIOS_MIN: usize = 3;
const SEMANA: i64 = 7 * DIA;
const SEM_LUCRO: &str = "nenhuma carteira com lucro na semana passada";

/// O que se copiou de uma carteira nesta semana.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Placar {
    copiadas: i64,
    ganhas: i64,
    fechadas: i64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Seguir {
    /// a segunda-feira da escolha
    semana: Option<String>,
    carteiras: Vec<String>,
    escolhida_em: Option<i64>,
    mercados_lidos: Option<usize>,
    /// carteira → a última negociação vista
    cursor: IndexMap<String, i64>,
    contas: IndexMap<String, Placar>,
    /// "carteira|dia" → cópias
    por_dia: IndexMap<String, i64>,
    motivo: Option<String>,
}

/// Uma negociação pública (os nomes da versão 2 da API e, de reserva, os da 1).
struct Negocio {
    carteira: String,
    token: String,
    condicao: String,
    compra: bool,
    venda: bool,
    preco: Option<f64>,
    cotas: f64,
    lado: Option<f64>,
    t: Option<i64>,
}

impl Negocio {
    fn novo(x: &Value) -> Self {
        let tipo = escrito(&x["side"]).to_uppercase();
        let lado = x.get("outcome_index").or(x.get("outcomeIndex"));
        Negocio {
            carteira: escrito(algum(x, &["proxy_wallet", "proxyWallet", "user"])).to_lowercase(),
            token: escrito(algum(x, &["token_id", "asset", "asset_id"])),
            condicao: escrito(algum(x, &["condition_id", "conditionId", "market"])),
            compra: tipo == "BUY",
            venda: tipo == "SELL",
            preco: numero(&x["price"]),
            cotas: numero(&x["size"]).unwrap_or(0.0),
            lado: lado.and_then(numero),
            t: instante(algum(x, &["timestamp", "time"])),
        }
    }

    /// O resultado de quem ficou até a resolução. None se não dá para saber.
    fn resultado(&self, m: &Mercado) -> Option<f64> {
        let e: bool = self.carteira.len() == 42
            && self.carteira.strip_prefix("0x")?.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let preco = self.preco.filter(|_| e && self.cotas != 0.0)?;
        let lado = match m.tokens.iter().position(|t| *t == self.token) {
            Some(k) => k,
            None => [0.0, 1.0].iter().position(|k| Some(*k) == self.lado)?,
        };
        let paga = do_lado(m.resultado?, lado);
        Some(match (self.compra, self.venda) {
            (true, _) => self.cotas * (paga - preco),
            (_, true) => self.cotas * (preco - paga),
            _ => 0.0,
        })
    }
}

struct Ranking {
    /// (carteira, resultado), da que mais ganhou para a que mais perdeu
    carteiras: Vec<(String, f64)>,
    lidos: usize,
    motivo: Option<String>,
}

/// O ranking da semana anterior, pelas negociações públicas dos mercados de maior volume resolvidos nela.
fn ranking(r: &mut Rodada, segunda: i64) -> Ranking {
    let sem = |lidos, motivo: &str| Ranking { carteiras: vec![], lidos, motivo: Some(motivo.into()) };
    let q = format!(
        "/markets?closed=true&end_date_min={}&end_date_max={}&volume_num_min=10000&order=volumeNum&ascending=false&limit={}",
        iso_utc(segunda - SEMANA),
        iso_utc(segunda),
        MERCADOS * 2
    );
    let Some(resposta) = r.pedir(Casa::Gamma, &q, "gamma /markets (semana passada)", true) else {
        return sem(0, "os mercados da semana passada não vieram");
    };
    let decidido = |m: &Mercado| !m.condicao.is_empty() && matches!(m.resultado, Some(0.0 | 1.0));
    let mut da_semana: Vec<Mercado> = mercados(&resposta).filter(decidido).collect();
    da_semana.sort_by(|a, b| decrescente(a.volume, b.volume));
    let mut soma: IndexMap<String, (f64, usize)> = IndexMap::new();
    let (mut lidos, mut pediu_chave) = (0, None);
    for m in da_semana.iter().take(MERCADOS) {
        if !r.da_tempo(80.0) {
            break;
        }
        let q = format!("/v2/trades?condition={}&limit=500&takerOnly=false", m.condicao);
        let Some(resposta) = r.pedir(Casa::PmData, &q, "pmdata /trades (mercado)", true) else {
            pediu_chave = r.recusado.filter(|c| [401, 403].contains(c));
            if pediu_chave.is_some() {
                break;
            }
            continue;
        };
        lidos += 1;
        for n in itens(&resposta, &["data", "trades"]).iter().map(Negocio::novo) {
            if let Some(v) = n.resultado(m) {
                let dela = soma.entry(n.carteira).or_default();
                dela.0 += v;
                dela.1 += 1;
            }
        }
    }
    if da_semana.is_empty() {
        return sem(lidos, "nenhum mercado resolvido na semana passada com volume");
    }
    if lidos == 0 {
        return match pediu_chave {
            Some(c) => sem(0, &format!("a Data API v2 pede chave (HTTP {c}); o seguir fica parado")),
            None => sem(0, "as negociações públicas (Data API v2 /trades) não vieram"),
        };
    }
    let bastante = soma.into_iter().filter(|x| x.1.1 >= NEGOCIOS_MIN);
    let mut carteiras: Vec<(String, f64)> = bastante.map(|(c, x)| (c, arred(x.0, 2))).collect();
    if carteiras.is_empty() {
        return sem(lidos, "nenhuma carteira com negócios suficientes nos mercados da semana passada");
    }
    carteiras.sort_by(|a, b| decrescente(a.1, b.1));
    Ranking { carteiras, lidos, motivo: None }
}

/// O primeiro preço em `t` ou até 2 h depois; sem ele, o último antes.
fn preco_em(pts: &Pontos, t: i64) -> Option<f64> {
    let depois = pts.iter().find(|x| (t..=t + 2 * HORA).contains(&x.0));
    depois.or(pts.iter().rfind(|x| x.0 <= t)).map(|x| x.1)
}

impl Seguir {
    /// Uma posição copiada fechou com este resultado.
    pub fn fechou(&mut self, carteira: &str, resultado: f64) {
        let p = self.contas.entry(carteira.into()).or_default();
        p.fechadas += 1;
        p.ganhas += i64::from(resultado > 0.0);
    }

    /// Numa semana nova, escolhe as carteiras.
    pub fn escolher(&mut self, r: &mut Rodada, ev: &mut Eventos) {
        let segunda = segunda_feira(dia_num(r.agora));
        if self.semana.as_deref() == Some(iso(segunda).as_str()) || !r.da_tempo(90.0) {
            return;
        }
        let rk = ranking(r, ms_do_dia(segunda));
        let com_lucro = rk.carteiras.into_iter().filter(|x| x.1 > 0.0).map(|x| x.0);
        let novas: Vec<String> = com_lucro.take(CARTEIRAS).collect();
        if novas.is_empty() {
            let motivo = rk.motivo.unwrap_or_else(|| SEM_LUCRO.into());
            r.sem.entry("ranking").or_insert_with(|| motivo.clone());
            self.motivo = Some(motivo);
            return;
        }
        let antigas: HashSet<String> = self.carteiras.drain(..).collect();
        let ficaram = novas.iter().filter(|c| antigas.contains(*c)).count();
        let texto = format!(
            "Escolheu as {} carteiras de maior lucro da semana passada (nas negociações de {} mercados resolvidos) para copiar nesta ({} novas, {} saíram).",
            novas.len(),
            rk.lidos,
            novas.len() - ficaram,
            antigas.len() - ficaram
        );
        ev.add(r.agora, "trocou", texto, Some("seguir"));
        self.semana = Some(iso(segunda));
        self.escolhida_em = Some(r.agora);
        self.mercados_lidos = Some(rk.lidos);
        self.cursor = novas.iter().map(|c| (c.clone(), r.agora)).collect();
        self.contas = novas.iter().map(|c| (c.clone(), self.contas.get(c).cloned().unwrap_or_default())).collect();
        self.carteiras = novas;
    }

    /// Copia o que as carteiras fizeram desde a última rodada.
    pub fn copiar(&mut self, r: &mut Rodada, conta: &mut Conta, novidades: &mut Novidades) {
        let desde = dia_de(r.agora - 3 * DIA);
        self.por_dia.retain(|k, _| k.rsplit('|').next() >= Some(desde.as_str()));
        let mut feitas = 0;
        for carteira in self.carteiras.clone() {
            if !r.da_tempo(70.0) || feitas >= POR_RODADA {
                break;
            }
            let q = format!("/v2/trades?user={}&limit=100", na_url(&carteira));
            let Some(resposta) = r.pedir(Casa::PmData, &q, "pmdata /trades", true) else { continue };
            let visto = self.cursor.get(&carteira).copied().unwrap_or(r.agora);
            let com_hora = |n: Negocio| Some((n.t.filter(|t| *t > visto && *t <= r.agora)?, n));
            let mut negocios: Vec<(i64, Negocio)> =
                itens(&resposta, &["data", "trades"]).iter().map(Negocio::novo).filter_map(com_hora).collect();
            negocios.sort_by_key(|x| x.0);
            for (t, n) in negocios {
                if feitas >= POR_RODADA || !r.da_tempo(60.0) {
                    break;
                }
                feitas += usize::from(self.um_negocio(r, conta, novidades, &carteira, t, &n));
                self.cursor.insert(carteira.clone(), t);
            }
        }
    }

    /// Devolve se o negócio foi copiado (ou se tentou).
    fn um_negocio(
        &mut self,
        r: &mut Rodada,
        conta: &mut Conta,
        novidades: &mut Novidades,
        carteira: &str,
        t: i64,
        n: &Negocio,
    ) -> bool {
        if n.token.is_empty() {
            return false;
        }
        let nossa = conta.pos.iter().find(|x| x.1.tok == n.token).map(|x| x.0.clone());
        let dia = format!("{carteira}|{}", dia_de(t));
        match nossa {
            Some(k) if n.venda && conta.pos[&k].de.as_deref() == Some(carteira) => {
                let Some(px) = preco_da_copia(r, n, t) else { return false };
                let Some(p) = conta.pos.shift_remove(&k) else { return false };
                let px = maior(0.001, px - DESLIZE);
                let resultado = conta.vender(&p, px);
                self.fechou(carteira, resultado);
                novidades.anotar(
                    r.agora,
                    "saiu",
                    || {
                        format!(
                            "A carteira {} vendeu: vendemos “{}” em “{}” a {} centavos ({}).",
                            curto(carteira),
                            p.nome,
                            curta(&p.q, 60),
                            cent(px),
                            moeda_br(resultado)
                        )
                    },
                    "seguir",
                );
                true
            }
            None if n.compra
                && n.cotas * n.preco.unwrap_or(0.0) >= MINIMO
                && conta.caixa >= APOSTA
                && self.por_dia.get(&dia).is_none_or(|x| *x < POR_DIA)
                && !n.condicao.is_empty() =>
            {
                let Some(m) = r.por_condicao(&n.condicao).filter(|m| m.aberto) else { return false };
                let Some(lado) = m.tokens.iter().position(|x| *x == n.token) else { return false };
                let px = preco_da_copia(r, n, t);
                if self.comprar(r, conta, novidades, carteira, &m, lado, px) {
                    *self.por_dia.entry(dia).or_default() += 1;
                }
                true
            }
            _ => false,
        }
    }

    fn comprar(
        &mut self,
        r: &Rodada,
        conta: &mut Conta,
        novidades: &mut Novidades,
        carteira: &str,
        m: &Mercado,
        lado: usize,
        px: Option<f64>,
    ) -> bool {
        let Some(px) = px.filter(|p| (0.01..=0.98).contains(p)) else { return false };
        let pago = menor(0.999, px + DESLIZE);
        let p = Posicao { de: Some(carteira.into()), carteira: Some(curto(carteira)), ..super::posicao(m, lado) };
        if !conta.comprar(p, Preco { cotas: APOSTA / pago, medio: pago, melhor: px }, r.agora, m.taxa) {
            return false;
        }
        if let Some(p) = conta.pos.get_mut(&Posicao::chave(&m.id, lado)) {
            p.marcar(arred(m.marca(lado), 5));
        }
        self.contas.entry(carteira.into()).or_default().copiadas += 1;
        let texto = || {
            let (nome, pergunta) = (&m.nomes[lado], curta(&m.pergunta, 60));
            format!("Copiou a carteira {}: “{nome}” a {} centavos em “{pergunta}”.", curto(carteira), cent(pago))
        };
        novidades.anotar(r.agora, "entrou", texto, "seguir");
        true
    }

    /// O bloco `seguir` da saída.
    pub fn json(&self, r: &Rodada, conta: &Conta) -> Value {
        let motivo = self.motivo.as_ref().or(r.sem.get("ranking")).filter(|_| self.carteiras.is_empty());
        let uma = |c: &String| {
            let mut x = json!(self.contas.get(c));
            let abertas = conta.pos.values().filter(|p| p.de.as_ref() == Some(c)).count();
            x["carteira"] = curto(c).into();
            x["abertas"] = abertas.into();
            x
        };
        json!({
            "semana": self.semana, "escolhidaEm": self.escolhida_em, "mercadosLidos": self.mercados_lidos,
            "motivo": motivo, "fonte": "negociações públicas dos mercados resolvidos na semana anterior",
            "proxima": ms_do_dia(segunda_feira(dia_num(r.agora))) + SEMANA,
            "carteiras": self.carteiras.iter().map(uma).collect::<Vec<_>>(),
            "regra": {"n": CARTEIRAS, "atrasoMin": ATRASO / 60_000, "deslize": DESLIZE, "minimo": MINIMO},
        })
    }
}

/// O preço 5 minutos depois do negócio da carteira; sem o histórico, o dela.
fn preco_da_copia(r: &mut Rodada, n: &Negocio, t: i64) -> Option<f64> {
    let pts = r.historico(&n.token, t, t + 3 * HORA, 1).unwrap_or_default();
    preco_em(&pts, t + ATRASO).filter(|p| *p != 0.0).or(n.preco)
}
