//! A Evolução dos Cofres (docs/regras/cofres_evolucao.md): a espécie "carteira de cofres", refeita por um banco com um
//! ponto por dia da cota e do TVL de cada cofre, que o teste fora da amostra semeia e a lista da corretora anda.

use super::dados::{Linha, Pontos, R_MAX};
use super::estado::{Acompanhado, DadosDoCofre, Estado, PartidasDoDia};
use super::passado::PRE_DIAS;
use super::regra::{CONST_DIAS, Constancia, nota};
use super::rodada::Rodada;
use super::simulacao::{CofrePassado, Universo, simular_regras};
use super::{COMISSAO_PADRAO, HLP, VERSOES};
use crate::conta::{CAPITAL, Resumo};
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Evolucao, Parametros};
use crate::fonte::{Resposta, numero};
use crate::genetica::{Especie, Genes};
use crate::num::{arred, arred_int, decrescente, limitar, maior, menor, soma};
use crate::partidas::{DasVersoes, Partidas, comecos};
use crate::tempo::{DIA, Dia, dia_de, dia_num, iso, ordinal};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

const VERSAO: i64 = 1;
const BANCO_V: i64 = 1;
/// Dias de cota guardados por cofre (o que passa disso vira só o topo e a pior queda de antes).
const MAX_DIAS: i64 = 260;
/// Dias sem voltar ao cofre de que saiu pelo stop.
const CASTIGO: i64 = 28;

const FRASE: &str = "Carteiras de cofres que evoluem: toda semana as piores regras saem, as melhores se cruzam e, às vezes, um gene muda. Só no papel.";
const AVISOS: [&str; 4] = [
    "Só simulação, com saldo fictício: nenhum depósito, nenhuma conta.",
    "As contas são refeitas pela cota de cada cofre, um ponto por dia; a comissão do líder sai no saque. A trava do depósito e a parte do líder não entram.",
    "O controle é a regra dos 5 melhores refeita por este simulador: não bate centavo a centavo com a conta 5 melhores do teste.",
    "Os cofres são os do teste fora da amostra (os abertos pelo TVL de hoje e os fechados que ainda estão na lista); quando ele é refeito, a história de cada cofre fica mais fina e as contas podem mudar um pouco.",
];
/// A espécie como o app lê (os genes com os rótulos).
const ESPECIE: &str = include_str!("especie.json");

// ---------------------------------------------------------------------------------------------- o banco
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Banco {
    v: i64,
    pub cofres: IndexMap<String, NoBanco>,
    /// o último dia que a lista andou
    ate: Option<String>,
    /// o 1º dia do laboratório
    primeiro: Option<String>,
    semeado: Option<i64>,
}

/// Um cofre no banco: um valor por dia, sem buracos.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoBanco {
    n: String,
    com: Option<f64>,
    /// criado (ms)
    c: Option<i64>,
    /// o dia em que fechou ou sumiu
    f: Option<String>,
    /// o 1º dia e a cota de cada dia
    d0: String,
    s: Vec<f64>,
    /// o 1º dia e o TVL de cada dia, em milhares de dólares
    a0: Option<String>,
    av: Vec<i64>,
    /// antes do 1º dia: a cota do começo, o topo e a pior queda
    antes: (f64, f64, f64),
    /// da lista na última vez: (lucro desde o início, TVL)
    p: Option<(f64, f64)>,
    /// a cota do acompanhado na última vez
    ci: Option<f64>,
}

fn mil(v: f64) -> i64 {
    arred_int(v / 1000.0)
}

/// O último ponto de cada dia; um dia sem ponto repete o de antes.
fn por_dia(pts: impl Iterator<Item = (i64, f64)>) -> Option<(Dia, Vec<f64>)> {
    let por: BTreeMap<Dia, f64> = pts.map(|(t, v)| (dia_num(t), v)).collect();
    let (&d0, &primeiro) = por.first_key_value()?;
    let mut ult = primeiro;
    let dias = d0..=*por.last_key_value()?.0;
    Some((d0, dias.map(|d| *por.get(&d).inspect(|v| ult = **v).unwrap_or(&ult)).collect()))
}

