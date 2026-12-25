//! Taxa de financiamento no papel (docs/regras/funding.md, onde a ideia e as suposições estão explicadas): compra a moeda
//! no à vista, vende a mesma quantidade no perpétuo e recebe o financiamento de hora em hora.

mod dados;
mod entre;
mod evolucao;
mod leitura;
mod passado;
mod posicao;
mod textos;
mod versao;

use crate::aave::{self, Aave};
use crate::conta::{Cdi, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::evolucao_series;
use crate::fonte::{Fonte, Relogio, Resposta};
use crate::num::arred;
use crate::partidas::{Contra, DasVersoes};
use crate::tempo::{DIA, HORA, dia_de};
use dados::{Dados, JANELA_MEDIA, MOEDAS, custo_por_lado, custos, deslize, hora_de, horas};
use entre::Entre;
use indexmap::IndexMap;
use leitura::{Leitor, Pares};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use textos::VERSOES;
use versao::{Conta, NoEstado};

const VERSAO: i64 = 1;
/// Mudou o teste no passado (versões, regras): subir para refazer na próxima rodada.
const HIST_V: i64 = 2;
const HIST_DIAS: i64 = 180;
const HIST_REFAZER: i64 = 7 * DIA;
/// Segundos que precisam sobrar na rodada para refazer o teste no passado.
const HIST_TEMPO_MIN: f64 = 300.0;
/// As velas de 1 h só vão até ~200 dias atrás.
const ALCANCE: i64 = 195 * DIA;
/// O financiamento da hora sai alguns segundos depois: não processa a hora que acabou de virar.
const FOLGA: i64 = 5 * 60_000;
const ANO_H: f64 = 24.0 * 365.0;
/// Regra do Alediov: no funding, no máximo 3×.
const ALAV_MAX: f64 = 3.0;
const CDI_PADRAO: f64 = 0.149;

/// Os limites que o teste fora da amostra varia, ao ano: a seletiva entra e sai; o rodízio troca com esta diferença.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Limites {
    entra: f64,
    sai: f64,
    dif: f64,
}

const PADRAO: Limites = Limites { entra: 0.10, sai: 0.03, dif: 0.05 };

#[derive(Clone, Copy)]
enum Regra {
    /// sempre dentro
    Fixa,
    /// só com o financiamento alto
    Seletiva,
    /// na moeda que paga mais
    Rodizio,
    /// idem, e na Aave quando nenhuma paga mais que ela
    RodizioCaixa,
    /// só se o previsto paga a ida e a volta
    Compensa,
    /// troca só com a vantagem firme
    RodizioCalmo,
}

fn ao_ano(taxa_hora: f64) -> f64 {
    taxa_hora * ANO_H
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que a rodada confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    vivo: IndexMap<String, NoEstado>,
    entre: Option<Entre>,
    hist: Option<Historico>,
    eventos: Vec<Evento>,
    pares: Pares,
    #[serde(skip_serializing_if = "Option::is_none")]
    aave: Option<Aave>,
    observatorio: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    banco_ev: Option<evolucao::Banco>,
    #[serde(skip_serializing_if = "Option::is_none")]
    evolucao: Option<evolucao_series::Estado>,
}

