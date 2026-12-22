//! A Evolução das Pools (tools/papel/pools_evolucao.py): a espécie "faixa", refeita pela própria conta da forma sobre o
//! caminho do preço de hora em hora de cada pool. Aproximado: dentro de cada hora só se perde a ordem do vai e vem.

use super::conta::{Conta, Largura, Momento, Opcoes, Regra, Versao};
use super::par::Par;
use super::textos::{AVISOS_EVOLUCAO, FRASE_EVOLUCAO};
use crate::conta::{CAPITAL, Resumo};
use crate::evolucao_series::{self as series, ContaRefeita, Definicao, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, arred_int, maior};
use crate::tempo::{DIA, Dia, HORA, dia_num};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const VERSAO: i64 = 1;
/// O caminho de cada balde vai ao estado em décimos de milionésimo.
const ESCALA: f64 = 1e7;
const MAX_DIAS_BANCO: i64 = 60;
/// Menos horas que isto de banco: sem a espécie ainda (no mercado de mentira, menos).
const MIN_HORAS: usize = 24;
const MIN_HORAS_EXEMPLO: usize = 12;
/// O nó guarda 28 dias: o laboratório começa quando o banco os tiver.
const MIN_DIAS_LAB: i64 = 25;
const ESPECIE: &str = include_str!("especie.json");

/// Os pools que têm o banco: os dois medidos em dólar com faixas de tamanho parecido.
pub const POOLS: [(&str, &str); 2] = [("weth_usdc", "WETH/USDC"), ("cbbtc_usdc", "cbBTC/USDC")];

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estados {
    faixa: Faixa,
}

impl Estados {
    pub fn nenhum(&self) -> bool {
        self.faixa.evolucao.is_none()
    }
}

/// O laboratório e a liga da espécie.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Faixa {
    evolucao: Option<series::Estado>,
}

// ---------------------------------------------------------------------------------------------- o banco
/// O tamanho de um balde em ln √P: 0,1% (~0,2% no preço).
fn balde() -> f64 {
    1.001f64.ln()
}

/// Uma hora: [abertura, mínima, máxima, fechamento (√P), s da mínima e da máxima, salto, {balde: caminho}].
type HoraNoEstado = (f64, f64, f64, f64, i64, i64, i64, BTreeMap<i64, i64>);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Banco {
    bloco: i64,
    s: Option<f64>,
    salto: bool,
    h: BTreeMap<i64, HoraNoEstado>,
}

#[derive(Clone, Debug)]
struct Hora {
    abertura: f64,
    min: f64,
    max: f64,
    fim: f64,
    /// ms desde o começo da hora
    t_min: i64,
    t_max: i64,
    /// a abertura veio depois de blocos que não deu para ler: o caminho até ela se perdeu
    salto: bool,
    /// quanto o preço andou dentro de cada balde
    caminho: BTreeMap<i64, f64>,
}

/// Anota o caminho do preço de um pool, com as mesmas trocas das contas.
pub struct Gravador {
    /// o último bloco lido
    pub bloco: i64,
    s: Option<f64>,
    salto: bool,
    horas: BTreeMap<i64, Hora>,
}

/// Soma em cada balde o pedaço do trecho de `x0` a `x1` (ln √P) que passa por ele.
fn caminhar(baldes: &mut BTreeMap<i64, f64>, x0: f64, x1: f64) {
    let (mut lo, hi) = if x0 < x1 { (x0, x1) } else { (x1, x0) };
    let mut b = (lo / balde()).floor() as i64;
    while lo < hi {
        let fim = hi.min((b + 1) as f64 * balde());
        *baldes.entry(b).or_default() += fim - lo;
        (lo, b) = (fim, b + 1);
    }
}

/// Com 10 algarismos.
fn curto(v: f64) -> f64 {
    format!("{v:.9e}").parse().unwrap_or(v)
}

