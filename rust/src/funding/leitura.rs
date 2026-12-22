//! O que o Funding lê das APIs: os pares do à vista, a alavancagem máxima, o financiamento previsto, o juro da Aave, as
//! velas e as taxas, e o observatório das moedas fora da lista.

use super::ao_ano;
use super::dados::{Aave, DaMoeda, Dados, MOEDAS, Velas, ler_taxas};
use super::entre::Leitura;
use crate::fonte::{Erro, Fonte, Resposta, inteiro, lista, numero, texto};
use crate::num::{arred, arred_int, decrescente, soma};
use crate::tempo::{DIA, HORA};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::HashMap;

/// moeda, o nome do à vista dela na corretora e o par conhecido
const VISTA: [(&str, &str, &str); 4] =
    [("BTC", "UBTC", "@142"), ("ETH", "UETH", "@151"), ("SOL", "USOL", "@156"), ("HYPE", "HYPE", "@107")];
const POOL: &str = "0xA238Dd80C259a72e81d7e4664a9801593F98d1c5";
const USDC: &str = "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913";
const BASE: i64 = 8453;

// o observatório
const OBS_VOLUME: f64 = 5_000_000.0;
const OBS_CANDIDATAS: usize = 12;
const OBS_MOSTRAR: usize = 5;
const OBS_DIAS: i64 = 14;
/// "alta": a média do dia acima disto ao ano
const OBS_ALTA: f64 = 0.10;

pub type Pares = IndexMap<String, String>;

/// Uma lista de dois itens ("os nomes" e "os números").
fn dois(r: &Value) -> Resposta<(&Value, &[Value])> {
    match r.as_array().map(Vec::as_slice) {
        Some([meta, numeros]) => Ok((meta, lista(numeros))),
        _ => Err(Erro("resposta em formato desconhecido".into())),
    }
}

/// O par à vista de cada moeda (o de maior volume contra o USDC).
fn pares_da_corretora(r: &Value) -> Resposta<HashMap<&'static str, String>> {
    let (meta, numeros) = dois(r)?;
    let nomes: IndexMap<i64, &str> = lista(&meta["tokens"])
        .iter()
        .enumerate()
        .map(|(i, t)| (inteiro(&t["index"]).unwrap_or(i as i64), t["name"].as_str().unwrap_or("")))
        .collect();
    let usdc = nomes.iter().find(|x| *x.1 == "USDC").map_or(0, |x| *x.0);
    let volume = |nome: &str, pos: usize| {
        let do_par = numeros.iter().rev().find(|c| texto(&c["coin"]) == Some(nome));
        let sem_nome = || numeros.get(pos).filter(|c| texto(&c["coin"]).is_none());
        do_par.or_else(sem_nome).and_then(|c| numero(&c["dayNtlVlm"])).unwrap_or(0.0)
    };
    let mut achados: HashMap<&'static str, (String, f64)> = HashMap::new();
    for (pos, u) in lista(&meta["universe"]).iter().enumerate() {
        let [base, contra] = lista(&u["tokens"]) else { continue };
        if inteiro(contra) != Some(usdc) {
            continue;
        }
        let base = inteiro(base).and_then(|b| nomes.get(&b));
        let Some((m, ..)) = VISTA.iter().find(|x| base == Some(&x.1)) else { continue };
        let Some(nome) = texto(&u["name"]) else { continue };
        let v = volume(nome, pos);
        if achados.get(m).is_none_or(|x| v > x.1) {
            achados.insert(m, (nome.into(), v));
        }
    }
    Ok(achados.into_iter().map(|(m, x)| (m, x.0)).collect())
}

pub struct Leitor<'a> {
    pub fonte: &'a mut dyn Fonte,
    pub log: Vec<String>,
    pub erros: Vec<String>,
}

