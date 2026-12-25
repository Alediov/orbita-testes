//! Os mercados da bolsa na corretora: quanto cobram, quanto o financiamento custa e o que o fim de semana faz com eles.

use super::textos::{NASDAQ, NVIDIA, OURO, SP500, TESLA};
use crate::fonte::{lista, numero};
use crate::num::{arred, media};
use crate::robos::conta::{NaBolsa, bolsa_fechada, taxas};
use crate::robos::mercado::{Leitor, Vela};
use crate::robos::regras::Mercado;
use crate::tempo::{DIA, HORA};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A bolsa da trade.xyz, a primeira e a maior das que rodam em cima da Hyperliquid.
const BOLSA: &str = "xyz";
pub const MERCADOS: [(&str, &str); 5] =
    [(OURO, "Ouro"), (SP500, "S&P 500"), (NASDAQ, "Nasdaq (100 maiores)"), (NVIDIA, "Nvidia"), (TESLA, "Tesla")];
/// Quem cria o mercado cobra o mesmo que a corretora: o dobro da taxa normal.
const DE_TERCEIROS: f64 = 2.0;
/// O modo de crescimento cobra um décimo.
const CRESCIMENTO: f64 = 0.1;
/// Sem a resposta da corretora.
const ALAV_PADRAO: i64 = 10;
const DIAS_FINANCIAMENTO: i64 = 30;
const DIAS_FIM_DE_SEMANA: i64 = 90;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DoMercado {
    pub alav_max: Option<i64>,
    crescimento: bool,
    preco: Option<f64>,
    /// o preço de verdade, pela fonte do mercado
    oraculo: Option<f64>,
    volume_dia: Option<f64>,
    /// contratos abertos, em dólares
    abertos: Option<f64>,
    /// a média de 30 dias, ao ano, que o comprado paga
    financiamento: Option<f64>,
    fim_de_semana: Option<FimDeSemana>,
}

/// Quanto o preço andou com a bolsa fechada e com ela aberta, em média, para qualquer lado.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FimDeSemana {
    n: usize,
    fechada: f64,
    aberta: f64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mercados {
    por_moeda: IndexMap<String, DoMercado>,
    /// quando o financiamento e os fins de semana foram medidos
    medido: Option<i64>,
}

impl DoMercado {
    fn vezes_taxa(&self) -> f64 {
        if self.crescimento { DE_TERCEIROS * CRESCIMENTO } else { DE_TERCEIROS }
    }
}

impl Mercados {
    /// Os números de agora. Sem a resposta, ficam os de antes.
    pub fn atualizar(&mut self, l: &mut Leitor, agora: i64) {
        match l.fonte.meta_da_bolsa(BOLSA) {
            Ok(r) => {
                if self.por_moeda.is_empty() {
                    l.log.push(format!("  bolsa: mercado de verdade: {}", amostra(&r)));
                }
                self.ler(&r);
                for (moeda, _) in MERCADOS.iter().filter(|x| !self.por_moeda.contains_key(x.0)) {
                    l.erros.push(format!("bolsa: {moeda} não está na lista da corretora"));
                }
            }
            Err(e) => l.erros.push(format!("bolsa: os mercados ({e}); ficam as taxas de antes")),
        }
        if agora - self.medido.unwrap_or(0) < DIA {
            return;
        }
        for (moeda, _) in MERCADOS {
            let Some(m) = self.por_moeda.get_mut(moeda) else { continue };
            if let Some(t) = l.taxas(moeda, agora - DIAS_FINANCIAMENTO * DIA, agora) {
                let horas: Vec<f64> = t.entre(0, agora).iter().map(|x| x.1).collect();
                m.financiamento = (horas.len() >= 24).then(|| arred(media(&horas) * 24.0 * 365.0, 6));
            }
            if let Some(v) = l.velas(moeda, "1h", agora - DIAS_FIM_DE_SEMANA * DIA, agora) {
                m.fim_de_semana = fins_de_semana(&v);
            }
            self.medido = Some(agora);
        }
    }

    fn ler(&mut self, r: &Value) {
        for (u, c) in lista(&r[0]["universe"]).iter().zip(lista(&r[1])) {
            let Some((moeda, _)) = MERCADOS.iter().find(|x| u["name"].as_str() == Some(x.0)) else { continue };
            let m = self.por_moeda.entry(moeda.to_string()).or_default();
            m.alav_max = numero(&u["maxLeverage"]).filter(|x| *x >= 1.0).map(|x| x as i64);
            m.crescimento = u["growthMode"].as_str() == Some("enabled");
            m.preco = numero(&c["markPx"]);
            m.oraculo = numero(&c["oraclePx"]);
            m.volume_dia = numero(&c["dayNtlVlm"]).map(|x| arred(x, 0));
            m.abertos = numero(&c["openInterest"]).zip(m.preco).map(|(q, p)| arred(q * p, 0));
        }
    }

