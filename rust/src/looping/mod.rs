//! Empréstimo em cascata no Aave v3 da Base, no papel (docs/regras/looping.md, onde a ideia, as suposições e o porquê
//! dos números estão explicados): deposita, toma emprestado contra o depósito e deposita de novo.

mod conta;
mod estresse;
mod evolucao;
mod garantia;
mod leitura;
mod taxas;
mod textos;

use crate::conta::{Cdi, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::fonte::{Erro, Fonte, Resposta};
use crate::janelas::{self, Contra, janelas};
use crate::num::{arred, maior, media, menor};
use crate::partidas::{self, DasVersoes, Partidas};
use crate::tempo::{DIA, HORA, dia_de};
use crate::texto::pct_br;
use conta::{Barra, COMPENSA, Conta, MEDIA_DIAS, MEDIA_MIN, Regra, Tipo, Versao, media_movel};
use garantia::Conta as ContaGarantia;
use indexmap::IndexMap;
use leitura::{Deposito, Leitor, POOL, Params, PoolEth, Reserva};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use taxas::{Chave, Diaria, PorDia, STAKING_PADRAO, Taxas, dia_utc};
use textos::{DE_GARANTIA, VERSOES};

/// Mudou o teste no passado (versões, regras): subir para refazer na próxima rodada.
const HIST_V: i64 = 5;
const HIST_DIAS: i64 = 365;
const HIST_REFAZER: i64 = DIA;
const TAXAS_REFAZER: i64 = 12 * HORA;
const PARAMS_REFAZER: i64 = 7 * DIA;
/// As velas de 1 h só vão até ~200 dias atrás.
const ALCANCE: i64 = 195 * DIA;
const FOLGA: i64 = 5 * 60_000;
/// A maior média que a Evolução usa: as velas de 1 dia são buscadas com essa folga.
const MEDIA_MAX: i64 = 200;
const CDI_PADRAO: f64 = 0.149;

const TAXA_TROCA: f64 = 0.0005;
const DESLIZE: f64 = 0.0003;
const TAXA_RELAMPAGO: f64 = 0.0005;
/// Montar ou desmontar: várias transações na Base.
const GAS_US: f64 = 0.05;
/// Regra do Alediov: 6× só no looping.
const ALAV_MAX: i64 = 6;

const ETH: (&str, &str) = ("ETH", "ether");
const BTC: (&str, &str) = ("BTC", "bitcoin");

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que a rodada confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    taxas: Option<Historicos>,
    dolar: DepositosDeDolar,
    params: Option<Params>,
    formato_visto: bool,
    vivo: Vivo,
    pool_eth: PoolEth,
    hist: Option<Historico>,
    evolucoes: evolucao::Estados,
    eventos: Vec<Evento>,
}

/// Os juros e o staking de cada dia, relidos a cada 12 h.
#[derive(Serialize, Deserialize)]
struct Historicos {
    em: i64,
    serie: IndexMap<Chave, PorDia>,
}

/// Os depósitos de USDC fora do Aave.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct DepositosDeDolar {
    morpho: Deposito,
    moonwell: Deposito,
}

impl DepositosDeDolar {
    fn da(&self, id: &str) -> Option<&Deposito> {
        match id {
            "morpho" => Some(&self.morpho),
            "moonwell" => Some(&self.moonwell),
            _ => None,
        }
    }
}

/// As contas ao vivo, de duas espécies no mesmo objeto do JSON.
#[derive(Default, Serialize, Deserialize)]
#[serde(try_from = "IndexMap<String, Value>", into = "IndexMap<String, Value>")]
struct Vivo {
    contas: IndexMap<String, conta::NoEstado>,
    garantia: IndexMap<String, garantia::NoEstado>,
}

impl TryFrom<IndexMap<String, Value>> for Vivo {
    type Error = serde_json::Error;

    fn try_from(m: IndexMap<String, Value>) -> Result<Self, Self::Error> {
        let mut out = Vivo::default();
        for (id, x) in m {
            if DE_GARANTIA.iter().any(|v| v.id == id) {
                out.garantia.insert(id, serde_json::from_value(x)?);
            } else {
                out.contas.insert(id, serde_json::from_value(x)?);
            }
        }
        Ok(out)
    }
}