impl Gravador {
    /// `inicio`: o bloco de onde um banco novo começa.
    pub fn novo(e: &Banco, inicio: i64) -> Self {
        let hora = |&(abertura, min, max, fim, t_min, t_max, salto, ref baldes): &HoraNoEstado| Hora {
            abertura,
            min,
            max,
            fim,
            t_min: t_min * 1000,
            t_max: t_max * 1000,
            salto: salto != 0,
            caminho: baldes.iter().map(|(b, x)| (*b, *x as f64 / ESCALA)).collect(),
        };
        Gravador {
            bloco: if e.bloco == 0 { inicio } else { e.bloco },
            s: e.s,
            salto: e.salto,
            horas: e.h.iter().map(|(h, x)| (*h, hora(x))).collect(),
        }
    }

    pub fn no_estado(self) -> Banco {
        let corte = self.horas.keys().next_back().map_or(0, |h| h - MAX_DIAS_BANCO * DIA);
        let hora = |x: Hora| {
            let baldes = x.caminho.into_iter().map(|(b, v)| (b, arred_int(v * ESCALA))).filter(|b| b.1 != 0);
            let [abertura, min, max, fim] = [x.abertura, x.min, x.max, x.fim].map(curto);
            (abertura, min, max, fim, x.t_min / 1000, x.t_max / 1000, i64::from(x.salto), baldes.collect())
        };
        let recentes = self.horas.into_iter().filter(|(h, _)| *h >= corte);
        Banco { bloco: self.bloco, s: self.s, salto: self.salto, h: recentes.map(|(h, x)| (h, hora(x))).collect() }
    }

    pub fn ver(&mut self, t: i64, s: f64) {
        let inicio = t.div_euclid(HORA) * HORA;
        let antes = self.s.filter(|x| *x != 0.0);
        let salto = &mut self.salto;
        let h = self.horas.entry(inicio).or_insert_with(|| {
            let o = antes.unwrap_or(s);
            let veio_de_um_salto = std::mem::take(salto) || antes.is_none();
            Hora {
                abertura: o,
                min: o,
                max: o,
                fim: o,
                t_min: 0,
                t_max: 0,
                salto: veio_de_um_salto,
                caminho: BTreeMap::new(),
            }
        });
        if let Some(a) = antes.filter(|a| *a != s) {
            caminhar(&mut h.caminho, a.ln(), s.ln());
        }
        if s < h.min {
            (h.min, h.t_min) = (s, t - inicio);
        }
        if s > h.max {
            (h.max, h.t_max) = (s, t - inicio);
        }
        h.fim = s;
        self.s = Some(s);
    }

    /// Blocos que não deu para ler.
    pub fn pular(&mut self, bloco: i64) {
        (self.bloco, self.s, self.salto) = (bloco, None, true);
    }
}

// ---------------------------------------------------------------------------------------------- o simulador
/// Um pedaço do caminho dentro de um balde só.
#[derive(Clone, Copy, Debug)]
struct Pedaco {
    /// a fração da hora
    quando: f64,
    s1: f64,
    /// quantas vezes o preço passou por ali
    peso: f64,
}

/// O caminho resumido de uma hora (abertura, os dois extremos na ordem, fechamento), cortado nos baldes.
fn pedacos(h: &Hora) -> Vec<Pedaco> {
    let bw = balde();
    let (e1, e2) = if h.t_min <= h.t_max { (h.min, h.max) } else { (h.max, h.min) };
    let xs = [h.abertura, e1, e2, h.fim].map(f64::ln);
    let mut resumido = BTreeMap::new();
    xs.windows(2).for_each(|x| caminhar(&mut resumido, x[0], x[1]));
    let mut out = vec![];
    for x in xs.windows(2) {
        let (mut x, b) = (x[0], x[1]);
        let sobe = b > x;
        while x != b {
            let ate_a_borda = |k: i64| {
                if sobe { b.min((k + 1) as f64 * bw) } else { b.max(k as f64 * bw) }
            };
            let mut k = if sobe { (x / bw).floor() as i64 } else { (x / bw).ceil() as i64 - 1 };
            let mut y = ate_a_borda(k);
            if y == x {
                k += if sobe { 1 } else { -1 }; // em cima da borda: o próximo balde
                y = ate_a_borda(k);
            }
            let anda = resumido.get(&k).copied().unwrap_or(0.0);
            let andou = h.caminho.get(&k).copied().unwrap_or(0.0);
            out.push(Pedaco { quando: 0.0, s1: y.exp(), peso: if anda > 0.0 { andou / anda } else { 1.0 } });
            x = y;
        }
    }
    let n = out.len() as f64;
    out.iter_mut().enumerate().for_each(|(i, p)| p.quando = (i + 1) as f64 / (n + 1.0));
    out
}

