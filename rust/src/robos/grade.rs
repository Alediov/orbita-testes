//! A grade: ordens de compra abaixo do preço e de venda acima, em degraus. Fixa, recentrada, com saída ou com a largura
//! medida pela oscilação.

use super::conta::{Conta, DESLIZE, Ordem, Robo, taxas};
use super::horas::{Horas, OSCILACAO_PADRAO};
use super::regras::{Grade, Largura, Mercado, Recentra};
use crate::num::{arred, limitar, maior, menor, soma};
use crate::tempo::{DIA, dia_num, semana_num};
use crate::texto::{moeda_br, pct_br, preco_br};
use serde::{Deserialize, Serialize};

/// Com saída: fecha tudo estes degraus além da borda…
pub const SAIDA_ALEM: f64 = 1.0;
/// …e remonta depois deste tempo, com o vai e vem das últimas 24 h até este.
pub const SAIDA_ESPERA: i64 = DIA;
pub const SAIDA_CALMA: f64 = 0.04;
/// Os limites da largura pela oscilação.
pub const VOL_MIN: f64 = 0.02;
pub const VOL_MAX: f64 = 0.30;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GradeMontada {
    /// as linhas, de baixo para cima
    #[serde(rename = "L")]
    pub linhas: Vec<f64>,
    /// a quantidade de cada degrau
    q: f64,
    /// o intervalo entre a linha k e a k + 1 tem a moeda (ordem de venda em cima); vazio, ordem de compra embaixo
    pub cheio: Vec<bool>,
    /// a perna aberta de cada intervalo, esperando fechar o par
    ab: Vec<Option<Perna>>,
    centro: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Perna {
    l: Compra,
    /// o preço com a taxa e sem ela
    px: f64,
    #[serde(default)]
    raw: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Compra {
    #[serde(rename = "c")]
    Sim,
    #[serde(rename = "v")]
    Nao,
}

/// Por que lado o preço saiu da grade.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lado {
    Cima,
    Baixo,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Parada {
    desde: i64,
    motivo: String,
}

pub fn semana_de(t: i64) -> i64 {
    semana_num(dia_num(t))
}

/// `k` vezes a oscilação de um dia normal.
pub fn pela_oscilacao(horas: Option<&Horas>, t: i64) -> Option<f64> {
    horas.and_then(|h| h.oscilacao_do_dia(t))
}

impl GradeMontada {
    fn degrau(&self) -> f64 {
        self.linhas[1] - self.linhas[0]
    }

    fn borda(&self) -> (f64, f64) {
        (self.linhas[0], self.linhas[self.linhas.len() - 1])
    }
}

impl Robo<'_> {
    /// A meia-largura da grade (fração do preço).
    fn largura(&self, s: &mut Conta, g: &Grade, t: i64) -> f64 {
        match g.largura {
            Largura::Fixa(f) => f,
            Largura::Oscilacoes(k) => {
                let v = pela_oscilacao(s.hb.horas(), t);
                s.vol_dia = v.map(|v| arred(v, 6));
                limitar(k * v.unwrap_or(OSCILACAO_PADRAO), VOL_MIN, VOL_MAX)
            }
        }
    }

    /// Monta (ou remonta) a grade em volta de `px`: abaixo, ordens de compra; acima, de venda. No à vista compra a
    /// mercado a moeda das vendas; no perpétuo começa sem posição (a venda de cima abre a posição vendida).
    pub fn montar_grade(&self, s: &mut Conta, g: &Grade, px: f64, t: i64) {
        let (n, a) = (g.degraus, self.largura(s, g, t));
        let (lo, hi) = (px * (1.0 - a), px * (1.0 + a));
        let linhas: Vec<f64> = (0..=n).map(|i| lo + (hi - lo) * i as f64 / n as f64).collect();
        let meio = n / 2;
        let acima = (n - meio) as f64;
        let mut ab = vec![None; n];
        let q = if self.r.mercado == Mercado::Vista {
            let (limite, mercado) = taxas(self.r.mercado);
            let compras = soma(linhas[..meio].iter().map(|l| l * (1.0 + limite)));
            let pb = px * (1.0 + DESLIZE) * (1.0 + mercado);
            let ps = px * (1.0 - DESLIZE) * (1.0 - mercado);
            let (caixa, moeda) = (s.caixa(), s.posicao());
            let mut q = (caixa + moeda * pb) / (compras + acima * pb);
            if acima * q < moeda {
                q = (caixa + moeda * ps) / (compras + acima * ps);
            }
            q *= 0.999;
            let delta = acima * q - moeda;
            if delta.abs() * px > 0.01 {
                let res = self.negociar(s, delta, px, Ordem::Mercado);
                if delta < 0.0 {
                    s.buf.fech.push(res);
                }
            }
            let custo = s.preco_medio().unwrap_or(px) * (1.0 + mercado);
            ab[meio..].fill(Some(Perna { l: Compra::Sim, px: custo, raw: Some(px) }));
            q
        } else {
            s.patrimonio(px) * self.r.alav / (maior(meio as f64, acima) * px) * 0.999
        };
        let cheio = (0..n).map(|k| k >= meio).collect();
        s.grade = Some(GradeMontada { linhas, q, cheio, ab, centro: px });
        s.fora = None;
        s.faixa = Some(a);
        s.pico_g = Some(s.patrimonio(px));
        s.sem = Some(semana_de(t));
    }

    /// Executa a ordem do intervalo `k`. Devolve false se faltou dinheiro ou moeda.
    pub fn executar_degrau(&self, s: &mut Conta, k: usize) -> bool {
        let Some(g) = &s.grade else { return false };
        let (compra, q) = (!g.cheio[k], g.q);
        let px = g.linhas[if compra { k } else { k + 1 }];
        let vista = s.no_vista();
        let limite = taxas(self.r.mercado).0;
        let falta = if compra { s.caixa() < q * px * (1.0 + limite) - 1e-9 } else { s.posicao() < q * 0.999 };
        if vista && falta {
            return false;
        }
        let vende = if vista { menor(q, s.posicao()) } else { q };
        self.negociar(s, if compra { q } else { -vende }, px, Ordem::Limite);
        let com_taxa = if compra { px * (1.0 + limite) } else { px * (1.0 - limite) };
        let Some(g) = &mut s.grade else { return false };
        g.cheio[k] = compra;
        match g.ab[k].take() {
            None => {
                let l = if compra { Compra::Sim } else { Compra::Nao };
                g.ab[k] = Some(Perna { l, px: com_taxa, raw: Some(px) });
            }
            Some(p) => {
                let raw = p.raw.unwrap_or(p.px);
                let (lucro, sem_taxas) = match p.l {
                    Compra::Sim => (q * (com_taxa - p.px), q * (px - raw)),
                    Compra::Nao => (q * (p.px - com_taxa), q * (raw - px)),
                };
                s.acc.pares += sem_taxas;
                s.buf.fech.push(lucro);
                s.dia.lucro += lucro;
            }
        }
        s.degraus += 1;
        s.dia.n += 1;
        true
    }

    /// No fechamento da vela: a saída, a segunda-feira e se o preço saiu ou voltou.
    pub fn fechar_na_grade(&self, s: &mut Conta, g: &Grade, inicio: i64, fim: i64, c: f64) {
        if g.saida.is_some_and(|queda| self.sair_da_grade(s, queda, fim, c)) {
            return;
        }
        if g.recentra == Recentra::TodaSegunda && s.sem != Some(semana_de(fim)) {
            self.recentrar_na_semana(s, g, fim, c);
        }
        self.ver_a_borda(s, g, inicio, c);
    }

    fn ver_a_borda(&self, s: &mut Conta, g: &Grade, t: i64, c: f64) {
        let Some(m) = &s.grade else { return };
        let ((baixo, cima), degrau, antes) = (m.borda(), m.degrau(), s.fora);
        // volta para dentro só quando o preço entra um degrau inteiro (para não piscar a cada minuto na borda)
        let fora = if c > cima {
            Some(Lado::Cima)
        } else if c < baixo {
            Some(Lado::Baixo)
        } else if (antes == Some(Lado::Cima) && c > cima - degrau) || (antes == Some(Lado::Baixo) && c < baixo + degrau)
        {
            antes
        } else {
            None
        };
        if fora == antes {
            return;
        }
        if let (Some(lado), Recentra::AoSair) = (fora, g.recentra) {
            let custo = s.buf.taxas;
            self.montar_grade(s, g, c, t);
            let custo = s.buf.taxas - custo;
            let lado = if lado == Lado::Cima { "por cima" } else { "por baixo" };
            self.evento(s, t, "reequilibrou", || {
                format!(
                    "o preço saiu da grade {lado}; recentrou a grade em {} (custo de {}).",
                    preco_br(c),
                    moeda_br(custo)
                )
            });
            return;
        }
        s.fora = fora;
        let vista = s.no_vista();
        match fora {
            Some(Lado::Cima) => self.evento(s, t, "saiu", || {
                let fica = if vista {
                    "ficou tudo em dólar"
                } else {
                    "a grade ficou toda vendida (ganha só se o preço cair)"
                };
                format!("o preço saiu da grade por cima ({}): {fica}.", preco_br(c))
            }),
            Some(Lado::Baixo) => self.evento(s, t, "saiu", || {
                let fica = if vista {
                    format!("ficou tudo em {}", self.r.moeda)
                } else {
                    "a grade ficou toda comprada".into()
                };
                format!("o preço saiu da grade por baixo ({}): {fica}.", preco_br(c))
            }),
            None => {
                self.evento(s, t, "entrou", || format!("o preço voltou para dentro da grade ({}).", preco_br(c)));
            }
        }
    }

    /// Fecha tudo se o preço passou a borda por um degrau ou a conta caiu `queda` do melhor momento desde a montagem.
    fn sair_da_grade(&self, s: &mut Conta, queda: f64, t: i64, c: f64) -> bool {
        let Some(m) = &s.grade else { return false };
        let ((baixo, cima), degrau) = (m.borda(), m.degrau());
        let eq = s.patrimonio(c);
        let pico = maior(s.pico_g.filter(|x| *x != 0.0).unwrap_or(eq), eq);
        s.pico_g = Some(pico);
        let (motivo, texto) = if c > cima + SAIDA_ALEM * degrau {
            ("grade", format!("o preço passou {SAIDA_ALEM} degrau acima da grade ({})", preco_br(c)))
        } else if c < baixo - SAIDA_ALEM * degrau {
            ("grade", format!("o preço passou {SAIDA_ALEM} degrau abaixo da grade ({})", preco_br(c)))
        } else if pico > 0.0 && eq < pico * (1.0 - queda) {
            ("stop", format!("a conta caiu {} do melhor momento", pct_br(1.0 - eq / pico, 1)))
        } else {
            return false;
        };
        let custo = s.acc.das_ordens();
        if s.tem_posicao() {
            self.negociar(s, -s.posicao(), c, Ordem::Mercado);
        }
        let custo = s.acc.das_ordens() - custo;
        s.parada = Some(Parada { desde: t, motivo: motivo.into() });
        s.fora = None;
        self.com_motivo(s, t, "saiu", Some(motivo), || {
            format!("{texto}; fechou tudo (custo de {}) e espera o preço acalmar para montar de novo.", moeda_br(custo))
        });
        true
    }

    /// A grade parada volta em volta do preço, passada a espera, quando ele acalma.
    pub fn remontar(&self, s: &mut Conta, g: &Grade, t: i64, c: f64) {
        if s.parada.as_ref().is_none_or(|p| t - p.desde < SAIDA_ESPERA) {
            return;
        }
        let Some(osc) = s.hb.horas().and_then(|h| h.vai_e_vem(t, c)).filter(|o| *o <= SAIDA_CALMA) else { return };
        s.parada = None;
        self.montar_grade(s, g, c, t);
        s.remontes = Some(s.remontes.unwrap_or(0) + 1);
        self.evento(s, t, "entrou", || {
            format!(
                "o preço acalmou ({} de vai e vem em 24 h); montou a grade de novo em volta de {}.",
                pct_br(osc, 1),
                preco_br(c)
            )
        });
    }

    fn recentrar_na_semana(&self, s: &mut Conta, g: &Grade, t: i64, c: f64) {
        let custo = s.acc.das_ordens();
        self.montar_grade(s, g, c, t);
        let custo = s.acc.das_ordens() - custo;
        let (oscilacao, faixa) = (s.vol_dia, s.faixa.unwrap_or(0.0));
        self.evento(s, t, "reequilibrou", || {
            format!(
                "segunda-feira; mediu a oscilação ({} por dia) e remontou a grade com ±{} em volta de {} (custo de {}).",
                oscilacao.map_or("sem dados".into(), |v| pct_br(v, 1)),
                pct_br(faixa, 1),
                preco_br(c),
                moeda_br(custo)
            )
        });
    }
}
