//! O `resumo.json` do copy trading, como o app lê.

use super::agregadas::REGRAS;
use super::consenso::{FRACAO, MINIMO as MIN_CONSENSO};
use super::estado::{Carteira, Encerrada, Estado, PorJeito, cortar};
use super::filtros::{Linha, criterios_json};
use super::jeitos::{ALAVANCAGENS, ATRASOS_MIN, CONTROLE_ATRASO, PADRAO, todos, variantes_json};
use super::risco::{MIN_OPS_MOEDA, limites_json};
use super::rodada::Regua;
use super::{ANALISAR, JANELA_HIST, contrario, passado};
use crate::conta::{CAPITAL, Cdi};
use crate::num::{arred, arred_int, decrescente, pot};
use crate::sim::ResumoCopia;
use crate::tempo::{DIA, dia_da_semana, dia_num, iso};
use crate::texto::curto;
use serde_json::{Map, Value, json};

const MAX_QUARENTENA: usize = 30;

/// Tudo, menos a Evolução e os números da rodada.
pub fn resumo(est: &Estado, agora: i64, regua: Regua) -> Value {
    let comeco = est.inicio.filter(|t| *t != 0).unwrap_or(agora);
    let de = dia_num(comeco - (JANELA_HIST + 2) * DIA);
    let mut carteiras: Vec<(f64, &String, Value)> = est
        .carteiras
        .iter()
        .map(|(e, c)| (c.ao_vivo(PADRAO).map_or(0.0, |r| r.retorno), e, carteira_json(e, c, regua)))
        .collect();
    carteiras.sort_by(|a, b| decrescente(a.0, b.0));
    let btc: Vec<(&String, f64)> = est.btc.range(iso(de)..).map(|(d, v)| (d, arred(*v, 2))).collect();
    json!({
        "inicio": est.inicio, "proximaEscolha": est.ultima_escolha.unwrap_or(agora) + 7 * DIA, "config": config_json(),
        "referencias": {"btc": btc, "cdi": indice_cdi(regua.cdi, de, dia_num(agora), regua.ano), "cdiAno": regua.ano},
        "ranking": carteiras.iter().map(|c| c.1).collect::<Vec<_>>(),
        "carteiras": carteiras.iter().map(|c| &c.2).collect::<Vec<_>>(),
        "encerradas": encerradas_json(&est.encerradas, 20), "quarentena": quarentena(est), "funil": est.funil,
        "agregadas": agregadas_json(est, regua), "passado": passado::resumo(est, regua),
        "contrario": contrario::resumo(est, agora, regua),
    })
}

fn config_json() -> Value {
    json!({"capital": CAPITAL, "alavancagens": ALAVANCAGENS, "atrasos": ATRASOS_MIN, "combos": todos(),
           "controleAtraso": CONTROLE_ATRASO, "variantes": variantes_json(), "margemFixa": 50,
           "saidas": {"dias": 3, "stop": 0.05}, "taxaLivro": 0.00015, "minOpsMoeda": MIN_OPS_MOEDA, "analisar": ANALISAR,
           "risco": limites_json(), "padrao": PADRAO, "taxa": 0.00045,
           "deslize": {"BTC": 0.0005, "ETH": 0.0005, "outras": 0.001}, "criterios": criterios_json(),
           "frequencia": "a cada 2 h", "janelaHistorico": JANELA_HIST})
}

fn carteira_json(e: &str, c: &Carteira, regua: Regua) -> Value {
    let vazia = Linha::default();
    let l = c.ranking.as_ref().unwrap_or(&vazia);
    // quem acabou de entrar ainda não tem resumo: as contas como começaram
    let das_contas =
        || -> PorJeito<ResumoCopia> { c.contas.iter().map(|(k, x)| (k.clone(), x.resumo(None, c.desde))).collect() };
    let resumo = c.resumo.clone().filter(|r| !r.is_empty()).unwrap_or_else(das_contas);
    let com_metricas = |(k, r): (String, ResumoCopia)| {
        let mut x = json!(r);
        x["metricas"] = regua.metricas(&r.serie, c.desde, r.pior_queda);
        (k, x)
    };
    let risco = c.risco.as_ref().map(|r| {
        let mut x = json!({"piorPerdaRazao": r.pior_perda_razao, "quedaLucro": r.queda_lucro, "vermelhoH": r.vermelho_h,
                           "vermelhoMoeda": r.vermelho_moeda});
        if let Some(t) = r.reavaliado {
            x["reavaliado"] = json!(t);
        }
        x
    });
    json!({"endereco": e, "curto": curto(e), "desde": c.desde, "situacao": "seguindo", "motivos": c.motivos,
           "conta": arred_int(l.conta), "pnlMes": arred_int(l.mes.pnl), "roiMes": arred(l.mes.roi, 4),
           "pnlTotal": arred_int(l.total.pnl), "medidas": c.medidas,
           "aoVivo": resumo.into_iter().map(com_metricas).collect::<Map<_, _>>(),
           "historico": c.historico.clone().unwrap_or_default(), "moedasBoas": c.moedas_boas,
           "alertas": c.risco.as_ref().map_or(&[][..], |r| &r.alertas), "risco": risco, "nota": c.nota,
           "perfil": c.perfil, "selo": c.selo()})
}