/// Uma hora pronta para o simulador.
struct Trecho {
    inicio: i64,
    dia: Dia,
    salto: bool,
    abertura: f64,
    pedacos: Vec<Pedaco>,
}

struct DoPool<'a> {
    par: &'a Par,
    horas: Vec<Trecho>,
}

struct Dados<'a> {
    pools: IndexMap<&'static str, DoPool<'a>>,
    gas_wei: f64,
}

fn numero_de(g: &Genes, k: &str) -> f64 {
    g.get(k).and_then(numero).unwrap_or(0.0)
}

fn texto_de<'a>(g: &'a Genes, k: &str) -> &'a str {
    g.get(k).and_then(Value::as_str).unwrap_or("")
}

fn conta_de(g: &Genes, inicio: i64) -> Conta {
    let largura = Some(numero_de(g, "largura")).filter(|v| *v != 0.0).map_or(Largura::Cheia, Largura::Fixa);
    let regra = match texto_de(g, "regra") {
        _ if largura == Largura::Cheia => Regra::Nunca,
        "sai" => Regra::Sai,
        "hora" => Regra::Hora,
        "dia" => Regra::Dia,
        "espera" => Regra::Espera3,
        "sobra" => Regra::Sobra,
        "krystal" => Regra::Krystal,
        _ => Regra::Nunca,
    };
    let v = Versao {
        id: "ev".into(),
        vid: "ev".into(),
        nome: "ev".into(),
        largura,
        regra,
        risco: "médio",
        frase: String::new(),
        no_gauge: false,
    };
    let opc = Opcoes {
        fora: (numero_de(g, "fora") * HORA as f64) as i64,
        espera_dias: numero_de(g, "espera") as i64,
        reinvestir_dias: numero_de(g, "reinv") as i64,
    };
    Conta::da_evolucao(v, opc, inicio)
}

impl series::Dados for Dados<'_> {
    fn tem_dados(&self) -> bool {
        !self.pools.is_empty()
    }

    /// O 1º dia inteiro do banco.
    fn primeiro(&self) -> Option<Dia> {
        let horas = self.pools.get(POOLS[0].0).or_else(|| self.pools.values().next())?;
        horas.horas.first().map(|h| h.dia + 1)
    }

    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let horas = self.pools.get(texto_de(genes, "pool"));
        let janela = horas.map_or(&[][..], |p| {
            let ate = |d: Dia| p.horas.partition_point(|h| h.dia < d);
            &p.horas[ate(inicio)..ate(hoje + 1).max(ate(inicio))]
        });
        let extras = |membros: &[String], custos: f64, largadas: i64, taxas: f64, dentro: Option<f64>| {
            let x = json!({"membros": membros, "custos": custos, "largadas": largadas, "taxas": taxas,
                "dentroFrac": dentro});
            x.as_object().cloned().unwrap_or_default()
        };
        let Some((par, primeira)) = horas.map(|p| p.par).zip(janela.first()) else {
            return ContaRefeita { extras: extras(&[], 0.0, 0, 0.0, None), ..Default::default() };
        };
        let mut c = conta_de(genes, primeira.inicio);
        let m = Momento { gas_wei: self.gas_wei, oscilacao: 0.0, liq: None, gauge: None, peso: 1.0 };
        let mut serie: Vec<(Dia, f64)> = vec![];
        let (mut pico, mut queda, mut s) = (CAPITAL, 0.0, primeira.abertura);
        for (i, h) in janela.iter().enumerate() {
            if h.salto || i == 0 {
                c.troca(par, h.inicio, None, h.abertura, &m, None);
                s = h.abertura;
            }
            for p in &h.pedacos {
                let t = h.inicio + (p.quando * HORA as f64) as i64;
                c.troca(par, t, Some(s), p.s1, &Momento { peso: p.peso, ..m }, None);
                s = p.s1;
            }
            let v = c.valor(par, s);
            match serie.last_mut() {
                Some(x) if x.0 == h.dia => x.1 = v,
                _ => serie.push((h.dia, v)),
            }
            pico = maior(pico, v);
            queda = maior(queda, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
        }
        let ultimo = serie.last().map_or(CAPITAL, |x| x.1);
        let onde = if c.v.largura == Largura::Cheia {
            "faixa cheia".to_string()
        } else {
            c.texto_da_faixa(par) + if c.dentro(s) { "" } else { " (fora)" }
        };
        let acc = &c.e.acc;
        let remontagens = acc.repos as i64;
        let dentro = (acc.total != 0.0).then(|| arred(acc.dentro / acc.total, 4));
        ContaRefeita {
            retorno: arred(ultimo / CAPITAL - 1.0, 5),
            pior_queda: arred(queda, 4),
            ops: 1 + remontagens,
            montou: true,
            extras: extras(&[onde], arred(acc.gas + acc.krystal, 2), remontagens, arred(acc.taxas, 2), dentro),
            serie: serie.into_iter().map(|(d, v)| (d, arred(v, 2))).collect(),
        }
    }
}