/// O valor do dia `d` numa série que começa em `d0`: None antes; o último depois do fim.
fn no_dia<T: Copy>(v: &[T], d0: Dia, d: Dia) -> Option<T> {
    let k = usize::try_from(d - d0).ok()?;
    v.get(k).or(v.last()).copied()
}

/// (o topo, a pior queda) andando por `vals`.
fn andar_topo(vals: &[f64], mut pico: f64, mut queda: f64) -> (f64, f64) {
    for &v in vals {
        pico = maior(pico, v);
        queda = maior(queda, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
    }
    (pico, queda)
}

impl NoBanco {
    fn tvl_mil(&self, d: Dia) -> Option<i64> {
        no_dia(&self.av, ordinal(self.a0.as_ref()?), d)
    }

    /// A cota (e o TVL) do dia `d`: os dias que faltaram repetem o último valor.
    fn estender(&mut self, d: Dia, v: f64, tvl: Option<f64>) {
        fn por<T: Copy>(serie: &mut Vec<T>, d0: Dia, d: Dia, v: T) {
            let Ok(k) = usize::try_from(d - d0) else { return };
            let ultimo = serie.last().copied().unwrap_or(v);
            serie.resize(serie.len().max(k + 1), ultimo);
            serie[k] = v;
        }
        por(&mut self.s, ordinal(&self.d0), d, arred(v, 5));
        let Some(tvl) = tvl.map(mil) else { return };
        match &self.a0 {
            Some(a0) => por(&mut self.av, ordinal(a0), d, tvl),
            None => (self.a0, self.av) = (Some(iso(d)), vec![tvl]),
        }
    }

    /// Joga fora os dias antes de `corte`.
    fn podar(&mut self, corte: Dia) {
        let k = corte - ordinal(&self.d0);
        if k <= 0 {
            return;
        }
        let k = (k as usize).min(self.s.len());
        let (i0, pico, queda) = self.antes;
        let (pico, queda) = andar_topo(&self.s[..k], pico, queda);
        self.antes = (i0, arred(pico, 6), arred(queda, 5));
        self.s.drain(..k);
        self.d0 = iso(corte);
        if let Some(a0) = &self.a0
            && let ka = corte - ordinal(a0)
            && ka > 0
        {
            self.av.drain(..(ka as usize).min(self.av.len()));
            self.a0 = Some(iso(corte));
        }
    }
}

/// Os cofres detalhados pelo teste fora da amostra entram no banco, ou trocam a história que ele tinha (os dias depois
/// de `fim`, que vieram da lista, ficam, na escala nova). Devolve quantos.
pub fn semear(est: &mut Estado, dados: &IndexMap<String, DadosDoCofre>, ini: i64, fim: i64) -> usize {
    let vazio = Banco { v: BANCO_V, cofres: IndexMap::new(), ate: None, primeiro: None, semeado: None };
    let b = est.banco_ev.take().filter(|b| b.v == BANCO_V).unwrap_or(vazio);
    let b = est.banco_ev.insert(b);
    let corte = ini - PRE_DIAS * DIA;
    let mut n = 0;
    for (a, x) in dados {
        let velhos: Vec<f64> = x.s.iter().filter(|p| p.0 < corte).map(|p| p.1).collect();
        let Some((d0, s)) = por_dia(x.s.iter().copied().filter(|p| p.0 >= corte)) else { continue };
        if s.len() < 2 {
            continue;
        }
        let s: Vec<f64> = s.into_iter().map(|v| arred(v, 6)).collect();
        let i0 = velhos.first().copied().unwrap_or(s[0]);
        let (pico, queda) = andar_topo(&velhos, 0.0, 0.0);
        let tvl = por_dia(x.av.iter().copied());
        let mut novo = NoBanco {
            n: x.n.clone(),
            com: Some(x.com),
            c: x.c,
            f: x.f.map(dia_de),
            d0: iso(d0),
            s: s.iter().map(|v| arred(*v, 5)).collect(),
            a0: tvl.as_ref().map(|t| iso(t.0)),
            av: tvl.map_or(vec![], |t| t.1.into_iter().map(mil).collect()),
            antes: (arred(i0, 6), arred(pico, 6), arred(queda, 5)),
            p: None,
            ci: None,
        };
        if let Some(velho) = b.cofres.get(a).filter(|_| novo.f.is_none()) {
            novo.continuar(velho, d0 + s.len() as i64 - 1, s[s.len() - 1]);
        }
        b.cofres.insert(a.clone(), novo);
        n += 1;
    }
    if n > 0 {
        let d = dia_de(ini);
        b.primeiro = Some(b.primeiro.take().map_or(d.clone(), |p| p.min(d)));
        b.semeado = Some(fim);
    }
    n
}

impl NoBanco {
    /// Põe no fim os dias que só a história velha tem, na escala desta.
    fn continuar(&mut self, velho: &NoBanco, ultimo_dia: Dia, ultima: f64) {
        let v0 = ordinal(&velho.d0);
        let fim = v0 + velho.s.len() as i64 - 1;
        if let Some(base) = no_dia(&velho.s, v0, ultimo_dia).filter(|b| fim > ultimo_dia && *b > 0.0) {
            let k = ultima / base;
            self.s.extend((ultimo_dia + 1..=fim).filter_map(|d| no_dia(&velho.s, v0, d)).map(|v| arred(v * k, 5)));
            if let Some(a0) = &self.a0 {
                let do_fim = self.av.last().copied().unwrap_or(0);
                let de = ordinal(a0) + self.av.len() as i64;
                self.av.extend((de..=fim).map(|d| velho.tvl_mil(d).filter(|v| *v != 0).unwrap_or(do_fim)));
            }
        }
        (self.p, self.ci) = (velho.p, velho.ci);
    }
}

/// Uma vez por dia: a cota de cada cofre do banco anda até hoje, pela dos acompanhados (mais fina) ou pela lista.
/// Devolve quantos andaram.
fn atualizar(
    b: &mut Banco,
    linhas: &IndexMap<String, Linha>,
    cofres: &IndexMap<String, Acompanhado>,
    agora: i64,
) -> usize {
    let hoje = dia_num(agora);
    let mut n = 0;
    for (a, x) in b.cofres.iter_mut().filter(|(_, x)| x.f.is_none()) {
        let l = linhas.get(a);
        let c = cofres.get(a).filter(|c| c.sumiu.is_none() && c.i != 0.0);
        if l.is_none() && c.is_none() {
            x.f = Some(iso(hoje)); // sumiu da lista: sai pelo último valor
            continue;
        }
        let mut r = None;
        if let Some(c) = c {
            r = x.ci.filter(|ci| *ci != 0.0).map(|ci| c.i / ci - 1.0);
        }
        x.ci = c.map(|c| c.i);
        if let Some(l) = l {
            let pela_lista = || x.p.filter(|p| p.1 > 0.0).map(|p| (l.lucro_total - p.0) / p.1);
            r = r.or_else(pela_lista);
            x.p = Some((arred(l.lucro_total, 2), arred(l.tvl, 2)));
        }
        let ultima = x.s.last().copied().unwrap_or(1.0);
        x.estender(
            hoje,
            ultima * (1.0 + limitar(r.unwrap_or(0.0), -1.0, R_MAX)),
            l.map(|l| l.tvl).or(c.and_then(|c| c.tvl)),
        );
        if l.is_some_and(|l| l.fechado) || c.is_some_and(|c| c.fechado) {
            x.f = Some(iso(hoje));
        }
        n += 1;
    }
    b.ate = Some(iso(hoje));
    let corte = hoje - MAX_DIAS;
    b.cofres.retain(|_, x| x.f.as_ref().is_none_or(|f| ordinal(f) >= corte));
    b.cofres.values_mut().for_each(|x| x.podar(corte));
    b.primeiro = b.primeiro.take().map(|p| iso(ordinal(&p).max(corte + PRE_DIAS)));
    n
}

// ---------------------------------------------------------------------------------------------- as várias partidas
impl NoBanco {
    /// O cofre como o teste no passado o lê, pelo fim de cada dia. O que o banco jogou fora volta como três pontos: a
    /// cota do começo, o topo e a pior queda.
    fn para_o_passado(&self) -> CofrePassado {
        let em = |d: &str, k: usize| (ordinal(d) + k as i64) * DIA + DIA - 1;
        let (i0, pico, queda) = self.antes;
        let primeiro = em(&self.d0, 0);
        let criado = self.c.filter(|c| *c < primeiro - 3 * DIA);
        let mut s: Pontos = match criado {
            Some(c) if pico > 0.0 => vec![(c, i0), (primeiro - 2 * DIA, pico), (primeiro - DIA, pico * (1.0 - queda))],
            Some(c) => vec![(c, i0)],
            None => vec![],
        };
        s.extend(self.s.iter().enumerate().map(|(k, v)| (em(&self.d0, k), *v)));
        let do_dia = |a0: &String| self.av.iter().enumerate().map(|(k, v)| (em(a0, k), *v as f64 * 1000.0)).collect();
        CofrePassado {
            nome: self.n.clone(),
            com: self.com.unwrap_or(COMISSAO_PADRAO),
            lf: None,
            filho_hlp: false,
            criado: self.c,
            fechado: false,
            aceita: true,
            fim_dados: self.f.as_ref().map(|f| em(f, 0)),
            s,
            av: self.a0.as_ref().map(do_dia).unwrap_or_default(),
        }
    }
}

/// Todas as versões começadas do zero em cada dia do banco, com as mesmas regras do teste fora da amostra.
fn varias_partidas(b: &Banco) -> Option<DasVersoes> {
    let ini = (ordinal(b.primeiro.as_ref()?) + 1) * DIA - 1;
    let fim = (ordinal(b.ate.as_ref()?) + 1) * DIA - 1;
    let cofres: Universo = b.cofres.iter().map(|(a, x)| (a.clone(), x.para_o_passado())).collect();
    let jogos: Vec<_> = comecos(ini, fim).map(|(a, z)| simular_regras(&cofres, a, z, &[], true).0).collect();
    let da_versao = |id: &str| Partidas::de_retornos(ini, jogos.iter().map(|c| Some(c.get(id)?.retorno)));
    Some(VERSOES.iter().filter(|v| v.id != "fixos").map(|v| (v.id.into(), da_versao(v.id))).collect())
}

impl Rodada<'_> {
    /// Uma vez por dia, depois que o banco andou.
    pub(super) fn jogar_partidas(&mut self) {
        let hoje = dia_de(self.agora);
        let Some(b) = self.est.banco_ev.as_ref().filter(|b| b.ate.as_ref() == Some(&hoje)) else { return };
        if self.est.partidas.as_ref().is_some_and(|p| p.dia == hoje) {
            return;
        }
        if let Some(versoes) = varias_partidas(b) {
            self.est.partidas = Some(PartidasDoDia { dia: hoje, versoes });
        }
    }
}

