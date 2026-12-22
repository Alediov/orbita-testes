//! O perfil de uma carteira (tools/mercado/perfil.py, onde os sinais e os pesos estão explicados): robô ou pessoa, os
//! "parâmetros" dela e a frase do app, pelas execuções de 30 dias.

use super::imitador::imitar;
use crate::num::{arred, arred_int, crescente, desvio_pop, maior, media, mediana, menor, soma};
use crate::sim::{Execucao, Mercado, Operacao, Patrimonio, operacoes};
use crate::tempo::{DIA, FUSO, HORA, dia_da_semana, dia_num};
use crate::texto::lista_nomes;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const VERSAO: i64 = 1;
const MIN: i64 = 60_000;
/// A nota a partir da qual é robô provável, e a partir da qual não dá para dizer.
pub const NOTA_ROBO: i64 = 62;
const NOTA_INCERTA: i64 = 38;

// ---------------------------------------------------------------------------------------------- negócios fechados
/// Um negócio: da posição saindo do zero até voltar a zero (ou virar de lado).
#[derive(Clone, Debug)]
pub struct Negocio {
    pub moeda: String,
    /// 1 comprado, −1 vendido
    pub lado: i64,
    pub t0: i64,
    pub t1: i64,
    /// a variação a favor, em fração
    pub mov: f64,
    pub dur_h: f64,
    /// o maior tamanho, em dólares
    pico: f64,
    aumentos: usize,
    /// os aumentos com o preço contra a entrada média
    contra: usize,
}

struct Aberto {
    lado: i64,
    t0: i64,
    entrada: f64,
    tam: f64,
    pico: f64,
    contra: usize,
    aumentos: usize,
    saidas: Vec<(f64, f64)>,
}

impl Aberto {
    fn novo(o: &Operacao) -> Self {
        let tam = o.pos.abs();
        Aberto {
            lado: if o.pos > 0.0 { 1 } else { -1 },
            t0: o.t,
            entrada: o.px,
            tam,
            pico: tam * o.px,
            contra: 0,
            aumentos: 0,
            saidas: vec![],
        }
    }

    fn fechar(mut self, o: &Operacao) -> Negocio {
        self.saidas.push((o.antes.abs(), o.px));
        let tot = soma(self.saidas.iter().map(|s| s.0));
        let saida = if tot != 0.0 { soma(self.saidas.iter().map(|s| s.0 * s.1)) / tot } else { o.px };
        Negocio {
            moeda: o.moeda.clone(),
            lado: self.lado,
            t0: self.t0,
            t1: o.t,
            mov: (saida / self.entrada - 1.0) * self.lado as f64,
            dur_h: (o.t - self.t0) as f64 / HORA as f64,
            pico: self.pico,
            aumentos: self.aumentos,
            contra: self.contra,
        }
    }
}