fn descrever(g: &Genes) -> String {
    let inteiro = |k: &str| numero_de(g, k) as i64;
    let dias = |n: i64| format!("{n} {}", if n == 1 { "dia" } else { "dias" });
    let mut t = String::new();
    if let Some((_, nome)) = POOLS[1..].iter().find(|(id, _)| *id == texto_de(g, "pool")) {
        t = format!("{nome} · ");
    }
    let largura = numero_de(g, "largura");
    if largura == 0.0 {
        return t + "Faixa cheia";
    }
    t += &format!("±{}% · ", arred(largura * 100.0, 4).to_string().replace('.', ","));
    let regra = texto_de(g, "regra");
    t += &match regra {
        "sai" => "remonta ao sair".to_string(),
        "hora" => format!("remonta depois de {} h fora", inteiro("fora")),
        "dia" => "olha 1×/dia".into(),
        "espera" => format!("espera {} fora", dias(inteiro("espera"))),
        "sobra" => format!("remonta com o que sobrou depois de {}", dias(inteiro("espera"))),
        "krystal" => format!("Krystal depois de {} h fora", inteiro("fora")),
        _ => "nunca remonta".into(),
    };
    if ["dia", "espera", "sobra", "krystal"].contains(&regra) {
        t += " · taxas de volta ";
        t += &match inteiro("reinv") {
            0 => "nunca".to_string(),
            1 => "todo dia".into(),
            n => format!("a cada {n} dias"),
        };
    }
    t
}

/// As versões da forma que viram sementes.
fn sementes(esp: &Especie) -> Vec<(&'static str, Genes)> {
    let (largura, regra) = (|v: f64| ("largura", json!(v)), |r: &str| ("regra", json!(r)));
    let todo_dia = || ("reinv", json!(1));
    vec![
        ("r1", esp.com(&[largura(0.01), regra("sai")])),
        ("r1h", esp.com(&[largura(0.01)])),
        ("r3", esp.com(&[regra("sai")])),
        ("r10h", esp.com(&[largura(0.1)])),
        ("dia10", esp.com(&[largura(0.1), regra("dia")])),
        ("dia5", esp.com(&[largura(0.05), regra("dia")])),
        ("esp3", esp.com(&[largura(0.05), regra("espera")])),
        ("esp7", esp.com(&[largura(0.05), regra("espera"), ("espera", json!(7))])),
        ("sobra", esp.com(&[largura(0.05), regra("sobra")])),
        ("krystal10", esp.com(&[largura(0.1), regra("krystal"), todo_dia()])),
        ("krystal5", esp.com(&[largura(0.05), regra("krystal"), todo_dia()])),
        ("cheia", esp.com(&[("largura", json!(0))])),
        ("r3fixa", esp.com(&[regra("nunca")])),
    ]
}

fn da_especie<T: serde::de::DeserializeOwned>() -> T {
    serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"))
}

