//! O ouro, os índices e as ações que a Hyperliquid negocia 24 horas por dia, com as tendências dos Robôs.
//! Regras e porquês em docs/regras/bolsa.md.

mod mercados;
mod mistura;
mod textos;

use crate::conta::{CAPITAL, Cdi, Curva, Evento, Eventos, cdi_ano_da_serie};
use crate::fonte::{Fonte, Relogio, Resposta};
use crate::janelas;
use crate::num::arred;
use crate::partidas::{Contra, Partidas};
use crate::robos::conta::{DESLIZE, DESLIZE_FECHADA, bolsa_fechada, taxas};
use crate::robos::mercado::{Leitor, alavancagem_conhecida};
use crate::robos::regras::Mercado;
use crate::robos::{HIST_DIAS, Historico, Mundo, Vivo, versao_json};
use crate::tempo::{dia_num, ms_do_dia, ordinal};
use crate::texto::moeda_br;
use mercados::Mercados;
use mistura::{Parte, misturar};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use textos::{ESPERAM_ABRIR, GRUPO_MISTURA, MISTURAS, Mistura, VERSOES};

const CDI_PADRAO: f64 = 0.149;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    /// a versão do formato, que a rodada confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    mercados: Mercados,
    vivo: Vivo,
    #[serde(skip_serializing_if = "Historico::vazio")]
    hist: Historico,
    eventos: Vec<Evento>,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `bolsa.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, cdi } = entrada;
    let mut l = Leitor { forma: "bolsa", fonte, log: vec![], erros: vec![], falhas: vec![], sucessos: 0 };
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    est.mercados.atualizar(&mut l, agora);
    let mut alav_max = est.mercados.alavancagens();
    alav_max.insert("BTC".into(), alavancagem_conhecida("BTC"));
    let custos = |v: &crate::robos::textos::Versao| {
        Some((v.id, est.mercados.custos(v.regras.moeda, ESPERAM_ABRIR.contains(&v.id))?))
    };
    let m = Mundo {
        forma: "bolsa",
        versoes: &VERSOES,
        agora,
        pares: Default::default(),
        alav_max,
        aave: None,
        bolsa: VERSOES.iter().filter_map(custos).collect(),
        nota: textos::NOTA,
    };

    let estreia = est.vivo.is_empty();
    m.andar(&mut est.vivo, &mut l, &mut ev);
    est.hist.atualizar(&m, &mut l, relogio);
    l.conferir()?;
    if estreia {
        for x in &MISTURAS {
            let texto = format!("{}: começou ao vivo com {} fictícios.", x.nome, moeda_br(CAPITAL));
            ev.add(agora, "abriu", texto, Some(x.id));
        }
    }

    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let misturas = MISTURAS.iter().map(|x| mistura_json(x, &est, &m, cdi, ano));
    let mut versoes: Vec<Value> = misturas.collect();
    versoes.extend(VERSOES.iter().map(|v| versao_json(v, &mut est.vivo, &est.hist, &m, cdi, ano)));
    est.eventos = ev.em_ordem();
    let saida = json!({"frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": "mixrompe",
        "versoes": versoes, "eventos": est.eventos, "itens": [], "avisos": textos::AVISOS,
        "mercados": est.mercados.json(), "fechada": bolsa_fechada(agora), "config": config(), "erros": l.erros});
    Ok(Resultado { saida, estado: est, log: l.log })
}

/// Quanto custa trocar um dólar de cada parte (a segunda é dia de bolsa aberta).
fn custo(m: &Mundo, id: &str) -> f64 {
    taxas(Mercado::Perpetuo).1 * m.bolsa.get(id).map_or(1.0, |b| b.vezes_taxa) + DESLIZE
}

/// As misturas saem das séries das partes, refeitas a cada rodada: não têm estado.
fn mistura_json(x: &Mistura, est: &Estado, m: &Mundo, cdi: &Cdi, ano: f64) -> Value {
    let curvas = x.partes.map(|id| &est.vivo[id].curva);
    let vivas = x.partes.map(|id| Parte::nova(est.vivo[id].curva.serie.iter().map(|p| (p.0, *p.1)), custo(m, id)));
    let inicio = curvas.iter().map(|c| c.inicio).max().unwrap_or(m.agora);
    let ate = curvas.iter().map(|c| c.t).min().unwrap_or(m.agora).max(inicio);
    let ao_vivo = misturar(&vivas, inicio, ate).unwrap_or_else(|| Curva::nova(inicio));
    let mut out = json!({"id": x.id, "nome": x.nome, "frase": x.frase, "risco": "médio", "alav": 1.0,
        "grupo": GRUPO_MISTURA, "moeda": "Ouro, Nasdaq e BTC", "aoVivo": ao_vivo.resumo().com_metricas(cdi, ano),
        "historico": null});
    let antes: Option<Vec<_>> = x.partes.iter().map(|id| est.hist.contas.get(*id)).collect();
    let Some(antes) = antes else { return out };
    let partes: Vec<Parte> = antes
        .iter()
        .zip(x.partes)
        .map(|(h, id)| Parte::nova(h.serie.iter().map(|p| (&p.0, p.1)), custo(m, id)))
        .collect();
    // o dia do começo e o do fim, em que todas já existiam e ainda existem
    let ini = antes.iter().map(|h| h.inicio).max().unwrap_or(0);
    let fim = antes.iter().filter_map(|h| Some(ordinal(&h.serie.last()?.0))).min().map_or(ini, ms_do_dia);
    if let Some(c) = misturar(&partes, ini, fim) {
        let mut h = c.resumo().no_periodo(ini, fim, true);
        h.nota = Some(textos::NOTA.into());
        let janelas = janelas::janelas(&h.serie, &janelas::Contra::Cdi(cdi, ano)).map(|j| j.contra_cdi());
        out["historico"] = json!(h.com_metricas(cdi, ano));
        out["historico"]["janelas"] = json!(janelas);
    }
    let p = Partidas::jogar(ini, fim, |a, b| {
        // o fim da partida é o fim do dia de antes
        let ultimo = ms_do_dia(dia_num(b) - 1).max(a);
        Some(arred(misturar(&partes, a, ultimo)?.ultimo / CAPITAL - 1.0, 5))
    });
    out["partidas"] = json!(p.contra(&Contra::Cdi(cdi, ano), "cdi", "CDI"));
    out
}

/// Os números das regras, que o app mostra.
fn config() -> Value {
    json!({"frequencia": "a cada 6 h", "alavMax": 1.0, "velas": {"aoVivo": "1m", "historico": "1h"},
           "historicoDias": HIST_DIAS, "deslize": DESLIZE, "deslizeFechada": DESLIZE * DESLIZE_FECHADA})
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::hl::de_mentira::{Folgado, corretora};
    use crate::tempo::{DIA, HORA};
    use textos::*;

    /// O ouro sobe sem parar, a Tesla cai, os outros ficam parados com um vai e vem.
    fn preco(moeda: &str, t: i64) -> f64 {
        let dias = t as f64 / DIA as f64 - 20_000.0;
        match moeda {
            OURO => 1000.0 * 1.002f64.powf(dias),
            TESLA => 1000.0 * 0.998f64.powf(dias),
            _ => 100.0 + (dias * 0.7).sin(),
        }
    }

    fn responder(c: &Value) -> Value {
        match c["type"].as_str() {
            Some("metaAndAssetCtxs") => {
                assert_eq!(c["dex"], "xyz");
                let u: Vec<Value> =
                    mercados::MERCADOS.iter().map(|x| json!({"name": x.0, "maxLeverage": 20})).collect();
                json!([{"universe": u}, vec![json!({"markPx": "10", "oraclePx": "10"}); 5]])
            }
            Some("candleSnapshot") => {
                let r = &c["req"];
                let passo = match r["interval"].as_str().unwrap() {
                    "1m" => 60_000,
                    "5m" => 300_000,
                    "15m" => 900_000,
                    _ => HORA,
                };
                let (de, ate) = (r["startTime"].as_i64().unwrap(), r["endTime"].as_i64().unwrap());
                let moeda = r["coin"].as_str().unwrap();
                let vela = |k: i64| {
                    let (a, b) = (preco(moeda, k * passo), preco(moeda, (k + 1) * passo));
                    json!({"t": k * passo, "o": a, "c": b, "h": a.max(b), "l": a.min(b), "v": "1"})
                };
                (de.div_euclid(passo)..=ate / passo).take(6000).map(vela).collect()
            }
            _ => json!([]),
        }
    }

    #[test]
    fn uma_rodada_inteira_e_a_seguinte() {
        let agora = 20_800 * DIA + 5 * HORA;
        let cdi = Cdi::new();
        let r = rodar(Entrada { estado: Estado::default(), agora, cdi: &cdi }, &mut corretora(responder), &mut Folgado);
        let r = r.unwrap();
        let versoes = r.saida["versoes"].as_array().unwrap();
        assert_eq!(versoes.len(), VERSOES.len() + MISTURAS.len());
        let da = |saida: &Value, id: &str| -> Value {
            saida["versoes"].as_array().unwrap().iter().find(|v| v["id"] == id).unwrap().clone()
        };
        let passado = |id: &str| da(&r.saida, id)["historico"]["retorno"].as_f64().unwrap();
        // 180 dias a 0,2%: +43%, menos a taxa e o deslize; a mistura fica com um terço disso
        assert!((passado("ouro") - 0.43).abs() < 0.01 && passado("tesla") < -0.25, "{}", passado("ouro"));
        assert!((0.08..0.2).contains(&passado("mixseg")), "{}", passado("mixseg"));
        assert!(da(&r.saida, "mixseg")["partidas"]["n"].as_i64().unwrap() > 100);

        let estado = serde_json::from_value(serde_json::to_value(r.estado).unwrap()).unwrap();
        let agora = agora + 3 * DIA;
        let r = rodar(Entrada { estado, agora, cdi: &cdi }, &mut corretora(responder), &mut Folgado).unwrap();
        let vivo = |id: &str| da(&r.saida, id)["aoVivo"]["retorno"].as_f64().unwrap();
        // 3 dias a 0,2%, menos a compra num domingo (0,09% de taxa e 0,15% de deslize)
        assert!((vivo("ouro") - 0.0036).abs() < 0.0002 && vivo("tesla") < 0.0, "{}", vivo("ouro"));
        let das_partes = (vivo("ouro") + vivo("nasdaq") + vivo("btcseg")) / 3.0;
        assert!((vivo("mixseg") - das_partes).abs() < 1e-3, "{} {das_partes}", vivo("mixseg"));
        assert_eq!(r.saida["mercados"].as_array().unwrap().len(), 5);
        assert!(r.saida["erros"].as_array().unwrap().is_empty(), "{}", r.saida["erros"]);
    }

    #[test]
    fn a_bolsa_fecha_de_sexta_a_domingo() {
        let as_ = |s: &str| bolsa_fechada(crate::tempo::instante_iso(s).unwrap());
        assert!(!as_("2026-12-25T21:59:00Z") && as_("2026-12-25T22:00:00Z"));
        assert!(as_("2026-12-27T22:59:00Z") && !as_("2026-12-27T23:00:00Z"));
    }
}
