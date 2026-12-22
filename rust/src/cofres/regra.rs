//! A regra da escolha: os números de cada cofre, quem passa, a nota, a constância e os sinais de saída.

use super::dados::{Linha, interp, valor_em};
use super::estado::NaLista;
use super::{HLP, IDADE_MIN_DIAS, PARTE_LIDER_MIN, QUEDA_MAX, TVL_MIN};
use crate::num::{limitar, maior, menor, ou, pot, soma};
use crate::tempo::DIA;
use crate::texto::{dinheiro_curto, pct_br};
use indexmap::IndexMap;
use std::collections::HashSet;

/// Os sinais de saída: o TVL caiu 30% em 7 dias.
pub const SINAL_TVL: f64 = 0.30;
/// A janela (dias) da constância.
pub const CONST_DIAS: i64 = 90;
/// A constância recusa o cofre em que um só dia fez mais da metade do lucro.
pub const CONST_MAIOR_DIA: f64 = 0.5;
/// O escolhido fica pelo menos 4 semanas.
pub const FICA: i64 = 28 * DIA;

/// Os números da cota até um instante.
#[derive(Clone, Copy, Debug)]
pub struct Medidas {
    pub lucro_mes: f64,
    pub lucro_total: f64,
    pub lucro_semana: f64,
    pub pior_queda: f64,
    pub idade_dias: f64,
    pub tvl: f64,
    pub nota: f64,
}

/// A nota: rende bem caindo pouco. (0,6 × mês × 12 + 0,4 × ano) ÷ (pior queda + 5%), com um bônus pequeno pelo tamanho.
pub fn nota(lucro_mes: f64, lucro_total: f64, idade_dias: f64, pior_queda: f64, tvl: f64) -> f64 {
    let ano = if lucro_total > -1.0 { pot(1.0 + lucro_total, 365.0 / maior(idade_dias, 30.0)) - 1.0 } else { -1.0 };
    let bonus = menor(1.4, maior(1.0, 1.0 + 0.1 * (maior(tvl, 1.0) / TVL_MIN).log10()));
    (0.6 * limitar(lucro_mes * 12.0, -1.0, 3.0) + 0.4 * limitar(ano, -1.0, 3.0)) / (pior_queda + 0.05) * bonus
}

/// None com menos de 2 pontos até `t`. Sem `tvl`, vale o do patrimônio em `t`.
pub fn medidas(s: &[(i64, f64)], av: &[(i64, f64)], criado: Option<i64>, t: i64, tvl: Option<f64>) -> Option<Medidas> {
    let pts = &s[..s.partition_point(|p| p.0 <= t)];
    let [primeiro, .., ultimo] = pts else { return None };
    let i_0 = primeiro.1;
    let i_m = ou(interp(s, t - 30 * DIA), i_0);
    let i_s = ou(interp(s, t - 7 * DIA), i_0);
    let i_t = ou(interp(s, t), ultimo.1);
    let (mut pico, mut queda) = (0.0, 0.0);
    for p in pts {
        pico = maior(pico, p.1);
        if pico > 0.0 {
            queda = maior(queda, 1.0 - p.1 / pico);
        }
    }
    let criado = criado.filter(|c| *c != 0).unwrap_or(primeiro.0);
    let idade = (t - criado) as f64 / DIA as f64;
    let lucro = |de: f64| if de > 0.0 { i_t / de - 1.0 } else { -1.0 };
    let tvl = tvl.unwrap_or_else(|| valor_em(av, t).unwrap_or(0.0));
    Some(Medidas {
        lucro_mes: lucro(i_m),
        lucro_total: lucro(i_0),
        lucro_semana: lucro(i_s),
        pior_queda: queda,
        idade_dias: idade,
        tvl,
        nota: nota(lucro(i_m), lucro(i_0), idade, queda, tvl),
    })
}

/// O que a regra confere além das medidas.
#[derive(Clone, Copy, Debug)]
pub struct Condicao<'a> {
    pub endereco: &'a str,
    pub filho_hlp: bool,
    pub fechado: bool,
    pub aceita: bool,
    /// None = não se sabe (os fechados, no teste fora da amostra)
    pub lf: Option<f64>,
}

