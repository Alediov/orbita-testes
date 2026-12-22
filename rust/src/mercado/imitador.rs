//! O robô imitador (tools/mercado/imitador.py): uma regra simples de preço ajustada nos primeiros 20 dias e conferida nos
//! 10 últimos, só para as carteiras com perfil de robô.

use super::perfil::Negocio;
use crate::conta::CAPITAL;
use crate::num::{arred, arred_int, crescente, maior, mediana, ou, repr};
use crate::sim::{Conta, Mercado, Operacao, Patrimonio, simular};
use crate::tempo::{DIA, dia_de};
use crate::texto::lista_nomes;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

const PASSO: i64 = 15 * 60_000;
/// Em passos de 15 min.
const JANELAS: [usize; 4] = [1, 2, 4, 8];
const LIMIARES: [f64; 9] = [0.003, 0.005, 0.0075, 0.01, 0.015, 0.02, 0.025, 0.03, 0.04];
/// Um acerto: a mesma moeda e o mesmo lado com até 30 min de diferença.
const TOLERANCIA: i64 = 2 * PASSO;
const TREINO_DIAS: i64 = 20;
const MIN_NEGOCIOS: usize = 10;

#[derive(Clone, Copy)]
struct Gatilho {
    /// entra contra o movimento (senão, a favor)
    contra: bool,
    janela: usize,
    limiar: f64,
}

/// O que a regra tira dos negócios do treino.
struct Base {
    moedas: Vec<String>,
    lados: Vec<i64>,
    alvo: f64,
    stop: f64,
    /// em passos
    tempo_max: usize,
}

/// Uma entrada inventada pela regra.
struct Sinal<'a> {
    t: i64,
    moeda: &'a str,
    lado: i64,
    px: f64,
    saida: (i64, f64),
}

impl Base {
    /// As entradas da regra entre os passos `i0` e `i1`. `precos`: por moeda, um preço por passo de `ts`.
    fn sinais<'a>(
        &'a self,
        precos: &HashMap<&str, Vec<Option<f64>>>,
        ts: &[i64],
        g: Gatilho,
        i0: usize,
        i1: usize,
    ) -> Vec<Sinal<'a>> {
        let mut out = vec![];
        for m in &self.moedas {
            let c = &precos[m.as_str()];
            let ultimo = c.len().saturating_sub(1);
            let mut i = i0.max(g.janela);
            while i < i1.min(ultimo) {
                let lado = c[i].zip(c[i - g.janela]).map_or(0, |(agora, antes)| {
                    let mov = agora / antes - 1.0;
                    let sobe = i64::from(mov >= g.limiar) - i64::from(mov <= -g.limiar);
                    if g.contra { -sobe } else { sobe }
                });
                let Some(px) = c[i].filter(|_| self.lados.contains(&lado)) else {
                    i += 1;
                    continue;
                };
                let fim = ultimo.min(i + self.tempo_max);
                let sai = |x: f64| {
                    let r = (x / px - 1.0) * lado as f64;
                    r >= self.alvo || r <= -self.stop
                };
                let j = (i + 1..fim).find(|j| c[*j].is_some_and(sai)).unwrap_or(fim.max(i + 1));
                out.push(Sinal { t: ts[i], moeda: m, lado, px, saida: (ts[j], c[j].unwrap_or(px)) });
                i = j + 1;
            }
        }
        out.sort_by_key(|s| (s.t, s.moeda));
        out
    }

    fn regras_json(&self, g: Gatilho) -> Value {
        json!({"moedas": self.moedas, "modo": if g.contra { "contra" } else { "segue" }, "janelaMin": g.janela * 15,
               "limiar": g.limiar, "lados": self.lados, "alvo": arred(self.alvo, 4), "stop": arred(self.stop, 4),
               "tempoMaxH": self.horas()})
    }

    fn horas(&self) -> f64 {
        arred(self.tempo_max as f64 / 4.0, 1)
    }

    /// "compra depois de quedas de 2% em 60 min, em BTC e ETH; sai com +1,5% ou −1%, ou depois de 12 h"
    fn texto(&self, g: Gatilho) -> String {
        let sem_zero = |s: String| s.replace('.', ",").replace(",0", "");
        let num = |v: f64| sem_zero(format!("{:.1}", v * 100.0));
        let limiar = num(g.limiar);
        let o_que = match (g.contra, self.lados.as_slice()) {
            (true, [1]) => format!("compra depois de quedas de {limiar}%"),
            (true, [-1]) => format!("vende depois de altas de {limiar}%"),
            (true, _) => format!("entra contra movimentos de {limiar}%"),
            (false, [1]) => format!("compra depois de altas de {limiar}%"),
            (false, [-1]) => format!("vende depois de quedas de {limiar}%"),
            (false, _) => format!("segue movimentos de {limiar}%"),
        };
        format!(
            "{o_que} em {} min, em {}; sai com +{}% ou −{}%, ou depois de {} h",
            g.janela * 15,
            lista_nomes(&self.moedas),
            num(arred(self.alvo, 4)),
            num(arred(self.stop, 4)),
            sem_zero(repr(self.horas()))
        )
    }
}

