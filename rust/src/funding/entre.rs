//! A versão entre corretoras, só ao vivo e aproximada: comprado no perpétuo de uma e vendido no da outra, na mesma moeda.
//! Ganha a diferença do financiamento previsto, lido a cada rodada.

use super::dados::{deslize, moeda};
use super::versao::PorDentro;
use crate::conta::{Curva, Eventos};
use crate::num::arred;
use crate::tempo::DIA;
use crate::texto::{moeda_br, pct_br};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Entra e sai com esta diferença ao ano; troca de combinação se a outra pagar isto a mais.
pub const ENTRA: f64 = 0.08;
pub const SAI: f64 = 0.02;
pub const TROCA: f64 = 0.06;
const FICA: i64 = 3 * DIA;
/// US$ por montagem: o saque e o depósito entre as corretoras.
pub const PONTE: f64 = 1.0;
/// (chave, nome, a taxa de quem tira liquidez)
pub const CORRETORAS: [(&str, &str, f64); 3] =
    [("hl", "Hyperliquid", 0.00045), ("binance", "Binance", 0.0005), ("bybit", "Bybit", 0.00055)];
const LEITURAS: usize = 120;

/// moeda → corretora → financiamento previsto ao ano
pub type Leitura = IndexMap<String, IndexMap<String, f64>>;

