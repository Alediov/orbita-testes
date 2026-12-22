//! O laboratório: gerações no passado (velas de 1 h dos últimos 180 dias), até 10 por dia.

use super::{Frente, Onde, Passado, SEG_MIN, Versao};
use crate::conta::{CAPITAL, Curva};
use crate::fonte::Relogio;
use crate::genetica::{Genes, chave};
use crate::liga::{cortar, n, pior_queda};
use crate::num::{arred, crescente, decrescente, desvio_pop, maior, media, mediana, pot, primeiro_maior};
use crate::robos::conta::Conta;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// O treino são as 3 primeiras quartas partes; a prova, a última.
pub const JANELAS: usize = 3;
/// Gerações guardadas.
const MAX_HIST: usize = 300;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Laboratorio {
    pub g: i64,
    pub dia: Option<String>,
    /// quantas gerações já rodaram hoje
    pub hoje: i64,
    pub pop: Vec<NoLab>,
    pub hist: Vec<Value>,
    pub saiu: Vec<Value>,
    pub nasceu: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controle: Option<ProvaDoControle>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProvaDoControle {
    #[serde(flatten)]
    pub prova: Prova,
    dia: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NoLab {
    #[serde(flatten)]
    pub v: Versao,
    #[serde(flatten)]
    pub prova: Prova,
    /// o dia da última nota
    #[serde(skip_serializing_if = "Option::is_none")]
    dia: Option<String>,
    /// a quantas gerações sobreviveu
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idade: Option<i64>,
}

/// O que uma versão fez no passado (tudo vazio = nunca avaliada).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Prova {
    /// média das janelas do treino − ½ desvio
    pub nota: Option<f64>,
    pub val: Option<f64>,
    pub jan: Option<Vec<Option<f64>>>,
    pub ret: Option<f64>,
    pub queda: Option<f64>,
    pub ops: Option<i64>,
    pub liq: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub morta: Option<bool>,
    /// por que não tem nota
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sem_nota: Option<String>,
}

/// chave dos genes → a prova (None: a moeda dela está sem velas)
pub type Cache = HashMap<String, Option<Prova>>;

impl NoLab {
    fn nova(v: Versao) -> Self {
        NoLab { v, ..Default::default() }
    }

    pub fn nota(&self) -> f64 {
        n(self.prova.nota)
    }
}

impl Prova {
    /// Duas versões com o mesmo resultado são clones: genes diferentes que não mudam nada.
    fn igual(&self, b: &Prova) -> bool {
        let f = |p: &Prova| (p.nota, p.val, p.ops, p.ret, p.queda);
        f(self) == f(b)
    }

    fn da_conta(curva: &Curva, morta: bool, min_ops: i64) -> Self {
        let mut p = Prova {
            ret: Some(arred(curva.ultimo / CAPITAL - 1.0, 5)),
            queda: Some(arred(curva.queda, 4)),
            ops: Some(curva.ops),
            liq: Some(curva.n_liq),
            ..Default::default()
        };
        if morta {
            (p.nota, p.val, p.morta) = (Some(-1.0), Some(-1.0), Some(true));
            p.jan = Some(vec![Some(-1.0); JANELAS]);
            return p;
        }
        let mut serie: Vec<(&String, &f64)> = curva.serie.iter().collect();
        serie.sort_by_key(|x| x.0);
        let vals: Vec<f64> = std::iter::once(CAPITAL).chain(serie.into_iter().map(|x| *x.1)).collect();
        let q = ((vals.len() - 1) / (JANELAS + 1)).max(1);
        let trecho = |de: usize, ate: usize| &vals[de.min(vals.len())..ate.min(vals.len())];
        let jan: Vec<Option<f64>> = (0..JANELAS).map(|i| nota_janela(trecho(i * q, (i + 1) * q + 1), q)).collect();
        let da_prova = trecho(JANELAS * q, vals.len());
        p.val = nota_janela(da_prova, da_prova.len().saturating_sub(1)).map(|x| arred(x, 5));
        p.jan = Some(jan.iter().map(|x| x.map(|x| arred(x, 5))).collect());
        match jan.into_iter().collect::<Option<Vec<f64>>>() {
            _ if curva.ops < min_ops => p.sem_nota = Some(format!("menos de {min_ops} operações")),
            None => p.sem_nota = Some("pouco tempo".into()),
            Some(jan) => p.nota = Some(arred(media(&jan) - 0.5 * desvio_pop(&jan), 5)),
        }
        p
    }
}

/// Retorno ao mês − ½ pior queda de um trecho de pontos diários (o 1º é o começo).
fn nota_janela(vals: &[f64], dias: usize) -> Option<f64> {
    if vals.len() < 2 || vals[0] <= 0.0 {
        return None;
    }
    let r = vals[vals.len() - 1] / vals[0] - 1.0;
    let mes = pot(maior(0.0, 1.0 + r), 30.0 / dias.max(1) as f64) - 1.0;
    Some(mes - 0.5 * pior_queda(vals))
}

/// `ordem` sem os clones (fica a primeira de cada resultado).
pub fn sem_clones<'a>(ordem: impl IntoIterator<Item = &'a NoLab>) -> Vec<&'a NoLab> {
    let mut out: Vec<&NoLab> = vec![];
    for i in ordem {
        if !out.iter().any(|x| x.prova.igual(&i.prova)) {
            out.push(i);
        }
    }
    out
}