// ---------------------------------------------------------------------------------------------- as medidas de um dia
/// Os números de um cofre num dia (os mesmos da regra do teste, pela cota de um ponto por dia).
#[derive(Clone, Copy)]
struct NoDia {
    mes: f64,
    total: f64,
    queda: f64,
    idade: i64,
    tvl: f64,
    nota: f64,
    /// lucro de 90 dias e a constância (None = reprovado ou sem história)
    tri: Option<f64>,
    constancia: Option<f64>,
}

struct Serie<'a> {
    x: &'a NoBanco,
    d0: Dia,
    a0: Option<Dia>,
    fim: Option<Dia>,
    criado: Option<Dia>,
    /// a pior queda acumulada até cada dia
    quedas: Vec<f64>,
}

impl Serie<'_> {
    fn cota(&self, d: Dia) -> Option<f64> {
        no_dia(&self.x.s, self.d0, d)
    }

    fn acabou(&self, d: Dia) -> bool {
        self.fim.is_some_and(|f| d > f)
    }

    fn no_dia(&self, d: Dia) -> Option<NoDia> {
        if d - self.d0 < 1 || self.fim.is_some_and(|f| d >= f) {
            return None;
        }
        let s = &self.x.s;
        let k = ((d - self.d0) as usize).min(s.len() - 1);
        let (i_t, i_0, i_m) = (s[k], self.x.antes.0, s[k.saturating_sub(30)]);
        if i_t <= 0.0 || i_m <= 0.0 || i_0 <= 0.0 {
            return None;
        }
        let (mes, total, queda) = (i_t / i_m - 1.0, i_t / i_0 - 1.0, self.quedas[k]);
        let idade = self.criado.map_or(k as i64, |c| d - c);
        let primeiro_tvl = self.x.av.first().copied().unwrap_or(0);
        let tvl_mil = self.a0.and_then(|a0| no_dia(&self.x.av, a0, d)).filter(|v| *v != 0).unwrap_or(primeiro_tvl);
        let tvl = 1000.0 * tvl_mil as f64;
        let c = k.checked_sub(CONST_DIAS as usize).and_then(|de| Constancia::de_valores(&s[de..=k]));
        Some(NoDia {
            mes,
            total,
            queda,
            idade,
            tvl,
            nota: nota(mes, total, idade as f64, queda, tvl),
            tri: c.map(|c| c.lucro),
            constancia: c.filter(Constancia::ok).map(|c| c.razao),
        })
    }
}

