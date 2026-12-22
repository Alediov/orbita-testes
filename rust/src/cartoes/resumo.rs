//! O que o observatório mostra: as taxas do 2º tempo (com o intervalo de Wilson e a odd justa), por campeonato, time e
//! árbitro, os escanteios e os gols.

use super::arbitros::LINHAS_ESCANTEIOS;
use super::intervalo::Robo;
use super::lances::{JANELA_PRESSAO, Narracao, TARDE, chave_arbitro};
use super::{Estado, Jogo, LIGAS, nome_da_liga};
use crate::num::{arred, decrescente, maior, menor};
use crate::tempo::{DIA, HORA};
use crate::texto::num_br;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::HashMap;

pub use crate::num::mediana;

const LINHAS: [(f64, &str); 3] = [(1.5, "o15"), (2.5, "o25"), (3.5, "o35")];
const LINHAS_ESCANTEIOS_2T: [(f64, &str); 2] = [(3.5, "s35"), (4.5, "s45")];
/// A odd típica que ele pegava (a média da planilha de agosto).
const ODD_REF: f64 = 1.9;
/// Jogos mínimos para um time entrar na lista.
const MIN_TIME: i64 = 4;
const ULTIMOS: usize = 10;
/// O filtro do método dele: árbitro e expectativa de pelo menos 4 cartões, com médias só dos jogos de antes.
const FILTRO: f64 = 4.0;
const MIN_MEDIA: usize = 3;
/// "1º tempo com poucos escanteios" e "com muitas faltas" (os dois times).
const POUCOS_ESCANTEIOS: i64 = 3;
const MUITAS_FALTAS: i64 = 12;

/// O intervalo de Wilson (95%) de `k` acertos em `n`.
pub fn wilson(k: usize, n: usize) -> Option<(f64, f64)> {
    if n == 0 {
        return None;
    }
    let (z, n) = (1.96, n as f64);
    let p = k as f64 / n;
    let den = 1.0 + z * z / n;
    let c = (p + z * z / (2.0 * n)) / den;
    let m = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / den;
    Some((maior(0.0, c - m), menor(1.0, c + m)))
}

/// Em quantos dos números passou da linha: a taxa, o intervalo e a odd justa.
fn taxa(xs: impl IntoIterator<Item = i64>, linha: f64) -> Value {
    let (mut n, mut k) = (0, 0);
    for x in xs {
        n += 1;
        k += usize::from(x as f64 > linha);
    }
    let t = (n > 0).then(|| k as f64 / n as f64);
    let (lo, hi) = wilson(k, n).unzip();
    json!({"n": n, "k": k, "taxa": t.map(|t| arred(t, 4)), "lo": lo.map(|x| arred(x, 4)),
        "hi": hi.map(|x| arred(x, 4)), "justa": t.filter(|t| *t > 0.0).map(|t| arred(1.0 / t, 2))})
}

/// A média com 2 casas; None sem nenhum.
fn media(xs: impl IntoIterator<Item = i64>) -> Option<f64> {
    let (n, total) = xs.into_iter().fold((0, 0), |(n, s), x| (n + 1, s + x));
    (n > 0).then(|| arred(total as f64 / f64::from(n), 2))
}

fn mais_de(linha: f64, o_que: &str) -> String {
    format!("Mais de {} {o_que}", num_br(linha, 1))
}

/// Os times com mais cartões ou escanteios. `do_jogo`: os da casa e os de fora.
struct Times<'a>(IndexMap<(&'a str, &'a str), [i64; 3]>);