/// None se o cofre passa; senão, o motivo.
pub fn motivo_regra(c: &Condicao, m: &Medidas) -> Option<String> {
    Some(if c.endereco == HLP {
        "é o HLP (tem versão própria)".into()
    } else if c.filho_hlp {
        "é um cofre filho do HLP (entra pelo HLP)".into()
    } else if c.fechado {
        "fechado".into()
    } else if !c.aceita {
        "não aceita depósitos".into()
    } else if m.tvl < TVL_MIN {
        format!("TVL abaixo de {}", dinheiro_curto(TVL_MIN))
    } else if m.idade_dias < IDADE_MIN_DIAS as f64 {
        format!("tem menos de {IDADE_MIN_DIAS} dias")
    } else if let Some(lf) = c.lf.filter(|x| *x < PARTE_LIDER_MIN) {
        format!("o líder tem só {} do cofre (mínimo 5%)", pct_br(lf, 1))
    } else if m.pior_queda > QUEDA_MAX {
        format!("caiu {} do topo (máximo 30%)", pct_br(m.pior_queda, 0))
    } else if m.lucro_mes <= 0.0 {
        "prejuízo no mês".into()
    } else if m.lucro_total <= 0.0 {
        "prejuízo desde o início".into()
    } else {
        return None;
    })
}

/// O pré-filtro barato, só pela lista do site.
pub fn motivo_lista(l: &Linha, agora: i64) -> Option<String> {
    Some(if l.endereco == HLP {
        "é o HLP (tem versão própria)".into()
    } else if l.filho_do_hlp() {
        "é um cofre filho do HLP (entra pelo HLP)".into()
    } else if l.fechado {
        "fechado".into()
    } else if l.tvl < TVL_MIN {
        format!("TVL abaixo de {}", dinheiro_curto(TVL_MIN))
    } else if l.criado.is_some_and(|c| agora - c < IDADE_MIN_DIAS * DIA) {
        format!("tem menos de {IDADE_MIN_DIAS} dias")
    } else if l.lucro_mes <= 0.0 {
        "prejuízo no mês".into()
    } else if l.lucro_total <= 0.0 {
        "prejuízo desde o início".into()
    } else {
        return None;
    })
}

pub fn texto_motivo(m: &Medidas, com: f64) -> String {
    format!(
        "TVL de {}; lucro de {} no mês e {} desde o início; pior queda de {}; comissão de {}",
        dinheiro_curto(m.tvl),
        pct_br(m.lucro_mes, 1),
        pct_br(m.lucro_total, 0),
        pct_br(m.pior_queda, 1),
        pct_br(com, 0)
    )
}

// ---------------------------------------------------------------------------------------------- constância
/// O lucro dos últimos 90 dias contra o quanto oscilou, um ponto por dia.
#[derive(Clone, Copy, Debug)]
pub struct Constancia {
    pub lucro: f64,
    /// desvio dos retornos diários
    pub vol: f64,
    /// lucro ÷ (vol × √dias)
    pub razao: f64,
    /// a parte do lucro feita no melhor dia
    pub maior_dia: Option<f64>,
}

impl Constancia {
    /// `vals`: o valor de cada um dos dias, todos positivos.
    pub fn de_valores(vals: &[f64]) -> Option<Constancia> {
        let dias = vals.len().checked_sub(1).filter(|d| *d > 0)?;
        if vals.iter().any(|v| *v <= 0.0) {
            return None;
        }
        let rets: Vec<f64> = vals.windows(2).map(|p| p[1] / p[0] - 1.0).collect();
        let (primeiro, ultimo) = (vals[0], vals[dias]);
        let lucro = ultimo / primeiro - 1.0;
        let m = soma(rets.iter().copied()) / dias as f64;
        let vol = (soma(rets.iter().map(|r| pot(r - m, 2.0))) / dias.saturating_sub(1).max(1) as f64).sqrt();
        let ganho = ultimo - primeiro;
        let maior_dia = (ganho > 0.0).then(|| vals.windows(2).map(|p| (p[1] - p[0]) / ganho).reduce(maior)).flatten();
        let razao = if vol > 1e-9 {
            lucro / (vol * (dias as f64).sqrt())
        } else if lucro > 0.0 {
            99.0
        } else {
            -99.0
        };
        Some(Constancia { lucro, vol, razao: menor(99.0, razao), maior_dia })
    }

    pub fn ok(&self) -> bool {
        self.lucro > 0.0 && self.maior_dia.is_none_or(|m| m <= CONST_MAIOR_DIA)
    }

    pub fn texto(&self) -> String {
        format!(
            "lucro de {} em {CONST_DIAS} dias, oscilando {} por dia; o melhor dia fez {} do lucro",
            pct_br(self.lucro, 1),
            pct_br(self.vol, 2),
            pct_br(self.maior_dia.unwrap_or(0.0), 0)
        )
    }
}

/// A constância pela cota até `t`. None sem 90 dias de história.
pub fn constancia(s: &[(i64, f64)], t: i64) -> Option<Constancia> {
    if s.first()?.0 > t - CONST_DIAS * DIA {
        return None;
    }
    let vals: Vec<f64> = (0..=CONST_DIAS).map(|k| interp(s, t - (CONST_DIAS - k) * DIA)).collect::<Option<_>>()?;
    Constancia::de_valores(&vals)
}