type MedidasDoDia<'a> = Rc<Vec<(&'a str, NoDia)>>;

/// O banco para o simulador, com as medidas de cada dia guardadas.
struct DoBanco<'a> {
    series: IndexMap<&'a str, Serie<'a>>,
    primeiro: Option<Dia>,
    dias: RefCell<HashMap<Dia, MedidasDoDia<'a>>>,
}

impl<'a> DoBanco<'a> {
    fn novo(b: &'a Banco) -> Self {
        let serie = |x: &'a NoBanco| {
            let (_, mut pico, mut queda) = x.antes;
            let quedas = x.s.iter().map(|v| {
                (pico, queda) = andar_topo(&[*v], pico, queda);
                queda
            });
            Serie {
                quedas: quedas.collect(),
                x,
                d0: ordinal(&x.d0),
                a0: x.a0.as_deref().map(ordinal),
                fim: x.f.as_deref().map(ordinal),
                criado: x.c.filter(|c| *c != 0).map(dia_num),
            }
        };
        // um cofre que parou de andar antes da poda fica sem nenhum dia
        let series: IndexMap<_, _> =
            b.cofres.iter().filter(|(_, x)| !x.s.is_empty()).map(|(a, x)| (a.as_str(), serie(x))).collect();
        let primeiro = b.primeiro.as_deref().map(ordinal).filter(|_| !series.is_empty());
        DoBanco { series, primeiro, dias: RefCell::default() }
    }

    fn medidas(&self, d: Dia) -> MedidasDoDia<'a> {
        let todas = || Rc::new(self.series.iter().filter_map(|(a, s)| Some((*a, s.no_dia(d)?))).collect());
        self.dias.borrow_mut().entry(d).or_insert_with(todas).clone()
    }

    /// Os cofres que passam na regra da versão no dia, do melhor para o pior (sem o HLP).
    fn escolher(&self, r: &Regra, d: Dia) -> Vec<&'a str> {
        let mut ok: Vec<(f64, &str)> = self
            .medidas(d)
            .iter()
            .filter(|(a, m)| {
                *a != HLP && m.tvl >= r.tvl && m.idade >= r.idade && m.queda <= r.queda && m.mes > 0.0 && m.total > 0.0
            })
            .filter_map(|(a, m)| Some((r.ordem.de(m)?, *a)))
            .collect();
        ok.sort_by(|a, b| decrescente(a.0, b.0).then(a.1.cmp(b.1)));
        ok.into_iter().map(|x| x.1).collect()
    }
}

