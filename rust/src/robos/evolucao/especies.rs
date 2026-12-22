//! As 5 espécies dos Robôs (os genes em `especies.json`): dos genes para as regras de um robô e para o texto que o app
//! mostra embaixo do nome.

use crate::genetica::{self, Genes};
use crate::robos::mercado::moeda_conhecida;
use crate::robos::regras::*;
use crate::tempo::DIA;
use serde::Deserialize;
use serde_json::Value;

const ESPECIES: &str = include_str!("especies.json");

#[derive(Deserialize)]
pub struct Especie {
    #[serde(flatten)]
    pub genetica: genetica::Especie,
    /// as versões de hoje que começam a população; a primeira é o controle
    pub partida: Vec<Partida>,
    /// os genes como o app lê
    #[serde(skip)]
    pub genes_json: Value,
}

#[derive(Deserialize)]
pub struct Partida {
    pub de: String,
    pub nome: String,
    pub genes: Genes,
}

pub fn especies() -> Vec<Especie> {
    let ler = |v: Value| {
        let genes_json = v["genes"].clone();
        let e: Especie = serde_json::from_value(v)?;
        Ok(Especie { genes_json, ..e })
    };
    let todas: serde_json::Result<Vec<Especie>> =
        serde_json::from_str::<Vec<Value>>(ESPECIES).and_then(|l| l.into_iter().map(ler).collect());
    todas.unwrap_or_else(|e| unreachable!("especies.json: {e}"))
}

/// Os valores dos genes já reparados.
struct Valores<'a>(&'a Genes);

impl Valores<'_> {
    fn num(&self, k: &str) -> f64 {
        self.0[k].as_f64().unwrap_or(0.0)
    }

    fn int(&self, k: &str) -> usize {
        self.num(k) as usize
    }

    fn sim(&self, k: &str) -> bool {
        self.0.get(k) == Some(&Value::Bool(true))
    }

    fn texto(&self, k: &str) -> &str {
        self.0.get(k).and_then(Value::as_str).unwrap_or("")
    }

    /// Zero = sem.
    fn se_tem(&self, k: &str) -> Option<f64> {
        Some(self.num(k)).filter(|x| *x != 0.0)
    }

    fn perpetuo(&self) -> bool {
        self.texto("mercado") == "perp"
    }
}

impl Especie {
    pub fn controle(&self) -> &Partida {
        &self.partida[0]
    }

    pub fn regras(&self, genes: &Genes) -> Regras {
        let g = Valores(genes);
        let mercado = if g.perpetuo() { Mercado::Perpetuo } else { Mercado::Vista };
        let sinal = |regra, stop| {
            let lados = if g.sim("ls") { Lados::Dois } else { Lados::SoCompra };
            Jeito::Sinal(Sinal { regra, lados, stop })
        };
        let mut alav = 1.0;
        let jeito = match self.genetica.id.as_str() {
            "grade" => {
                alav = g.num("alav");
                Jeito::Grade(Grade {
                    largura: Largura::Fixa(g.num("faixa")),
                    degraus: g.int("degraus"),
                    recentra: if g.sim("recentrar") { Recentra::AoSair } else { Recentra::Nunca },
                    saida: g.sim("saida").then(|| g.num("saidaQueda")),
                })
            }
            "bandas" => {
                let filtro = g.se_tem("filtro").map(|x| x as usize);
                let regra = Regra::Bandas { media: g.int("media"), desvios: g.num("z"), filtro };
                sinal(regra, Some(g.num("stop")))
            }
            "tendencia" => sinal(Regra::Cruz { rapida: g.int("rapida"), lenta: g.int("lenta") }, g.se_tem("stop")),
            "indicadores" => sinal(indicador(&g), g.se_tem("stop")),
            "dca" if g.texto("tipo") == "martingale" => {
                alav = if g.perpetuo() { g.num("alav") } else { 1.0 };
                let (compras, mult) = (g.int("seguranca") as i64, g.num("mult"));
                Jeito::Protecao(Protecao { passo: g.num("passo"), compras, mult, alvo: g.num("alvo") })
            }
            "dca" => Jeito::Dca(Dca {
                partes: g.int("partes") as i64,
                cada: g.int("cada") as i64 * DIA,
                queda: (g.texto("tipo") == "queda").then(|| g.num("queda")),
                caixa: g.sim("caixa"),
            }),
            outra => unreachable!("espécie {outra:?}"),
        };
        Regras { mercado, moeda: moeda_conhecida(g.texto("moeda")), alav, jeito }
    }

    /// A versão em poucas palavras, com a moeda na frente quando não é o bitcoin.
    pub fn descrever(&self, genes: &Genes) -> String {
        let r = self.regras(genes);
        let t = descrever(&r, &Valores(genes));
        if r.moeda == "BTC" { t } else { format!("{} · {t}", r.moeda) }
    }
}