impl<'a> Times<'a> {
    fn dos(jogos: impl Iterator<Item = (&'a Jogo, i64, i64)>) -> Self {
        let mut por_time: IndexMap<_, [i64; 3]> = IndexMap::new();
        for (j, casa, fora) in jogos {
            for (nome, a, b) in [(&j.casa, casa, fora), (&j.fora, fora, casa)] {
                let t = por_time.entry((j.liga.as_str(), nome.as_str())).or_default();
                *t = [t[0] + 1, t[1] + a, t[2] + b];
            }
        }
        por_time.retain(|_, t| t[0] >= MIN_TIME);
        Times(por_time)
    }

    /// Os 8 primeiros pela `media` do que cada time faz e sofre.
    fn lista(self, linha: impl Fn(f64, f64, f64) -> Value) -> Vec<Value> {
        let cada = self.0.into_iter().map(|((liga, nome), [n, a, b])| {
            let mut x = linha(a as f64, b as f64, n as f64);
            (x["time"], x["liga"], x["jogos"]) = (json!(nome), json!(nome_da_liga(liga)), json!(n));
            x
        });
        os_maiores(cada.collect(), 8)
    }
}

/// Os `n` de maior média (no empate, com mais jogos).
fn os_maiores(mut xs: Vec<Value>, n: usize) -> Vec<Value> {
    let num = |x: &Value, k: &str| x[k].as_f64().unwrap_or(0.0);
    let ordem = |a: &Value, b: &Value| {
        decrescente(num(a, "media"), num(b, "media")).then(decrescente(num(a, "jogos"), num(b, "jogos")))
    };
    xs.sort_by(ordem);
    xs.truncate(n);
    xs
}

/// Uma linha por campeonato com jogos, os de mais jogos primeiro.
fn por_liga<T>(jogos: &[T], liga: impl Fn(&T) -> &str, linha: impl Fn(&[&T]) -> Value) -> Vec<Value> {
    let da_liga = |(id, nome, _): (&str, &str, &str)| {
        let xs: Vec<&T> = jogos.iter().filter(|j| liga(j) == id).collect();
        let mut x = (!xs.is_empty()).then(|| linha(&xs))?;
        (x["liga"], x["nome"], x["jogos"]) = (json!(id), json!(nome), json!(xs.len()));
        Some((xs.len(), x))
    };
    let mut out: Vec<_> = LIGAS.into_iter().filter_map(da_liga).collect();
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    out.into_iter().map(|x| x.1).collect()
}

/// O que o filtro diz de um jogo com o que se sabia antes dele.
struct Filtrado {
    passa: bool,
    tem_medias: bool,
}

/// (jogos, cartões) somados até aqui.
#[derive(Default)]
struct Acumulado(HashMap<String, (usize, i64)>);

impl Acumulado {
    fn somar(&mut self, quem: &str, cartoes: i64) {
        let x = self.0.entry(quem.into()).or_default();
        *x = (x.0 + 1, x.1 + cartoes);
    }

    fn media(&self, quem: &str) -> Option<f64> {
        self.0.get(quem).filter(|x| x.0 >= MIN_MEDIA).map(|x| x.1 as f64 / x.0 as f64)
    }
}

impl Estado {
    /// (jogos, média de cartões) do árbitro nas planilhas, só nos jogos de antes.
    fn nas_planilhas(&self, chave: &str, antes: i64) -> Option<(usize, f64)> {
        let xs: Vec<i64> = self.arb.hist.get(chave)?.iter().filter(|x| x.0 < antes - 6 * HORA).map(|x| x.1).collect();
        (xs.len() >= MIN_MEDIA).then(|| (xs.len(), xs.iter().sum::<i64>() as f64 / xs.len() as f64))
    }

    /// O filtro do método em cada jogo. O árbitro com histórico nas planilhas usa só ele (o mesmo jogo não conta duas
    /// vezes); os outros, os jogos vistos aqui.
    fn filtrar(&self) -> HashMap<&str, Filtrado> {
        let mut jogos: Vec<(&String, &Jogo)> = self.jogos.iter().collect();
        jogos.sort_by_key(|x| x.1.inicio);
        let (mut arbitros, mut times) = (Acumulado::default(), Acumulado::default());
        let mut out = HashMap::new();
        for (id, j) in jogos {
            let chave = j.arbitro.as_deref().and_then(chave_arbitro);
            let do_arbitro = chave.as_ref().and_then(|k| {
                if self.arb.hist.contains_key(k) {
                    self.nas_planilhas(k, j.inicio).map(|x| x.1)
                } else {
                    arbitros.media(k)
                }
            });
            let dos_times = times.media(&j.casa).zip(times.media(&j.fora));
            let expectativa = dos_times.map(|(c, f)| match do_arbitro {
                Some(a) => (c + f + a) / 3.0,
                None => (c + f) / 2.0,
            });
            let passa = expectativa.is_some_and(|e| e >= FILTRO) && do_arbitro.is_none_or(|a| a >= FILTRO);
            out.insert(id.as_str(), Filtrado { passa, tem_medias: expectativa.is_some() });
            if let Some(k) = chave {
                arbitros.somar(&k, j.total());
            }
            times.somar(&j.casa, j.total());
            times.somar(&j.fora, j.total());
        }
        out
    }

