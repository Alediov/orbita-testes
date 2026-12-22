//! Os testes no passado: um cofre sozinho e as versões dia a dia, com as mesmas regras do ao vivo.

use super::carteira::{Carteira, Mundo, Ordem, pesos_mistura};
use super::dados::{Pontos, interp, serie_cota, tvl_queda7, valor_em};
use super::estado::{Escolha, Nomeado};
use super::regra::{Condicao, Info, Lista, Medidas, atualizar_lista, constancia, medidas, motivo_regra, ordem_de};
use super::{HIST_DIAS, HLP, IDADE_MIN_DIAS, N_LISTA, SEGUIR, TVL_GRANDE, VERSOES};
use crate::conta::{CAPITAL, Curva, Resumo};
use crate::num::{decrescente, maior, primeiro_maior};
use crate::tempo::{DIA, dia_de};
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// US$ 1.000 só neste cofre nos últimos 180 dias, pela cota: aproximado (os pontos antigos são grossos).
pub fn historico_item(det: &Value, agora: i64, com: f64) -> Option<Resumo> {
    let (mut s, _) = serie_cota(det);
    s.retain(|p| p.0 <= agora);
    if s.len() < 2 {
        return None;
    }
    let ini = agora - HIST_DIAS * DIA;
    let (base, t0) = valor_em(&s, ini).map_or((s[0].1, s[0].0), |b| (b, ini));
    if base <= 0.0 {
        return None;
    }
    let mut c = Curva::nova(t0);
    c.marcar(t0, CAPITAL);
    c.operou(0.0);
    for (t, i) in s.into_iter().filter(|p| p.0 > t0) {
        let v = CAPITAL * i / base;
        c.marcar(t, v - com * maior(0.0, v - CAPITAL));
    }
    Some(no_passado(c.resumo(), t0, agora))
}

fn no_passado(r: Resumo, de: i64, ate: i64) -> Resumo {
    Resumo { de: Some(dia_de(de)), ate: Some(dia_de(ate)), aproximado: Some(true), ..r }
}

/// Um cofre no teste no passado.
pub struct CofrePassado {
    pub nome: String,
    pub com: f64,
    pub lf: Option<f64>,
    pub filho_hlp: bool,
    pub criado: Option<i64>,
    pub fechado: bool,
    pub aceita: bool,
    /// quando os dados acabam (o cofre fechou depois)
    pub fim_dados: Option<i64>,
    pub s: Pontos,
    pub av: Pontos,
}

impl CofrePassado {
    fn acabou(&self, t: i64) -> bool {
        self.fim_dados.is_some_and(|f| t > f)
    }
}

pub type Universo = IndexMap<String, CofrePassado>;

/// O teste "no período da escolha" (otimista): os últimos 180 dias sobre os cofres detalhados agora, que foram
/// escolhidos justamente por terem ido bem.
pub fn historico_versoes(cofres: &Universo, agora: i64, fixos: &[String]) -> IndexMap<String, Resumo> {
    let comeco = cofres.values().filter_map(|m| m.s.first()).map(|p| p.0).min().unwrap_or(agora);
    let ini = (agora - HIST_DIAS * DIA).max(comeco + IDADE_MIN_DIAS * DIA);
    if ini >= agora - 7 * DIA {
        return IndexMap::new();
    }
    simular_regras(cofres, ini, agora, fixos, false).0
}