// ---------------------------------------------------------------------------------------------- o simulador
#[derive(Clone, Copy)]
enum Ordenar {
    Nota,
    Mes,
    Tri,
    Constancia,
}

impl Ordenar {
    fn de(self, m: &NoDia) -> Option<f64> {
        match self {
            Ordenar::Nota => Some(m.nota),
            Ordenar::Mes => Some(m.mes),
            Ordenar::Tri => m.tri,
            Ordenar::Constancia => m.constancia,
        }
    }
}

/// Os genes de uma versão.
struct Regra {
    ordem: Ordenar,
    n: usize,
    tvl: f64,
    idade: i64,
    queda: f64,
    fica: i64,
    stop: f64,
    hlp: f64,
}

impl Regra {
    fn ler(g: &Genes) -> Self {
        let num = |k: &str| g.get(k).and_then(numero).unwrap_or(0.0);
        Regra {
            ordem: match g.get("ordem").and_then(Value::as_str) {
                Some("mes") => Ordenar::Mes,
                Some("tri") => Ordenar::Tri,
                Some("const") => Ordenar::Constancia,
                _ => Ordenar::Nota,
            },
            n: num("n") as usize,
            tvl: num("tvl"),
            idade: num("idade") as i64,
            queda: num("queda"),
            fica: num("fica") as i64,
            stop: num("stop"),
            hlp: num("hlp"),
        }
    }
}

