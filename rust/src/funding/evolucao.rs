//! A Evolução do Funding (tools/papel/funding_evolucao.py): a espécie "carry", refeita com um passo por dia por um banco
//! com o financiamento somado e os preços de cada dia, que a forma escreve a cada rodada.

use super::dados::{Aave, Dados as DadosDeHora, MOEDAS, Medias, custos, manutencao, moeda};
use super::posicao::Posicao;
use super::versao::custo_caixa;
use super::{ALAV_MAX, ao_ano};
use crate::conta::{CAPITAL, Cdi, Resumo, cdi_ano_da_serie};
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Estado, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, arred_int, maior, pot, soma};
use crate::tempo::{Dia, dia_num, iso, ordinal};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const VERSAO: i64 = 1;
const BANCO_V: i64 = 1;
/// Dias guardados por moeda.
const MAX_DIAS: usize = 260;
/// A média mais longa que um gene pode pedir: o laboratório começa depois desses dias.
const MEDIA_MAX: i64 = 14;
const CDI_PADRAO: f64 = 0.149;

const FRASE: &str = "Versões do carry que evoluem: toda semana as piores regras saem, as melhores se cruzam e, às vezes, um gene muda. Só no papel.";
const AVISOS: [&str; 4] = [
    "Só simulação, com saldo fictício: nenhuma ordem, nenhuma conta.",
    "Aqui as contas andam um passo por dia (o financiamento somado do dia, o preço do fechamento, a liquidação pela máxima do dia); as versões do teste andam de hora em hora.",
    "O controle é o BTC 1× refeito por este simulador: não bate centavo a centavo com a conta BTC 1× do teste.",
    "A alavancagem nunca passa de 3×.",
];
const ESPECIE: &str = include_str!("especie.json");

// ---------------------------------------------------------------------------------------------- o banco de dias
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Banco {
    v: i64,
    moedas: IndexMap<String, NoBanco>,
    ate: Option<String>,
    /// o dia da última rodada, ainda incompleto
    parcial: Option<String>,
    #[serde(default)]
    lev: IndexMap<String, Option<i64>>,
}

/// Uma moeda no banco: um valor por dia, sem buracos.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct NoBanco {
    /// o 1º dia
    d0: Option<String>,
    /// a soma do financiamento das 24 horas
    f: Vec<f64>,
    /// o fechamento e a máxima do perpétuo, e o fechamento do à vista
    p: Vec<f64>,
    h: Vec<f64>,
    s: Vec<f64>,
}

#[derive(Clone, Copy, Default)]
struct NoDia {
    funding: f64,
    perp: f64,
    maxima: f64,
    vista: f64,
}

/// 7 algarismos.
fn sig(v: f64) -> f64 {
    format!("{v:.6e}").parse().unwrap_or(v)
}

impl NoBanco {
    fn inicio(&self) -> Option<Dia> {
        self.d0.as_deref().map(ordinal)
    }

    fn dia(&self, k: usize) -> Option<NoDia> {
        Some(NoDia { funding: *self.f.get(k)?, perp: self.p[k], maxima: self.h[k], vista: self.s[k] })
    }

    fn por(&mut self, x: NoDia) {
        self.f.push(x.funding);
        self.p.push(x.perp);
        self.h.push(x.maxima);
        self.s.push(x.vista);
    }

    /// Escreve o dia `k`; os dias pulados antes dele ficam sem taxa, com o preço de antes.
    fn escrever(&mut self, k: usize, x: NoDia) {
        while self.f.len() < k {
            let antes = self.f.len().checked_sub(1).and_then(|u| self.dia(u)).unwrap_or(x);
            self.por(NoDia { funding: 0.0, ..antes });
        }
        if k == self.f.len() {
            self.por(x);
        } else {
            (self.f[k], self.p[k], self.h[k], self.s[k]) = (x.funding, x.perp, x.maxima, x.vista);
        }
    }
}

/// O que as horas de um dia dizem.
#[derive(Default)]
struct Somado {
    funding: f64,
    horas: usize,
    perp: Option<f64>,
    maxima: f64,
    vista: Option<f64>,
}

/// True enquanto o banco não tem história: a rodada baixa os 180 dias uma vez para semeá-lo.
pub fn precisa_semear(b: Option<&Banco>) -> bool {
    !b.is_some_and(|b| b.v == BANCO_V && b.moedas.values().any(|x| x.f.len() as i64 > MEDIA_MAX + 7))
}