fn indicador(g: &Valores) -> Regra {
    match g.texto("regra") {
        "ichimoku" => Regra::Ichimoku { tenkan: g.int("tenkan"), kijun: g.int("kijun") },
        "dmi" => Regra::Dmi { periodo: g.int("dmiN"), adx: g.num("adx") },
        "vwap" => Regra::Vwap { janela: g.int("janela") },
        "kst" => Regra::Kst { prazos: g.num("kstx") },
        "chande" => Regra::Chande { velas: g.int("ckp"), oscilacoes: g.num("ckx"), suaviza: g.int("ckq") },
        "pivo" => Regra::Pivo {
            alvo: match g.texto("pivoAlvo") {
                "P" => Pivo::P,
                "R2" => Pivo::R2,
                _ => Pivo::R1,
            },
        },
        "mmalvo" => Regra::MediasComAlvo { rapida: g.int("rapida"), lenta: g.int("lenta"), alvo: g.num("alvo") },
        _ => Regra::Rsi { periodo: g.int("periodo"), baixo: g.num("baixo"), alto: g.num("alto") },
    }
}

/// 2 → "2"; 2,5 → "2,5"
fn num(x: f64) -> String {
    if (x - x.round_ties_even()).abs() < 1e-9 { format!("{x:.0}") } else { format!("{x:.1}").replace('.', ",") }
}

fn pct(x: f64) -> String {
    format!("{}%", num(x * 100.0))
}

fn descrever(r: &Regras, g: &Valores) -> String {
    let perpetuo = r.mercado == Mercado::Perpetuo;
    match r.jeito {
        Jeito::Grade(x) => {
            let mut t = format!("±{:.0}%, {} degraus", g.num("faixa") * 100.0, x.degraus);
            t += &if perpetuo { format!(", perpétuo {}×", num(r.alav)) } else { ", à vista".into() };
            if x.recentra != Recentra::Nunca {
                t += ", recentra";
            }
            x.saida.map_or(t.clone(), |q| format!("{t}, sai com −{:.0}%", q * 100.0))
        }
        Jeito::Protecao(x) => {
            let mut t = format!(
                "Com proteção: até {} compras a mais, cada uma {}× maior, a cada {} de queda; vende com {}",
                x.compras,
                num(x.mult),
                pct(x.passo),
                pct(x.alvo)
            );
            if perpetuo {
                t += &format!(", perpétuo {}×", num(r.alav));
            }
            t
        }
        Jeito::Dca(x) => {
            let ritmo = if x.cada == DIA { "todo dia".into() } else { format!("a cada {} dias", x.cada / DIA) };
            let mut t = match x.queda {
                None => format!("{} compras, {ritmo}", x.partes),
                Some(q) => format!("{} compras, só com {} de queda, no máximo 1 {ritmo}", x.partes, pct(q)),
            };
            if x.caixa {
                t += ", caixa na Aave";
            }
            t
        }
        Jeito::Sinal(x) => {
            let mut t = do_sinal(&x.regra);
            if let Some(s) = x.stop {
                t += &format!(", stop {}", pct(s));
            }
            if let Regra::Bandas { filtro: Some(h), .. } = x.regra {
                t += &format!(", só acima da média de {h} h");
            }
            if x.lados == Lados::Dois {
                t += ", dois lados";
            } else if perpetuo {
                t += ", perpétuo";
            }
            t
        }
        Jeito::Segurar => unreachable!("nenhuma espécie só segura"),
    }
}

fn do_sinal(regra: &Regra) -> String {
    match *regra {
        Regra::Bandas { media, desvios, .. } => format!("{} desvios da média de {media} h", num(desvios)),
        Regra::Cruz { rapida, lenta } => format!("Médias de {rapida} h e {lenta} h"),
        Regra::Rsi { periodo, baixo, alto } => format!("RSI de {periodo} h, {baixo}/{alto}"),
        Regra::Ichimoku { tenkan, kijun } => format!("Ichimoku {tenkan}/{kijun} h"),
        Regra::Dmi { periodo, adx } => format!("DMI de {periodo} h, ADX ≥ {adx}"),
        Regra::Vwap { janela } => format!("VWAP de {janela} h"),
        Regra::Kst { prazos } => format!("KST com prazos × {}", num(prazos)),
        Regra::Chande { velas, oscilacoes, suaviza } => format!("Chande Kroll {velas}, {}, {suaviza}", num(oscilacoes)),
        Regra::Pivo { alvo } => format!("Pivôs do S1 ao {}", alvo.nome()),
        Regra::MediasComAlvo { rapida, lenta, alvo } => format!("Médias {rapida} × {lenta} h, alvo {}", pct(alvo)),
        Regra::Rompe { .. } | Regra::Faixa { .. } => unreachable!("nenhuma espécie usa o rompimento nem a faixa"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::genetica::chave;
    use serde_json::json;

    #[test]
    fn genes_viram_regras() {
        let es = especies();
        for e in &es {
            for p in &e.partida {
                assert_eq!(chave(&e.genetica.reparar(&p.genes)), chave(&p.genes), "{}", p.de);
                e.descrever(&p.genes);
            }
        }
        let g = es[3].genetica.com(&[("regra", json!("mmalvo")), ("rapida", json!(20)), ("moeda", json!("ETH"))]);
        assert_eq!(es[3].descrever(&g), "ETH · Médias 20 × 24 h, alvo 2%, stop 1%");
        let g = es[2].genetica.com(&[("rapida", json!(70)), ("mercado", json!("perp"))]);
        assert_eq!(es[2].descrever(&g), "Médias de 70 h e 140 h, perpétuo");
    }
}