    /// Os árbitros com mais cartões por jogo.
    fn dos_arbitros(&self, agora: i64) -> Vec<Value> {
        let mut vistos: IndexMap<String, (String, i64, i64)> = IndexMap::new();
        let mut jogos: Vec<&Jogo> = self.jogos.values().collect();
        jogos.sort_by_key(|j| j.inicio);
        for j in jogos {
            let Some(nome) = &j.arbitro else { continue };
            let Some(k) = chave_arbitro(nome) else { continue };
            let x = vistos.entry(k).or_default();
            if nome.chars().count() > x.0.chars().count() {
                x.0.clone_from(nome);
            }
            (x.1, x.2) = (x.1 + 1, x.2 + j.total());
        }
        let linha = |(k, (nome, n, total)): (String, (String, i64, i64))| {
            let (n, media, fonte) = match self.nas_planilhas(&k, agora + DIA) {
                Some((n, m)) => (n, m, "planilha"),
                None => (n as usize, total as f64 / n as f64, "aqui"),
            };
            (n >= MIN_MEDIA).then(|| json!({"nome": nome, "jogos": n, "media": arred(media, 2), "fonte": fonte}))
        };
        os_maiores(vistos.into_iter().filter_map(linha).collect(), 8)
    }

    /// O bloco `cartoes` da saída das apostas.
    pub fn resumo(&self, agora: i64, robo: &Robo) -> Value {
        let mut js: Vec<&Jogo> = self.jogos.values().collect();
        js.sort_by_key(|j| j.inicio);
        let zero: Vec<&Jogo> = js.iter().filter(|j| j.no_1o() == 0).copied().collect();
        let paradas = self.pausa.iter().filter(|x| agora < *x.1);
        let mut out = json!({"desde": self.desde, "jogos": js.len(), "zero1t": zero.len(),
            "esperando": self.pend.len(), "semLances": self.sem_lances.unwrap_or(0), "oddRef": ODD_REF,
            "empateRef": arred(1.0 / ODD_REF, 4), "fonte": "ESPN (lances de cada jogo)",
            "ligasForaDaEspn": paradas.map(|x| nome_da_liga(x.0)).collect::<Vec<_>>(),
            "escanteios": self.escanteios(&js), "gols": self.gols(), "intervalo": self.resumo_do_intervalo(robo)});
        if js.is_empty() {
            return out;
        }
        out["media"] = json!({"jogo": media(js.iter().map(|j| j.total())), "t1": media(js.iter().map(|j| j.no_1o())),
            "t2": media(js.iter().map(|j| j.no_2o())), "t2SemCartao1t": media(zero.iter().map(|j| j.no_2o()))});
        let filtro = self.filtrar();
        let zero_com_id = || self.jogos.iter().filter(|x| x.1.no_1o() == 0);
        let passam: Vec<&Jogo> = zero_com_id().filter(|x| filtro[x.0.as_str()].passa).map(|x| x.1).collect();
        let faltas = |j: &Jogo| j.narracao.and_then(|e| Some((e[5]?, e[6]?)));
        let com_faltas: Vec<&Jogo> =
            zero.iter().filter(|j| faltas(j).is_some_and(|f| f.0 >= MUITAS_FALTAS)).copied().collect();
        let no_2o = |js: &[&Jogo], linha| taxa(js.iter().map(|j| j.no_2o()), linha);
        out["regras"] = LINHAS
            .iter()
            .map(|(l, id)| {
                json!({"id": id, "linha": l, "nome": mais_de(*l, "cartões no 2º tempo"), "comZero": no_2o(&zero, *l),
                    "todos": no_2o(&js, *l), "comFiltro": no_2o(&passam, *l), "comFaltas": no_2o(&com_faltas, *l)})
            })
            .collect();
        let narradas: Vec<(i64, i64)> = js.iter().filter_map(|j| faltas(j)).collect();
        out["faltas"] = json!({"jogos": narradas.len(), "muitas": MUITAS_FALTAS,
            "t1": media(narradas.iter().map(|f| f.0)), "t2": media(narradas.iter().map(|f| f.1)),
            "zeroComMuitas": com_faltas.len()});
        out["filtro"] = json!({"arbitro": FILTRO, "expectativa": FILTRO, "minimo": MIN_MEDIA,
            "jogosComArbitro": js.iter().filter(|j| j.arbitro.is_some()).count(), "zeroComFiltro": passam.len(),
            "zeroComMedias": zero_com_id().filter(|x| filtro[x.0.as_str()].tem_medias).count(),
            "fontes": self.arb.quantos()});
        out["arbitros"] = json!(self.dos_arbitros(agora));
        out["ligas"] = json!(por_liga(
            &js,
            |j| &j.liga,
            |xs| {
                let zero = || xs.iter().filter(|j| j.no_1o() == 0);
                json!({"zero1t": zero().count(), "media": media(xs.iter().map(|j| j.total())),
                "o15": taxa(zero().map(|j| j.no_2o()), 1.5)})
            }
        ));
        let times = Times::dos(js.iter().map(|j| (*j, j.cartoes[2], j.cartoes[3])));
        out["times"] = json!(times.lista(|a, b, n| json!({"media": arred(a / n, 2), "contra": arred(b / n, 2)})));
        let ultimo = |j: &&Jogo| {
            json!({"jogo": format!("{} × {}", j.casa, j.fora), "liga": nome_da_liga(&j.liga), "inicio": j.inicio,
                "t2": j.no_2o()})
        };
        out["ultimos"] = zero.iter().rev().take(ULTIMOS).map(ultimo).collect();
        out
    }