impl Laboratorio {
    pub fn tem_nota(&self) -> bool {
        self.pop.iter().any(|i| i.prova.nota.is_some())
    }

    /// Da melhor nota para a pior.
    pub fn em_ordem(&self) -> Vec<&NoLab> {
        let mut v: Vec<&NoLab> = self.pop.iter().collect();
        v.sort_by(|a, b| decrescente(a.nota(), b.nota()));
        v
    }

    /// As melhores que venceram o controle no treino E na prova, da melhor prova para a pior.
    pub fn aprovadas(&self, do_lab: usize) -> Vec<&NoLab> {
        // o controle que nunca teve velas não aprova ninguém
        let Some(c) = self.controle.as_ref().map(|c| &c.prova).filter(|c| c.ops.is_some()) else { return vec![] };
        let mut boas = sem_clones(self.em_ordem());
        boas.truncate((do_lab * 2).max(6));
        boas.retain(|i| i.nota() > n(c.nota) && n(i.prova.val) > n(c.val));
        boas.sort_by(|a, b| decrescente(n(a.prova.val), n(b.prova.val)));
        boas
    }

    fn anotar_geracao(&mut self) {
        let ordem = self.em_ordem();
        let notas: Vec<f64> = ordem.iter().filter_map(|i| i.prova.nota).collect();
        let (melhor, c) = (ordem.first(), self.controle.as_ref().map(|c| &c.prova));
        let linha = json!({"g": self.g, "dia": self.dia, "melhor": melhor.and_then(|m| m.prova.nota),
            "id": melhor.map(|m| &m.v.id), "mediana": mediana(&notas).map(|x| arred(x, 5)),
            "val": melhor.and_then(|m| m.prova.val), "controle": c.and_then(|c| c.nota),
            "valControle": c.and_then(|c| c.val)});
        self.hist.push(linha);
        cortar(&mut self.hist, MAX_HIST);
    }
}