/// Escreve os dias que os dados da rodada cobrem: o inteiro (24 taxas) sempre; o incompleto, só o de hoje ou o que o
/// banco não tinha. Devolve quantos.
fn atualizar(b: &mut Banco, d: &DadosDeHora, agora: i64) -> usize {
    let hoje = dia_num(agora);
    let mut escritos = 0;
    for m in MOEDAS {
        let x = d.da(m);
        if x.taxas.is_empty() || x.perp.0.is_empty() {
            continue;
        }
        let mut dias: BTreeMap<Dia, Somado> = BTreeMap::new();
        for (t, r) in &x.taxas {
            let s = dias.entry(dia_num(t - 1)).or_default(); // a taxa paga à meia-noite é do dia que acabou
            s.funding += r;
            s.horas += 1;
        }
        for (t, maxima, fecha) in &x.perp.0 {
            if let Some(s) = dias.get_mut(&dia_num(*t)) {
                (s.perp, s.maxima) = (Some(*fecha), maior(s.maxima, *maxima));
            }
        }
        for (t, _, fecha) in &x.spot.0 {
            if let Some(s) = dias.get_mut(&dia_num(*t)) {
                s.vista = Some(*fecha);
            }
        }
        let nb = b.moedas.entry(m.into()).or_default();
        for (dia, s) in dias {
            let Some(perp) = s.perp.filter(|_| dia <= hoje) else { continue };
            let d0 = ordinal(nb.d0.get_or_insert_with(|| iso(dia)));
            // o banco só cresce para a frente
            let Ok(k) = usize::try_from(dia - d0) else { continue };
            if s.horas < 24 && dia != hoje && k < nb.f.len() {
                continue;
            }
            let maxima = sig(maior(s.maxima, perp));
            nb.escrever(
                k,
                NoDia { funding: arred(s.funding, 8), perp: sig(perp), maxima, vista: sig(s.vista.unwrap_or(perp)) },
            );
            escritos += 1;
        }
        let corte = nb.f.len().saturating_sub(MAX_DIAS);
        if corte > 0 {
            for serie in [&mut nb.f, &mut nb.p, &mut nb.h, &mut nb.s] {
                serie.drain(..corte);
            }
            nb.d0 = nb.inicio().map(|d| iso(d + corte as i64));
        }
    }
    b.ate = Some(iso(hoje));
    b.parcial = Some(iso(hoje));
    b.lev = MOEDAS.into_iter().map(|m| (m.into(), Some(d.da(m).alav_max))).collect();
    escritos
}

// ---------------------------------------------------------------------------------------------- o banco para o simulador
struct DoBanco<'a> {
    moedas: IndexMap<&'static str, (Dia, &'a NoBanco)>,
    b: &'a Banco,
    parcial: Option<Dia>,
    aave: Option<&'a Aave>,
    medias: Medias,
}

impl<'a> DoBanco<'a> {
    fn novo(b: &'a Banco, aave: Option<&'a Aave>) -> Self {
        let com_dias = |(m, x): (&String, &'a NoBanco)| Some((moeda(m)?, (x.inicio().filter(|_| !x.f.is_empty())?, x)));
        DoBanco {
            moedas: b.moedas.iter().filter_map(com_dias).collect(),
            b,
            parcial: b.parcial.as_deref().map(ordinal),
            aave,
            medias: Medias::default(),
        }
    }

    fn dia(&self, m: &str, d: Dia) -> Option<NoDia> {
        let (d0, x) = self.moedas.get(m)?;
        x.dia(usize::try_from(d - d0).ok()?)
    }

    /// A média por hora do financiamento nos `n` dias até `d`.
    fn media(&self, m: &'static str, d: Dia, n: i64) -> Option<f64> {
        *self.medias.borrow_mut().entry((m, d, n)).or_insert_with(|| {
            let (d0, x) = self.moedas.get(m)?;
            let ate = usize::try_from(d - d0).ok()? + 1;
            let de = ate.saturating_sub(n as usize);
            let vs = &x.f[de.min(x.f.len())..ate.min(x.f.len())];
            (!vs.is_empty()).then(|| soma(vs.iter().copied()) / (24 * vs.len()) as f64)
        })
    }

    fn juro(&self, d: Dia) -> f64 {
        let Some(a) = self.aave else { return 0.0 };
        maior(0.0, a.serie.get(&iso(d)).copied().or(a.atual).unwrap_or(0.0))
    }

    fn manutencao(&self, m: &str) -> f64 {
        manutencao(m, self.b.lev.get(m).copied().flatten())
    }
}

// ---------------------------------------------------------------------------------------------- o simulador
/// Os genes de uma versão.
struct Regra {
    /// None: o rodízio das 4
    moeda: Option<&'static str>,
    alav: f64,
    seletiva: bool,
    media: i64,
    entra: f64,
    sai: f64,
    troca: i64,
    dif: f64,
    caixa: bool,
}

impl Regra {
    fn ler(g: &Genes) -> Self {
        let num = |k: &str| g.get(k).and_then(numero).unwrap_or(0.0);
        let texto = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or("");
        let seletiva = texto("regra") == "seletiva";
        Regra {
            moeda: moeda(texto("moedas")),
            alav: num("alav").min(ALAV_MAX),
            seletiva,
            media: num("media") as i64,
            entra: num("entra"),
            sai: num("entra") - num("folga"),
            troca: num("troca") as i64,
            dif: num("dif"),
            caixa: seletiva && g.get("caixa") == Some(&json!(true)),
        }
    }
}

struct Simulador {
    alav: f64,
    pos: Posicao,
    na_aave: bool,
    custos: f64,
}

impl Simulador {
    fn mover_caixa(&mut self, ida: bool) {
        let c = custo_caixa(self.pos.caixa, ida);
        self.pos.caixa = maior(0.0, self.pos.caixa - c);
        self.custos += c;
        self.na_aave = ida;
    }