// ---------------------------------------------------------------------------------------------- o cofre agora
/// O que a carteira precisa saber de um cofre num instante.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub endereco: String,
    pub nome: String,
    pub com: f64,
    pub aceita: bool,
    pub fechado: bool,
    pub tvl: Option<f64>,
    pub lucro_mes: Option<f64>,
    pub lf: Option<f64>,
    pub tvl_queda7: Option<f64>,
}

impl Info {
    /// O cofre aceita mais `valor` nosso? A corretora recusa o depósito que deixaria o líder com menos de 5%. O
    /// HLP não tem essa regra; sem a parte do líder (teste no passado), não dá para saber: aceita.
    pub fn cabe(&self, valor: f64) -> bool {
        match (self.lf, self.tvl) {
            (Some(lf), Some(tvl)) if self.endereco != HLP && tvl > 0.0 => {
                lf * tvl >= PARTE_LIDER_MIN * (tvl + maior(0.0, valor))
            }
            _ => true,
        }
    }

    /// Aberto e aceitando dinheiro novo.
    pub fn recebe(&self) -> bool {
        self.aceita && !self.fechado
    }

    /// Os sinais de saída (além do stop): (código, motivo).
    pub fn sinal(&self, usar_lider: bool) -> Option<(&'static str, String)> {
        if let Some(lf) = self.lf.filter(|x| usar_lider && self.endereco != HLP && *x < PARTE_LIDER_MIN) {
            return Some(("lider", format!("o líder ficou com só {} do cofre (mínimo 5%)", pct_br(lf, 1))));
        }
        if let Some(q) = self.tvl_queda7.filter(|q| *q >= SINAL_TVL) {
            return Some(("tvl", format!("o TVL caiu {} em 7 dias", pct_br(q, 0))));
        }
        (!self.aceita && !self.fechado).then(|| ("deposito", "o cofre fechou para depósitos".into()))
    }
}

/// O código curto do motivo de uma saída (vai no evento, para o app separar).
pub fn codigo_motivo(texto: &str) -> &'static str {
    const CODIGOS: [(&str, &str); 10] = [
        ("não passa", "lista"),
        ("saiu da lista", "lista"),
        ("tvl", "tvl"),
        ("líder", "lider"),
        ("depósito", "deposito"),
        ("fechou", "fechou"),
        ("sumiu", "sumiu"),
        ("caiu", "stop"),
        ("fixados", "fixos"),
        ("melhor da semana", "semana"),
    ];
    let t = texto.to_lowercase();
    CODIGOS.iter().find(|(chave, _)| t.contains(chave)).map_or("lista", |x| x.1)
}

// ---------------------------------------------------------------------------------------------- listas que duram
pub type Lista = IndexMap<String, NaLista>;

/// Os endereços de uma lista, da maior nota para a menor.
pub fn ordem_de(l: &Lista) -> Vec<String> {
    let mut v: Vec<(&String, f64)> = l.iter().map(|(a, x)| (a, x.nota.unwrap_or(0.0))).collect();
    v.sort_by(|a, b| crate::num::decrescente(a.1, b.1));
    v.into_iter().map(|x| x.0.clone()).collect()
}

