//! O motor comum da Evolução das formas refeitas por séries diárias (tools/papel/evolucao_series.py, onde as regras
//! estão explicadas): o laboratório (gerações no passado, uma vez por dia) e a liga (ao vivo, com a virada na segunda).
//!
//! A forma entrega a `Definicao` da espécie e os `Dados` (que refazem a conta de uma versão do zero).

use crate::conta::{CAPITAL, Resumo};
use crate::genetica::{Especie, Genes, NOMES, Origem, SOBRENOMES, chave, por_periodo, romano};
use crate::num::{arred, crescente, decrescente, desvio_pop, maior, media, mediana, primeiro_maior, repr};
use crate::sorte::Sorte;
use crate::tempo::{Dia, dia_num, iso, ordinal, segunda_da_semana, semana_num};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

const JANELAS: usize = 3;
const MAX_HIST: usize = 300;
const HIST_SAIDA: usize = 150;
const SERIE_SAIDA: usize = 120;
const COM_SERIE: usize = 6;
const MAX_SEMANAS: usize = 52;
const ARVORE_NIVEIS: usize = 4;
const MAX_EVENTOS: usize = 40;
const MAX_COROADAS: usize = 12;

/// Os números da evolução.
#[derive(Clone, Debug)]
pub struct Parametros {
    pub pop: usize,
    pub sobrevivem: usize,
    pub filhas: usize,
    pub mutantes: usize,
    pub novatas: usize,
    pub geracoes_dia: usize,
    pub min_dias_lab: i64,
    pub pop_liga: usize,
    pub saem_liga: usize,
    pub do_lab: usize,
    pub filhas_liga: usize,
    pub mutantes_liga: usize,
    pub semanas_nota: usize,
    pub semanas_coroa: usize,
    pub min_dias_semana: usize,
}

impl Parametros {
    pub fn reais() -> Self {
        Parametros {
            pop: 24,
            sobrevivem: 12,
            filhas: 8,
            mutantes: 2,
            novatas: 2,
            geracoes_dia: 10,
            min_dias_lab: 28,
            pop_liga: 24,
            saem_liga: 6,
            do_lab: 3,
            filhas_liga: 2,
            mutantes_liga: 1,
            semanas_nota: 4,
            semanas_coroa: 4,
            min_dias_semana: 5,
        }
    }

    /// Uma versão pequena, para o mercado de mentira.
    pub fn de_exemplo() -> Self {
        Parametros {
            pop: 8,
            sobrevivem: 4,
            filhas: 2,
            mutantes: 1,
            novatas: 1,
            geracoes_dia: 2,
            min_dias_lab: 8,
            pop_liga: 8,
            saem_liga: 2,
            do_lab: 1,
            filhas_liga: 1,
            mutantes_liga: 1,
            semanas_coroa: 2,
            min_dias_semana: 3,
            ..Self::reais()
        }
    }

    fn regras(&self) -> Value {
        json!({"pop": self.pop, "sobrevivem": self.sobrevivem, "filhas": self.filhas, "mutantes": self.mutantes,
               "novatas": self.novatas, "geracoesDia": self.geracoes_dia, "minDiasLab": self.min_dias_lab,
               "janelas": JANELAS, "popLiga": self.pop_liga, "saemLiga": self.saem_liga, "doLab": self.do_lab,
               "semanasNota": self.semanas_nota, "semanasCoroa": self.semanas_coroa, "minDiasSemana": self.min_dias_semana})
    }
}

/// O que a forma diz da espécie dela.
pub struct Definicao<'a> {
    pub versao: i64,
    pub especie: &'a Especie,
    /// O JSON dos genes como o app lê.
    pub genes_json: &'a Value,
    pub nome_controle: &'a str,
    /// "das carteiras de cofres"
    pub da_liga: &'a str,
    /// O nome no log.
    pub rotulo: &'a str,
    pub controle: Genes,
    /// (de que versão do teste veio, genes)
    pub sementes: Vec<(&'a str, Genes)>,
    pub descrever: &'a dyn Fn(&Genes) -> String,
}

/// A conta de uma versão, refeita do zero.
#[derive(Clone, Debug, Default)]
pub struct ContaRefeita {
    pub serie: Vec<(Dia, f64)>,
    pub retorno: f64,
    pub pior_queda: f64,
    pub ops: i64,
    /// Chegou a montar a posição alguma vez.
    pub montou: bool,
    /// O que mais vai no `aoVivo` da saída.
    pub extras: Map<String, Value>,
}

pub trait Dados {
    /// Já dá para começar a liga.
    fn tem_dados(&self) -> bool;
    /// O 1º dia do laboratório.
    fn primeiro(&self) -> Option<Dia>;
    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita;
}

// ---------------------------------------------------------------------------------------------- o estado
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    pub v: i64,
    contador: i64,
    arvore: IndexMap<String, No>,
    lab: Option<Laboratorio>,
    liga: Option<Liga>,
    eventos: Vec<crate::conta::Evento>,
    semente: u64,
    #[serde(rename = "labEspera", skip_serializing_if = "Option::is_none")]
    lab_espera: Option<Value>,
}

