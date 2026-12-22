//! A liga: 24 versões ao vivo e o controle. Na segunda, as piores saem, as melhores se cruzam e a campeã é escolhida.

use super::laboratorio::{Laboratorio, NoLab, melhores};
use super::{Frente, Onde, Versao};
use crate::conta::{CAPITAL, Curva, Eventos};
use crate::genetica::{Genes, chave};
use crate::liga::{Campea, Nota, Notas, ProvaDoLab, cortar, n, pior_queda};
use crate::num::{arred, crescente, decrescente, mediana, primeiro_maior};
use crate::robos::conta::{Conta, Robo};
use crate::robos::mercado::{MIN, Taxas, Vela};
use crate::tempo::{DIA, dia_de, iso, segunda_da_semana};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Com menos dias que isto na semana, a versão ainda fica sem nota.
pub const MIN_DIAS_SEMANA: i64 = 5;
const MAX_SEMANAS: usize = 52;
const MAX_COROADAS: usize = 20;
/// Operações fechadas guardadas por conta.
const GANHOS: usize = 50;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Liga {
    pub inicio: i64,
    /// a semana que está correndo
    pub semana: i64,
    pub pop: Vec<NaLiga>,
    pub semanas: Vec<Value>,
    pub coroadas: Vec<Campea>,
    pub campea: Option<Campea>,
    pub controle: NaLiga,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NaLiga {
    #[serde(flatten)]
    pub v: Versao,
    /// de onde veio: "laboratório", "sorteada" ou "liga"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fonte: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lab: Option<ProvaDoLab>,
    pub desde: i64,
    pub s: Conta,
    pub c: Curva,
    #[serde(default)]
    pub notas: Notas,
    marco: Marco,
    /// a semana em que entrou
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semana: Option<i64>,
}

/// O patrimônio no começo da semana.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Marco {
    em: i64,
    eq: f64,
}

/// Uma versão que vai entrar.
struct Candidata {
    v: Versao,
    fonte: Option<&'static str>,
    lab: Option<ProvaDoLab>,
}

impl Candidata {
    /// O mesmo número e o mesmo nome do laboratório: a mesma versão, na outra frente.
    fn do_lab(i: &NoLab) -> Self {
        let lab = Some(ProvaDoLab { nota: i.prova.nota, val: i.prova.val });
        Candidata { v: Versao { de: None, ..i.v.clone() }, fonte: Some("laboratório"), lab }
    }
}

impl Liga {
    pub fn todas_mut(&mut self) -> impl Iterator<Item = &mut NaLiga> {
        self.pop.iter_mut().chain([&mut self.controle])
    }

    fn buscar(&self, id: &str) -> Option<&NaLiga> {
        self.pop.iter().find(|i| i.v.id == id)
    }
}

impl NaLiga {
    pub fn andar(&mut self, robo: &Robo, velas: &[Vela], taxas: &Taxas) {
        robo.processar(&mut self.s, &mut self.c, velas, taxas, None);
        cortar(&mut self.c.ganhos, GANHOS);
    }

    fn patrimonio(&self) -> f64 {
        if self.s.morta { 0.0 } else { self.c.ultimo }
    }

    /// Retorno − ½ pior queda pelos pontos diários da semana que fechou; None com pouco tempo.
    fn nota_da_semana(&self, agora: i64) -> Option<Nota> {
        let Marco { em, eq } = self.marco;
        if agora - em < MIN_DIAS_SEMANA * DIA || eq == 0.0 {
            return None;
        }
        let (d0, ultimo) = (dia_de(em), self.patrimonio());
        let mut dias: Vec<(&String, f64)> = self.c.serie.iter().filter(|x| *x.0 > d0).map(|x| (x.0, *x.1)).collect();
        dias.sort_by_key(|x| x.0);
        let vals: Vec<f64> = std::iter::once(eq).chain(dias.into_iter().map(|x| x.1)).chain([ultimo]).collect();
        let (r, q) = (ultimo / eq - 1.0, pior_queda(&vals));
        Some((arred(r - 0.5 * q, 5), arred(r, 5), arred(q, 4)))
    }
}