    fn escanteios(&self, js: &[&Jogo]) -> Value {
        let com: Vec<(&Jogo, Narracao, i64)> =
            js.iter().filter_map(|j| j.narracao.and_then(|e| Some((*j, e, e[4]?)))).collect();
        let tempos: Vec<(i64, i64)> = com.iter().filter_map(|x| Some((x.1[0]?, x.1[1]?))).collect();
        let do_passado = self.esc_hist.iter().flatten().map(|(liga, x)| {
            let mut x = x.clone();
            (x["liga"], x["nome"]) = (json!(liga), json!(nome_da_liga(liga)));
            x
        });
        let mut out = json!({"jogos": com.len(), "comTempos": tempos.len(), "poucos1t": POUCOS_ESCANTEIOS,
            "hist": do_passado.collect::<Vec<_>>()});
        if com.is_empty() {
            return out;
        }
        out["media"] = json!({"jogo": media(com.iter().map(|x| x.2)), "t1": media(tempos.iter().map(|t| t.0)),
            "t2": media(tempos.iter().map(|t| t.1))});
        let no_jogo = LINHAS_ESCANTEIOS.iter().map(|(l, id)| {
            json!({"id": id, "linha": l, "nome": mais_de(*l, "escanteios no jogo"), "todos": taxa(com.iter().map(|x| x.2), *l)})
        });
        let poucos = || tempos.iter().filter(|t| t.0 <= POUCOS_ESCANTEIOS).map(|t| t.1);
        let no_2o = LINHAS_ESCANTEIOS_2T.iter().map(|(l, id)| {
            json!({"id": id, "linha": l, "nome": mais_de(*l, "escanteios no 2º tempo"),
                "todos": taxa(tempos.iter().map(|t| t.1), *l), "poucos1t": taxa(poucos(), *l)})
        });
        out["regras"] = no_jogo.chain(no_2o).collect();
        out["ligas"] = json!(por_liga(
            &com,
            |x| &x.0.liga,
            |xs| { json!({"media": media(xs.iter().map(|x| x.2)), "e95": taxa(xs.iter().map(|x| x.2), 9.5)}) }
        ));
        let times = Times::dos(com.iter().filter_map(|(j, e, _)| Some((*j, e[2]?, e[3]?))));
        out["times"] = json!(times.lista(|a, b, n| {
            json!({"aFavor": arred(a / n, 2), "contra": arred(b / n, 2), "media": arred((a + b) / n, 2)})
        }));
        out
    }