/// Quantas entradas reais têm uma da regra; cada sinal casa uma vez.
fn casar(reais: &[&Negocio], sinais: &[Sinal]) -> usize {
    let mut usados = HashSet::new();
    let casa = |n: &&&Negocio| {
        let serve = |(k, s): &(usize, &Sinal)| {
            !usados.contains(k) && s.moeda == n.moeda && s.lado == n.lado && (s.t - n.t0).abs() <= TOLERANCIA
        };
        let achou = sinais.iter().enumerate().find(serve).map(|x| x.0);
        achou.is_some_and(|k| usados.insert(k))
    };
    reais.iter().filter(casa).count()
}

/// Os acertos ÷ as entradas reais e ÷ as inventadas, numa nota só.
fn f1(acertos: usize, reais: usize, sinais: usize) -> f64 {
    if acertos == 0 {
        return 0.0;
    }
    let (p, r) = (acertos as f64 / sinais as f64, acertos as f64 / reais as f64);
    2.0 * p * r / (p + r)
}

fn nao_deu(motivo: &str, texto: &str) -> Value {
    json!({"ok": false, "motivo": motivo, "texto": texto})
}

/// `trades`: os negócios fechados dela; `aposta`: a fração da conta que ela costuma pôr; `merc`: as velas de 15 min.
pub fn imitar(
    trades: &[Negocio],
    aposta: f64,
    merc: &Mercado,
    ini: i64,
    fim: i64,
    robo: bool,
    copia: Option<&[(String, f64)]>,
) -> Value {
    if !robo {
        return nao_deu("humano", "Não parece robô: não há regra fixa para descobrir.");
    }
    if trades.len() < MIN_NEGOCIOS {
        let texto = format!("Só {} negócios fechados: poucos para descobrir as regras.", trades.len());
        return nao_deu("poucos", &texto);
    }
    let corte = ini + TREINO_DIAS * DIA;
    let (treino, teste): (Vec<&Negocio>, Vec<&Negocio>) = trades.iter().partition(|n| n.t0 < corte);
    if treino.len() < 6 || teste.len() < 3 {
        return nao_deu("poucos", "Poucos negócios no treino ou no teste para conferir as regras.");
    }
    let Some(base) = tirar_do_treino(&treino) else {
        return nao_deu("espalhado", "Opera muitas moedas, poucas vezes cada: não deu para descobrir as regras.");
    };
    let ts: Vec<i64> = (ini - ini.rem_euclid(PASSO)..fim).step_by(PASSO as usize).collect();
    let precos: HashMap<&str, Vec<Option<f64>>> =
        base.moedas.iter().map(|m| (m.as_str(), ts.iter().map(|t| merc.preco(m, *t)).collect())).collect();
    let i_corte = ts.partition_point(|t| *t < corte);
    let Some((nota, gatilho, n_treino)) = ajustar(&base, &precos, &ts, i_corte, &treino) else {
        return nao_deu(
            "sem_regra",
            "Nenhuma regra simples de preço explica as entradas dela: não deu para descobrir as regras desta carteira.",
        );
    };
    let sinais = base.sinais(&precos, &ts, gatilho, i_corte, ts.len());
    let acertos = casar(&teste, &sinais);
    let acerto = acertos as f64 / teste.len() as f64;
    let precisao = if sinais.is_empty() { 0.0 } else { acertos as f64 / sinais.len() as f64 };
    let c = conta_do_imitador(&sinais, aposta, merc, corte, fim);
    let ok = acerto >= 0.4 && precisao >= 0.25;
    let mut out = json!({
        "ok": ok, "motivo": (!ok).then_some("acerta_pouco"),
        "texto": (!ok).then_some("O imitador acertou pouco: não deu para descobrir as regras desta carteira."),
        "regras": base.regras_json(gatilho), "regrasTexto": base.texto(gatilho),
        "treino": {"de": ini, "ate": corte, "f1": arred(nota, 3), "reais": treino.len(), "sinais": n_treino},
        "teste": {"de": corte, "ate": fim, "reais": teste.len(), "acertadas": acertos, "sinais": sinais.len(),
                  "inventadas": sinais.len() - acertos, "acerto": arred(acerto, 3), "precisao": arred(precisao, 3)},
        "conta": c,
    });
    if let Some(serie) = copia.filter(|s| !s.is_empty()) {
        out["copiaTeste"] = json!(retorno_entre(serie, &dia_de(corte), &dia_de(fim)));
    }
    out
}