    fn montar(&mut self, m: &str, x: NoDia) {
        if self.na_aave {
            self.mover_caixa(false);
        }
        self.custos += self.pos.montar(x.vista, x.perp, self.alav, custos(m)).custo;
    }

    fn desmontar(&mut self, m: &str, x: NoDia) {
        self.custos += self.pos.desmontar(x.vista, x.perp, custos(m)).custo;
    }
}

impl Dados for DoBanco<'_> {
    fn tem_dados(&self) -> bool {
        self.moedas.contains_key("BTC")
    }

    fn primeiro(&self) -> Option<Dia> {
        self.moedas.values().map(|x| x.0).max().map(|d| d + MEDIA_MAX)
    }

    /// Um passo por dia: o financiamento entra de uma vez, pelo preço do fechamento, e a regra decide no fim do dia (não
    /// no de hoje, que ainda não acabou).
    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let r = Regra::ler(genes);
        let das_4 = || self.moedas.keys().copied();
        let moedas: Vec<&'static str> =
            r.moeda.map_or_else(|| MOEDAS.into_iter().filter(|m| das_4().any(|x| x == *m)).collect(), |m| vec![m]);
        let mut s = Simulador { alav: r.alav, pos: Posicao::com_caixa(CAPITAL), na_aave: false, custos: 0.0 };
        // a moeda de agora, o último dia dela com preço e o dia em que entrou nela
        let (mut atual, mut ultimo, mut entrou) = (r.moeda, None::<NoDia>, None::<Dia>);
        let (mut dentro, mut montou, mut serie, mut ops, mut n_liq) = (false, false, vec![], 0, 0);
        let (mut pico, mut queda) = (CAPITAL, 0.0);
        for d in inicio..=hoje {
            let mut x = atual.and_then(|m| self.dia(m, d));
            ultimo = x.or(ultimo);
            if let (Some(m), Some(x)) = (atual, x)
                && dentro
                && s.pos.qp > 0.0
            {
                n_liq += i64::from(s.pos.liquidar_se(x.maxima, self.manutencao(m)).is_some());
                if s.pos.qp > 0.0 {
                    s.pos.financiar(x.funding, x.perp);
                }
            }
            if s.na_aave && s.pos.caixa > 0.0 {
                s.pos.caixa *= pot(1.0 + self.juro(d), 1.0 / 365.0);
            }
            if self.parcial != Some(d) {
                // (moeda, a média, o dia dela), só as que têm os dois
                let medias: Vec<(&'static str, f64, NoDia)> =
                    moedas.iter().filter_map(|m| Some((*m, self.media(m, d, r.media)?, self.dia(m, d)?))).collect();
                let da = |m: &str| medias.iter().find(|x| x.0 == m).copied();
                let melhor = medias.iter().copied().reduce(|a, b| if (b.1, b.0) > (a.1, a.0) { b } else { a });
                let alvo = if r.moeda.is_some() { atual.and_then(da) } else { melhor };
                if !dentro {
                    if let Some((m, _, dia)) = alvo.filter(|a| !r.seletiva || ao_ano(a.1) > r.entra) {
                        s.montar(m, dia);
                        (atual, x, ultimo, entrou) = (Some(m), Some(dia), Some(dia), Some(d));
                        (dentro, montou) = (true, true);
                        ops += 1;
                    }
                } else if let (Some(m), Some(dia)) = (atual, x) {
                    let media = da(m).map(|x| x.1);
                    let baixa = |v: f64| ao_ano(v) < r.sai;
                    if r.seletiva
                        && media.is_some_and(baixa)
                        && (r.moeda.is_some() || melhor.is_none_or(|x| baixa(x.1)))
                    {
                        s.desmontar(m, dia);
                        dentro = false;
                        ops += 1;
                    } else if let Some((outra, dela, dia_dela)) = melhor.filter(|x| r.moeda.is_none() && x.0 != m)
                        && d - entrou.unwrap_or(d) >= r.troca
                        && media.is_none_or(|a| ao_ano(dela - a) >= r.dif)
                    {
                        s.desmontar(m, dia);
                        s.montar(outra, dia_dela);
                        (atual, x, ultimo, entrou) = (Some(outra), Some(dia_dela), Some(dia_dela), Some(d));
                        ops += 1;
                    }
                }
            }
            if let (Some(m), Some(x)) = (atual, x)
                && dentro
                && s.pos.qs + s.pos.qp > 0.0
                && s.pos.fora_do_ponto(x.perp, r.alav)
            {
                s.montar(m, x); // reequilibra, ou remonta depois da liquidação
            }
            if r.caixa && !dentro && !s.na_aave && s.pos.caixa > 1.0 {
                s.mover_caixa(true);
            }
            let total = ultimo.filter(|_| dentro).map_or(s.pos.caixa, |u| s.pos.valor(u.vista, u.perp));
            serie.push((d, arred(total, 2)));
            pico = maior(pico, total);
            queda = maior(queda, if pico > 0.0 { 1.0 - total / pico } else { 0.0 });
        }
        let onde: Vec<String> = match atual {
            Some(m) if dentro => vec![format!("{m} {}×", r.alav)],
            _ if s.na_aave => vec!["Aave (dólar)".into()],
            _ => vec![],
        };
        let extras = json!({"membros": onde, "custos": arred(s.custos, 2), "largadas": 0, "nLiq": n_liq});
        ContaRefeita {
            retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 5),
            serie,
            pior_queda: arred(queda, 4),
            ops,
            montou,
            extras: extras.as_object().cloned().unwrap_or_default(),
        }
    }
}