/// O teste no passado, refeito uma vez por semana.
#[derive(Serialize, Deserialize)]
struct Historico {
    v: i64,
    hv: i64,
    em: i64,
    de: i64,
    ate: i64,
    versoes: IndexMap<String, Resumo>,
    #[serde(default)]
    partidas: DasVersoes,
    /// o teste fora da amostra
    #[serde(default)]
    fora: Value,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a Evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `funding.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, exemplo, cdi } = entrada;
    let mut l = Leitor { fonte, log: vec![], erros: vec![] };
    let fim = hora_de(agora - FOLGA);

    let pares = l.pares();
    let contextos = l.contextos();
    let previsto = l.previstos();
    est.aave = aave::ler(l.fonte, est.aave.take(), agora, &mut l.erros, &mut l.log);

    let mut ini_vivo = est.vivo.values().map(|v| v.t).fold(fim, i64::min);
    if ini_vivo < fim - ALCANCE {
        let dias = (fim - ini_vivo) / DIA;
        l.log.push(format!(
            "  funding: {dias} dias sem rodar; só há velas de 1 h dos últimos ~200: o ao vivo pula o resto"
        ));
        ini_vivo = fim - ALCANCE;
    }
    let vale = |h: &Historico| h.v == VERSAO && h.hv == HIST_V && agora - h.em < HIST_REFAZER;
    let mut refazer = !est.hist.as_ref().is_some_and(vale);
    if refazer && relogio.restante() < HIST_TEMPO_MIN {
        let resta = relogio.restante();
        l.log.push(format!("  funding: pouco tempo na rodada ({resta:.0} s); o teste no passado fica para a próxima"));
        refazer = false;
    }
    let ini_hist = fim - HIST_DIAS * DIA;
    // sem banco, a Evolução precisa dos 180 dias uma vez
    let semear = evolucao::precisa_semear(est.banco_ev.as_ref()) && relogio.restante() >= HIST_TEMPO_MIN;
    let ini = if refazer || semear { ini_vivo.min(ini_hist) } else { ini_vivo } - (JANELA_MEDIA + 1) * HORA;
    let da_corretora = |m: &str| contextos.get(m).and_then(|c| c.0);
    let d = Dados::novo(l.precos(&pares, da_corretora, ini, agora)?, est.aave.clone());

    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    for v in &VERSOES {
        let mut c = match est.vivo.shift_remove(v.id) {
            Some(mut e) => {
                e.t = e.t.max(ini_vivo);
                Conta::do_estado(v, &d, e, PADRAO)
            }
            None => {
                let mut c = Conta::nova(v, &d, fim, PADRAO);
                c.passo(fim);
                c
            }
        };
        for t in horas(c.e.t, fim) {
            c.passo(t);
        }
        let (e, novos) = c.fechar();
        est.vivo.insert(v.id.into(), e);
        ev.0.extend(novos.0);
    }

    let mut entre = est.entre.take().unwrap_or_else(|| Entre::nova(fim));
    let com_par = previsto.iter().filter(|x| x.1.len() >= 2).map(|(m, x)| (m.clone(), x.clone())).collect();
    entre.passo(agora, com_par, &mut ev);

    if refazer {
        let primeira = MOEDAS.into_iter().filter_map(|m| d.primeira(m)).max().unwrap_or(ini_hist);
        let t0 = hora_de(ini_hist.max(primeira) + HORA - 1);
        l.log.push(format!("  funding: teste no passado refeito ({} a {})", dia_de(t0), dia_de(fim)));
        est.hist = Some(Historico {
            v: VERSAO,
            hv: HIST_V,
            em: agora,
            de: t0,
            ate: fim,
            versoes: passado::no_passado(&d, t0, fim),
            partidas: passado::varias_partidas(&d, t0, fim),
            fora: passado::fora_da_amostra(&d, t0, fim, cdi),
        });
    }

    let evolucao = evolucao::avancar(
        &mut est.banco_ev,
        &mut est.evolucao,
        &d,
        est.aave.as_ref(),
        (agora, exemplo),
        cdi,
        &mut l.log,
    );
    if let Some(obs) = l.observar(agora) {
        est.observatorio = obs;
    }

    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let resumo = |r: Resumo| r.com_metricas(cdi, ano);
    let do_passado = |id: &str| est.hist.as_ref().and_then(|h| h.versoes.get(id)).cloned().map(resumo);
    let partidas = |id: &str| {
        let p = est.hist.as_ref()?.partidas.get(id)?;
        p.contra(&Contra::Cdi(cdi, ano), "cdi", "CDI")
    };
    let versoes: Vec<Value> = VERSOES
        .iter()
        .map(|v| {
            json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": v.risco, "alav": v.alav, "grupo": v.grupo,
                   "aoVivo": resumo(est.vivo[v.id].curva.resumo()), "historico": do_passado(v.id), "partidas": partidas(v.id)})
        })
        .chain([json!({"id": "entre", "nome": "Entre corretoras", "frase": textos::FRASE_ENTRE, "risco": "médio",
                   "alav": 1, "grupo": "Entre corretoras", "aproximado": true,
                   "aoVivo": resumo(Resumo { aproximado: Some(true), ..entre.curva.resumo() }), "historico": null})])
        .collect();
    let itens: Vec<Value> = MOEDAS
        .into_iter()
        .map(|m| {
            let p = |c: &str| previsto.get(m).and_then(|x| x.get(c));
            let agora = contextos.get(m).and_then(|c| c.1);
            json!({"moeda": m, "par": pares[m], "alavMax": d.da(m).alav_max,
                   "fundingAgora": agora.map(|x| arred(ao_ano(x), 4)),
                   "media3d": d.media(m, fim, JANELA_MEDIA).map(|x| arred(ao_ano(x), 4)),
                   "binance": p("binance"), "bybit": p("bybit"), "hl": p("hl")})
        })
        .collect();
    est.eventos = ev.em_ordem();
    est.entre = Some(entre);
    est.pares = pares;
    let saida = json!({"frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": "btc1",
        "versoes": versoes, "eventos": est.eventos, "itens": itens, "avisos": textos::AVISOS,
        "foraDaAmostra": est.hist.as_ref().map(|h| &h.fora), "observatorio": est.observatorio, "evolucao": evolucao,
        "config": config(&est.pares, d.aave.as_ref().map(|_| arred(d.juro(fim), 5))), "erros": l.erros});
    Ok(Resultado { saida, estado: est, log: l.log })
}

/// Os números das regras, que o app mostra.
fn config(pares: &Pares, juro_agora: Option<f64>) -> Value {
    let por_moeda =
        |f: &dyn Fn(&str) -> f64| -> BTreeMap<&str, f64> { MOEDAS.into_iter().map(|m| (m, f(m))).collect() };
    let entra_ano = |m: &str| arred(ao_ano(2.0 * custo_por_lado(m) / versao::COMPENSA_DIAS as f64 / 24.0), 4);
    let (vista, perp) = custos("BTC");
    let taxas_entre: BTreeMap<&str, f64> = entre::CORRETORAS.into_iter().map(|c| (c.0, c.2)).collect();
    json!({"frequencia": "a cada 6 h", "moedas": MOEDAS, "pares": pares,
           "taxas": {"avista": vista.taxa, "perpetuo": perp.taxa, "deslize": por_moeda(&deslize)},
           "reequilibrio": posicao::REEQUILIBRIO, "seletiva": [PADRAO.entra, PADRAO.sai],
           "rodizio": {"semanas": 1, "diferencaAno": PADRAO.dif}, "alavMax": ALAV_MAX,
           "entre": {"entra": entre::ENTRA, "sai": entre::SAI, "troca": entre::TROCA, "taxas": taxas_entre,
                     "ponte": entre::PONTE},
           "caixa": {"juroAgora": juro_agora, "ida": aave::IDA, "volta": aave::VOLTA,
                     "ponte": aave::PONTE, "folga": versao::CAIXA_FOLGA},
           "compensa": {"dias": versao::COMPENSA_DIAS, "ficaDias": versao::COMPENSA_FICA / DIA,
                        "previstoHoras": versao::COMPENSA_PREVISTO_H, "entraAno": por_moeda(&entra_ano)},
           "calmo": {"dias": versao::CALMO_DIAS, "pagaDias": versao::CALMO_PAGA_DIAS, "diferencaAno": PADRAO.dif},
           "foraDaAmostra": {"seletiva": passado::GRADE_SELETIVA, "rodizio": passado::GRADE_RODIZIO,
                             "treinoDias": passado::TREINO / DIA}})
}