/// As moedas com 3 negócios ou mais, os lados com 25% ou mais, o alvo e o stop pelas medianas dela e o tempo máximo pelo
/// 3º quartil (até 3 dias).
fn tirar_do_treino(treino: &[&Negocio]) -> Option<Base> {
    let mut por_moeda: BTreeMap<&str, usize> = BTreeMap::new();
    treino.iter().for_each(|n| *por_moeda.entry(&n.moeda).or_default() += 1);
    let moedas: Vec<String> = por_moeda.into_iter().filter(|x| x.1 >= 3).map(|x| x.0.into()).collect();
    if moedas.is_empty() {
        return None;
    }
    let compras = treino.iter().filter(|n| n.lado > 0).count() as f64 / treino.len() as f64;
    let lados = [(1, compras), (-1, 1.0 - compras)].into_iter().filter(|x| x.1 >= 0.25).map(|x| x.0).collect();
    let tipico = |ganho: bool| {
        let movs: Vec<f64> = treino.iter().map(|n| n.mov).filter(|m| (*m > 0.0) == ganho).map(f64::abs).collect();
        maior(0.002, ou(mediana(&movs), 0.01))
    };
    let mut duracoes: Vec<f64> = treino.iter().map(|n| n.dur_h).collect();
    duracoes.sort_by(|a, b| crescente(*a, *b));
    let t75 = duracoes[(0.75 * (duracoes.len() - 1) as f64) as usize];
    let tempo_max = arred_int(t75 * 4.0).clamp(1, 3 * 24 * 4) as usize;
    Some(Base { moedas, lados, alvo: tipico(true), stop: tipico(false), tempo_max })
}

/// A regra com a melhor nota no treino (no empate, a que inventa menos entradas): (nota, regra, quantas entradas).
fn ajustar(
    base: &Base,
    precos: &HashMap<&str, Vec<Option<f64>>>,
    ts: &[i64],
    i_corte: usize,
    treino: &[&Negocio],
) -> Option<(f64, Gatilho, usize)> {
    let mut melhor: Option<(f64, Gatilho, usize)> = None;
    for contra in [true, false] {
        for janela in JANELAS {
            for limiar in LIMIARES {
                let g = Gatilho { contra, janela, limiar };
                let s = base.sinais(precos, ts, g, 0, i_corte);
                if s.is_empty() {
                    continue;
                }
                let f = f1(casar(treino, &s), treino.len(), s.len());
                if melhor.is_none_or(|(m, _, n)| f > m + 1e-9 || ((f - m).abs() < 1e-9 && s.len() < n)) {
                    melhor = Some((f, g, s.len()));
                }
            }
        }
    }
    melhor.filter(|m| m.0 != 0.0)
}

/// US$ 1.000 seguindo a regra no período do teste: 3× e sem atraso (ela não espera a carteira).
fn conta_do_imitador(sinais: &[Sinal], aposta: f64, merc: &Mercado, corte: i64, fim: i64) -> Value {
    let mut ops: Vec<Operacao> = vec![];
    for s in sinais {
        let q = s.lado as f64 * aposta * 1000.0 / s.px;
        let op = |t, pos, antes, px| Operacao { t, moeda: s.moeda.into(), pos, antes, px, passiva: false };
        ops.extend([op(s.t, q, 0.0, s.px), op(s.saida.0, 0.0, q, s.saida.1)]);
    }
    ops.sort_by_key(|o| o.t);
    let mut c = Conta::nova(3, 0, CAPITAL, corte - 1);
    simular(&ops, &Patrimonio(vec![(corte, CAPITAL)]), merc, &mut c, fim);
    let r = c.resumo(Some(merc), fim);
    json!({"retorno": r.retorno, "piorQueda": r.pior_queda, "ops": r.ops, "serie": r.serie})
}

/// O retorno de uma série diária entre dois dias (o último valor até cada um).
fn retorno_entre(serie: &[(String, f64)], de: &str, ate: &str) -> Option<f64> {
    let ultimo = |dia: &str| serie.iter().rev().find(|x| x.0.as_str() <= dia).map(|x| x.1);
    let fim = ultimo(ate)?;
    let ini = ultimo(de).unwrap_or(serie[0].1);
    (ini != 0.0).then(|| arred(fim / ini - 1.0, 4))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_texto_e_a_nota() {
        let b =
            Base { moedas: vec!["BTC".into(), "ETH".into()], lados: vec![1], alvo: 0.015, stop: 0.01, tempo_max: 48 };
        let t = b.texto(Gatilho { contra: true, janela: 4, limiar: 0.02 });
        assert_eq!(t, "compra depois de quedas de 2% em 60 min, em BTC e ETH; sai com +1,5% ou −1%, ou depois de 12 h");
        assert_eq!((f1(0, 5, 5), f1(5, 10, 5)), (0.0, 2.0 * 0.5 / 1.5));
        let s = [("2026-12-01".to_string(), 1000.0), ("2026-12-03".to_string(), 1100.0)];
        assert_eq!(retorno_entre(&s, "2026-12-02", "2026-12-09"), Some(0.1));
        assert_eq!(retorno_entre(&s, "2026-11-01", "2026-11-02"), None);
    }
}