    fn gols(&self) -> Value {
        // [gols no 1º tempo, no 2º, depois dos 75', empatado aos 75'], chutes entre 60' e 75', chutes no 1º tempo
        type Linha = ([i64; 4], Option<i64>, Option<i64>);
        let ler = |j: &Jogo| -> Option<Linha> {
            let [a, b, c, d, janela, no_1o] = j.gols?;
            Some(([a?, b?, c?, d?], janela, no_1o))
        };
        let js: Vec<Linha> = self.jogos.values().filter_map(ler).collect();
        let mut out = json!({"jogos": js.len(), "tarde": TARDE, "janela": [JANELA_PRESSAO.0, JANELA_PRESSAO.1]});
        if js.is_empty() {
            return out;
        }
        let de = |k: usize| media(js.iter().map(|x| x.0[k]));
        out["media"] = json!({"t1": de(0), "t2": de(1), "depois75": de(2)});
        let tipico =
            |f: fn(&Linha) -> Option<i64>| mediana(&js.iter().filter_map(f).map(|c| c as f64).collect::<Vec<_>>());
        // os gols da coluna `k` nos jogos com mais (ou não) chutes que o típico
        let com_pressao = |js: &[&Linha], chutes: fn(&Linha) -> Option<i64>, tipico: f64, mais: bool, k: usize| {
            let desses = js.iter().filter(|x| chutes(x).is_some_and(|c| (c as f64 > tipico) == mais));
            desses.map(|x| x.0[k]).collect::<Vec<_>>()
        };
        let zero: Vec<&Linha> = js.iter().filter(|x| x.0[0] == 0).collect();
        let no_1o = tipico(|x| x.2);
        (out["zero1t"], out["chutes1tMediana"]) = (json!(zero.len()), json!(no_1o));
        let regra = |(linha, id, nome): (f64, &str, &str)| {
            let mut x = json!({"id": id, "linha": linha, "nome": nome,
                "todos": taxa(js.iter().map(|x| x.0[1]), linha), "zero": taxa(zero.iter().map(|x| x.0[1]), linha)});
            if let Some(m) = no_1o {
                x["zeroPressao"] = taxa(com_pressao(&zero, |x| x.2, m, true, 1), linha);
                x["zeroCalmo"] = taxa(com_pressao(&zero, |x| x.2, m, false, 1), linha);
            }
            x
        };
        out["regras"] =
            json!([(0.5, "g2", "Gol no 2º tempo"), (1.5, "g2m15", "Mais de 1,5 gol no 2º tempo")].map(regra));
        let empatados: Vec<&Linha> = js.iter().filter(|x| x.0[3] == 1).collect();
        let na_janela = tipico(|x| x.1);
        let mut fim = json!({"todos": taxa(js.iter().map(|x| x.0[2]), 0.5),
            "empate": taxa(empatados.iter().map(|x| x.0[2]), 0.5), "empates": empatados.len(),
            "chutesMediana": na_janela});
        if let Some(m) = na_janela {
            fim["empatePressao"] = taxa(com_pressao(&empatados, |x| x.1, m, true, 2), 0.5);
            fim["empateCalmo"] = taxa(com_pressao(&empatados, |x| x.1, m, false, 2), 0.5);
        }
        out["fim"] = fim;
        out
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_taxas() {
        let t = taxa([0, 1, 2, 3], 1.5);
        assert_eq!((t["k"].as_i64(), t["taxa"].as_f64(), t["justa"].as_f64()), (Some(2), Some(0.5), Some(2.0)));
        let (lo, hi) = wilson(7, 7).unwrap();
        assert!((lo - 0.6457).abs() < 1e-3 && hi == 1.0);
        assert!(taxa([], 1.5)["taxa"].is_null() && taxa([1], 1.5)["justa"].is_null());
        assert_eq!((media([1, 2]), media([])), (Some(1.5), None));
    }
}