    /// Os custos de uma moeda; None para o bitcoin, que paga a taxa normal e não fecha.
    pub fn custos(&self, moeda: &str, espera_abrir: bool) -> Option<NaBolsa> {
        MERCADOS.iter().find(|x| x.0 == moeda)?;
        let vezes_taxa = self.por_moeda.get(moeda).map_or(DE_TERCEIROS, DoMercado::vezes_taxa);
        Some(NaBolsa { vezes_taxa, espera_abrir })
    }

    pub fn alavancagens(&self) -> IndexMap<String, i64> {
        let de = |m: &str| self.por_moeda.get(m).and_then(|x| x.alav_max).unwrap_or(ALAV_PADRAO);
        MERCADOS.iter().map(|x| (x.0.to_string(), de(x.0))).collect()
    }

    /// A lista que o app mostra.
    pub fn json(&self) -> Vec<Value> {
        let um = |(moeda, nome): &(&str, &str)| {
            let m = self.por_moeda.get(*moeda)?;
            let premio = m.preco.zip(m.oraculo).filter(|x| x.1 > 0.0).map(|(p, o)| arred(p / o - 1.0, 6));
            let taxa = taxas(Mercado::Perpetuo).1 * m.vezes_taxa();
            Some(json!({"id": moeda, "nome": nome, "preco": m.preco, "premio": premio, "volumeDia": m.volume_dia,
                "abertos": m.abertos, "taxa": arred(taxa, 6), "crescimento": m.crescimento,
                "financiamentoAno": m.financiamento, "fimDeSemana": m.fim_de_semana}))
        };
        MERCADOS.iter().filter_map(um).collect()
    }
}

/// O começo da resposta, para conferir a estrutura no log da primeira rodada.
fn amostra(r: &Value) -> String {
    let n = lista(&r[0]["universe"]).len();
    format!("{n} mercados; {} · {}", r[0]["universe"][0], r[1][0]).chars().take(600).collect()
}

/// Os fins de semana inteiros das velas de 1 h e as semanas entre eles.
fn fins_de_semana(velas: &[Vela]) -> Option<FimDeSemana> {
    let (mut fechada, mut aberta) = (vec![], vec![]);
    // o preço na última mudança entre aberta e fechada; o primeiro pedaço começa no meio e fica de fora
    let mut desde: Option<f64> = None;
    for par in velas.windows(2) {
        let (antes, agora) = (bolsa_fechada(par[0].t), bolsa_fechada(par[1].t));
        if antes == agora || par[1].t - par[0].t > 2 * HORA {
            continue;
        }
        if let Some(p) = desde.replace(par[1].abre) {
            let andou = (par[1].abre / p - 1.0).abs();
            if antes { fechada.push(andou) } else { aberta.push(andou) }
        }
    }
    (fechada.len() >= 4 && !aberta.is_empty()).then(|| FimDeSemana {
        n: fechada.len(),
        fechada: arred(media(&fechada), 6),
        aberta: arred(media(&aberta), 6),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_taxa_de_cada_mercado() {
        let mut m = Mercados::default();
        m.ler(&json!([{"universe": [
                {"name": "xyz:OUTRA"}, {"name": OURO, "maxLeverage": 25}, {"name": NVIDIA, "maxLeverage": 20, "growthMode": "enabled"}]},
            [{}, {"markPx": "101", "oraclePx": "100", "openInterest": "10", "dayNtlVlm": "5.4"}, {}]]));
        let vezes = |x| m.custos(x, false).map(|c| c.vezes_taxa);
        assert_eq!((vezes(OURO), vezes(NVIDIA), vezes(TESLA), vezes("BTC")), (Some(2.0), Some(0.2), Some(2.0), None));
        assert_eq!((m.alavancagens()[OURO], m.alavancagens()[TESLA]), (25, ALAV_PADRAO));
        let j = m.json();
        assert_eq!(j.len(), 2);
        assert_eq!((&j[0]["taxa"], &j[0]["premio"], &j[0]["abertos"]), (&json!(0.0009), &json!(0.01), &json!(1010.0)));
        assert_eq!(j[1]["taxa"], json!(0.00009));
    }

    #[test]
    fn o_fim_de_semana_separado_da_semana() {
        // com a bolsa fechada sobe 0,1 por hora; aberta, 0,2
        let mut px = 100.0;
        let velas: Vec<Vela> = (0..24 * 50)
            .map(|h| {
                let (t, abre) = (h * HORA, px);
                px += if bolsa_fechada(t) { 0.1 } else { 0.2 };
                Vela { t, fim: t + HORA - 1, abre, alta: px, baixa: abre, fecho: px, volume: 1.0 }
            })
            .collect();
        let f = fins_de_semana(&velas).unwrap();
        assert_eq!(f.n, 7);
        assert!(f.aberta > 4.0 * f.fechada, "{f:?}");
        assert!(fins_de_semana(&velas[..24 * 20]).is_none());
    }
}