/// "BTC 1× · sempre dentro"
fn descrever(g: &Genes) -> String {
    let r = Regra::ler(g);
    let mut out = vec![format!("{} {}×", r.moeda.unwrap_or("Rodízio"), r.alav)];
    if r.seletiva {
        out.push(format!("entra a {}%, sai a {}%", arred_int(r.entra * 100.0), arred_int(r.sai * 100.0)));
        if r.caixa {
            out.push("caixa na Aave".into());
        }
    } else {
        out.push("sempre dentro".into());
    }
    if r.moeda.is_none() || r.seletiva {
        out.push(if r.media == 1 { "média de 1 dia".into() } else { format!("média de {} dias", r.media) });
    }
    out.join(" · ")
}

/// O banco anda com os dados desta rodada, o laboratório e a liga rodam. Null sem dados.
pub fn avancar(
    banco: &mut Option<Banco>,
    evolucao: &mut Option<Estado>,
    d: &DadosDeHora,
    aave: Option<&Aave>,
    (agora, exemplo): (i64, bool),
    cdi: &Cdi,
    log: &mut Vec<String>,
) -> Value {
    let b = banco.take().filter(|b| b.v == BANCO_V).unwrap_or(Banco { v: BANCO_V, ..Default::default() });
    let b = banco.insert(b);
    let n = atualizar(b, d, agora);
    let d = DoBanco::novo(b, aave);
    let Some((_, btc)) = d.moedas.get("BTC") else { return Value::Null };
    if n > 10 * MOEDAS.len() {
        let dias = btc.f.len();
        log.push(format!("  evolução (funding): banco com {dias} dias de BTC ({n} dias escritos nesta rodada)"));
    }
    let genes_json: Value = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let esp: Especie = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let seletiva = ("regra", json!("seletiva"));
    let df = Definicao {
        versao: VERSAO,
        especie: &esp,
        genes_json: &genes_json["genes"],
        nome_controle: "BTC 1×",
        da_liga: "do carry",
        rotulo: "funding",
        controle: esp.com(&[]),
        sementes: vec![
            ("eth1", esp.com(&[("moedas", json!("ETH"))])),
            ("hype1", esp.com(&[("moedas", json!("HYPE"))])),
            ("sol1", esp.com(&[("moedas", json!("SOL"))])),
            ("btc3", esp.com(&[("alav", json!(3))])),
            ("seletiva", esp.com(std::slice::from_ref(&seletiva))),
            ("seletiva3", esp.com(&[seletiva.clone(), ("alav", json!(3))])),
            ("rodizio", esp.com(&[("moedas", json!("todas"))])),
            ("seletivaC", esp.com(&[seletiva, ("caixa", json!(true))])),
        ],
        descrever: &descrever,
    };
    let p = if exemplo { Parametros::de_exemplo() } else { Parametros::reais() };
    let mut ev = Evolucao::nova(evolucao.take(), &df, agora, p);
    ev.rodar(&d, &mut |x| log.push(x));
    let metricas = |r: Resumo| r.com_metricas(cdi, cdi_ano_da_serie(cdi, CDI_PADRAO));
    let mut saida = ev.resumo(&d, ("funding", "Funding"), FRASE, &AVISOS, &metricas);
    saida["regras"]["alavMax"] = json!(ALAV_MAX);
    *evolucao = Some(ev.estado());
    saida
}