/// Uma lista em que cada cofre fica pelo menos 4 semanas: sai o que `fora` mandar e, depois das 4 semanas, o que não
/// está mais em `passam`; as vagas até `n` vão para os primeiros de `passam`. `sem_dados`: sem números agora, fica.
/// Devolve (os que saíram, com o motivo; os que entraram).
pub fn atualizar_lista(
    l: &mut Lista,
    passam: &[String],
    t: i64,
    n: usize,
    nota: &dyn Fn(&str) -> Option<f64>,
    fora: &dyn Fn(&str) -> Option<String>,
    sem_dados: &HashSet<String>,
) -> (Vec<(String, String)>, Vec<String>) {
    let ok: HashSet<&String> = passam.iter().collect();
    let mut sairam: Vec<(String, String)> = vec![];
    for (a, x) in l.iter_mut() {
        let venceu = !sem_dados.contains(a) && t - x.desde >= FICA && !ok.contains(a);
        if let Some(m) = fora(a).or_else(|| venceu.then(|| "não passa mais na regra".to_string())) {
            sairam.push((a.clone(), m));
        } else if let Some(v) = nota(a) {
            x.nota = Some(v);
        }
    }
    l.retain(|a, _| !sairam.iter().any(|s| s.0 == *a));
    let mut entraram = vec![];
    for a in passam {
        if l.len() >= n {
            break;
        }
        if !l.contains_key(a) && !sairam.iter().any(|s| s.0 == *a) {
            l.insert(a.clone(), NaLista { desde: t, nota: nota(a), motivo: None });
            entraram.push(a.clone());
        }
    }
    (sairam, entraram)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn constancia_recusa_o_lucro_de_um_dia_so() {
        let espalhado: Vec<_> = (0..120).map(|k| (k * DIA, 1.0 + 0.001 * k as f64)).collect();
        let c = constancia(&espalhado, 119 * DIA).unwrap();
        assert!(c.ok() && c.maior_dia.unwrap() < 0.1);
        let salto: Vec<_> = (0..120).map(|k| (k * DIA, if k < 100 { 1.0 } else { 1.2 })).collect();
        assert!(!constancia(&salto, 119 * DIA).unwrap().ok());
        assert!(constancia(&espalhado, 50 * DIA).is_none());
    }

    #[test]
    fn a_regra() {
        let ok = Condicao { endereco: "0x1", filho_hlp: false, fechado: false, aceita: true, lf: Some(0.1) };
        let m = Medidas {
            lucro_mes: 0.01,
            lucro_total: 0.2,
            lucro_semana: 0.0,
            pior_queda: 0.1,
            idade_dias: 60.0,
            tvl: 2e5,
            nota: 1.0,
        };
        assert_eq!(motivo_regra(&ok, &m), None);
        assert_eq!(motivo_regra(&Condicao { lf: None, ..ok }, &m), None);
        let casos = [
            (Condicao { endereco: HLP, ..ok }, m, "HLP"),
            (Condicao { filho_hlp: true, ..ok }, m, "filho"),
            (Condicao { fechado: true, ..ok }, m, "fechado"),
            (Condicao { aceita: false, ..ok }, m, "depósitos"),
            (Condicao { lf: Some(0.03), ..ok }, m, "líder"),
            (ok, Medidas { tvl: 5e4, ..m }, "TVL"),
            (ok, Medidas { idade_dias: 10.0, ..m }, "30 dias"),
            (ok, Medidas { pior_queda: 0.35, ..m }, "topo"),
            (ok, Medidas { lucro_mes: -0.01, ..m }, "mês"),
            (ok, Medidas { lucro_total: -0.1, ..m }, "início"),
        ];
        for (c, m, trecho) in casos {
            assert!(motivo_regra(&c, &m).unwrap().contains(trecho), "{trecho}");
        }
    }

    #[test]
    fn deposito_recusado_pela_parte_do_lider() {
        // um líder com 5,0008% do cofre: só cabem uns US$ 40
        let frio = Info {
            endereco: "0x1".into(),
            lf: Some(0.05000762466250538),
            tvl: Some(261_688.783849),
            ..Default::default()
        };
        assert!(!frio.cabe(60.0) && frio.cabe(30.0));
        assert!(Info { endereco: HLP.into(), ..frio.clone() }.cabe(1000.0) && Info::default().cabe(1000.0));
    }

    #[test]
    fn sinais_e_codigos() {
        let i = Info { endereco: "0x1".into(), aceita: true, lf: Some(0.03), ..Default::default() };
        assert_eq!(i.sinal(true).unwrap().0, "lider");
        assert!(i.sinal(false).is_none());
        assert_eq!(Info { lf: Some(0.2), tvl_queda7: Some(0.31), ..i.clone() }.sinal(true).unwrap().0, "tvl");
        assert_eq!(Info { lf: Some(0.2), aceita: false, ..i }.sinal(true).unwrap().0, "deposito");
        assert_eq!((codigo_motivo("o cofre fechou"), codigo_motivo("o TVL caiu 40%")), ("fechou", "tvl"));
    }

    #[test]
    fn a_lista_fica_quatro_semanas() {
        let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (nota, nada) = (|_: &str| Some(1.0), HashSet::new());
        let mut l = Lista::new();
        assert_eq!(atualizar_lista(&mut l, &v(&["a", "b", "c"]), 0, 2, &nota, &|_| None, &nada).1, v(&["a", "b"]));
        assert_eq!(atualizar_lista(&mut l, &v(&["c"]), 7 * DIA, 2, &nota, &|_| None, &nada), (vec![], vec![]));
        let fechou = |a: &str| (a == "b").then(|| "o cofre fechou".to_string());
        let (sai, entra) = atualizar_lista(&mut l, &v(&["c"]), 29 * DIA, 2, &nota, &fechou, &nada);
        assert_eq!((sai.len(), sai[1].1.as_str(), entra), (2, "o cofre fechou", v(&["c"])));
    }
}