struct Posicao {
    cotas: f64,
    base: f64,
    pico: f64,
    desde: Dia,
}

/// A carteira de uma versão: sem trava, a comissão paga no saque.
struct Simulador<'a, 'b> {
    d: &'b DoBanco<'a>,
    pos: IndexMap<&'a str, Posicao>,
    caixa: f64,
    custos: f64,
}

impl<'a> Simulador<'a, '_> {
    fn vale(&self, a: &str, d: Dia) -> f64 {
        self.pos[a].cotas * self.d.series[a].cota(d).unwrap_or(0.0)
    }

    fn com(&self, a: &str) -> f64 {
        self.d.series[a].x.com.unwrap_or(COMISSAO_PADRAO)
    }

    fn liquido(&self, a: &str, d: Dia) -> f64 {
        let v = self.vale(a, d);
        v - self.com(a) * maior(0.0, v - self.pos[a].base)
    }

    fn total(&self, d: Dia) -> f64 {
        self.caixa + soma(self.pos.keys().map(|a| self.liquido(a, d)))
    }

    fn tirar(&mut self, a: &str, d: Dia, parte: f64) {
        let v = self.vale(a, d);
        let taxa = self.com(a) * maior(0.0, v - self.pos[a].base) * parte;
        self.custos += taxa;
        self.caixa += v * parte - taxa;
        if parte >= 1.0 {
            self.pos.shift_remove(a);
        } else {
            let p = &mut self.pos[a];
            p.cotas *= 1.0 - parte;
            p.base *= 1.0 - parte;
        }
    }

    fn por(&mut self, a: &'a str, d: Dia, v: f64) {
        let Some(c) = self.d.series[a].cota(d).filter(|c| *c > 0.0 && v > 0.01) else { return };
        let v = menor(v, self.caixa);
        let p = self.pos.entry(a).or_insert(Posicao { cotas: 0.0, base: 0.0, pico: 0.0, desde: d });
        p.cotas += v / c;
        p.base += v;
        p.pico = maior(p.pico, p.cotas * c);
        self.caixa -= v;
    }

    /// As partes certas: o HLP com a dele (tudo, se a regra não achou cofre nenhum) e o resto igual.
    fn repartir(&mut self, d: Dia, membros: &[&'a str], novos: &[&'a str], no_hlp: f64) {
        let hlp = self
            .d
            .series
            .get_key_value(HLP)
            .filter(|(_, s)| no_hlp != 0.0 && s.cota(d).is_some_and(|c| c != 0.0) && !s.acabou(d));
        let alvo: Vec<&str> = membros.iter().chain(novos).copied().collect();
        let total = self.total(d);
        let parte = match hlp {
            Some(_) if alvo.is_empty() => 1.0,
            Some(_) => no_hlp,
            None => 0.0,
        };
        let mut quer: IndexMap<&'a str, f64> =
            alvo.iter().map(|a| (*a, total * (1.0 - parte) / alvo.len() as f64)).collect();
        if let Some((a, _)) = hlp {
            quer.insert(a, total * parte);
        }
        for a in self.pos.keys().copied().collect::<Vec<_>>() {
            let (v, meta) = (self.liquido(a, d), quer.get(a).copied().unwrap_or(0.0));
            if v > meta + 0.01 && v > 0.0 {
                self.tirar(a, d, menor(1.0, (v - meta) / v));
            }
        }
        let (primeiro, depois): (Vec<_>, Vec<_>) = quer.into_iter().partition(|(a, _)| novos.contains(a));
        for (a, meta) in primeiro.into_iter().chain(depois) {
            let tem = if self.pos.contains_key(a) { self.liquido(a, d) } else { 0.0 };
            self.por(a, d, meta - tem);
        }
    }
}