/// O laboratório e a liga da faixa, pelos bancos que os pools guardaram. Null sem dados.
pub fn avancar<'a>(
    estados: &mut Estados,
    banco: &dyn Fn(&str) -> Option<(&'a Par, &'a Banco)>,
    gas_wei: f64,
    (agora, exemplo): (i64, bool),
    metricas: &dyn Fn(Resumo) -> Resumo,
    log: &mut Vec<String>,
) -> Value {
    let min_horas = if exemplo { MIN_HORAS_EXEMPLO } else { MIN_HORAS };
    let trecho = |(inicio, h): (i64, Hora)| Trecho {
        inicio,
        dia: dia_num(inicio + HORA - 1),
        salto: h.salto,
        abertura: h.abertura,
        pedacos: pedacos(&h),
    };
    let do_pool = |(id, _): (&'static str, _)| {
        let (par, banco) = banco(id)?;
        let horas: Vec<Trecho> = Gravador::novo(banco, 0).horas.into_iter().map(trecho).collect();
        (horas.len() >= min_horas).then_some((id, DoPool { par, horas }))
    };
    let d = Dados { pools: POOLS.into_iter().filter_map(do_pool).collect(), gas_wei };
    if d.pools.is_empty() {
        return Value::Null;
    }
    let (genes_json, esp): (Value, Especie) = (da_especie(), da_especie());
    let df = Definicao {
        versao: VERSAO,
        especie: &esp,
        genes_json: &genes_json["genes"],
        nome_controle: "±3% · 1 h fora",
        da_liga: "das faixas",
        rotulo: "pools",
        controle: esp.com(&[]),
        sementes: sementes(&esp),
        descrever: &descrever,
    };
    let p = if exemplo {
        Parametros::de_exemplo()
    } else {
        Parametros { min_dias_lab: MIN_DIAS_LAB, ..Parametros::reais() }
    };
    let mut ev = Evolucao::nova(estados.faixa.evolucao.take(), &df, agora, p);
    ev.rodar(&d, &mut |x| log.push(x));
    let mut bloco = ev.resumo(&d, ("pools", "Pools"), FRASE_EVOLUCAO, &AVISOS_EVOLUCAO, metricas);
    bloco["regras"]["horas"] = d.pools.iter().map(|(id, p)| (id.to_string(), json!(p.horas.len()))).collect();
    estados.faixa.evolucao = Some(ev.estado());
    bloco
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn os_pedacos_refazem_o_caminho() {
        let mut g = Gravador::novo(&Banco::default(), 1);
        for (i, p) in [2500.0f64, 2520.0, 2490.0, 2530.0, 2480.0, 2500.0].into_iter().enumerate() {
            g.ver(i as i64 * 60_000, p.sqrt());
        }
        let h = &g.horas[&0];
        assert!(h.salto && h.t_min > h.t_max);
        let ps = pedacos(h);
        assert!(perto(ps.last().unwrap().s1, 50.0));
        // a soma do que cada pedaço vale é o caminho de verdade
        let (mut antes, mut total) = (h.abertura.ln(), 0.0);
        for p in &ps {
            total += (p.s1.ln() - antes).abs() * p.peso;
            antes = p.s1.ln();
        }
        assert!((total - h.caminho.values().sum::<f64>()).abs() < 1e-9);
    }

    #[test]
    fn o_banco_vai_e_volta() {
        let mut g = Gravador::novo(&Banco::default(), 7);
        g.ver(10 * HORA, 50.0);
        g.ver(10 * HORA + 90_000, 50.123_456_789_012);
        g.pular(99);
        g.ver(11 * HORA, 51.0);
        let b = Gravador::novo(&g.no_estado(), 0);
        assert_eq!((b.bloco, b.s, b.horas.len()), (99, Some(51.0), 2));
        assert_eq!((b.horas[&(10 * HORA)].max, b.horas[&(10 * HORA)].t_max), (50.123_456_79, 90_000));
        assert!(b.horas[&(11 * HORA)].salto);
    }

    #[test]
    fn os_textos() {
        let esp: Especie = da_especie();
        assert_eq!(descrever(&esp.com(&[])), "±3% · remonta depois de 1 h fora");
        let g = esp.com(&[("pool", json!("cbbtc_usdc")), ("largura", json!(0.005)), ("regra", json!("espera"))]);
        assert_eq!(descrever(&g), "cbBTC/USDC · ±0,5% · espera 3 dias fora · taxas de volta a cada 7 dias");
        assert_eq!(descrever(&esp.com(&[("largura", json!(0))])), "Faixa cheia");
    }
}
