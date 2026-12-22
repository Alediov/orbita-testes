//! O que o app lê de cada espécie (FORMATO.md, "Evolução").

use super::laboratorio::{JANELAS, Laboratorio, NoLab};
use super::liga::{Liga, MIN_DIAS_SEMANA, NaLiga};
use super::{Frente, Parametros, Versao};
use crate::conta::Cdi;
use crate::genetica::MUT_FILHA;
use crate::num::decrescente;
use crate::tempo::{iso, segunda_da_semana};
use serde_json::{Map, Value, json};

/// Gerações no app (no estado ficam mais).
const HIST: usize = 150;
/// Pontos da série, só nas primeiras da liga (e na campeã).
const PONTOS: usize = 120;
const COM_SERIE: usize = 6;

impl Parametros {
    pub fn json(&self) -> Value {
        json!({"pop": self.pop, "sobrevivem": self.sobrevivem, "filhas": self.filhas, "mutantes": self.mutantes,
               "novatas": self.novatas, "geracoesDia": self.geracoes_dia, "histDias": self.hist_dias,
               "janelas": JANELAS, "minOps": self.min_ops, "popLiga": self.pop_liga, "saemLiga": self.saem_liga,
               "doLab": self.do_lab, "semanasNota": self.semanas_nota, "semanasCoroa": self.semanas_coroa,
               "minDiasSemana": MIN_DIAS_SEMANA, "mutFilha": MUT_FILHA})
    }
}

/// Põe só os campos que têm valor.
fn por(o: &mut Map<String, Value>, campos: impl IntoIterator<Item = (&'static str, Value)>) {
    o.extend(campos.into_iter().filter(|x| !x.1.is_null()).map(|(k, v)| (k.to_string(), v)));
}

impl Frente<'_> {
    pub fn json(&self, cdi: &Cdi, cdi_ano: f64) -> Value {
        let (e, c) = (&self.esp.genetica, self.esp.controle());
        let mut out = json!({"id": e.id, "nome": e.nome, "icone": e.icone, "frase": e.frase,
            "genes": self.esp.genes_json, "controle": {"id": c.de, "nome": c.nome, "genes": c.genes,
            "descricao": self.esp.descrever(&c.genes)}});
        if let Some(lab) = self.pop.lab.as_ref().filter(|l| !l.pop.is_empty()) {
            out["lab"] = self.lab_json(lab);
        }
        if let Some(liga) = &self.pop.liga {
            out["liga"] = self.liga_json(liga, cdi, cdi_ano);
        }
        out["arvore"] = self.pop.linhagem.arvore();
        out
    }

    fn versao_json(&self, v: &Versao) -> Map<String, Value> {
        let mut o = Map::new();
        por(
            &mut o,
            [
                ("id", json!(v.id)),
                ("nome", json!(v.nome)),
                ("genes", json!(v.genes)),
                ("tipo", json!(v.tipo)),
                ("pais", json!(v.pais)),
                ("origem", json!(v.origem)),
                ("de", json!(v.de)),
                ("familia", json!(v.sob.last())),
                ("descricao", json!(self.esp.descrever(&v.genes))),
            ],
        );
        o
    }

    fn lab_json(&self, lab: &Laboratorio) -> Value {
        let no_lab = |i: &NoLab| {
            let (mut o, p) = (self.versao_json(&i.v), &i.prova);
            por(
                &mut o,
                [
                    ("g", json!(i.v.g)),
                    ("nota", json!(p.nota)),
                    ("val", json!(p.val)),
                    ("jan", json!(p.jan)),
                    ("ret", json!(p.ret)),
                    ("queda", json!(p.queda)),
                    ("ops", json!(p.ops)),
                    ("morta", json!(p.morta)),
                    ("semNota", json!(p.sem_nota)),
                    ("idade", json!(i.idade)),
                ],
            );
            Value::Object(o)
        };
        let aprovadas = lab.aprovadas(self.r.p.do_lab);
        json!({"g": lab.g, "dia": lab.dia, "hoje": lab.hoje,
               "pop": lab.em_ordem().into_iter().map(no_lab).collect::<Vec<_>>(),
               "controle": lab.controle.as_ref().map_or(json!({}), |c| json!(c.prova)),
               "hist": lab.hist[lab.hist.len().saturating_sub(HIST)..], "saiu": lab.saiu, "nasceu": lab.nasceu,
               "aprovadas": aprovadas.iter().map(|i| &i.v.id).collect::<Vec<_>>()})
    }

    fn liga_json(&self, liga: &Liga, cdi: &Cdi, cdi_ano: f64) -> Value {
        let na_liga = |i: &NaLiga, com_serie: bool| {
            let mut o = self.versao_json(&i.v);
            let r = i.c.resumo();
            let mut ao_vivo = json!({"retorno": r.retorno, "piorQueda": r.pior_queda, "ops": r.ops, "nLiq": r.n_liq,
                                     "morta": i.s.morta, "inicio": r.inicio});
            if com_serie {
                ao_vivo["serie"] = json!(r.serie[r.serie.len().saturating_sub(PONTOS)..]);
                ao_vivo["metricas"] = json!(r.com_metricas(cdi, cdi_ano).metricas);
            }
            por(
                &mut o,
                [
                    ("fonte", json!(i.fonte)),
                    ("desde", json!(i.desde)),
                    ("lab", json!(i.lab)),
                    ("semana", json!(i.semana)),
                    ("notas", i.notas.json()),
                    ("aoVivo", ao_vivo),
                ],
            );
            o.insert("media".into(), json!(i.notas.media(self.r.p.semanas_nota)));
            Value::Object(o)
        };
        let mut ordem: Vec<&NaLiga> = liga.pop.iter().collect();
        ordem.sort_by(|a, b| decrescente(self.media(a), self.media(b)).then(decrescente(a.c.ultimo, b.c.ultimo)));
        let campea_id = liga.campea.as_ref().map(|c| &c.id);
        let pop: Vec<Value> =
            ordem.iter().enumerate().map(|(k, i)| na_liga(i, k < COM_SERIE || Some(&i.v.id) == campea_id)).collect();
        let campea = liga.campea.as_ref().map(|c| {
            let mut x = json!(c);
            x["descricao"] = json!(self.esp.descrever(&c.genes));
            if let Some(atual) = liga.pop.iter().find(|i| i.v.id == c.id) {
                x["vsControle"] = atual.notas.contra(&liga.controle.notas);
            }
            x
        });
        json!({"inicio": liga.inicio, "semana": liga.semana, "semanaDe": iso(segunda_da_semana(liga.semana)),
               "pop": pop, "controle": na_liga(&liga.controle, true), "campea": campea, "coroadas": liga.coroadas,
               "semanas": liga.semanas})
    }
}
