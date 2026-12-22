//! Comprar aos poucos: toda semana, só na queda, ou com proteção (compra mais a cada queda e vende tudo com lucro).

use super::conta::{Conta, Ordem, Robo};
use super::regras::{Dca, Mercado, Protecao};
use crate::aave;
use crate::conta::CAPITAL;
use crate::num::{maior, menor, pot, soma};
use crate::texto::{moeda_br, num_br, pct_br, preco_br};
use serde::{Deserialize, Serialize};

const ANO: f64 = 365.0 * crate::tempo::DIA as f64;

/// O ciclo do DCA com proteção.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Ciclo {
    /// o preço da 1ª compra
    #[serde(rename = "ref")]
    inicio: f64,
    /// quantas compras de proteção já fez
    k: i64,
    /// o tamanho da 1ª compra (US$)
    #[serde(rename = "B")]
    base: f64,
    /// o patrimônio de antes
    eq0: f64,
}

/// Uma ordem do ciclo: a compra de proteção `j` ou a venda de tudo no alvo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DoCiclo {
    Compra(i64),
    Alvo,
}

impl Robo<'_> {
    // ------------------------------------------------------------------ as compras
    /// Só segurar: o dinheiro todo no 1º dia.
    pub fn comprar_tudo(&self, s: &mut Conta, t: i64, px: f64) {
        let q = self.comprar_dolares(s, s.caixa(), px, Ordem::Mercado);
        s.compras += 1;
        self.evento(s, t, "comprou", || {
            format!(
                "comprou {} {} a {} com o dinheiro todo; agora só segura.",
                num_br(q, 6),
                self.r.moeda,
                preco_br(px)
            )
        });
    }

    /// Uma das compras. `onde`: o que o evento conta entre parênteses.
    pub fn comprar_parte(&self, s: &mut Conta, d: &Dca, t: i64, px: f64, onde: &str) {
        let parte = CAPITAL / d.partes as f64;
        let ultima = s.compras + 1 >= d.partes;
        if d.caixa && s.caixa() < parte - 0.01 {
            self.tirar_da_aave(s, parte - s.caixa(), ultima);
        }
        if s.caixa() < 1.0 {
            return;
        }
        let gasto = menor(parte, s.caixa());
        self.comprar_dolares(s, gasto, px, Ordem::Mercado);
        s.compras += 1;
        if d.caixa && !s.foi_aave && !ultima {
            s.foi_aave = true;
            self.por_na_aave(s, t);
        }
        s.degraus += 1;
        let fim = if s.compras >= d.partes { "; agora só segura o bitcoin" } else { "" };
        self.evento(s, t, "comprou", || {
            format!("comprou {} de {} a {} ({onde}){fim}.", moeda_br(gasto), self.r.moeda, preco_br(px))
        });
    }

    // ------------------------------------------------------------------ o caixa na Aave
    fn por_na_aave(&self, s: &mut Conta, t: i64) {
        let v = s.caixa();
        if v <= 1.0 {
            return;
        }
        let c = aave::custo(v, true);
        s.por_caixa(0.0, s.na_aave() + maior(0.0, v - c));
        self.pagar_a_ponte(s, c);
        self.evento(s, t, "caixa", || {
            format!(
                "pôs {} no empréstimo de dólar da Aave a {} ao ano (saque, ponte e gás: {}).",
                moeda_br(v - c),
                pct_br(self.juro(t), 1),
                moeda_br(c)
            )
        });
    }

    /// Tira da Aave o que falta para `dolares` chegarem (ou `tudo`).
    fn tirar_da_aave(&self, s: &mut Conta, dolares: f64, tudo: bool) {
        let a = s.na_aave();
        if a <= 0.0 {
            return;
        }
        let v = if tudo { a } else { menor(a, (dolares + aave::VOLTA) / maior(1e-9, 1.0 - aave::PONTE)) };
        let c = aave::custo(v, false);
        let sobra = if a - v < 0.01 { 0.0 } else { a - v };
        s.por_caixa(s.caixa() + maior(0.0, v - c), sobra);
        self.pagar_a_ponte(s, c);
    }

    fn pagar_a_ponte(&self, s: &mut Conta, c: f64) {
        s.acc.ponte += c;
        s.buf.pagou(c);
    }

    /// O juro do dinheiro na Aave entre `t` e o fim da vela.
    pub fn render(&self, s: &mut Conta, t: i64, fim: i64) {
        let a = s.na_aave();
        if a <= 0.0 {
            return;
        }
        let j = a * (pot(1.0 + maior(0.0, self.juro(t)), (fim + 1 - t) as f64 / ANO) - 1.0);
        s.por_caixa(s.caixa(), a + j);
        s.acc.juros += j;
    }

    // ------------------------------------------------------------------ com proteção
    pub fn comecar_ciclo(&self, s: &mut Conta, p: &Protecao, px: f64) {
        let eq = s.patrimonio(px);
        let partes = soma((0..=p.compras).map(|j| pot(p.mult, j as f64)));
        let base = eq * self.r.alav / partes / 1.003;
        if base < 1.0 {
            return;
        }
        s.c0 = Some(s.custos_ate_aqui());
        if self.r.mercado == Mercado::Vista {
            self.comprar_dolares(s, base, px, Ordem::Mercado);
        } else {
            self.negociar(s, base / px, px, Ordem::Mercado);
        }
        s.fase = Some("ciclo".into());
        s.ciclo = Some(Ciclo { inicio: px, k: 0, base, eq0: eq });
    }

    fn ciclo_aberto(s: &Conta) -> Option<Ciclo> {
        s.ciclo.filter(|_| s.fase.as_deref() == Some("ciclo"))
    }

    /// As ordens do ciclo: (preço, é compra, qual).
    pub fn ordens_do_ciclo(&self, s: &Conta, p: &Protecao) -> Vec<(f64, bool, DoCiclo)> {
        let Some(c) = Self::ciclo_aberto(s) else { return vec![] };
        let compra = |j: i64| (c.inicio * (1.0 - p.passo * j as f64), true, DoCiclo::Compra(j));
        let alvo = s.preco_medio().map(|m| (m * (1.0 + p.alvo), false, DoCiclo::Alvo));
        (c.k + 1..=p.compras).map(compra).chain(alvo).collect()
    }

    pub fn executar_do_ciclo(&self, s: &mut Conta, p: &Protecao, ordem: DoCiclo, px: f64, t: i64) -> bool {
        let Some(c) = s.ciclo else { return false };
        let j = match ordem {
            DoCiclo::Alvo => {
                if s.posicao() <= 0.0 {
                    return false;
                }
                self.negociar(s, -s.posicao(), px, Ordem::Limite);
                let lucro = s.patrimonio(px) - c.eq0;
                s.fechou(lucro);
                s.dia.lucro += lucro;
                s.ciclos += 1;
                s.fase = Some("esperando".into());
                return true;
            }
            DoCiclo::Compra(j) => j,
        };
        let dolares = c.base * pot(p.mult, j as f64);
        if self.r.mercado == Mercado::Perpetuo {
            self.negociar(s, dolares / px, px, Ordem::Limite);
        } else if self.comprar_dolares(s, dolares, px, Ordem::Limite) <= 0.0 {
            return false;
        }
        s.ciclo = Some(Ciclo { k: c.k.max(j), ..c });
        s.compras += 1;
        if j == p.compras {
            let alvo = s.preco_medio().unwrap_or(px) * (1.0 + p.alvo);
            self.evento(s, t, "aviso", || {
                format!(
                    "usou as {} compras de proteção (queda de {}); o caixa acabou e agora espera o preço voltar a {}.",
                    p.compras,
                    pct_br(p.passo * j as f64, 0),
                    preco_br(alvo)
                )
            });
        }
        true
    }
}