impl Dados for DoBanco<'_> {
    fn tem_dados(&self) -> bool {
        self.primeiro.is_some()
    }

    fn primeiro(&self) -> Option<Dia> {
        self.primeiro
    }

    /// Antes de a regra achar algum cofre, o dinheiro fica parado. O valor de cada dia já desconta a comissão que seria
    /// paga no saque.
    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let r = Regra::ler(genes);
        let mut s = Simulador { d: self, pos: IndexMap::new(), caixa: CAPITAL, custos: 0.0 };
        let mut ban: HashMap<&str, Dia> = HashMap::new();
        let (mut serie, mut ops, mut largadas, mut montou, mut repor) = (vec![], 0, 0, false, false);
        let (mut pico, mut queda) = (CAPITAL, 0.0);
        for d in inicio..=hoje {
            for a in s.pos.keys().copied().collect::<Vec<_>>() {
                let v = s.vale(a, d);
                let p = &mut s.pos[a];
                p.pico = maior(p.pico, v);
                let bateu = r.stop != 0.0 && a != HLP && v <= p.pico * (1.0 - r.stop);
                let acabou = self.series[a].acabou(d);
                if acabou || bateu {
                    s.tirar(a, d, 1.0);
                    repor = true;
                }
                if bateu && !acabou {
                    ban.insert(a, d + CASTIGO);
                    largadas += 1;
                }
            }
            let semana = (d - inicio) % 7 == 0;
            if semana || repor || !montou {
                let mut passam = self.escolher(&r, d);
                passam.retain(|a| ban.get(a).is_none_or(|ate| *ate <= d));
                let antes: HashSet<&str> = s.pos.keys().copied().collect();
                if semana {
                    let venceu = |a: &&str| *a != HLP && !passam.contains(a) && d - s.pos[*a].desde >= r.fica;
                    for a in s.pos.keys().copied().filter(venceu).collect::<Vec<_>>() {
                        s.tirar(a, d, 1.0);
                    }
                }
                let membros: Vec<&str> = s.pos.keys().copied().filter(|a| *a != HLP).collect();
                passam.retain(|a| !s.pos.contains_key(a));
                passam.truncate(r.n.saturating_sub(membros.len()));
                if semana || !montou {
                    s.repartir(d, &membros, &passam, r.hlp);
                } else if !passam.is_empty() && s.caixa > 1.0 {
                    // uma vaga abriu no meio da semana: o dinheiro parado vai para quem entra
                    let cada = s.caixa / passam.len() as f64;
                    for a in &passam {
                        s.por(a, d, cada);
                    }
                }
                montou |= !s.pos.is_empty();
                if s.pos.keys().copied().collect::<HashSet<_>>() != antes {
                    ops += 1;
                }
                repor = false;
            }
            let total = s.total(d);
            serie.push((d, arred(total, 2)));
            pico = maior(pico, total);
            queda = maior(queda, if pico > 0.0 { 1.0 - total / pico } else { 0.0 });
        }
        let mut membros: Vec<&str> =
            s.pos.keys().map(|a| if *a == HLP { "HLP" } else { &self.series[a].x.n }).collect();
        membros.sort_by_key(|x| (*x == "HLP", x.to_lowercase()));
        let extras = json!({"membros": membros, "custos": arred(s.custos, 2), "largadas": largadas});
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