fn corretora(chave: &str) -> (&'static str, f64) {
    CORRETORAS.iter().find(|c| c.0 == chave).map_or(("?", 0.0), |c| (c.1, c.2))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Combinacao {
    moeda: String,
    /// a corretora em que está comprado e a em que está vendido
    longo: String,
    curto: String,
}

impl Combinacao {
    fn diferenca(&self, l: &Leitura) -> Option<f64> {
        let d = l.get(&self.moeda)?;
        Some(d.get(&self.curto)? - d.get(&self.longo)?)
    }

    /// (taxas, deslize) de abrir ou fechar as duas pernas
    fn custo(&self, valor: f64) -> (f64, f64) {
        let taxas = corretora(&self.longo).1 + corretora(&self.curto).1;
        let tudo = valor * (taxas + 2.0 * deslize(moeda(&self.moeda).unwrap_or("")));
        (valor * taxas, tudo)
    }

    fn texto(&self) -> String {
        let (longo, curto) = (corretora(&self.longo).0, corretora(&self.curto).0);
        format!("comprado na {longo} e vendido na {curto} ({})", self.moeda)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Aberta {
    #[serde(flatten)]
    c: Combinacao,
    desde: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Acumulado {
    recebido: f64,
    pago: f64,
    trocas: f64,
    #[serde(rename = "tx")]
    taxas: f64,
    #[serde(rename = "des")]
    deslize: f64,
    ponte: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entre {
    pub curva: Curva,
    pos: Option<Aberta>,
    t: i64,
    /// a leitura que vale de `t` até a próxima rodada
    antes: Option<Leitura>,
    leituras: Vec<(i64, Leitura)>,
    acc: Acumulado,
}

impl Entre {
    pub fn nova(inicio: i64) -> Self {
        Entre {
            curva: Curva::nova(inicio),
            pos: None,
            t: inicio,
            antes: None,
            leituras: vec![],
            acc: Acumulado::default(),
        }
    }

    /// A diferença de uma combinação pela média das 2 últimas leituras (uma ruim sozinha não decide).
    fn media(&self, c: &Combinacao, agora: &Leitura) -> Option<f64> {
        let x = c.diferenca(agora)?;
        let y = self.leituras.last().and_then(|l| c.diferenca(&l.1));
        Some(y.map_or(x, |y| (x + y) / 2.0))
    }

    fn melhor(&self, agora: &Leitura) -> Option<(f64, Combinacao)> {
        let mut melhor: Option<(f64, Combinacao)> = None;
        for m in agora.keys() {
            for (longo, ..) in CORRETORAS {
                for (curto, ..) in CORRETORAS.into_iter().filter(|c| c.0 != longo) {
                    let c = Combinacao { moeda: m.clone(), longo: longo.into(), curto: curto.into() };
                    if let Some(v) = self.media(&c, agora)
                        && melhor.as_ref().is_none_or(|x| v > x.0)
                    {
                        melhor = Some((v, c));
                    }
                }
            }
        }
        melhor
    }

    /// Paga para abrir ou fechar; devolve o custo.
    fn pagar(&mut self, c: &Combinacao, patrimonio: f64, ponte: f64) -> f64 {
        let (taxas, tudo) = c.custo(patrimonio / 2.0);
        self.acc.taxas += taxas;
        self.acc.deslize += tudo - taxas;
        self.acc.ponte += ponte;
        self.curva.operou_n(tudo + ponte, 2);
        tudo + ponte
    }

    /// Anda até `agora` com a leitura anterior e decide com a de agora.
    pub fn passo(&mut self, agora: i64, leitura: Leitura, ev: &mut Eventos) {
        let mut v = if self.curva.ultimo > 0.0 { self.curva.ultimo } else { self.curva.capital };
        if let (Some(p), Some(antes)) = (&self.pos, &self.antes)
            && let Some(dif) = p.c.diferenca(antes).filter(|_| agora > self.t)
        {
            let ganho = v / 2.0 * dif * (agora - self.t) as f64 / (365 * DIA) as f64;
            v += ganho;
            *(if ganho >= 0.0 { &mut self.acc.recebido } else { &mut self.acc.pago }) += ganho.abs();
        }
        self.curva.marcar(agora, v);
        let melhor = self.melhor(&leitura);
        if let Some(p) = &self.pos {
            let atual = self.media(&p.c, &leitura).filter(|a| *a >= SAI);
            let outra = |(m, c): &(f64, Combinacao)| {
                *c != p.c && atual.is_some_and(|a| m - a >= TROCA) && agora - p.desde >= FICA
            };
            let trocar = melhor.as_ref().is_some_and(outra);
            if atual.is_none() || trocar {
                let c = p.c.clone();
                let custo = self.pagar(&c, v, 0.0);
                v -= custo;
                let mais = if trocar { " e outra combinação paga mais" } else { "" };
                let (qual, custo) = (c.texto(), moeda_br(custo));
                let texto = format!("Desmontou ({qual}): a diferença das taxas caiu{mais} (custou {custo}).");
                ev.add(agora, "saiu", texto, Some("entre"));
                self.pos = None;
                self.curva.marcar(agora, v);
            }
        }
        if let Some((dif, c)) = melhor.filter(|m| self.pos.is_none() && m.0 >= ENTRA) {
            let custo = self.pagar(&c, v, PONTE);
            v -= custo;
            self.acc.trocas += 1.0;
            let (qual, dif, custo) = (c.texto(), pct_br(dif, 1), moeda_br(custo));
            let texto = format!("Montou {qual}: a diferença prevista é de {dif} ao ano (custou {custo}).");
            ev.add(agora, "entrou", texto, Some("entre"));
            self.pos = Some(Aberta { c, desde: agora });
            self.curva.marcar(agora, v);
        }
        let dif = self.pos.as_ref().and_then(|p| p.c.diferenca(&leitura));
        self.t = agora;
        if !leitura.is_empty() {
            self.leituras.push((agora, leitura.clone()));
            let sobra = self.leituras.len().saturating_sub(LEITURAS);
            self.leituras.drain(..sobra);
            self.antes = Some(leitura);
        }
        if let Value::Object(extra) = self.extra(dif) {
            self.curva.extra = extra;
        }
    }

    fn extra(&self, dif: Option<f64>) -> Value {
        let a = &self.acc;
        let v = self.curva.ultimo;
        let por_dentro = PorDentro {
            financiamento: a.recebido - a.pago,
            recebido: a.recebido,
            pago: a.pago,
            juros: 0.0,
            taxas: a.taxas,
            deslize: a.deslize,
            reequilibrio: 0.0,
            ponte: a.ponte,
            liquidacoes: 0.0,
            resultado: v - self.curva.capital,
            ritmo: dif.map(|d| v / 2.0 * d / 365.0),
            na_aave: None,
        };
        let p = self.pos.as_ref().map(|p| &p.c);
        let dif = dif.map(|d| arred(d, 4));
        json!({"recebido": arred(a.recebido, 4), "pago": arred(a.pago, 4), "moeda": p.map(|p| &p.moeda),
               "dentro": p.is_some(), "longo": p.map(|p| corretora(&p.longo).0),
               "curto": p.map(|p| corretora(&p.curto).0), "diferencaAno": dif, "fundingAno": dif, "base": null,
               "montagens": a.trocas as i64, "leituras": self.leituras.len(), "porDentro": por_dentro.json()})
    }
}