/// As versões dia a dia de `ini` a `fim`, escolhendo a cada 7 dias só com os números até aquele dia. `passado` (o teste
/// fora da amostra): a parte do líder de cada semana não é conhecida, então o sinal dele não entra. Devolve as contas e
/// as escolhas de cada semana.
pub fn simular_regras(
    cofres: &Universo,
    ini: i64,
    fim: i64,
    fixos: &[String],
    passado: bool,
) -> (IndexMap<String, Resumo>, Vec<Escolha>) {
    let mut tempos: Vec<i64> = (ini..=fim).step_by(DIA as usize).collect();
    if tempos.last().is_none_or(|t| *t < fim) {
        tempos.push(fim);
    }
    let fixos: Vec<String> = fixos.iter().filter(|a| cofres.contains_key(*a)).cloned().collect();
    let mut contas: Vec<_> =
        VERSOES.iter().filter(|v| v.id != "fixos" || !fixos.is_empty()).map(|v| (v, Carteira::nova(ini))).collect();
    let (mut seguidos, mut grandes, mut constantes) = (Lista::new(), Lista::new(), Lista::new());
    let mut alvo: Option<String> = None;
    let mut da_semana: IndexMap<&String, Medidas> = IndexMap::new();
    let mut escolhas = vec![];
    let (sem_motivos, ninguem) = (HashMap::new(), HashSet::new());
    let hlp: Vec<String> = cofres.get_key_value(HLP).map(|x| x.0.clone()).into_iter().collect();

    for (k, &t) in tempos.iter().enumerate() {
        let semanal = k % 7 == 0;
        if semanal {
            da_semana = cofres
                .iter()
                .filter(|(_, m)| !m.acabou(t))
                .filter_map(|(a, m)| Some((a, medidas(&m.s, &m.av, m.criado, t, None)?)))
                .collect();
            let passa = |a: &String, x: &Medidas| {
                let m = &cofres[a];
                let c =
                    Condicao { endereco: a, filho_hlp: m.filho_hlp, fechado: m.fechado, aceita: m.aceita, lf: m.lf };
                motivo_regra(&c, x).is_none()
            };
            let mut ok: Vec<(&String, &Medidas)> =
                da_semana.iter().filter(|(a, x)| passa(a, x)).map(|(a, x)| (*a, x)).collect();
            ok.sort_by(|a, b| decrescente(a.1.nota, b.1.nota));
            let nomes = |l: &[(&String, &Medidas)]| l.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
            let nota = |a: &str| ok.iter().find(|x| x.0 == a).map(|x| x.1.nota);
            let por_na_lista = |l: &mut Lista, passam: &[String], n: usize, nota: &dyn Fn(&str) -> Option<f64>| {
                atualizar_lista(l, passam, t, n, nota, &|_| None, &ninguem);
            };
            por_na_lista(&mut seguidos, &nomes(&ok), SEGUIR, &nota);
            let maiores: Vec<_> = ok.iter().copied().filter(|x| x.1.tvl >= TVL_GRANDE).collect();
            por_na_lista(&mut grandes, &nomes(&maiores), N_LISTA, &nota);
            let mut cons: Vec<(String, f64)> = ok
                .iter()
                .filter_map(|(a, _)| Some(((*a).clone(), constancia(&cofres[*a].s, t).filter(|c| c.ok())?.razao)))
                .collect();
            cons.sort_by(|a, b| decrescente(a.1, b.1));
            let razao = |a: &str| cons.iter().find(|x| x.0 == a).map(|x| x.1);
            por_na_lista(&mut constantes, &cons.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), N_LISTA, &razao);
            alvo = primeiro_maior(&ok, |x| x.1.lucro_semana).map(|x| x.0.clone()).or(alvo);
            let top5 = ordem_de(&seguidos).into_iter().take(5);
            escolhas.push(Escolha {
                semana: dia_de(t),
                top5: top5.map(|a| Nomeado { nome: cofres[&a].nome.clone(), endereco: a }).collect(),
                passaram: ok.len(),
                com_dados: da_semana.len(),
            });
        }
        let info = |a: &str| {
            let m = &cofres[a];
            let x = da_semana.get(&a.to_string());
            Info {
                endereco: a.into(),
                nome: m.nome.clone(),
                com: m.com,
                aceita: m.aceita,
                fechado: m.acabou(t),
                tvl: x.map(|x| x.tvl),
                lucro_mes: x.map(|x| x.lucro_mes),
                lf: m.lf.filter(|_| !passado),
                tvl_queda7: tvl_queda7(&m.av, t),
            }
        };
        let mundo = Mundo { t, info: &info, cota: &|a| interp(&cofres.get(a)?.s, t) };
        let ordem = ordem_de(&seguidos);
        let cinco = &ordem[..ordem.len().min(5)];
        let forcar: HashSet<String> =
            contas.iter().flat_map(|(_, c)| c.h.keys()).filter(|a| cofres[*a].acabou(t)).cloned().collect();
        let (dos_grandes, da_constancia) = (ordem_de(&grandes), ordem_de(&constantes));
        let o = Ordem { motivos: &sem_motivos, limite: &|_| None, forcar: &forcar, reequilibrar: semanal };
        for (v, cart) in &mut contas {
            if matches!(v.id, "top5s" | "sinais") {
                cart.conferir_sinais(v.id, &mundo, v.id == "sinais", !passado, None);
            }
            let todo_dia = matches!(v.id, "top5s" | "sinais" | "fixos");
            let saindo = |c: &Carteira| c.h.iter().any(|(a, p)| p.sair.is_some() || forcar.contains(a));
            if semanal || todo_dia || cart.caixa > 1.0 || saindo(cart) {
                if let Some(parte) = v.no_hlp {
                    cart.ajustar_pesos(v.id, &pesos_mistura(parte, cinco, !hlp.is_empty()), &mundo, &o, None);
                } else {
                    let desejo = match v.id {
                        "hlp" => &hlp[..],
                        "semana" => alvo.as_slice(),
                        "constancia" => &da_constancia,
                        "grandes" => &dos_grandes,
                        "fixos" => &fixos,
                        _ => &ordem,
                    };
                    cart.ajustar(v.id, desejo, if v.n == 0 { fixos.len() } else { v.n }, &mundo, &o, None);
                }
            }
            cart.marcar(&mundo);
        }
    }
    let contas = contas.into_iter().filter(|(_, c)| c.curva.ops > 0);
    (contas.map(|(v, c)| (v.id.to_string(), no_passado(c.resumo(fim), ini, fim))).collect(), escolhas)
}