impl Clone for Vivo {
    fn clone(&self) -> Self {
        Vivo { contas: self.contas.clone(), garantia: self.garantia.clone() }
    }
}

impl From<Vivo> for IndexMap<String, Value> {
    fn from(v: Vivo) -> Self {
        let contas = v.contas.into_iter().map(|(k, x)| (k, json!(x)));
        contas.chain(v.garantia.into_iter().map(|(k, x)| (k, json!(x)))).collect()
    }
}

/// O teste no passado, refeito uma vez por dia.
#[derive(Serialize, Deserialize)]
struct Historico {
    v: i64,
    em: i64,
    versoes: IndexMap<String, Resumo>,
    #[serde(default)]
    partidas: DasVersoes,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a Evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `looping.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

/// A taxa da pool de ether × dólar em cada dia.
struct TaxaDaPool {
    serie: Diaria,
    agora: Option<f64>,
}

impl TaxaDaPool {
    /// A do dia do período que acaba em `t`.
    fn em(&self, t: i64) -> Option<f64> {
        self.serie.em(dia_utc(t - 1)).or(self.agora)
    }
}

/// O mercado de uma rodada.
struct Mercado {
    tx: Taxas,
    params: Params,
    pool: TaxaDaPool,
    /// as velas de 1 dia do ether, com a folga das médias
    diarias: Vec<Barra>,
}

/// versão → o motivo de não ter como rodar
type SemDados = HashMap<&'static str, String>;

impl Mercado {
    fn tendencia(&self, regra: Regra, t: i64) -> Option<(f64, f64)> {
        let Regra::SoNaAlta(dias) = regra else { return None };
        media_movel(&self.diarias, t, dias)
    }

    /// Anda uma conta até `fim`, de hora em hora; uma nova começa montada em `fim`.
    fn andar(&self, v: Versao, guardada: Option<conta::NoEstado>, horas: &[Barra], fim: i64) -> Conta {
        let nova = guardada.is_none();
        let e = guardada.map_or_else(|| Conta::nova(v, &self.params, fim), |e| Conta::do_estado(v, &self.params, e));
        let mut c = e.contando();
        let mut andou = false;
        let mut passo = |c: &mut Conta, x: Barra, ms: i64| {
            c.passo(x, ms, &self.tx, self.tendencia(v.regra, x.t));
            andou = true;
        };
        if nova {
            if let Some(x) = horas.iter().rfind(|x| x.t <= fim) {
                passo(&mut c, Barra { t: fim, min: x.fech, ..*x }, 0);
            }
        } else {
            for x in horas.iter().filter(|x| x.t <= fim) {
                if x.t > c.e.t {
                    let ms = x.t - c.e.t;
                    passo(&mut c, *x, ms);
                }
            }
        }
        if andou {
            c.resumir(&self.tx);
        }
        c
    }

    /// O mesmo para uma conta com o bitcoin de garantia, nas horas em que há os dois preços.
    fn andar_garantia(
        &self,
        v: garantia::Versao,
        guardada: Option<garantia::NoEstado>,
        horas: &[(Barra, f64)],
        fim: i64,
    ) -> ContaGarantia {
        let nova = guardada.is_none();
        let e = guardada.map_or_else(
            || ContaGarantia::nova(v, &self.params, fim),
            |e| ContaGarantia::do_estado(v, &self.params, e),
        );
        let mut c = e.contando();
        let mut ultima = None;
        let mut passo = |c: &mut ContaGarantia, x: Barra, eth: f64, ms: i64| {
            let apr = self.pool.em(x.t);
            c.passo(x, eth, ms, &self.tx, apr);
            ultima = Some(apr);
        };
        if nova {
            if let Some((x, eth)) = horas.iter().rfind(|x| x.0.t <= fim) {
                passo(&mut c, Barra { t: fim, min: x.fech, ..*x }, *eth, 0);
            }
        } else {
            for (x, eth) in horas.iter().filter(|x| x.0.t <= fim) {
                if x.t > c.e.t {
                    let ms = x.t - c.e.t;
                    passo(&mut c, *x, *eth, ms);
                }
            }
        }
        if let Some(apr) = ultima {
            c.resumir(apr);
        }
        c
    }

    /// O teste no passado, um passo por dia desde `inicio`.
    fn no_passado(&self, btc: &[Barra], inicio: i64, sem_dados: &SemDados) -> IndexMap<String, Resumo> {
        const NOTA: &str = "Aproximado: juros do Aave e staking pela média de cada dia e o ether pelas velas de 1 dia (a liquidação confere a mínima do dia).";
        const NOTA_GARANTIA: &str = "Aproximado: juros do Aave pela média de cada dia, o bitcoin e o ether pelas velas de 1 dia (a liquidação confere a mínima do dia) e a pool pela taxa de cada dia da DefiLlama, em faixa cheia.";
        let mut out = IndexMap::new();
        let janela: Vec<Barra> = self.diarias.iter().copied().filter(|x| x.t >= inicio).collect();
        if let [primeira, _, .., ultima] = janela.as_slice() {
            for v in VERSOES.iter().filter(|v| !sem_dados.contains_key(v.id)) {
                let mut c = Conta::nova(*v, &self.params, primeira.t);
                for x in &janela {
                    c.passo(*x, DIA, &self.tx, self.tendencia(v.regra, x.t - 1));
                }
                c.resumir(&self.tx);
                let nota = match v.tipo {
                    Tipo::Dolar(taxa, onde) if taxa != Chave::SupUsdc => {
                        format!("Aproximado: a taxa de cada dia da {onde}, sem as recompensas em moedas do protocolo.")
                    }
                    _ => NOTA.into(),
                };
                let r = c.e.curva.resumo().no_periodo(primeira.t, ultima.t, true);
                out.insert(v.id.into(), Resumo { nota: Some(nota), ..r });
            }
        }
        let janela: Vec<(Barra, f64)> = nas_duas(btc, &self.diarias).filter(|x| x.0.t >= inicio).collect();
        if let [(primeira, _), _, .., (ultima, _)] = janela.as_slice() {
            for v in &DE_GARANTIA {
                let mut c = ContaGarantia::nova(*v, &self.params, primeira.t);
                for (x, eth) in &janela {
                    c.passo(*x, *eth, DIA, &self.tx, self.pool.em(x.t));
                }
                c.resumir(self.pool.em(ultima.t));
                let r = c.e.curva.resumo().no_periodo(primeira.t, ultima.t, true);
                out.insert(v.id.into(), Resumo { nota: Some(NOTA_GARANTIA.into()), ..r });
            }
        }
        out
    }

    /// Cada versão começada do zero em cada dia do teste no passado.
    fn varias_partidas(&self, btc: &[Barra], inicio: i64, sem_dados: &SemDados) -> DasVersoes {
        let mut out = DasVersoes::new();
        let em = |a: i64, b: i64| move |x: &&Barra| a <= x.t && x.t <= b;
        let limites = |xs: &[i64]| Some((*xs.first()?, *xs.last()?));
        let dias: Vec<i64> = self.diarias.iter().map(|x| x.t).filter(|t| *t >= inicio).collect();
        if let Some((de, ate)) = limites(&dias) {
            for v in VERSOES.iter().filter(|v| !sem_dados.contains_key(v.id)) {
                let conta = |a: i64, b: i64| {
                    let mut c = Conta::nova(*v, &self.params, a);
                    for x in self.diarias.iter().filter(em(a, b)) {
                        c.passo(*x, DIA, &self.tx, self.tendencia(v.regra, x.t - 1));
                    }
                    Some(c.e.curva.resumo().retorno)
                };
                out.insert(v.id.into(), Partidas::jogar(de, ate, conta));
            }
        }
        let nos_dois: Vec<(Barra, f64)> = nas_duas(btc, &self.diarias).filter(|x| x.0.t >= inicio).collect();
        let dias: Vec<i64> = nos_dois.iter().map(|x| x.0.t).collect();
        if let Some((de, ate)) = limites(&dias) {
            for v in &DE_GARANTIA {
                let conta = |a: i64, b: i64| {
                    let mut c = ContaGarantia::nova(*v, &self.params, a);
                    for (x, eth) in nos_dois.iter().filter(|x| em(a, b)(&&x.0)) {
                        c.passo(*x, *eth, DIA, &self.tx, self.pool.em(x.t));
                    }
                    Some(c.e.curva.resumo().retorno)
                };
                out.insert(v.id.into(), Partidas::jogar(de, ate, conta));
            }
        }
        out
    }

    /// No log: quanto o staking pagou a mais que o juro do ether no ano (por que o 1×, o 3× e o 6× rendem parecido).
    fn contar_o_ano(&self, inicio: i64, log: &mut Vec<String>) {
        let janela: Vec<i64> = self.diarias.iter().map(|x| x.t).filter(|t| *t >= inicio).collect();
        let [primeira, .., ultima] = janela.as_slice() else { return };
        log.push(format!("  looping: teste no passado refeito ({} a {})", dia_de(*primeira), dia_de(*ultima)));
        let difs: Vec<f64> = janela.iter().map(|t| self.tx.diferenca(t - 1)).collect();
        log.push(format!(
            "  looping: staking − juro do ether no ano: média {} ao ano (de {} a {}); montar custa ~{} do dinheiro por × a mais",
            pct_br(media(&difs), 2),
            pct_br(difs.iter().copied().fold(f64::INFINITY, menor), 2),
            pct_br(difs.iter().copied().fold(f64::NEG_INFINITY, maior), 2),
            pct_br(TAXA_TROCA + DESLIZE + TAXA_RELAMPAGO, 2)
        ));
    }
}

/// As velas do bitcoin com o fechamento do ether na mesma hora.
fn nas_duas(btc: &[Barra], eth: &[Barra]) -> impl Iterator<Item = (Barra, f64)> {
    let eth: HashMap<i64, f64> = eth.iter().map(|x| (x.t, x.fech)).collect();
    btc.iter().filter_map(move |x| Some((*x, *eth.get(&x.t)?)))
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, exemplo, cdi } = entrada;
    let mut l = Leitor { fonte, log: vec![], erros: vec![] };

    // ------------------------------------------------------------------ as taxas e as regras do Aave
    let (mut atual, enderecos) = l.mercado(est.formato_visto)?;
    let guardadas = est.taxas.take().filter(|x| !x.serie.is_empty());
    let historicos = match guardadas {
        Some(x) if agora - x.em < TAXAS_REFAZER => x,
        velhas => {
            let mut serie = l.historicos(&enderecos);
            serie.extend(l.staking().map(|s| (Chave::Stake, s)));
            for (k, s) in velhas.into_iter().flat_map(|x| x.serie) {
                serie.entry(k).or_insert(s); // o que falhou agora fica com o da rodada anterior
            }
            Historicos { em: agora, serie }
        }
    };
    if historicos.serie.is_empty() {
        let motivos = l.erros[..l.erros.len().min(2)].join("; ");
        return Err(Erro(format!("sem o histórico de juros do Aave: {motivos}")));
    }
    let staking = historicos.serie.get(&Chave::Stake).and_then(|s| s.values().next_back());
    atual.insert(Chave::Stake, staking.copied().unwrap_or(STAKING_PADRAO));
    l.deposito("morpho", &mut est.dolar.morpho, agora);
    l.deposito("moonwell", &mut est.dolar.moonwell, agora);
    let mut series: IndexMap<Chave, &PorDia> = historicos.serie.iter().map(|(k, s)| (*k, s)).collect();
    for (c, g) in [(Chave::SupMorpho, &est.dolar.morpho), (Chave::SupMoonwell, &est.dolar.moonwell)] {
        series.extend(g.serie.as_ref().filter(|s| !s.is_empty()).map(|s| (c, s)));
        atual.extend(g.taxa.map(|v| (c, v)));
    }
    let tx = Taxas::novas(&series, atual);
    let params = match est.params.take() {
        Some(p) if agora - p.em < PARAMS_REFAZER => p,
        antes => l.params(&enderecos, antes, agora),
    };
    est.formato_visto = true;

    // ------------------------------------------------------------------ as velas e a pool de ether
    let mut diarias = l.velas(ETH, "1d", agora - (HIST_DIAS + 1 + MEDIA_MAX + 5) * DIA, agora);
    diarias.retain(|x| x.t <= agora);
    let fim = (agora - FOLGA).div_euclid(HORA) * HORA;
    let mut vivo = std::mem::take(&mut est.vivo);
    let cursores = vivo.contas.values().map(|x| x.t).chain(vivo.garantia.values().map(|x| x.t));
    let ini_vivo = cursores.fold(fim, i64::min).max(fim - ALCANCE);
    let horas = l.velas(ETH, "1h", ini_vivo - HORA, agora);
    let Some(ultimo_preco) = horas.last().map(|x| x.fech) else {
        let motivos = l.erros[l.erros.len().saturating_sub(2)..].join("; ");
        return Err(Erro(format!("sem as velas do ether: {motivos}")));
    };
    l.pool_eth(&mut est.pool_eth, agora);
    let horas_btc: Vec<(Barra, f64)> = nas_duas(&l.velas(BTC, "1h", ini_vivo - HORA, agora), &horas).collect();
    let pool = TaxaDaPool {
        serie: est.pool_eth.serie.as_ref().map(Diaria::nova).unwrap_or_default(),
        agora: est.pool_eth.taxa,
    };
    let m = Mercado { tx, params, pool, diarias };

    // ------------------------------------------------------------------ ao vivo
    // a régua da Morpho ficou em 0% até 22/12/2026 (a fonte trazia um pool vazio): recomeça com a taxa de verdade
    let parada = |x: &conta::NoEstado| x.acc.rec == 0.0 && fim - x.curva.inicio > DIA;
    if vivo.contas.get("morpho").is_some_and(parada) && m.tx.taxa(Chave::SupMorpho, fim) > 0.0 {
        vivo.contas.shift_remove("morpho");
    }
    let sem_dados: SemDados = VERSOES.iter().filter_map(|v| Some((v.id, sem_a_taxa(v, &m.tx, &est.dolar)?))).collect();
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    for v in &VERSOES {
        let guardada = vivo.contas.shift_remove(v.id);
        if guardada.is_none() && sem_dados.contains_key(v.id) {
            continue;
        }
        let (e, novos) = m.andar(*v, guardada, &horas, fim).fechar();
        vivo.contas.insert(v.id.into(), e);
        ev.0.extend(novos.0);
    }
    for v in &DE_GARANTIA {
        let guardada = vivo.garantia.shift_remove(v.id);
        let (e, novos) = m.andar_garantia(*v, guardada, &horas_btc, fim).fechar();
        vivo.garantia.insert(v.id.into(), e);
        ev.0.extend(novos.0);
    }

    // ------------------------------------------------------------------ o teste no passado e a Evolução
    let velho = |h: &Historico| h.v != HIST_V || agora - h.em >= HIST_REFAZER;
    if est.hist.as_ref().is_none_or(velho) {
        let inicio = agora - (HIST_DIAS + 1) * DIA;
        let mut btc = l.velas(BTC, "1d", inicio - 2 * DIA, agora);
        btc.retain(|x| x.t <= agora);
        let novas = m.no_passado(&btc, inicio, &sem_dados);
        if !novas.is_empty() {
            let antes = est.hist.take().filter(|h| h.v == HIST_V);
            let (mut versoes, mut partidas) = antes.map(|h| (h.versoes, h.partidas)).unwrap_or_default();
            versoes.extend(novas); // a versão sem dados hoje fica com o teste de ontem
            partidas.extend(m.varias_partidas(&btc, inicio, &sem_dados));
            est.hist = Some(Historico { v: HIST_V, em: agora, versoes, partidas });
            m.contar_o_ano(inicio, &mut l.log);
        }
    }
    let dados = (m.diarias.as_slice(), &m.tx, &m.params);
    let evolucao = evolucao::avancar(&mut est.evolucoes, dados, (agora, exemplo), cdi, &mut l.log);

    // ------------------------------------------------------------------ a saída
    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let resumo = |r: Resumo| r.com_metricas(cdi, ano);
    let hist = est.hist.as_ref().map(|h| &h.versoes);
    let passado = |id: &str, contra: &str| -> Value {
        let Some(h) = hist.and_then(|h| h.get(id)) else { return Value::Null };
        let regua = hist.and_then(|h| h.get(contra)).map_or(&[][..], |r| &r.serie);
        let referencia = match contra {
            "cdi" => Contra::Cdi(cdi, ano),
            "ether" => Contra::Parada,
            _ => Contra::Regua(regua),
        };
        let mut x = json!(resumo(h.clone()));
        x["janelas"] = json!(janelas(&h.serie, &referencia).map(|j| j.contra(contra, nome_da_referencia(contra))));
        x
    };
    let das_partidas = est.hist.as_ref().map(|h| &h.partidas);
    let partidas = |id: &str, contra: &str| -> Option<Value> {
        let todas = das_partidas?;
        let referencia = match contra {
            "cdi" => partidas::Contra::Cdi(cdi, ano),
            "ether" => partidas::Contra::Parada,
            _ => partidas::Contra::Regua(todas.get(contra)?),
        };
        todas.get(id)?.contra(&referencia, contra, nome_da_referencia(contra))
    };
    let do_aave = VERSOES.iter().map(|v| {
        let e = vivo.contas.get(v.id);
        let contra = match v.tipo {
            Tipo::Wst if v.id == "wst1" => "ether",
            Tipo::Wst => "wst1",
            _ => "cdi",
        };
        let mut x = json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": v.risco, "alav": v.alav,
            "grupo": v.grupo, "medida": if v.tipo == Tipo::Wst { "ether" } else { "dolar" }, "contra": contra,
            "aoVivo": e.map(|e| resumo(e.curva.resumo())), "historico": passado(v.id, contra),
            "partidas": partidas(v.id, contra)});
        if let Tipo::Dolar(_, onde) = v.tipo {
            x["onde"] = json!(onde);
        }
        if let Some(motivo) = sem_dados.get(v.id).filter(|_| e.is_none()) {
            x["semDados"] = json!(motivo);
        }
        let conta = e.map(|e| Conta::do_estado(*v, &m.params, e.clone()));
        let preco = e.and_then(|e| e.p).unwrap_or(ultimo_preco);
        if let Some(es) = estresse::estresse(v, conta.as_ref(), &m.tx, fim, &m.params, preco) {
            x["estresse"] = es;
        }
        x
    });
    let pool = &est.pool_eth;
    let com_garantia = DE_GARANTIA.iter().map(|v| {
        let contra = if v.na_pool { "btc1" } else { "cdi" };
        let mut x = json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": v.risco, "alav": arred(1.0 + v.ltv, 2),
            "grupo": v.grupo, "medida": "dolar", "contra": contra,
            "aoVivo": vivo.garantia.get(v.id).map(|e| resumo(e.curva.resumo())), "historico": passado(v.id, contra),
            "partidas": partidas(v.id, contra)});
        if v.na_pool {
            let info = pool.info.as_ref();
            let da_fonte = pool.serie.as_ref().is_some_and(|s| !s.is_empty());
            x["pool"] = json!({"projeto": info.and_then(|i| i.projeto.as_ref()), "tvl": info.and_then(|i| i.tvl),
                "taxa": pool.taxa, "fonte": if da_fonte { "DefiLlama" } else { "padrão" }, "motivo": pool.motivo});
        }
        x
    });
    let versoes: Vec<Value> = do_aave.chain(com_garantia).collect();
    est.eventos = ev.em_ordem();
    let saida = json!({"frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": "wst3",
        "versoes": versoes, "eventos": est.eventos, "itens": itens(&m.tx, &m.params), "avisos": textos::AVISOS,
        "dolar": onde_rende(&series, &m.tx, &est.dolar, &sem_dados), "evolucao": evolucao,
        "config": config(&m.params, historicos.serie.contains_key(&Chave::Stake)), "erros": l.erros});
    est.taxas = Some(historicos);
    est.params = Some(m.params);
    est.vivo = vivo;
    Ok(Resultado { saida, estado: est, log: l.log })
}

fn nome_da_referencia(id: &str) -> &'static str {
    match id {
        "ether" => "o ether parado",
        "wst1" => "Só wstETH",
        "btc1" => "Só BTC no Aave",
        _ => "CDI",
    }
}

/// O motivo de uma régua de fora do Aave não poder rodar.
fn sem_a_taxa(v: &Versao, tx: &Taxas, dolar: &DepositosDeDolar) -> Option<String> {
    let Tipo::Dolar(taxa, onde) = v.tipo else { return None };
    if taxa == Chave::SupUsdc || tx.tem(taxa) {
        return None;
    }
    Some(match dolar.da(v.id).and_then(|g| g.motivo.as_ref()) {
        Some(m) => format!("Sem a taxa da {onde}: {m}"),
        None => format!("Sem a taxa da {onde} ainda."),
    })
}

/// Onde o dólar parado rende mais: agora e na média de 30 e de 365 dias.
fn onde_rende(
    series: &IndexMap<Chave, &PorDia>,
    tx: &Taxas,
    dolar: &DepositosDeDolar,
    sem_dados: &SemDados,
) -> Vec<Value> {
    let lugares = VERSOES.iter().filter_map(|v| match v.tipo {
        Tipo::Dolar(taxa, onde) => Some((v.id, taxa, onde)),
        _ => None,
    });
    lugares
        .map(|(id, taxa, onde)| {
            let dias: Vec<f64> = series.get(&taxa).map(|s| s.values().copied().collect()).unwrap_or_default();
            let dos_ultimos =
                |n: usize| (!dias.is_empty()).then(|| arred(media(&dias[dias.len().saturating_sub(n)..]), 5));
            let info = dolar.da(id).and_then(|g| g.info.as_ref());
            let fonte = if id == "usdc" { Some("Aave (GraphQL)") } else { info.and_then(|i| i.fonte.as_deref()) };
            json!({"id": id, "nome": onde, "agora": tx.agora(taxa), "media30": dos_ultimos(30),
                "media365": dos_ultimos(365), "fonte": fonte,
                "cofre": info.filter(|_| id == "morpho").and_then(|i| i.nome.as_ref()),
                "tvl": info.and_then(|i| i.tvl), "recompensa": info.and_then(|i| i.recompensa),
                "semDados": sem_dados.get(id)})
        })
        .collect()
}

/// As taxas de agora e as regras de cada moeda.
fn itens(tx: &Taxas, p: &Params) -> Value {
    let da_moeda = |nome: &str, deposito: Chave, emprestimo: Chave, r: &Reserva| {
        json!({"ativo": nome, "deposito": tx.agora(deposito), "emprestimo": tx.agora(emprestimo), "lt": r.lt,
               "bonus": r.bonus})
    };
    json!([
        {"ativo": "wstETH", "deposito": tx.agora(Chave::SupWsteth), "staking": tx.agora(Chave::Stake),
         "lt": p.emode.lt, "bonus": p.emode.bonus, "nota": "no e-mode do ether"},
        da_moeda("WETH", Chave::SupWeth, Chave::BorWeth, &p.weth),
        da_moeda("USDC", Chave::SupUsdc, Chave::BorUsdc, &p.usdc),
    ])
}

/// Os números das regras, que o app mostra.
fn config(p: &Params, com_staking: bool) -> Value {
    json!({"frequencia": "a cada 6 h (de hora em hora pelas velas)", "rede": "Base", "protocolo": "Aave v3",
        "pool": POOL, "alavMax": ALAV_MAX, "emode": p.emode, "fontesParametros": p.fontes,
        "custos": {"troca": TAXA_TROCA, "deslize": DESLIZE, "relampago": TAXA_RELAMPAGO, "gas": GAS_US},
        "stakingFonte": if com_staking { "DefiLlama (Lido)" } else { "fixo" },
        "auto": {"entra": COMPENSA.entra, "sai": COMPENSA.sai, "dispara": COMPENSA.dispara,
                 "diasEntra": COMPENSA.dias_entra, "diasSai": COMPENSA.dias_sai, "pagaDias": COMPENSA.paga_dias,
                 "ficaDias": COMPENSA.fica},
        "tendencia": {"dias": MEDIA_DIAS, "minimo": MEDIA_MIN},
        "estresse": {"juro": estresse::JURO, "desvio": estresse::DESVIO, "queda": estresse::QUEDA},
        "janelas": {"dias": janelas::DIAS, "passo": janelas::PASSO}})
}