impl Frente<'_> {
    pub fn falta_laboratorio(&self) -> bool {
        let lab = self.pop.lab.as_ref();
        lab.is_none_or(|l| l.dia.as_ref() != Some(&self.r.hoje) || l.hoje < self.r.p.geracoes_dia)
    }

    /// A conta de uma versão no passado; None se a moeda dela está sem velas.
    fn provar(&self, genes: &Genes, passado: &HashMap<Onde, Passado>) -> Option<Prova> {
        let p = passado.get(&self.onde(genes))?;
        let robo = self.robo(genes);
        let ini = p.depois[0].t;
        let (mut s, mut curva) = (Conta::nova(&robo.r, ini), Curva::nova(ini));
        robo.aquecer(&mut s, &p.antes);
        robo.processar(&mut s, &mut curva, &p.depois, &p.taxas, None);
        Some(Prova::da_conta(&curva, s.morta, self.r.p.min_ops))
    }

    /// Sem as velas da moeda dela hoje, fica a nota que tinha.
    fn dar_nota(&self, i: &mut NoLab, passado: &HashMap<Onde, Passado>, cache: &mut Cache) {
        let prova = cache.entry(chave(&i.v.genes)).or_insert_with(|| self.provar(&i.v.genes, passado));
        if let Some(p) = prova {
            i.prova = p.clone();
        }
    }

    /// Reavalia quem tem nota de outro dia e roda uma geração. Devolve se rodou.
    pub fn rodar_laboratorio(
        &mut self,
        passado: &HashMap<Onde, Passado>,
        cache: &mut Cache,
        relogio: &mut dyn Relogio,
    ) -> bool {
        let hoje = Some(self.r.hoje.clone());
        let mut lab = self.pop.lab.take().unwrap_or_default();
        if lab.dia != hoje {
            (lab.dia, lab.hoje) = (hoje.clone(), 0);
        }
        if lab.pop.is_empty() {
            lab.pop = self.semear();
        }
        for i in lab.pop.iter_mut().filter(|i| i.dia != hoje) {
            self.dar_nota(i, passado, cache);
            i.dia = hoje.clone();
        }
        if lab.controle.as_ref().is_none_or(|c| c.dia != self.r.hoje)
            && let Some(prova) = self.provar(&self.esp.controle().genes, passado)
        {
            lab.controle = Some(ProvaDoControle { prova, dia: self.r.hoje.clone() });
        }
        let roda = lab.hoje < self.r.p.geracoes_dia && relogio.restante() > SEG_MIN;
        if roda {
            self.geracao(&mut lab, passado, cache);
            lab.hoje += 1;
            lab.anotar_geracao();
        }
        self.pop.lab = Some(lab);
        roda
    }

    /// A 1ª população: as versões de hoje e as sorteadas.
    fn semear(&mut self) -> Vec<NoLab> {
        let (esp, mut vistos, mut pop) = (self.esp, HashSet::new(), vec![]);
        for p in &esp.partida {
            if vistos.insert(chave(&p.genes)) {
                let v = self.nascer(p.genes.clone(), "semente", &[], None, Some(0));
                pop.push(NoLab::nova(Versao { de: Some(p.de.clone()), ..v }));
            }
        }
        while pop.len() < self.r.p.pop {
            let genes = esp.genetica.sortear(&mut self.sorte);
            if vistos.insert(chave(&genes)) {
                pop.push(NoLab::nova(self.nascer(genes, "novata", &[], None, Some(0))));
            }
        }
        pop.truncate(self.r.p.pop);
        pop
    }

    /// Ficam as melhores; nascem filhas, mutantes e novatas, já avaliadas.
    fn geracao(&mut self, lab: &mut Laboratorio, passado: &HashMap<Onde, Passado>, cache: &mut Cache) {
        let (esp, p) = (&self.esp.genetica, &self.r.p);
        let mut ordem = std::mem::take(&mut lab.pop);
        // no empate a mais velha primeiro: entre clones, fica a que já estava
        ordem.sort_by(|a, b| decrescente(a.nota(), b.nota()).then(b.idade.unwrap_or(0).cmp(&a.idade.unwrap_or(0))));
        let mut ficam: Vec<NoLab> = vec![];
        lab.saiu.clear();
        for i in ordem {
            let clone = ficam.iter().any(|x| x.prova.igual(&i.prova));
            if !clone && ficam.len() < p.sobrevivem {
                ficam.push(i);
                continue;
            }
            let mut saiu = json!({"id": i.v.id, "nome": i.v.nome, "nota": i.prova.nota});
            if clone {
                saiu["clone"] = true.into();
            }
            lab.saiu.push(saiu);
        }
        lab.g += 1;
        let g = Some(lab.g);
        let mut vistos: HashSet<String> = ficam.iter().map(|i| chave(&i.v.genes)).collect();
        let mut novas: Vec<NoLab> = vec![];
        let mut tentativas = 0;
        while novas.len() < p.filhas && tentativas < 60 {
            tentativas += 1;
            let a = self.torneio(&ficam, None);
            let b = self.torneio(&ficam, Some(a));
            // o pai é o de nota melhor
            let (pai, mae) = if ficam[b].nota() > ficam[a].nota() { (b, a) } else { (a, b) };
            let (pai, mae) = (&ficam[pai].v, &ficam[mae].v);
            let (genes, origem) = esp.cruzar(&mut self.sorte, &pai.genes, &mae.genes);
            if vistos.insert(chave(&genes)) {
                novas.push(NoLab::nova(self.nascer(genes, "filha", &[&pai.id, &mae.id], Some(origem), g)));
            }
        }
        while novas.len() < p.filhas + p.mutantes && tentativas < 120 {
            tentativas += 1;
            let base = &ficam[self.torneio(&ficam, None)].v;
            let quantos = if self.sorte.real() < 0.6 { 1 } else { 2 };
            let origem = base.genes.keys().map(|k| (k.clone(), "pai".into())).collect();
            let (genes, origem) = esp.mutar(&mut self.sorte, &base.genes, &origem, quantos);
            if vistos.insert(chave(&genes)) {
                novas.push(NoLab::nova(self.nascer(genes, "mutante", &[&base.id], Some(origem), g)));
            }
        }
        while ficam.len() + novas.len() < p.pop && tentativas < 200 {
            tentativas += 1;
            let genes = esp.sortear(&mut self.sorte);
            if vistos.insert(chave(&genes)) {
                novas.push(NoLab::nova(self.nascer(genes, "novata", &[], None, g)));
            }
        }
        for i in &mut novas {
            self.dar_nota(i, passado, cache);
            i.dia = Some(self.r.hoje.clone());
        }
        for i in &mut ficam {
            i.idade = Some(i.idade.unwrap_or(0) + 1);
        }
        lab.nasceu = novas.iter().map(|i| i.v.id.clone()).collect();
        ficam.append(&mut novas);
        lab.pop = ficam;
    }

    /// A melhor de 3 sorteadas.
    fn torneio(&mut self, pop: &[NoLab], menos: Option<usize>) -> usize {
        let mut quem: Vec<usize> = (0..pop.len()).filter(|k| Some(*k) != menos).collect();
        if quem.is_empty() {
            quem = (0..pop.len()).collect();
        }
        let sorteadas = self.sorte.amostra(&quem, quem.len().min(3));
        primeiro_maior(sorteadas, |k| pop[*k].nota()).unwrap_or(0)
    }
}

/// As melhores do laboratório com nota, sem clones.
pub fn melhores(lab: &Laboratorio) -> Vec<&NoLab> {
    let mut com_nota: Vec<&NoLab> = lab.pop.iter().filter(|i| i.prova.nota.is_some()).collect();
    com_nota.sort_by(|a, b| crescente(-a.nota(), -b.nota()));
    sem_clones(com_nota)
}