/// Os que começaram antes da janela (sem a abertura) e os ainda abertos ficam de fora.
fn negocios(ops: &[Operacao]) -> Vec<Negocio> {
    let mut abertos: HashMap<&str, Aberto> = HashMap::new();
    let mut out = vec![];
    for o in ops {
        let (m, antes, pos) = (o.moeda.as_str(), o.antes, o.pos);
        if antes != 0.0 && (pos == 0.0 || (antes > 0.0) != (pos > 0.0)) {
            out.extend(abertos.remove(m).map(|n| n.fechar(o)));
            if pos != 0.0 {
                abertos.insert(m, Aberto::novo(o));
            }
        } else if pos.abs() > antes.abs() {
            if antes == 0.0 {
                abertos.insert(m, Aberto::novo(o));
            } else if let Some(n) = abertos.get_mut(m) {
                let q = pos.abs() - antes.abs();
                if (o.px - n.entrada) * (n.lado as f64) < -0.003 * n.entrada {
                    n.contra += 1;
                }
                n.aumentos += 1;
                n.entrada = (n.tam * n.entrada + q * o.px) / (n.tam + q);
                n.tam = pos.abs();
                n.pico = maior(n.pico, pos.abs() * o.px);
            }
        } else if let Some(n) = abertos.get_mut(m).filter(|_| pos.abs() < antes.abs()) {
            n.saidas.push((antes.abs() - pos.abs(), o.px));
            n.tam = pos.abs();
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------- sinais de robô
/// `s`: de −1 (cara de pessoa) a +1 (cara de robô).
struct Sinal {
    id: &'static str,
    s: f64,
    peso: f64,
    frase: String,
}

/// Uma abertura ou um aumento.
struct Entrada {
    t: i64,
    tam: f64,
    px: f64,
}

/// O desvio ÷ a média, com 3 números ou mais.
fn variacao(xs: &[f64]) -> Option<f64> {
    let m = (xs.len() >= 3).then(|| media(xs))?;
    (m > 0.0).then(|| desvio_pop(xs) / m)
}

fn intervalos(xs: &[f64]) -> Vec<f64> {
    xs.windows(2).map(|p| p[1] - p[0]).collect()
}

/// As frações viram "37%".
fn por_cento(x: f64) -> i64 {
    arred_int(x * 100.0)
}

fn fracao(n: usize, total: usize) -> f64 {
    n as f64 / total as f64
}

/// "Não dorme": a maior sequência (em círculo) de horas quase sem operação, menos de 10% da média por hora.
fn dorme(ops: &[Operacao]) -> Option<Sinal> {
    if ops.len() < 20 {
        return None;
    }
    let mut por_hora = [0usize; 24];
    ops.iter().for_each(|o| por_hora[(o.t.rem_euclid(DIA) / HORA) as usize] += 1);
    let limite = 0.1 * ops.len() as f64 / 24.0;
    let (mut pausa, mut atual) = (0, 0);
    for h in 0..48 {
        atual = if por_hora[h % 24] as f64 <= limite { atual + 1 } else { 0 };
        pausa = pausa.max(atual);
    }
    let p = pausa.min(24);
    let (s, frase) = match p {
        0..=3 => (if p <= 2 { 1.0 } else { 0.5 }, format!("Opera a qualquer hora: a maior pausa do dia é de {p} h")),
        4 | 5 => (0.0, format!("Para cerca de {p} h por dia")),
        _ => (-1.0, format!("Fica cerca de {p} h por dia sem operar, como quem dorme")),
    };
    Some(Sinal { id: "dorme", s, peso: if ops.len() >= 40 { 2.0 } else { 1.0 }, frase })
}

/// Tamanhos repetidos: o mesmo tamanho exato, ou o mesmo valor com até 0,5% de diferença.
fn tamanho(entradas: &[Entrada]) -> Option<Sinal> {
    let n = entradas.len();
    if n < 8 {
        return None;
    }
    let mut iguais: HashMap<u64, usize> = HashMap::new();
    entradas.iter().for_each(|e| *iguais.entry(arred(e.tam, 6).to_bits()).or_default() += 1);
    let mut usd: Vec<f64> = entradas.iter().map(|e| e.tam * e.px).collect();
    usd.sort_by(|a, b| crescente(*a, *b));
    let perto = |u: &f64| usd.partition_point(|x| *x <= u * 1.005) - usd.partition_point(|x| *x < u * 0.995);
    let maior_grupo = iguais.values().copied().chain(usd.iter().map(perto)).max().unwrap_or(0);
    let r = fracao(maior_grupo, n);
    let s = match r {
        r if r >= 0.5 => 1.0,
        r if r >= 0.3 => 0.5,
        r if r <= 0.12 => -0.5,
        _ => 0.0,
    };
    let frase = if r >= 0.3 {
        format!("{}% das entradas têm o mesmo tamanho", por_cento(r))
    } else {
        "O tamanho das entradas muda de uma para outra".into()
    };
    Some(Sinal { id: "tamanho", s, peso: 1.5, frase })
}

/// Intervalos regulares entre as entradas, ou entradas nos minutos fixos (:00, :15, :30, :45).
fn relogio(entradas: &[Entrada]) -> Option<Sinal> {
    let n = entradas.len();
    if n < 8 {
        return None;
    }
    let mut ts: Vec<i64> = entradas.iter().map(|e| e.t).collect();
    ts.sort_unstable();
    let espacos: Vec<f64> = ts.windows(2).filter(|p| p[1] > p[0]).map(|p| (p[1] - p[0]) as f64).collect();
    let fixo = fracao(ts.iter().filter(|t| matches!((*t / MIN) % 15, 14 | 0 | 1)).count(), n); // ao acaso, ~20%
    // quem opera uma vez por dia também é "regular": só um relógio de verdade conta forte
    let regular = match variacao(&espacos) {
        Some(v) if v < 0.25 => 1.0,
        Some(v) if v < 0.4 => 0.3,
        Some(v) if v > 1.2 => -0.3,
        _ => 0.0,
    };
    let no_minuto = match fixo {
        f if f >= 0.6 => 1.0,
        f if f >= 0.4 => 0.5,
        _ => 0.0,
    };
    let s = if no_minuto > 0.0 { maior(regular, no_minuto) } else { regular };
    let frase = if no_minuto >= regular && no_minuto > 0.0 {
        format!("{}% das entradas caem em minutos fixos (:00, :15, :30, :45)", por_cento(fixo))
    } else if regular >= 1.0 {
        "Os intervalos entre as entradas são muito regulares".into()
    } else if regular > 0.0 {
        "Os intervalos entre as entradas são um pouco regulares".into()
    } else if regular < 0.0 {
        "Os intervalos entre as entradas são irregulares, como os de uma pessoa".into()
    } else {
        "Os intervalos entre as entradas não mostram padrão".into()
    };
    Some(Sinal { id: "relogio", s, peso: 1.5, frase })
}

/// Várias ordens limite na mesma hora com o mesmo espaço entre os preços.
fn grade(limites: &[&Execucao]) -> Option<Sinal> {
    // os preços diferentes de cada (moeda, hora), pelos bits: são todos positivos, então a ordem é a mesma
    let mut janelas: BTreeMap<(&str, i64), BTreeSet<u64>> = BTreeMap::new();
    for f in limites {
        janelas.entry((&f.moeda, f.t.div_euclid(HORA))).or_default().insert(f.px.to_bits());
    }
    let boas: Vec<Vec<f64>> =
        janelas.values().filter(|v| v.len() >= 4).map(|v| v.iter().map(|b| f64::from_bits(*b)).collect()).collect();
    if boas.len() < 3 {
        return None;
    }
    let iguais = boas.iter().filter(|v| variacao(&intervalos(v)).is_some_and(|x| x < 0.25)).count();
    let s = match fracao(iguais, boas.len()) {
        g if g >= 0.5 => 1.0,
        g if g >= 0.25 => 0.5,
        _ => 0.0,
    };
    let frase =
        if s > 0.0 { "Ordens limite em grade, com o mesmo espaço entre os preços" } else { "Sem ordens em grade" };
    Some(Sinal { id: "grade", s, peso: 1.0, frase: frase.into() })
}

/// Um preço com até 3 algarismos significativos (62.300, 3,45, 0,123).
fn redondo(px: f64) -> bool {
    if px <= 0.0 {
        return false;
    }
    let x = px / 10f64.powi(px.log10().floor() as i32 - 2);
    (x - x.round_ties_even()).abs() < 1e-6
}

/// Gente digita 62.300; robô calcula 62.347,5.
fn preco_redondo(limites: &[&Execucao]) -> Option<Sinal> {
    if limites.len() < 10 {
        return None;
    }
    let r = fracao(limites.iter().filter(|f| redondo(f.px)).count(), limites.len());
    let s = match r {
        r if r >= 0.3 => -1.0,
        r if r >= 0.15 => -0.5,
        r if r <= 0.03 => 0.5,
        _ => 0.0,
    };
    let frase = if r >= 0.15 {
        format!("{}% das ordens limite em preço redondo, como faz uma pessoa", por_cento(r))
    } else if r <= 0.03 {
        "Ordens limite em preços quebrados, calculados".into()
    } else {
        "Ordens limite em preços nem redondos nem quebrados".into()
    };
    Some(Sinal { id: "redondo", s, peso: 1.0, frase })
}

/// O começo de cada ordem a menos de 3 s do começo da anterior.
fn rapido(fills: &[Execucao]) -> Option<Sinal> {
    let mut inicio: HashMap<(Option<i64>, &str), i64> = HashMap::new();
    for f in fills {
        let k = (f.ordem, if f.ordem.is_some() { "" } else { f.hash.as_str() });
        inicio.entry(k).and_modify(|t| *t = f.t.min(*t)).or_insert(f.t);
    }
    if inicio.len() < 10 {
        return None;
    }
    let mut ts: Vec<i64> = inicio.into_values().collect();
    ts.sort_unstable();
    let r = fracao(ts.windows(2).filter(|p| p[1] - p[0] < 3000).count(), ts.len() - 1);
    let s = match r {
        r if r >= 0.2 => 1.0,
        r if r >= 0.08 => 0.5,
        r if r <= 0.01 => -0.3,
        _ => 0.0,
    };
    let frase = if r >= 0.08 {
        format!("{}% das ordens saem a menos de 3 s da anterior", por_cento(r))
    } else {
        "Ordens espaçadas, no ritmo de uma pessoa".into()
    };
    Some(Sinal { id: "rapido", s, peso: 1.0, frase })
}

fn sinais(fills: &[Execucao], ops: &[Operacao], entradas: &[Entrada]) -> Vec<Sinal> {
    let limites: Vec<&Execucao> = fills.iter().filter(|f| f.passiva).collect();
    [dorme(ops), tamanho(entradas), relogio(entradas), grade(&limites), preco_redondo(&limites), rapido(fills)]
        .into_iter()
        .flatten()
        .collect()
}

/// De 0 (pessoa) a 100 (robô): 50 + 50 × a média ponderada dos sinais.
fn nota_robo(ss: &[Sinal]) -> i64 {
    let peso = soma(ss.iter().map(|x| x.peso));
    if peso == 0.0 { 50 } else { arred_int(50.0 + 50.0 * soma(ss.iter().map(|x| x.s * x.peso)) / peso) }
}

fn rotulo(nota: i64) -> &'static str {
    match nota {
        80.. => "robô (quase certo)",
        NOTA_ROBO.. => "robô provável",
        NOTA_INCERTA.. => "não dá para dizer",
        _ => "humano provável",
    }
}

/// "robo", "humano" ou "incerto", pela nota de um perfil guardado.
pub fn selo(perfil: &Value) -> &'static str {
    match perfil["robo"]["nota"].as_i64().unwrap_or(50) {
        NOTA_ROBO.. => "robo",
        NOTA_INCERTA.. => "incerto",
        _ => "humano",
    }
}

// ---------------------------------------------------------------------------------------------- os "parâmetros"
/// Operações por dia da semana (0 = segunda) × hora, em Brasília.
fn horario(ops: &[Operacao]) -> [[i64; 24]; 7] {
    let mut g = [[0; 24]; 7];
    for o in ops {
        g[dia_da_semana(dia_num(o.t)) as usize][((o.t + FUSO).rem_euclid(DIA) / HORA) as usize] += 1;
    }
    g
}

/// A menor janela de horas seguidas com pelo menos 85% das operações: (a 1ª hora, quantas).
fn janela_horas(g: &[[i64; 24]; 7]) -> (Option<usize>, usize) {
    let por_hora: Vec<i64> = (0..24).map(|h| g.iter().map(|dia| dia[h]).sum()).collect();
    let total: i64 = por_hora.iter().sum();
    if total == 0 {
        return (None, 24);
    }
    let cobre = |h: usize, n: usize| (0..n).map(|k| por_hora[(h + k) % 24]).sum::<i64>() as f64 >= 0.85 * total as f64;
    let janelas = (1..=24).flat_map(|n| (0..24).map(move |h| (h, n)));
    janelas.into_iter().find(|(h, n)| cobre(*h, *n)).map_or((Some(0), 24), |(h, n)| (Some(h), n))
}

/// A variação do preço nos 15 e 60 min antes das entradas, a favor do lado.
struct Antes {
    m15: f64,
    m60: f64,
    tipo: &'static str,
}

fn antes_da_entrada(trades: &[Negocio], merc: &Mercado) -> Option<Antes> {
    let variacoes = |minutos: i64| -> Vec<f64> {
        let variou = |n: &Negocio| {
            let ha = |min: i64| merc.preco(&n.moeda, n.t0 - min * MIN).filter(|p| *p != 0.0);
            Some((ha(0)? / ha(minutos)? - 1.0) * n.lado as f64)
        };
        trades.iter().filter_map(variou).collect()
    };
    let (m15, m60) = (variacoes(15), variacoes(60));
    if m60.len() < 5 {
        return None;
    }
    let (a15, a60) = (mediana(&m15)?, mediana(&m60)?);
    let salto = |(a, b): (&f64, &f64)| b.abs() > 0.002 && a.abs() >= 0.6 * b.abs() && a * b > 0.0;
    let rapido = fracao(m15.iter().zip(&m60).filter(|p| salto(*p)).count(), m60.len());
    let tipo = if a60 <= -0.005 {
        "contra"
    } else if a15 >= 0.003 && rapido >= 0.5 {
        "rompimento"
    } else if a60 >= 0.005 {
        "segue"
    } else {
        "nenhum"
    };
    Some(Antes { m15: arred(a15, 4), m60: arred(a60, 4), tipo })
}

/// Os "parâmetros" de uma carteira, em números.
struct Parametros {
    /// as 4 com mais operações, e a fração de cada uma
    moedas: Vec<(String, f64)>,
    horas: (Option<usize>, usize),
    ganho_mediano: Option<f64>,
    perda_mediana: Option<f64>,
    negocios: usize,
    aumenta_contra: f64,
    martingale: bool,
    /// a posição típica e a dos 10% maiores ÷ a conta
    aposta_pct: Option<f64>,
    alav_efetiva: Option<f64>,
    compras: Option<f64>,
    tempo_h: Option<f64>,
    antes: Option<Antes>,
}

impl Parametros {
    fn novos(ops: &[Operacao], trades: &[Negocio], g: &[[i64; 24]; 7], eq: &Patrimonio, merc: &Mercado) -> Self {
        let mut moedas: IndexMap<&str, usize> = IndexMap::new();
        ops.iter().for_each(|o| *moedas.entry(&o.moeda).or_default() += 1);
        moedas.sort_by(|_, a, _, b| b.cmp(a));
        let movs = |ganho: bool| -> Vec<f64> {
            trades.iter().map(|n| n.mov).filter(|m| (*m > 0.0) == ganho).map(f64::abs).collect()
        };
        let parte = |f: &dyn Fn(&Negocio) -> bool| fracao(trades.iter().filter(|n| f(n)).count(), trades.len().max(1));
        let contra = parte(&|n| n.contra > 0);
        let mut apostas: Vec<f64> =
            trades.iter().filter_map(|n| Some(n.pico / eq.em(n.t0).filter(|v| *v > 0.0)?)).collect();
        apostas.sort_by(|a, b| crescente(*a, *b));
        let k90 = (0.9 * (apostas.len() as f64 - 1.0) + 0.5) as usize;
        let tempos: Vec<f64> = trades.iter().map(|n| n.dur_h).collect();
        Parametros {
            moedas: moedas.iter().take(4).map(|(m, n)| ((*m).into(), arred(fracao(*n, ops.len()), 3))).collect(),
            horas: janela_horas(g),
            ganho_mediano: mediana(&movs(true)).map(|x| arred(x, 4)),
            perda_mediana: mediana(&movs(false)).map(|x| arred(x, 4)),
            negocios: trades.len(),
            aumenta_contra: arred(contra, 3),
            martingale: contra >= 0.3 && trades.iter().filter(|n| n.aumentos > 0).count() >= 3,
            aposta_pct: mediana(&apostas).map(|x| arred(x, 3)),
            alav_efetiva: apostas.get(k90).map(|x| arred(*x, 2)),
            compras: (!trades.is_empty()).then(|| arred(parte(&|n| n.lado > 0), 3)),
            tempo_h: mediana(&tempos).map(|x| arred(x, 2)),
            antes: antes_da_entrada(trades, merc),
        }
    }

    fn json(&self) -> Value {
        let (de, tam) = self.horas;
        let antes = self.antes.as_ref().map(|a| json!({"m15": a.m15, "m60": a.m60, "tipo": a.tipo}));
        json!({"moedas": self.moedas, "horas": {"de": de, "ate": de.map(|h| (h + tam) % 24), "tam": tam},
               "ganhoMediano": self.ganho_mediano, "perdaMediana": self.perda_mediana, "negocios": self.negocios,
               "aumentaContra": self.aumenta_contra, "martingale": self.martingale, "apostaPct": self.aposta_pct,
               "alavEfetiva": self.alav_efetiva, "compras": self.compras, "tempoH": self.tempo_h, "antes": antes})
    }

    /// "Robô provável: opera BTC e ETH a qualquer hora, sai com cerca de +1,2% ou −0,8%…"
    fn frase(&self, rotulo: &str, mesmo_tamanho: bool) -> String {
        let principais: Vec<&str> = self.moedas.iter().filter(|m| m.1 >= 0.15).take(3).map(|m| m.0.as_str()).collect();
        let lista = match self.moedas.first() {
            None => "várias moedas".into(),
            Some(m) if principais.is_empty() => m.0.clone(),
            _ => lista_nomes(&principais),
        };
        let quando = match self.horas {
            (Some(de), tam) if tam <= 17 => format!("entre {de}h e {}h", (de + tam) % 24),
            _ => "a qualquer hora".into(),
        };
        let mut txt = format!("opera {lista} {quando}");
        let pc = |v: f64| format!("{:.1}", v * 100.0).replace('.', ",");
        if let Some((g, p)) = self.ganho_mediano.zip(self.perda_mediana) {
            txt += &format!(", sai com cerca de +{}% ou −{}%", pc(g), pc(p));
        }
        if mesmo_tamanho {
            txt += ", sempre do mesmo tamanho";
        }
        txt += match self.antes.as_ref().map(|a| a.tipo) {
            Some("contra") if self.compras.is_some_and(|c| c >= 0.7) => " e costuma comprar depois de quedas",
            Some("contra") if self.compras.is_some_and(|c| c <= 0.3) => " e costuma vender depois de altas",
            Some("contra") => " e costuma entrar contra o movimento (compra depois de quedas, vende depois de altas)",
            Some("segue") => " e costuma seguir o movimento (entra depois que o preço já andou a favor)",
            Some("rompimento") => " e entra em rompimentos (logo depois de um salto rápido)",
            _ => "",
        };
        let mut letras = rotulo.chars();
        let inicial = letras.next().map(char::to_uppercase).into_iter().flatten();
        let risco = if self.martingale { " Aumenta a posição quando o preço vai contra (risco)." } else { "" };
        format!("{}{}: {txt}.{risco}", inicial.collect::<String>(), letras.as_str())
    }
}

/// As operações sem os restos de arredondamento: menos de US$ 1 conta como posição zerada.
fn sem_restos(fills: &[Execucao]) -> Vec<Operacao> {
    let mut ops = operacoes(fills);
    for o in &mut ops {
        for x in [&mut o.pos, &mut o.antes] {
            if x.abs() * o.px < 1.0 {
                *x = 0.0;
            }
        }
    }
    ops.retain(|o| o.pos != o.antes);
    ops
}

/// O perfil completo e, para os robôs, o imitador, pelas execuções de `ini` a `fim`. `merc`: as velas de 15 min;
/// `copia`: a série da cópia no jeito padrão, para comparar com o imitador.
pub fn calcular(
    fills: &[Execucao],
    eq: &[(i64, f64)],
    merc: &Mercado,
    ini: i64,
    fim: i64,
    copia: Option<&[(String, f64)]>,
) -> Value {
    let fills: Vec<Execucao> = fills.iter().filter(|f| (ini..=fim).contains(&f.t)).cloned().collect();
    let ops = sem_restos(&fills);
    let mut trades = negocios(&ops);
    let entrada = |o: &Operacao| {
        let mesmo_lado = o.antes != 0.0 && (o.antes > 0.0) == (o.pos > 0.0);
        let tam = if mesmo_lado { o.pos.abs() - o.antes.abs() } else { o.pos.abs() };
        (o.pos != 0.0 && tam > 0.0).then_some(Entrada { t: o.t, tam, px: o.px })
    };
    let entradas: Vec<Entrada> = ops.iter().filter_map(entrada).collect();
    let ss = sinais(&fills, &ops, &entradas);
    let nota = nota_robo(&ss);
    let g = horario(&ops);
    let p = Parametros::novos(&ops, &trades, &g, &Patrimonio::novo(eq.to_vec()), merc);
    let mesmo_tamanho = ss.iter().any(|x| x.id == "tamanho" && x.s >= 1.0);
    trades.retain(|n| n.t1 <= fim);
    let aposta = menor(1.0, maior(0.1, crate::num::ou(p.aposta_pct, 0.5)));
    let lista: Vec<Value> =
        ss.iter().map(|x| json!({"id": x.id, "s": x.s, "peso": x.peso, "frase": x.frase})).collect();
    json!({"v": VERSAO, "robo": {"nota": nota, "rotulo": rotulo(nota), "sinais": lista}, "parametros": p.json(),
           "horario": g, "frase": p.frase(rotulo(nota), mesmo_tamanho),
           "imitador": imitar(&trades, aposta, merc, ini, fim, nota >= NOTA_ROBO, copia)})
}

#[cfg(test)]
mod testes {
    use super::*;

    fn op(t: i64, antes: f64, pos: f64, px: f64) -> Operacao {
        Operacao { t, moeda: "BTC".into(), pos, antes, px, passiva: false }
    }

    #[test]
    fn os_negocios() {
        let n = negocios(&[op(0, 0.0, 1.0, 100.0), op(1, 1.0, 2.0, 90.0), op(HORA, 2.0, -1.0, 114.0)]);
        assert_eq!((n.len(), n[0].contra, n[0].dur_h), (1, 1, 1.0));
        assert!((n[0].mov - 0.2).abs() < 1e-12);
    }

    #[test]
    fn os_precos_redondos() {
        assert!(redondo(62_300.0) && redondo(3.45) && !redondo(62_347.5) && !redondo(0.0));
        assert_eq!(
            (rotulo(80), rotulo(61), rotulo(10)),
            ("robô (quase certo)", "não dá para dizer", "humano provável")
        );
    }
}