impl Frente<'_> {
    pub fn media(&self, i: &NaLiga) -> f64 {
        n(i.notas.media(self.r.p.semanas_nota))
    }

    /// Começa a conta ao vivo agora, aquecida com as velas de 1 h dos últimos dias se precisar.
    fn entrar(&self, c: Candidata, semana: Option<i64>, aquecer: &HashMap<Onde, Vec<Vela>>) -> NaLiga {
        let agora = self.r.agora;
        let robo = self.robo(&c.v.genes);
        let mut s = Conta::nova(&robo.r, agora.div_euclid(MIN) * MIN);
        if robo.r.aquece() {
            let velas = aquecer.get(&self.onde(&c.v.genes)).map_or(&[][..], Vec::as_slice);
            robo.aquecer(&mut s, &velas[..velas.partition_point(|v| v.fim < agora)]);
        }
        let mut curva = Curva::nova(agora);
        curva.marcar(agora, CAPITAL);
        NaLiga {
            v: c.v,
            fonte: c.fonte.map(Into::into),
            lab: c.lab,
            desde: agora,
            s,
            c: curva,
            notas: Notas::default(),
            marco: Marco { em: agora, eq: CAPITAL },
            semana,
        }
    }

    /// A 1ª liga: as melhores do laboratório e algumas sorteadas.
    pub fn semear_liga(&mut self, aquecer: &HashMap<Onde, Vec<Vela>>, ev: &mut Eventos) {
        let (esp, p) = (self.esp, &self.r.p);
        let mut pop: Vec<Candidata> = self.pop.lab.as_ref().map_or(vec![], |lab| {
            melhores(lab).into_iter().take(p.pop_liga - p.novatas_semente).map(Candidata::do_lab).collect()
        });
        let mut vistos: HashSet<String> = pop.iter().map(|c| chave(&c.v.genes)).collect();
        while pop.len() < p.pop_liga {
            let genes = esp.genetica.sortear(&mut self.sorte);
            if vistos.insert(chave(&genes)) {
                let v = self.nascer(genes, "novata", &[], None, None);
                pop.push(Candidata { v, fonte: Some("sorteada"), lab: None });
            }
        }
        let c = esp.controle();
        let controle = Versao {
            id: "controle".into(),
            nome: "Controle".into(),
            genes: c.genes.clone(),
            tipo: "controle".into(),
            de: Some(c.de.clone()),
            ..Default::default()
        };
        let texto =
            format!("{}: a liga começou com {} versões e o controle ({}).", esp.genetica.nome, pop.len(), c.nome);
        ev.add(self.r.agora, "liga", texto, Some(self.id()));
        self.pop.liga = Some(Liga {
            inicio: self.r.agora,
            semana: self.r.semana,
            pop: pop.into_iter().map(|c| self.entrar(c, None, aquecer)).collect(),
            semanas: vec![],
            coroadas: vec![],
            campea: None,
            controle: self.entrar(Candidata { v: controle, fonte: None, lab: None }, None, aquecer),
        });
    }

    /// A virada da semana: as notas, a coroa, quem sai e quem entra.
    pub fn fechar_semana(&mut self, aquecer: &HashMap<Onde, Vec<Vela>>, ev: &mut Eventos, log: &mut Vec<String>) {
        let Some(mut liga) = self.pop.liga.take() else { return };
        let (agora, w) = (self.r.agora, liga.semana);
        for i in liga.todas_mut() {
            if let Some(nota) = i.nota_da_semana(agora) {
                i.notas.por(w, nota);
            }
            i.marco = Marco { em: agora, eq: i.patrimonio() };
        }
        self.passar_a_coroa(&mut liga, ev);
        let saem = self.tirar_as_piores(&mut liga);
        let entram: Vec<NaLiga> =
            self.escolher_as_novas(&liga).into_iter().map(|c| self.entrar(c, Some(self.r.semana), aquecer)).collect();
        let lista = |v: &[NaLiga]| v.iter().map(|i| i.v.nome.as_str()).collect::<Vec<_>>().join(", ");
        let trocas: Vec<String> = [("saíram", lista(&saem), "; "), ("entraram", lista(&entram), ".")]
            .into_iter()
            .filter(|x| !x.1.is_empty())
            .map(|(verbo, nomes, fim)| format!("{verbo} {nomes}{fim}"))
            .collect();

        // ---- o resumo da semana
        let com_nota: Vec<(&NaLiga, f64)> =
            liga.pop.iter().chain(&saem).filter_map(|i| Some((i, i.notas.da_semana(w)?))).collect();
        let (nc, segunda) = (liga.controle.notas.da_semana(w), iso(segunda_da_semana(w)));
        if !com_nota.is_empty() || !trocas.is_empty() {
            let notas: Vec<f64> = com_nota.iter().map(|x| x.1).collect();
            let melhor = primeiro_maior(&com_nota, |x| x.1);
            let linha = json!({"semana": w, "de": segunda, "melhor": melhor.map(|x| &x.0.v.id),
                "nota": melhor.map(|x| x.1), "controle": nc, "mediana": mediana(&notas).map(|x| arred(x, 5)),
                "venceram": notas.iter().filter(|x| nc.is_some_and(|c| **x > c)).count(), "notas": notas.len(),
                "saiu": saem.iter().map(|i| json!({"id": i.v.id, "nome": i.v.nome,
                    "media": i.notas.media(self.r.p.semanas_nota)})).collect::<Vec<_>>(),
                "entrou": entram.iter().map(|i| json!({"id": i.v.id, "nome": i.v.nome, "fonte": i.fonte,
                    "tipo": i.v.tipo})).collect::<Vec<_>>()});
            liga.semanas.push(linha);
        }
        cortar(&mut liga.semanas, MAX_SEMANAS);
        if !trocas.is_empty() {
            let (nome, trocas) = (&self.esp.genetica.nome, trocas.concat());
            let texto = format!("{nome}, semana de {}/{}: {trocas}", &segunda[8..10], &segunda[5..7]);
            ev.add(agora, "semana", texto, Some(self.id()));
        }
        let (s, e) = (saem.len(), entram.len());
        log.push(format!("  evolucao: {} fechou a semana {w} ({s} saíram, {e} entraram)", self.id()));
        liga.semana = self.r.semana;
        liga.pop.extend(entram);
        self.pop.liga = Some(liga);
    }

    /// A campeã perde a coroa se perder do controle em todas as últimas semanas; ganha quem vencer todas.
    fn passar_a_coroa(&self, liga: &mut Liga, ev: &mut Eventos) {
        let (quantas, agora, nome, w) = (self.r.p.semanas_coroa, self.r.agora, &self.esp.genetica.nome, liga.semana);
        let mut ultimas: Vec<i64> = liga.controle.notas.em_ordem().iter().map(|x| x.0).collect();
        cortar(&mut ultimas, quantas);
        if ultimas.len() < quantas || ultimas.last() != Some(&w) {
            return;
        }
        let contra = |i: &NaLiga| i.notas.venceu(&liga.controle.notas, &ultimas);
        let atual = liga.campea.as_ref().and_then(|c| liga.buscar(&c.id));
        let mut nova = None;
        let perdeu = liga.campea.is_some() && atual.is_none_or(|a| contra(a) == Some(-1));
        if perdeu {
            let quem = atual.map_or("a campeã", |a| &a.v.nome);
            let texto = format!("{nome}: {quem} perdeu a coroa (perdeu do controle {quantas} semanas seguidas).");
            ev.add(agora, "coroa", texto, Some(self.id()));
        }
        let media = |i: &NaLiga| n(i.notas.media(quantas));
        if let Some(m) = primeiro_maior(liga.pop.iter().filter(|i| contra(i) == Some(1)), |i| media(i)) {
            let fica = !perdeu && atual.is_some_and(|a| a.v.id == m.v.id || media(m) <= media(a));
            if !fica {
                let texto = format!(
                    "{nome}: {} é a campeã: venceu o controle {quantas} semanas seguidas ({}).",
                    m.v.nome,
                    self.esp.descrever(&m.v.genes)
                );
                ev.add(agora, "coroa", texto, Some(self.id()));
                let (id, nome, genes) = (m.v.id.clone(), m.v.nome.clone(), m.v.genes.clone());
                nova = Some(Campea { id, nome, desde: agora, genes, semana: w, ate: None });
            }
        }
        if perdeu || nova.is_some() {
            liga.coroadas.extend(liga.campea.take().map(|c| Campea { ate: Some(agora), ..c }));
            cortar(&mut liga.coroadas, MAX_COROADAS);
            liga.campea = nova;
        }
    }

    /// Só com notas suficientes, e nunca a campeã.
    fn tirar_as_piores(&self, liga: &mut Liga) -> Vec<NaLiga> {
        let saem_liga = self.r.p.saem_liga;
        if liga.pop.iter().filter(|i| !i.notas.vazias()).count() < 2 * saem_liga {
            return vec![];
        }
        let campea = liga.campea.as_ref().map(|c| &c.id);
        let mut piores: Vec<&NaLiga> =
            liga.pop.iter().filter(|i| !i.notas.vazias() && Some(&i.v.id) != campea).collect();
        piores.sort_by(|a, b| crescente(self.media(a), self.media(b)));
        let saem: Vec<NaLiga> = piores.into_iter().take(saem_liga).cloned().collect();
        liga.pop.retain(|i| !saem.iter().any(|s| s.v.id == i.v.id));
        saem
    }

    /// Para as vagas: as aprovadas do laboratório, as filhas das melhores e, por último, as mutantes da 1ª.
    fn escolher_as_novas(&mut self, liga: &Liga) -> Vec<Candidata> {
        let (esp, p) = (&self.esp.genetica, &self.r.p);
        let vagas = p.pop_liga.saturating_sub(liga.pop.len());
        let mut vistos: HashSet<String> = liga.pop.iter().map(|i| chave(&i.v.genes)).collect();
        let mut entram: Vec<Candidata> = vec![];
        let aprovadas = self.pop.lab.as_ref().map_or(vec![], |lab: &Laboratorio| lab.aprovadas(p.do_lab));
        for i in aprovadas.into_iter().take(p.do_lab) {
            if entram.len() < vagas && liga.buscar(&i.v.id).is_none() && vistos.insert(chave(&i.v.genes)) {
                entram.push(Candidata::do_lab(i));
            }
        }
        let mut boas: Vec<&NaLiga> = liga.pop.iter().filter(|i| !i.notas.vazias()).collect();
        boas.sort_by(|a, b| decrescente(self.media(a), self.media(b)));
        boas.truncate(8);
        let mut tentativas = 0;
        while entram.len() < vagas && tentativas < 80 {
            tentativas += 1;
            let v = if entram.len() + p.mutantes_liga >= vagas && !boas.is_empty() {
                let base = &boas[0].v;
                let origem = base.genes.keys().map(|k| (k.clone(), "pai".into())).collect();
                let (genes, origem) = esp.mutar(&mut self.sorte, &base.genes, &origem, 1);
                self.nascer(genes, "mutante", &[&base.id], Some(origem), None)
            } else if boas.len() >= 2 {
                let a = self.melhor_de_3(&boas);
                let outras: Vec<&NaLiga> = boas.iter().copied().filter(|i| i.v.id != a.v.id).collect();
                let b = self.melhor_de_3(&outras);
                let (pai, mae) = if self.media(b) > self.media(a) { (&b.v, &a.v) } else { (&a.v, &b.v) };
                let (genes, origem) = esp.cruzar(&mut self.sorte, &pai.genes, &mae.genes);
                self.nascer(genes, "filha", &[&pai.id, &mae.id], Some(origem), None)
            } else {
                let genes: Genes = esp.sortear(&mut self.sorte);
                self.nascer(genes, "novata", &[], None, None)
            };
            if vistos.insert(chave(&v.genes)) {
                entram.push(Candidata { v, fonte: Some("liga"), lab: None });
            }
        }
        entram
    }

    fn melhor_de_3<'a>(&mut self, quem: &[&'a NaLiga]) -> &'a NaLiga {
        let sorteadas = self.sorte.amostra(quem, quem.len().min(3));
        primeiro_maior(sorteadas, |i| self.media(i)).unwrap_or(quem[0])
    }
}