/// As `n` últimas que saíram.
pub fn encerradas_json(l: &[Encerrada], n: usize) -> Vec<Value> {
    let mut l = l.to_vec();
    cortar(&mut l, n);
    let com_curto = |x: &Encerrada| {
        let mut o = json!(x);
        o["curto"] = json!(curto(&x.endereco));
        o
    };
    l.iter().map(com_curto).collect()
}

/// As recusadas dos últimos 7 dias, as mais recentes primeiro, com o motivo e até quando ficam de fora.
fn quarentena(est: &Estado) -> Value {
    let mut l: Vec<(&String, &i64)> = est.recusadas.iter().collect();
    l.sort_by_key(|x| -x.1);
    let motivo = |e: &str| est.recusa_motivo.get(e).map_or("recusada", String::as_str);
    let lista: Vec<Value> = l
        .iter()
        .take(MAX_QUARENTENA)
        .map(|(e, t)| json!({"curto": curto(e), "ate": *t + 7 * DIA, "motivo": motivo(e)}))
        .collect();
    json!({"n": l.len(), "lista": lista})
}

fn agregadas_json(est: &Estado, regua: Regua) -> Value {
    let mut out = Map::new();
    for (id, _, nome, regra) in REGRAS {
        let Some(a) = est.agregadas.get(id).and_then(Option::as_ref) else { continue };
        let mut x = json!(a);
        (x["id"], x["nome"], x["regra"]) = (json!(id), json!(nome), json!(regra));
        x["metricas"] = regua.metricas(&a.serie, a.inicio, a.pior_queda);
        out.insert(id.into(), x);
    }
    if let Some(r) = est.consenso.as_ref().and_then(|c| c.resumo.as_ref()) {
        let mut x = json!(r);
        (x["id"], x["nome"]) = (json!("consenso"), json!("Consenso"));
        x["regra"] = json!(format!(
            "Só entra numa moeda quando {MIN_CONSENSO} ou mais carteiras seguidas estão do mesmo lado (e mais do que do outro); sai quando isso acaba. {}% da conta por moeda, 3× e 1 min.",
            arred_int(FRACAO * 100.0)
        ));
        x["metricas"] = regua.metricas(&r.conta.serie, r.conta.inicio, r.conta.pior_queda);
        out.insert("consenso".into(), x);
    }
    out.into()
}

/// O índice diário do CDI (1 no 1º dia): a série do Banco Central e, nos dias úteis depois dela, a taxa de agora.
fn indice_cdi(cdi: &Cdi, de: i64, ate: i64, ano: f64) -> Vec<(String, f64)> {
    let diaria = pot(1.0 + ano, 1.0 / 252.0) - 1.0;
    let ultimo = cdi.keys().next_back().map_or("", String::as_str);
    let mut v = 1.0;
    let ponto = |d: i64| {
        let (k, x) = (iso(d), arred(v, 6));
        match cdi.get(&k) {
            Some(taxa) => v *= 1.0 + taxa,
            None if dia_da_semana(d) < 5 && k.as_str() > ultimo => v *= 1.0 + diaria,
            None => {}
        }
        (k, x)
    };
    (de..=ate).map(ponto).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::ordinal;

    #[test]
    fn o_cdi_do_banco_central_e_depois_a_taxa() {
        let cdi = Cdi::from([("2026-12-17".to_string(), 0.01)]);
        let (de, ate) = (ordinal("2026-12-17"), ordinal("2026-12-21"));
        let x: Vec<f64> = indice_cdi(&cdi, de, ate, 0.149).into_iter().map(|p| p.1).collect();
        // quinta com a série, sexta com a taxa, sábado e domingo parados
        assert_eq!((x[0], x[1], x[3], x[4]), (1.0, 1.01, x[2], x[3]));
        assert!(x[2] > 1.01);
    }
}