impl Leitor<'_> {
    /// O par à vista de cada moeda; na falha, os conhecidos.
    pub fn pares(&mut self) -> Pares {
        let achados = self.fonte.spot_meta_e_contextos().and_then(|r| pares_da_corretora(&r));
        let da_lista = |m: &str| VISTA.iter().find(|x| x.0 == m).map_or("", |x| x.2);
        let achados = match achados {
            Ok(achados) => {
                let falta: Vec<&str> = MOEDAS.into_iter().filter(|m| !achados.contains_key(m)).collect();
                if !falta.is_empty() {
                    let usa: Vec<&str> = falta.iter().map(|m| da_lista(m)).collect();
                    let (falta, usa) = (falta.join(", "), usa.join(", "));
                    self.log.push(format!("  funding: par à vista não achado para {falta}; usando {usa}"));
                }
                achados
            }
            Err(e) => {
                self.erros.push(format!("pares do à vista: {e}"));
                self.log.push(format!("  funding: pares do à vista ({e}); usando os conhecidos"));
                HashMap::new()
            }
        };
        VISTA
            .iter()
            .map(|(m, _, par)| ((*m).into(), achados.get(m).cloned().unwrap_or_else(|| (*par).into())))
            .collect()
    }

    /// moeda → (alavancagem máxima, financiamento de agora)
    pub fn contextos(&mut self) -> HashMap<&'static str, (Option<i64>, Option<f64>)> {
        let mut out = HashMap::new();
        let r = self.fonte.meta_e_contextos();
        match r.as_ref().map_err(Clone::clone).and_then(dois) {
            Ok((meta, numeros)) => {
                for (u, c) in lista(&meta["universe"]).iter().zip(numeros) {
                    if let Some(m) = MOEDAS.into_iter().find(|m| u["name"].as_str() == Some(m)) {
                        let max = numero(&u["maxLeverage"]).map(|x| x as i64).filter(|x| *x != 0);
                        out.insert(m, (max, numero(&c["funding"])));
                    }
                }
            }
            Err(e) => self.erros.push(format!("contextos do perpétuo: {e}")),
        }
        out
    }

    /// O financiamento previsto das 3 corretoras, ao ano.
    pub fn previstos(&mut self) -> Leitura {
        let r = match self.fonte.funding_previsto() {
            Ok(r) => r,
            Err(e) => {
                self.erros.push(format!("financiamento previsto: {e}"));
                return Leitura::new();
            }
        };
        let ano = |par: &Value| {
            let corretora = match par[0].as_str()? {
                "HlPerp" => "hl",
                "BinPerp" => "binance",
                "BybitPerp" => "bybit",
                _ => return None,
            };
            let horas = numero(&par[1]["fundingIntervalHours"]).filter(|h| *h != 0.0).unwrap_or(1.0);
            Some((corretora.to_string(), arred(ao_ano(numero(&par[1]["fundingRate"])? / horas), 4)))
        };
        let da_moeda = |m: &str| {
            let item = lista(&r).iter().rev().find(|x| x[0].as_str() == Some(m))?;
            Some((m.to_string(), lista(&item[1]).iter().filter_map(ano).collect()))
        };
        MOEDAS.into_iter().filter_map(da_moeda).collect()
    }

    /// O juro de depósito de USDC na Aave v3 da Base (o histórico de 1 ano e o de agora); na falha, o que estava
    /// guardado.
    pub fn aave(&mut self, guardado: Option<Aave>, agora: i64) -> Option<Aave> {
        let consulta = format!(
            r#"{{ supplyAPYHistory(request:{{market:"{POOL}", underlyingToken:"{USDC}", window: LAST_YEAR, chainId: {BASE}}}) {{ date avgRate {{ value }} }} }}"#
        );
        let historico = match self.fonte.aave(&consulta) {
            Ok(d) => d,
            Err(e) => {
                self.erros.push(format!("Aave: {e}"));
                let fica = if guardado.is_some() { "fica o da rodada anterior" } else { "o caixa rende 0" };
                self.log.push(format!("  funding: juro da Aave ({e}); {fica}"));
                return guardado;
            }
        };
        // a taxa vem em fração; acima de 1,5 só pode estar em %
        let taxa = |v: &Value| numero(v).map(|v| if v > 1.5 { v / 100.0 } else { v });
        let serie: std::collections::BTreeMap<String, f64> = lista(&historico["supplyAPYHistory"])
            .iter()
            .filter_map(|x| Some((texto(&x["date"])?.get(..10)?.to_string(), taxa(&x["avgRate"]["value"])?)))
            .collect();
        let consulta = format!(
            "{{ markets(request:{{chainIds:[{BASE}]}}) {{ name address reserves {{ underlyingToken {{ symbol }} supplyInfo {{ apy {{ value }} }} borrowInfo {{ apy {{ value }} }} }} }} }}"
        );
        let atual = match self.fonte.aave(&consulta) {
            Ok(d) => {
                let mercados = lista(&d["markets"]);
                let do_pool = |m: &&Value| m["address"].as_str().is_some_and(|a| a.eq_ignore_ascii_case(POOL));
                let da_base = |m: &&Value| m["name"].as_str().is_some_and(|n| n.contains("Base"));
                let m = mercados.iter().find(do_pool).or_else(|| mercados.iter().find(da_base)).or(mercados.first());
                let reservas = m.map_or(&[][..], |m| lista(&m["reserves"]));
                let usdc = reservas.iter().rfind(|r| r["underlyingToken"]["symbol"].as_str() == Some("USDC"));
                usdc.and_then(|r| taxa(&r["supplyInfo"]["apy"]["value"]))
            }
            Err(e) => {
                self.erros.push(format!("Aave agora: {e}"));
                None
            }
        };
        let Some(ultima) = serie.values().next_back().copied() else {
            self.erros.push("Aave: histórico do USDC vazio".into());
            return guardado;
        };
        Some(Aave { em: agora, atual: atual.or(Some(ultima)), serie })
    }

    /// As velas de 1 h e o financiamento das 4 moedas. Sem o perpétuo ou o financiamento a rodada para; sem o à vista,
    /// vale o preço do perpétuo.
    pub fn precos(
        &mut self,
        pares: &Pares,
        alav_max: impl Fn(&str) -> Option<i64>,
        ini: i64,
        fim: i64,
    ) -> Resposta<HashMap<&'static str, DaMoeda>> {
        let mut out = HashMap::new();
        for m in MOEDAS {
            let perp = Velas::ler(&self.fonte.velas(m, "1h", ini, fim)?);
            let taxas = ler_taxas(&self.fonte.financiamento(m, ini, fim)?);
            let par = &pares[m];
            let spot = self.fonte.velas(par, "1h", ini, fim).unwrap_or_else(|e| {
                self.erros.push(format!("velas do à vista de {m} ({par}): {e}"));
                vec![json!(null)]
            });
            if spot.is_empty() {
                self.log.push(format!("  funding: sem velas do à vista {par} ({m}); usando o perpétuo"));
            }
            let spot = Velas::ler(&spot);
            out.insert(m, DaMoeda { perp, spot, taxas, alav_max: Dados::alav_max(m, alav_max(m)) });
        }
        Ok(out)
    }

    /// Só observando, sem conta: entre as moedas fora da lista com volume, as de maior financiamento de 7 dias.
    pub fn observar(&mut self, agora: i64) -> Option<Value> {
        let r = self.fonte.meta_e_contextos();
        let (meta, numeros) = match r.as_ref().map_err(Clone::clone).and_then(dois) {
            Ok(x) => x,
            Err(e) => {
                self.erros.push(format!("observatório: {e}"));
                return None;
            }
        };
        let mut candidatas: Vec<Candidata> =
            lista(&meta["universe"]).iter().zip(numeros).filter_map(|(u, c)| Candidata::ler(u, c)).collect();
        let total = candidatas.len();
        candidatas.sort_by(|a, b| decrescente(a.agora, b.agora));
        candidatas.truncate(OBS_CANDIDATAS);
        let mut out: Vec<(f64, Value)> = vec![];
        for c in &candidatas {
            match self.fonte.financiamento(&c.moeda, agora - OBS_DIAS * DIA, agora) {
                Ok(h) => out.extend(c.medir(&ler_taxas(&h).into_iter().collect::<Vec<_>>())),
                Err(e) => self.erros.push(format!("observatório {}: {e}", c.moeda)),
            }
        }
        out.sort_by(|a, b| decrescente(a.0, b.0));
        if out.is_empty() && total > 0 {
            self.log.push("  funding: observatório sem histórico das candidatas".into());
        }
        let moedas: Vec<&Value> = out.iter().take(OBS_MOSTRAR).map(|x| &x.1).collect();
        Some(json!({"em": agora, "moedas": moedas, "candidatas": total, "lidas": out.len(),
            "criterio": {"volumeMin": OBS_VOLUME as i64, "candidatas": OBS_CANDIDATAS, "dias": OBS_DIAS,
                         "alta": OBS_ALTA, "mostrar": OBS_MOSTRAR},
            "nota": "Só observando: nenhuma conta, nem no papel. Moedas pequenas têm financiamento alto porque são arriscadas: o preço pula, a fila de ordens é curta e muitas nem têm à vista para montar as duas pernas."}))
    }
}