/// "5 cofres · nota de hoje · stop a −15%"
fn descrever(esp: &Especie, g: &Genes) -> String {
    let gene = |k: &str| esp.genes.iter().find(|x| x.k == k);
    let rotulo = |k: &str| {
        let v = g[k].as_str().map_or_else(|| g[k].to_string(), Into::into);
        gene(k).and_then(|x| x.rotulos.get(&v).cloned()).unwrap_or(v)
    };
    let r = Regra::ler(g);
    let mut out =
        vec![if r.n == 1 { "1 cofre".into() } else { format!("{} cofres", r.n) }, rotulo("ordem").to_lowercase()];
    if gene("tvl").is_some_and(|x| numero(&x.neutro) != Some(r.tvl)) {
        out.push(format!("de {} ou mais", rotulo("tvl")));
    }
    if r.stop != 0.0 {
        out.push(format!("stop a −{}%", arred_int(r.stop * 100.0)));
    }
    if r.hlp != 0.0 {
        out.push(format!("{}% no HLP", arred_int(r.hlp * 100.0)));
    }
    out.join(" · ")
}

impl Rodada<'_> {
    /// O banco anda (uma vez por dia), o laboratório e a liga rodam. Null enquanto o banco não foi semeado.
    pub(super) fn avancar_evolucao(&mut self) -> Resposta<Value> {
        let hoje = dia_de(self.agora);
        let parado = |b: &Banco| !b.cofres.is_empty() && b.ate.as_ref() != Some(&hoje);
        if self.est.banco_ev.as_ref().is_some_and(parado) {
            self.linhas()?;
            let linhas = self.linhas()?.clone();
            if let Some(b) = &mut self.est.banco_ev {
                let n = atualizar(b, &linhas, &self.est.cofres, self.agora);
                let texto = format!("  evolução (cofres): banco com {} cofres; {n} andaram até hoje", b.cofres.len());
                self.nota(texto);
            }
        }
        let Some(banco) = &self.est.banco_ev else { return Ok(Value::Null) };
        let d = DoBanco::novo(banco);
        if !d.tem_dados() {
            return Ok(Value::Null);
        }
        let genes_json: Value = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
        let esp: Especie = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
        let sementes = vec![
            ("top10", esp.com(&[("n", json!(10))])),
            ("top5s", esp.com(&[("stop", json!(0.15))])),
            ("grandes", esp.com(&[("tvl", json!(1_000_000))])),
            ("constancia", esp.com(&[("ordem", json!("const"))])),
            ("mix50", esp.com(&[("hlp", json!(0.5))])),
            ("mix25", esp.com(&[("hlp", json!(0.25))])),
        ];
        let df = Definicao {
            versao: VERSAO,
            especie: &esp,
            genes_json: &genes_json["genes"],
            nome_controle: "5 melhores",
            da_liga: "das carteiras de cofres",
            rotulo: "cofres",
            controle: esp.com(&[]),
            sementes,
            descrever: &|g| descrever(&esp, g),
        };
        let p = if self.exemplo { Parametros::de_exemplo() } else { Parametros::reais() };
        let mut ev = Evolucao::nova(self.est.evolucao.take(), &df, self.agora, p);
        let log = &mut self.log;
        ev.rodar(&d, &mut |x| log.push(x));
        let cdi = self.cdi;
        let metricas = |r: Resumo| r.com_metricas(cdi, super::cdi_ano(cdi));
        let saida = ev.resumo(&d, ("cofres", "Cofres"), FRASE, &AVISOS, &metricas);
        self.est.evolucao = Some(ev.estado());
        Ok(saida)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cofres::regra::medidas;

    #[test]
    fn a_queda_de_antes_do_banco_volta_no_passado() {
        let d = |k: i64| iso(1000 + k);
        let x = NoBanco {
            n: "a".into(),
            com: None,
            c: Some(900 * DIA),
            f: None,
            d0: d(0),
            s: (0..60).map(|k| 1.5 + k as f64 / 100.0).collect(),
            a0: Some(d(0)),
            av: vec![200],
            antes: (1.0, 2.0, 0.45),
            p: None,
            ci: None,
        };
        let c = x.para_o_passado();
        let m = medidas(&c.s, &c.av, c.criado, 1040 * DIA, None).unwrap();
        // sem ela, um cofre que já caiu 45% passaria pela regra dos 30%
        assert!((m.pior_queda - 0.45).abs() < 1e-9);
        assert_eq!((m.tvl, m.idade_dias), (200_000.0, 140.0));
        assert!((m.lucro_total - 0.89).abs() < 0.011);
    }
}