/// Um antepassado (ou uma versão viva) na árvore.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct No {
    n: String,
    s: Vec<String>,
    t: String,
    p: Vec<String>,
    g: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Laboratorio {
    g: i64,
    dia: Option<String>,
    hoje: i64,
    pop: Vec<Versao>,
    hist: Vec<Value>,
    saiu: Vec<Value>,
    nasceu: Vec<String>,
    #[serde(default)]
    controle: Option<NotaControle>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct NotaControle {
    #[serde(flatten)]
    nota: NotaLab,
    dia: String,
}

/// O que uma versão fez no laboratório (tudo vazio = curta demais ou nunca montou).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct NotaLab {
    nota: Option<f64>,
    val: Option<f64>,
    jan: Option<Vec<f64>>,
    ret: Option<f64>,
    queda: Option<f64>,
    ops: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Liga {
    inicio: i64,
    semana: i64,
    pop: Vec<Versao>,
    semanas: Vec<Value>,
    coroadas: Vec<Campea>,
    campea: Option<Campea>,
    controle: Versao,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Campea {
    id: String,
    nome: String,
    desde: i64,
    genes: Genes,
    semana: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ate: Option<i64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct ProvaDoLab {
    nota: f64,
    val: f64,
}

/// Uma versão, no laboratório ou na liga.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Versao {
    id: String,
    nome: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sob: Vec<String>,
    genes: Genes,
    tipo: String,
    pais: Vec<String>,
    origem: Origem,
    #[serde(skip_serializing_if = "Option::is_none")]
    g: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    de: Option<String>,
    // no laboratório
    #[serde(flatten)]
    prova: NotaLab,
    #[serde(rename = "semNota", skip_serializing_if = "Option::is_none")]
    sem_nota: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    idade: Option<i64>,
    // na liga
    #[serde(skip_serializing_if = "Option::is_none")]
    fonte: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    desde: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dia0: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    semana: Option<i64>,
    /// semana → (nota, retorno, queda)
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    notas: IndexMap<String, (f64, f64, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lab: Option<ProvaDoLab>,
}

impl Versao {
    fn nota(&self) -> f64 {
        n(self.prova.nota)
    }

    /// As notas em ordem de semana.
    fn notas_em_ordem(&self) -> Vec<(i64, (f64, f64, f64))> {
        let mut v: Vec<_> = self.notas.iter().filter_map(|(w, x)| Some((w.parse().ok()?, *x))).collect();
        v.sort_by_key(|x| x.0);
        v
    }

    /// A média das últimas `quantas` notas da semana.
    fn media(&self, quantas: usize) -> Option<f64> {
        let ns: Vec<f64> = self.notas_em_ordem().iter().map(|x| x.1.0).collect();
        let ult = &ns[ns.len().saturating_sub(quantas)..];
        (!ult.is_empty()).then(|| arred(media(ult), 5))
    }

    fn nota_da_semana(&self, w: i64) -> Option<f64> {
        self.notas.get(&w.to_string()).map(|x| x.0)
    }
}

/// Sem nota = a pior de todas.
fn n(x: Option<f64>) -> f64 {
    x.unwrap_or(f64::NEG_INFINITY)
}

// ---------------------------------------------------------------------------------------------- notas
fn pior_queda(vals: &[f64]) -> f64 {
    let (mut pico, mut q) = (vals[0], 0.0);
    for &v in vals {
        pico = maior(pico, v);
        q = maior(q, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
    }
    q
}

/// Retorno ao mês − ½ pior queda de um trecho da série.
fn nota_janela(vals: &[f64], dias: usize) -> Option<f64> {
    if vals.len() < 2 || vals[0] <= 0.0 || dias == 0 {
        return None;
    }
    Some(por_periodo(vals[vals.len() - 1] / vals[0], 30.0 / dias as f64) - 0.5 * pior_queda(vals))
}

/// Três janelas de treino (média − ½ desvio) e uma de prova.
fn nota_lab(c: &ContaRefeita) -> Option<NotaLab> {
    let vals: Vec<f64> = c.serie.iter().map(|x| x.1).collect();
    if vals.len() < 8 || !c.montou {
        return None;
    }
    let q = vals.len() / (JANELAS + 1);
    let jan: Vec<f64> = (0..JANELAS).map(|i| nota_janela(&vals[i * q..(i + 1) * q + 1], q)).collect::<Option<_>>()?;
    let val = nota_janela(&vals[JANELAS * q..], vals.len() - 1 - JANELAS * q)?;
    Some(NotaLab {
        nota: Some(arred(media(&jan) - 0.5 * desvio_pop(&jan), 5)),
        val: Some(arred(val, 5)),
        jan: Some(jan.iter().map(|x| arred(*x, 5)).collect()),
        ret: Some(c.retorno),
        queda: Some(c.pior_queda),
        ops: Some(c.ops),
    })
}

/// (nota, retorno, queda) da semana `w` pelos pontos diários.
fn nota_semana(serie: &[(Dia, f64)], w: i64, min_dias: usize) -> Option<(f64, f64, f64)> {
    let antes = serie.iter().rev().find(|x| semana_num(x.0) < w).map_or(CAPITAL, |x| x.1);
    let mut vals = vec![antes];
    vals.extend(serie.iter().filter(|x| semana_num(x.0) == w).map(|x| x.1));
    if vals.len() - 1 < min_dias || antes <= 0.0 {
        return None;
    }
    let (r, q) = (vals[vals.len() - 1] / antes - 1.0, pior_queda(&vals));
    Some((arred(r - 0.5 * q, 5), arred(r, 5), arred(q, 4)))
}

fn cortar<T>(v: &mut Vec<T>, max: usize) {
    let sobra = v.len().saturating_sub(max);
    v.drain(..sobra);
}

// ---------------------------------------------------------------------------------------------- o motor
pub struct Evolucao<'a> {
    df: &'a Definicao<'a>,
    p: Parametros,
    agora: i64,
    hoje: Dia,
    e: Estado,
    sorte: Sorte,
    nomes: HashSet<String>,
    prenomes: Vec<&'static str>,
    sobrenomes: Vec<&'static str>,
}

impl<'a> Evolucao<'a> {
    pub fn nova(est: Option<Estado>, df: &'a Definicao<'a>, agora: i64, p: Parametros) -> Self {
        let mut e = est.filter(|e| e.v == df.versao).unwrap_or_else(|| Estado {
            v: df.versao,
            semente: Sorte::nova(agora.unsigned_abs()).abaixo(1 << 30) as u64,
            ..Default::default()
        });
        let hoje = dia_num(agora);
        let data: u64 = iso(hoje).replace('-', "").parse().unwrap_or(0);
        let sorte = Sorte::nova(e.semente * 1000 + semana_num(hoje).unsigned_abs() * 31 + data);
        let nomes = e.arvore.values().map(|a| a.n.clone()).collect();
        // os genes podem ter mudado de domínio desde a última rodada
        let lab = e.lab.iter_mut().flat_map(|l| &mut l.pop);
        for v in lab.chain(e.liga.iter_mut().flat_map(|l| l.pop.iter_mut().chain([&mut l.controle]))) {
            v.genes = df.especie.reparar(&v.genes);
        }
        let (prenomes, sobrenomes) = (NOMES.split(' ').collect(), SOBRENOMES.split(' ').collect());
        Evolucao { df, p, agora, hoje, e, sorte, nomes, prenomes, sobrenomes }
    }

    pub fn estado(self) -> Estado {
        self.e
    }

    fn evento(&mut self, tipo: &str, texto: String) {
        self.e.eventos.push(crate::conta::Evento {
            em: self.agora,
            versao: Some(self.df.especie.id.clone()),
            tipo: tipo.into(),
            texto,
            motivo: None,
        });
        cortar(&mut self.e.eventos, MAX_EVENTOS);
    }

    // ------------------------------------------------------------------ nascer
    /// A filha leva o último sobrenome da mãe e o do pai; a mutante, os de quem veio; as outras fundam uma família.
    fn batizar(&mut self, tipo: &str, pais: &[String]) -> (String, Vec<String>) {
        let sob_de = |k: usize| pais.get(k).and_then(|i| self.e.arvore.get(i)).map_or(&[][..], |a| &a.s);
        let sob: Vec<String> = match (tipo, sob_de(0), sob_de(1)) {
            ("filha", [.., pai], [.., mae]) if pai != mae => vec![mae.clone(), pai.clone()],
            ("filha", [.., pai], [.., _]) => vec![pai.clone()],
            ("mutante", s @ [_, ..], _) => s.to_vec(),
            _ => {
                let usados: HashSet<&str> = self.e.arvore.values().flat_map(|a| &a.s).map(String::as_str).collect();
                let livres: Vec<&str> = self.sobrenomes.iter().copied().filter(|s| !usados.contains(s)).collect();
                vec![(*self.sorte.escolher(if livres.is_empty() { &self.sobrenomes } else { &livres })).to_string()]
            }
        };
        let familia = sob.join(" ");
        let mut nome = String::new();
        for _ in 0..12 {
            nome = format!("{} {familia}", self.sorte.escolher(&self.prenomes));
            if !self.nomes.contains(&nome) {
                return (nome, sob);
            }
        }
        let livre = (2..).map(|k| format!("{nome} {}", romano(k))).find(|x| !self.nomes.contains(x));
        (livre.unwrap_or(nome), sob)
    }

    fn nascer(
        &mut self,
        genes: Genes,
        tipo: &str,
        pais: Vec<String>,
        origem: Option<Origem>,
        g: Option<i64>,
        de: Option<&str>,
    ) -> Versao {
        self.e.contador += 1;
        let (nome, sob) = self.batizar(tipo, &pais);
        let base = if tipo == "semente" { "base" } else { "novo" };
        let v = Versao {
            id: format!("{}{}", self.df.especie.prefixo, self.e.contador),
            nome: nome.clone(),
            sob: sob.clone(),
            origem: origem.unwrap_or_else(|| genes.keys().map(|k| (k.clone(), base.into())).collect()),
            genes,
            tipo: tipo.into(),
            pais: pais.clone(),
            g,
            de: de.map(Into::into),
            ..Default::default()
        };
        self.e.arvore.insert(v.id.clone(), No { n: nome.clone(), s: sob, t: tipo.into(), p: pais, g });
        self.nomes.insert(nome);
        v
    }

    /// Uma versão sorteada que ainda não existe na população.
    fn novata(&mut self, usadas: &mut HashSet<String>, g: Option<i64>) -> Versao {
        let mut genes = self.df.especie.sortear(&mut self.sorte);
        for _ in 0..30 {
            if !usadas.contains(&chave(&genes)) {
                break;
            }
            genes = self.df.especie.sortear(&mut self.sorte);
        }
        usadas.insert(chave(&genes));
        self.nascer(genes, "novata", vec![], None, g, None)
    }

    /// Dois torneios de 3; o pai é o de nota melhor.
    fn filha(&mut self, pop: &[(Versao, f64)], usadas: &mut HashSet<String>, g: Option<i64>) -> Versao {
        let indices: Vec<usize> = (0..pop.len()).collect();
        let k = pop.len().min(3);
        let torneio = |s: &mut Sorte| primeiro_maior(s.amostra(&indices, k), |i| pop[*i].1).unwrap_or(0);
        let (a, mut b) = (torneio(&mut self.sorte), torneio(&mut self.sorte));
        for _ in 0..6 {
            if pop[b].0.id != pop[a].0.id || pop.len() < 2 {
                break;
            }
            b = torneio(&mut self.sorte);
        }
        let (pai, mae) = if pop[a].1 >= pop[b].1 { (&pop[a].0, &pop[b].0) } else { (&pop[b].0, &pop[a].0) };
        let esp = self.df.especie;
        let (mut genes, mut origem) = esp.cruzar(&mut self.sorte, &pai.genes, &mae.genes);
        for _ in 0..10 {
            if !usadas.contains(&chave(&genes)) {
                break;
            }
            (genes, origem) = esp.mutar(&mut self.sorte, &genes, &origem, 1);
        }
        usadas.insert(chave(&genes));
        self.nascer(genes, "filha", vec![pai.id.clone(), mae.id.clone()], Some(origem), g, None)
    }

    fn mutante(&mut self, de: &Versao, usadas: &mut HashSet<String>, g: Option<i64>) -> Versao {
        let mut genes = de.genes.clone();
        let mut origem: Origem = genes.keys().map(|k| (k.clone(), "pai".into())).collect();
        for _ in 0..10 {
            let quantos = *self.sorte.escolher(&[1, 2]);
            (genes, origem) = self.df.especie.mutar(&mut self.sorte, &genes, &origem, quantos);
            if !usadas.contains(&chave(&genes)) {
                break;
            }
        }
        usadas.insert(chave(&genes));
        self.nascer(genes, "mutante", vec![de.id.clone()], Some(origem), g, None)
    }

    // ------------------------------------------------------------------ laboratório
    fn avaliar(&self, d: &dyn Dados, genes: &Genes, cache: &mut HashMap<String, Option<NotaLab>>) -> Option<NotaLab> {
        cache
            .entry(chave(genes))
            .or_insert_with(|| nota_lab(&d.simular(genes, d.primeiro().unwrap_or(self.hoje), self.hoje)))
            .clone()
    }

    /// As do laboratório melhores que o controle no treino E na prova (a melhor primeiro).
    fn aprovadas(&self) -> Vec<Versao> {
        let Some(lab) = &self.e.lab else { return vec![] };
        let Some(c) = lab.controle.as_ref().filter(|c| c.nota.nota.is_some()) else { return vec![] };
        let passou =
            |i: &&Versao| i.prova.nota.is_some() && i.nota() > n(c.nota.nota) && n(i.prova.val) > n(c.nota.val);
        let mut ok: Vec<Versao> = lab.pop.iter().filter(passou).cloned().collect();
        ok.sort_by(|a, b| decrescente(a.nota(), b.nota()));
        ok
    }

    fn rodar_lab(&mut self, d: &dyn Dados, log: &mut dyn FnMut(String)) {
        let dias = d.primeiro().map_or(0, |p| self.hoje - p);
        let precisa = self.p.min_dias_lab;
        if dias < precisa {
            self.e.lab_espera = Some(json!({"faltam": precisa - dias, "dias": dias, "precisa": precisa}));
            return;
        }
        self.e.lab_espera = None;
        let mut lab = match self.e.lab.take() {
            Some(l) => l,
            None => self.semear_lab(),
        };
        let hoje = iso(self.hoje);
        if lab.dia.as_ref() != Some(&hoje) {
            (lab.dia, lab.hoje) = (Some(hoje), 0);
            let mut cache = HashMap::new();
            for _ in 0..self.p.geracoes_dia {
                self.geracao(&mut lab, d, &mut cache);
            }
            let melhor = lab.pop[0].prova.nota.map_or("None".into(), repr);
            log(format!("  evolução ({}): laboratório na geração {}, melhor {melhor}", self.df.rotulo, lab.g));
        }
        self.e.lab = Some(lab);
    }

    fn semear_lab(&mut self) -> Laboratorio {
        let df = self.df;
        let mut usadas = HashSet::from([chave(&df.controle)]);
        let mut pop =
            vec![self.nascer(df.controle.clone(), "semente", vec![], None, Some(0), Some(&df.especie.controle))];
        for (de, genes) in &df.sementes {
            if usadas.insert(chave(genes)) {
                pop.push(self.nascer(genes.clone(), "semente", vec![], None, Some(0), Some(de)));
            }
        }
        while pop.len() < self.p.pop {
            pop.push(self.novata(&mut usadas, Some(0)));
        }
        Laboratorio { pop, ..Default::default() }
    }

    fn geracao(&mut self, lab: &mut Laboratorio, d: &dyn Dados, cache: &mut HashMap<String, Option<NotaLab>>) {
        let mut ordem = std::mem::take(&mut lab.pop);
        for i in &mut ordem {
            self.dar_nota(d, i, cache);
            i.idade = Some(i.idade.unwrap_or(0) + 1);
        }
        let controle = self.avaliar(d, &self.df.controle, cache).unwrap_or_default();
        lab.controle = Some(NotaControle { nota: controle.clone(), dia: iso(self.hoje) });
        ordem.sort_by(|a, b| decrescente(a.nota(), b.nota()).then(b.idade.cmp(&a.idade)));
        // clones (o mesmo resultado): fica a mais velha
        let mut vistos: Vec<NotaLab> = vec![];
        let (mut fica, mut saiu) = (vec![], vec![]);
        for i in ordem {
            let ass = NotaLab { jan: None, ..i.prova.clone() };
            if i.prova.nota.is_some() && vistos.contains(&ass) {
                saiu.push(json!({"id": i.id, "nome": i.nome, "nota": i.prova.nota, "clone": true}));
                continue;
            }
            vistos.push(ass);
            fica.push(i);
        }
        let notas: Vec<f64> = fica.iter().filter_map(|i| i.prova.nota).collect();
        let melhor = fica.first().map(|m| (m.id.clone(), m.prova.clone()));
        let mut sobrev = fica;
        let fora = sobrev.split_off(sobrev.len().min(self.p.sobrevivem));
        saiu.extend(fora.iter().map(|i| json!({"id": i.id, "nome": i.nome, "nota": i.prova.nota})));
        let mut com_nota: Vec<(Versao, f64)> =
            sobrev.iter().filter(|i| i.prova.nota.is_some()).map(|i| (i.clone(), i.nota())).collect();
        if com_nota.is_empty() {
            com_nota = sobrev.iter().map(|i| (i.clone(), i.nota())).collect();
        }
        let g = lab.g + 1;
        let mut usadas: HashSet<String> = sobrev.iter().map(|i| chave(&i.genes)).collect();
        let mut novas: Vec<Versao> = vec![];
        for _ in 0..self.p.filhas {
            novas.push(self.filha(&com_nota, &mut usadas, Some(g)));
        }
        for _ in 0..self.p.mutantes {
            let de = self.sorte.escolher(&com_nota).0.clone();
            novas.push(self.mutante(&de, &mut usadas, Some(g)));
        }
        while sobrev.len() + novas.len() < self.p.pop {
            novas.push(self.novata(&mut usadas, Some(g)));
        }
        lab.hist.push(json!({"g": g, "dia": iso(self.hoje), "melhor": melhor.as_ref().and_then(|m| m.1.nota),
                             "id": melhor.as_ref().map(|m| &m.0), "mediana": mediana(&notas).map(|x| arred(x, 5)),
                             "val": melhor.as_ref().and_then(|m| m.1.val), "controle": controle.nota,
                             "valControle": controle.val}));
        cortar(&mut lab.hist, MAX_HIST);
        for i in &mut novas {
            self.dar_nota(d, i, cache); // as que nascem já ganham a nota
            i.idade = Some(0);
        }
        (lab.saiu, lab.nasceu) = (saiu, novas.iter().map(|i| i.id.clone()).collect());
        sobrev.append(&mut novas);
        sobrev.sort_by(|a, b| decrescente(a.nota(), b.nota()));
        lab.pop = sobrev;
        (lab.g, lab.hoje) = (g, lab.hoje + 1);
    }

    fn dar_nota(&self, d: &dyn Dados, i: &mut Versao, cache: &mut HashMap<String, Option<NotaLab>>) {
        let r = self.avaliar(d, &i.genes, cache);
        i.sem_nota = Some(r.is_none());
        i.prova = r.unwrap_or_default();
    }

    // ------------------------------------------------------------------ liga
    /// Uma versão entra na liga: começa hoje, com US$ 1.000.
    fn entrar(&self, v: Versao, fonte: &str, semana: i64) -> Versao {
        let lab = v.prova.nota.zip(v.prova.val).map(|(nota, val)| ProvaDoLab { nota, val });
        Versao {
            prova: NotaLab::default(),
            sem_nota: None,
            idade: None,
            fonte: Some(fonte.into()),
            desde: Some(self.agora),
            dia0: Some(iso(self.hoje)),
            semana: Some(semana),
            notas: IndexMap::new(),
            lab,
            ..v
        }
    }

    fn semear_liga(&mut self) -> Liga {
        let (df, semana) = (self.df, semana_num(self.hoje));
        let controle = Versao {
            id: "controle".into(),
            nome: df.nome_controle.into(),
            genes: df.controle.clone(),
            tipo: "controle".into(),
            ..Default::default()
        };
        let mut liga = Liga {
            inicio: self.agora,
            semana,
            pop: vec![],
            semanas: vec![],
            coroadas: vec![],
            campea: None,
            controle: self.entrar(controle, "controle", semana),
        };
        let mut usadas = HashSet::from([chave(&df.controle)]);
        for i in self.aprovadas().into_iter().take(self.p.pop_liga / 2) {
            if usadas.insert(chave(&i.genes)) {
                liga.pop.push(self.entrar(i, "laboratório", semana));
            }
        }
        for (de, genes) in &df.sementes {
            if liga.pop.len() < self.p.pop_liga && usadas.insert(chave(genes)) {
                let v = self.nascer(genes.clone(), "semente", vec![], None, None, Some(de));
                liga.pop.push(self.entrar(v, "sorteada", semana));
            }
        }
        while liga.pop.len() < self.p.pop_liga {
            let v = self.novata(&mut usadas, None);
            liga.pop.push(self.entrar(v, "sorteada", semana));
        }
        self.evento(
            "liga",
            format!(
                "A liga {} começou com {} versões e o controle ({}).",
                df.da_liga,
                liga.pop.len(),
                df.nome_controle
            ),
        );
        liga
    }

    fn conta(&self, d: &dyn Dados, v: &Versao) -> ContaRefeita {
        d.simular(&v.genes, v.dia0.as_deref().map_or(self.hoje, ordinal), self.hoje)
    }

    /// 1 = venceu o controle em todas as semanas; −1 = perdeu em todas; 0 = nem uma coisa nem outra; None = falta nota.
    fn venceu(v: &Versao, controle: &Versao, semanas: &[i64]) -> Option<i8> {
        let pares: Vec<(f64, f64)> =
            semanas.iter().map(|w| v.nota_da_semana(*w).zip(controle.nota_da_semana(*w))).collect::<Option<_>>()?;
        if pares.is_empty() {
            None
        } else if pares.iter().all(|(a, b)| a > b) {
            Some(1)
        } else if pares.iter().all(|(a, b)| a < b) {
            Some(-1)
        } else {
            Some(0)
        }
    }

    /// A semana `liga.semana` acabou: as notas, a coroa, quem sai e quem entra.
    fn fechar_semana(&mut self, d: &dyn Dados, liga: &mut Liga) {
        let w = liga.semana;
        for i in liga.pop.iter_mut().chain([&mut liga.controle]) {
            if let Some(nota) = nota_semana(&self.conta(d, i).serie, w, self.p.min_dias_semana) {
                i.notas.insert(w.to_string(), nota);
                let velhas = i.notas_em_ordem();
                i.notas = velhas[velhas.len().saturating_sub(MAX_SEMANAS)..]
                    .iter()
                    .map(|(w, x)| (w.to_string(), *x))
                    .collect();
            }
        }
        let nc = liga.controle.nota_da_semana(w);
        let com: Vec<Versao> = liga.pop.iter().filter(|i| i.nota_da_semana(w).is_some()).cloned().collect();
        let mut reg = json!({"semana": w, "de": iso(segunda_da_semana(w)), "controle": nc, "notas": com.len(), "saiu": [], "entrou": []});
        if let Some(melhor) = primeiro_maior(&com, |i| n(i.nota_da_semana(w))) {
            let da_semana: Vec<f64> = com.iter().filter_map(|i| i.nota_da_semana(w)).collect();
            let venceram = da_semana.iter().filter(|x| nc.is_some_and(|c| **x > c)).count();
            reg["melhor"] = json!(melhor.id);
            reg["nota"] = json!(melhor.nota_da_semana(w));
            reg["mediana"] = json!(mediana(&da_semana).map(|x| arred(x, 5)));
            reg["venceram"] = json!(venceram);
            self.passar_a_coroa(liga, w);
            let (saem, novas) = self.trocar_as_piores(liga, &com);
            reg["saiu"] = saem
                .iter()
                .map(|i| json!({"id": i.id, "nome": i.nome, "media": i.media(self.p.semanas_nota)}))
                .collect();
            reg["entrou"] =
                novas.iter().map(|i| json!({"id": i.id, "nome": i.nome, "fonte": i.fonte, "tipo": i.tipo})).collect();
            let texto = format!(
                "Semana de {}: {venceram} de {} venceram o controle; saíram {} e entraram {}.",
                iso(segunda_da_semana(w)),
                com.len(),
                saem.len(),
                novas.len()
            );
            liga.pop.extend(novas);
            self.evento("semana", texto);
        }
        liga.semana = semana_num(self.hoje);
        liga.semanas.push(reg);
        cortar(&mut liga.semanas, MAX_SEMANAS);
    }

    fn passar_a_coroa(&mut self, liga: &mut Liga, w: i64) {
        let quantas = self.p.semanas_coroa;
        let ultimas: Vec<i64> = (0..quantas as i64).map(|k| w - k).collect();
        if let Some(c) = &liga.campea {
            let atual = liga.pop.iter().find(|i| i.id == c.id);
            if atual.is_none_or(|a| Self::venceu(a, &liga.controle, &ultimas) == Some(-1)) {
                let nome = atual.map_or("A campeã".to_string(), |a| a.nome.clone());
                liga.coroadas.push(Campea { ate: Some(self.agora), ..c.clone() });
                cortar(&mut liga.coroadas, MAX_COROADAS);
                liga.campea = None;
                self.evento("coroa", format!("{nome} perdeu a coroa: {quantas} semanas seguidas atrás do controle."));
            }
        }
        if liga.campea.is_none() {
            let venceram = liga.pop.iter().filter(|i| Self::venceu(i, &liga.controle, &ultimas) == Some(1));
            if let Some(c) = primeiro_maior(venceram, |i| n(i.media(self.p.semanas_nota))) {
                let (nome, genes) = (c.nome.clone(), c.genes.clone());
                liga.campea = Some(Campea {
                    id: c.id.clone(),
                    nome: nome.clone(),
                    desde: self.agora,
                    genes,
                    semana: w,
                    ate: None,
                });
                self.evento("coroa", format!("{nome} é a campeã: venceu o controle {quantas} semanas seguidas."));
            }
        }
    }

    /// Tira as piores (só quem já tem nota; a campeã fica) e devolve (as que saem, as que entram).
    fn trocar_as_piores(&mut self, liga: &mut Liga, com: &[Versao]) -> (Vec<Versao>, Vec<Versao>) {
        let sn = self.p.semanas_nota;
        let campea = liga.campea.as_ref().map(|c| c.id.clone());
        let mut saem: Vec<Versao> = com.iter().filter(|i| Some(&i.id) != campea.as_ref()).cloned().collect();
        saem.sort_by(|a, b| crescente(n(a.media(sn)), n(b.media(sn))));
        saem.truncate(self.p.saem_liga.min(saem.len().saturating_sub(2)));
        liga.pop.retain(|i| !saem.iter().any(|s| s.id == i.id));
        let mut usadas: HashSet<String> = liga.pop.iter().chain([&liga.controle]).map(|i| chave(&i.genes)).collect();
        let (semana, vagas) = (semana_num(self.hoje), saem.len());
        let mut novas: Vec<Versao> = vec![];
        for i in self.aprovadas() {
            if novas.len() >= self.p.do_lab.min(vagas) {
                break;
            }
            if usadas.insert(chave(&i.genes)) {
                novas.push(self.entrar(i, "laboratório", semana));
            }
        }
        let mut topo: Vec<(Versao, f64)> = liga.pop.iter().filter_map(|i| Some((i.clone(), i.media(sn)?))).collect();
        topo.sort_by(|a, b| decrescente(a.1, b.1));
        topo.truncate((topo.len() / 2).max(2));
        for _ in 0..self.p.filhas_liga {
            if novas.len() < vagas && topo.len() >= 2 {
                let v = self.filha(&topo, &mut usadas, None);
                novas.push(self.entrar(v, "liga", semana));
            }
        }
        for _ in 0..self.p.mutantes_liga {
            if novas.len() < vagas && !topo.is_empty() {
                let v = self.mutante(&topo[0].0, &mut usadas, None);
                novas.push(self.entrar(v, "liga", semana));
            }
        }
        while novas.len() < vagas {
            let v = self.novata(&mut usadas, None);
            novas.push(self.entrar(v, "sorteada", semana));
        }
        (saem, novas)
    }

    /// Uma rodada: o laboratório (uma vez por dia) e a liga (a virada na segunda).
    pub fn rodar(&mut self, d: &dyn Dados, log: &mut dyn FnMut(String)) {
        if !d.tem_dados() {
            return;
        }
        self.rodar_lab(d, log);
        let liga = match self.e.liga.take() {
            None => self.semear_liga(),
            Some(mut l) => {
                if semana_num(self.hoje) != l.semana {
                    self.fechar_semana(d, &mut l);
                }
                l
            }
        };
        self.e.liga = Some(liga);
        self.podar_arvore();
    }

    /// Só os antepassados próximos das versões vivas, da campeã e das coroadas.
    fn podar_arvore(&mut self) {
        let mut manter: HashSet<String> = HashSet::new();
        manter.extend(self.e.lab.iter().flat_map(|l| &l.pop).map(|i| i.id.clone()));
        if let Some(l) = &self.e.liga {
            manter.extend(l.pop.iter().map(|i| i.id.clone()));
            manter.extend(l.coroadas.iter().chain(&l.campea).map(|c| c.id.clone()));
        }
        let mut borda = manter.clone();
        for _ in 0..ARVORE_NIVEIS {
            let pais = borda.iter().filter_map(|i| self.e.arvore.get(i)).flat_map(|a| a.p.clone());
            borda = pais.filter(|p| !manter.contains(p)).collect();
            manter.extend(borda.iter().cloned());
        }
        self.e.arvore.retain(|k, _| manter.contains(k));
    }

    // ------------------------------------------------------------------ saída
    fn versao_json(&self, v: &Versao) -> Map<String, Value> {
        let mut o = Map::new();
        let mut por = |k: &str, x: Value| {
            if !x.is_null() {
                o.insert(k.into(), x);
            }
        };
        por("id", json!(v.id));
        por("nome", json!(v.nome));
        por("genes", json!(v.genes));
        por("tipo", json!(v.tipo));
        por("pais", json!(v.pais));
        por("origem", json!(v.origem));
        por("g", json!(v.g));
        por("fonte", json!(v.fonte));
        por("desde", json!(v.desde));
        por("lab", json!(v.lab));
        por("de", json!(v.de));
        por("semana", json!(v.semana));
        por("familia", json!(v.sob.last()));
        por("descricao", json!((self.df.descrever)(&v.genes)));
        o
    }

    fn lab_json(&self, lab: &Laboratorio) -> Value {
        let mut ordem: Vec<&Versao> = lab.pop.iter().collect();
        ordem.sort_by(|a, b| decrescente(a.nota(), b.nota()));
        let pop: Vec<Value> = ordem
            .into_iter()
            .map(|i| {
                let mut x = self.versao_json(i);
                let p = &i.prova;
                let campos = [
                    ("nota", json!(p.nota)),
                    ("val", json!(p.val)),
                    ("jan", json!(p.jan)),
                    ("ret", json!(p.ret)),
                    ("queda", json!(p.queda)),
                    ("ops", json!(p.ops)),
                    ("semNota", json!(i.sem_nota)),
                    ("idade", json!(i.idade)),
                ];
                x.extend(campos.into_iter().filter(|c| !c.1.is_null()).map(|(k, v)| (k.to_string(), v)));
                Value::Object(x)
            })
            .collect();
        let controle = lab.controle.as_ref().map(|c| match &c.nota {
            x if x.nota.is_none() => json!({"nota": null, "val": null}),
            x => json!(x),
        });
        json!({"g": lab.g, "dia": lab.dia, "hoje": lab.hoje, "pop": pop, "controle": controle.unwrap_or(json!({})),
               "hist": lab.hist[lab.hist.len().saturating_sub(HIST_SAIDA)..], "saiu": lab.saiu, "nasceu": lab.nasceu,
               "aprovadas": self.aprovadas().iter().map(|i| &i.id).collect::<Vec<_>>()})
    }

    fn liga_json(&self, liga: &Liga, d: &dyn Dados, metricas: &dyn Fn(Resumo) -> Resumo) -> Value {
        let sn = self.p.semanas_nota;
        let mut ordem: Vec<(&Versao, ContaRefeita)> = liga.pop.iter().map(|i| (i, self.conta(d, i))).collect();
        ordem.sort_by(|a, b| {
            decrescente(n(a.0.media(sn)), n(b.0.media(sn))).then(decrescente(a.1.retorno, b.1.retorno))
        });
        let viva = |i: &Versao, c: &ContaRefeita, com_serie: bool| {
            let mut x = self.versao_json(i);
            let notas: Vec<Value> = i.notas_em_ordem().iter().map(|(w, (a, b, c))| json!([w, a, b, c])).collect();
            x.insert("notas".into(), notas.into());
            x.insert("media".into(), json!(i.media(sn)));
            let mut ao_vivo = json!({"retorno": c.retorno, "piorQueda": c.pior_queda, "ops": c.ops, "nLiq": 0, "morta": false, "inicio": i.desde});
            for (k, v) in &c.extras {
                ao_vivo[k] = v.clone();
            }
            if com_serie {
                let serie: Vec<(String, f64)> = c.serie.iter().map(|(d, v)| (iso(*d), *v)).collect();
                ao_vivo["serie"] = json!(serie[serie.len().saturating_sub(SERIE_SAIDA)..]);
                let r = Resumo {
                    inicio: i.desde.unwrap_or(0),
                    serie,
                    retorno: c.retorno,
                    pior_queda: c.pior_queda,
                    ..Default::default()
                };
                ao_vivo["metricas"] = json!(metricas(r).metricas);
            }
            x.insert("aoVivo".into(), ao_vivo);
            Value::Object(x)
        };
        let campea_id = liga.campea.as_ref().map(|c| &c.id);
        let pop: Vec<Value> =
            ordem.iter().enumerate().map(|(k, (i, c))| viva(i, c, k < COM_SERIE || Some(&i.id) == campea_id)).collect();
        let campea = liga.campea.as_ref().map(|c| {
            let mut x = json!(c);
            x["descricao"] = json!((self.df.descrever)(&c.genes));
            if let Some(atual) = liga.pop.iter().find(|i| i.id == c.id) {
                x["vsControle"] = atual
                    .notas_em_ordem()
                    .iter()
                    .map(|(w, v)| json!([w, v.0, liga.controle.nota_da_semana(*w)]))
                    .collect();
            }
            x
        });
        json!({"inicio": liga.inicio, "semana": liga.semana, "semanaDe": iso(segunda_da_semana(liga.semana)), "pop": pop,
               "controle": viva(&liga.controle, &self.conta(d, &liga.controle), true), "campea": campea,
               "coroadas": liga.coroadas, "semanas": liga.semanas})
    }

    /// A espécie como o app lê (FORMATO.md, "Evolução").
    fn especie_json(&self, d: &dyn Dados, metricas: &dyn Fn(Resumo) -> Resumo) -> Value {
        let (df, esp) = (self.df, self.df.especie);
        let mut out = json!({"id": esp.id, "nome": esp.nome, "icone": esp.icone, "frase": esp.frase, "genes": df.genes_json,
                             "controle": {"id": esp.controle, "nome": df.nome_controle, "genes": df.controle,
                                          "descricao": (df.descrever)(&df.controle)}});
        if let Some(x) = &self.e.lab_espera {
            out["labEspera"] = x.clone();
        }
        if let Some(lab) = &self.e.lab {
            out["lab"] = self.lab_json(lab);
        }
        if let Some(liga) = &self.e.liga {
            out["liga"] = self.liga_json(liga, d, metricas);
        }
        out["arvore"] = json!(self.e.arvore);
        out
    }

    /// O bloco `evolucao` de uma forma.
    pub fn resumo(
        &self,
        d: &dyn Dados,
        forma: (&str, &str),
        frase: &str,
        avisos: &[&str],
        metricas: &dyn Fn(Resumo) -> Resumo,
    ) -> Value {
        let eventos: Vec<_> = self.e.eventos.iter().rev().collect();
        json!({"v": self.df.versao, "forma": "evolucao", "nome": "Evolução", "agora": self.agora, "frase": frase,
               "avisos": avisos, "eventos": eventos, "regras": self.p.regras(),
               "formas": [{"id": forma.0, "nome": forma.1, "especies": [self.especie_json(d, metricas)]}]})
    }
}