/// Uma moeda do observatório.
struct Candidata {
    moeda: String,
    agora: f64,
    volume: f64,
    alav_max: Option<i64>,
    aberto: f64,
}

impl Candidata {
    fn ler(u: &Value, c: &Value) -> Option<Self> {
        let moeda = texto(&u["name"]).filter(|n| !MOEDAS.contains(n))?;
        if u["isDelisted"].as_bool() == Some(true) {
            return None;
        }
        let n = |k: &str| numero(&c[k]).unwrap_or(0.0);
        Some(Candidata {
            moeda: moeda.into(),
            agora: numero(&c["funding"])?,
            volume: Some(n("dayNtlVlm")).filter(|v| *v >= OBS_VOLUME)?,
            alav_max: numero(&u["maxLeverage"]).map(|x| x as i64).filter(|x| *x != 0),
            aberto: n("openInterest") * n("markPx"),
        })
    }

    /// (a média de 7 dias, os números), com pelo menos 3 dias de taxas (hora, taxa) em ordem.
    fn medir(&self, taxas: &[(i64, f64)]) -> Option<(f64, Value)> {
        if taxas.len() < 72 {
            return None;
        }
        let (primeira, ultima) = (taxas[0].0, taxas[taxas.len() - 1].0);
        let entre =
            |de: i64, ate: i64| -> Vec<f64> { taxas.iter().filter(|x| de < x.0 && x.0 <= ate).map(|x| x.1).collect() };
        let media = |vs: &[f64]| ao_ano(soma(vs.iter().copied()) / vs.len() as f64);
        let (tres, sete) = (entre(ultima - 3 * DIA, ultima), entre(ultima - 7 * DIA, ultima));
        // há quantos dias seguidos, de trás para a frente, a média do dia está alta
        let (mut dias, mut fim) = (0, ultima);
        while fim - DIA >= primeira - HORA {
            let dia = entre(fim - DIA, fim);
            if dia.len() < 12 || media(&dia) <= OBS_ALTA {
                break;
            }
            dias += 1;
            fim -= DIA;
        }
        let ano7 = arred(media(&sete), 4);
        let negativas = sete.iter().filter(|x| **x < 0.0).count() as f64 / sete.len() as f64;
        let v = json!({"moeda": self.moeda, "ano3d": arred(media(&tres), 4), "ano7d": ano7,
            "agora": arred(ao_ano(self.agora), 4), "volumeDia": arred_int(self.volume),
            "oi": (self.aberto != 0.0).then(|| arred_int(self.aberto)), "alavMax": self.alav_max, "altaDias": dias,
            "altaDesde": (dias > 0).then(|| ultima - dias * DIA + HORA), "altaTodoPeriodo": dias >= OBS_DIAS - 1,
            "negativas7d": arred(negativas, 3)});
        Some((ano7, v))
    }
}
