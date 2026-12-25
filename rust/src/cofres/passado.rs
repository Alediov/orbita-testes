//! O teste fora da amostra (docs/regras/cofres_passado.md): a regra aplicada toda segunda das últimas 12 semanas só com
//! o que se sabia naquele dia, sobre a lista inteira da corretora. Anda aos poucos, nas sobras de tempo, e é refeito a
//! cada 7 dias. No fim, a cota de cada cofre semeia o banco da Evolução.

use super::dados::{Detalhe, Linha, Pontos, existe, interp, serie_cota, valor_em};
use super::estado::{DadosDoCofre, Estado, Fase, ForaDaAmostra, MetaDaLista, ResultadoFora, RodadaFora, Tamanho};
use super::rodada::Rodada;
use super::simulacao::{CofrePassado, Universo, simular_regras};
use super::{HLP, IDADE_MIN_DIAS, TVL_MIN, evolucao};
use crate::conta::Resumo;
use crate::fonte::{Erro, Resposta};
use crate::num::{arred, decrescente, maior, menor, repr};
use crate::tempo::{DIA, dia_de, dia_num, ms_do_dia, segunda_feira};
use crate::texto::curto;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::HashSet;

const VERSAO: i64 = 1;
const SEMANAS: i64 = 12;
const ABERTOS: usize = 300;
const FECHADOS: usize = 100;
const UNI_TVL_MIN: f64 = 30_000.0;
const FECHADO_PNL_MIN: f64 = 3_000.0;
/// Dias com um ponto por dia antes do começo (90 da constância + folga).
pub const PRE_DIAS: i64 = 100;
const REFAZER: i64 = 7 * DIA;
/// Segundos por rodada; com menos que `RESTANTE_MIN` na rodada, fica para a próxima.
const TEMPO_MAX: f64 = 240.0;
const RESTANTE_MIN: f64 = 600.0;
const MAX_RODADAS: usize = 12;

/// A segunda-feira (meia-noite de Brasília) de 12 semanas atrás.
fn inicio_do_teste(agora: i64) -> i64 {
    ms_do_dia(segunda_feira(dia_num(agora - SEMANAS * 7 * DIA)))
}

fn novo(antes: Option<ForaDaAmostra>, linhas: &IndexMap<String, Linha>, agora: i64) -> ForaDaAmostra {
    let corte = agora - (IDADE_MIN_DIAS + 7) * DIA;
    let (mut abertos, mut fechados): (Vec<&Linha>, Vec<&Linha>) = (vec![], vec![]);
    for l in linhas.values() {
        if l.endereco == HLP || l.filho_do_hlp() || l.criado.is_some_and(|c| c > corte) {
            continue;
        }
        if l.fechado {
            if l.lucro_total.abs() >= FECHADO_PNL_MIN {
                fechados.push(l);
            }
        } else if l.tvl >= UNI_TVL_MIN {
            abertos.push(l);
        }
    }
    abertos.sort_by(|a, b| decrescente(a.tvl, b.tvl).then_with(|| a.endereco.cmp(&b.endereco)));
    fechados.sort_by(|a, b| {
        decrescente(a.lucro_total.abs(), b.lucro_total.abs()).then_with(|| a.endereco.cmp(&b.endereco))
    });
    let candidatos = Tamanho { abertos: abertos.len(), fechados: fechados.len() };
    let escolhidos: Vec<&Linha> =
        abertos.into_iter().take(ABERTOS).chain(fechados.into_iter().take(FECHADOS)).collect();
    let (resultado, rodadas) = antes.map_or((None, vec![]), |a| (a.resultado, a.rodadas));
    ForaDaAmostra {
        v: VERSAO,
        fase: Fase::Detalhar,
        criado: agora,
        ini: inicio_do_teste(agora),
        fim: agora,
        fila: [HLP.to_string()].into_iter().chain(escolhidos.iter().map(|l| l.endereco.clone())).collect(),
        meta: escolhidos
            .iter()
            .map(|l| (l.endereco.clone(), MetaDaLista { n: l.nome.clone(), c: l.criado, f: l.fechado }))
            .collect(),
        i: 0,
        dados: IndexMap::new(),
        recusas: IndexMap::new(),
        lista: linhas.len(),
        candidatos,
        resultado,
        rodadas,
    }
}

/// A cota e o patrimônio resumidos: um ponto por semana antes de `ini − 100 dias` e um por dia depois.
fn compactar(s: &Pontos, av: &Pontos, ini: i64, fim: i64) -> (Pontos, Pontos) {
    let corte = ini - PRE_DIAS * DIA;
    let mut cota: Pontos = vec![];
    for &(t, v) in s.iter().take_while(|p| p.0 < corte) {
        if cota.last().is_none_or(|p| t - p.0 >= 7 * DIA) {
            cota.push((t, arred(v, 6)));
        }
    }
    let velhos = cota.len();
    let ((t0, _), (t1, v1)) = (s[0], s[s.len() - 1]);
    let dias = (corte.max(t0)..=fim.min(t1)).step_by(DIA as usize);
    cota.extend(dias.filter_map(|t| Some((t, arred(interp(s, t)?, 6)))));
    if t1 <= fim && (cota.len() == velhos || cota[cota.len() - 1].0 < t1) {
        cota.push((t1, arred(v1, 6)));
    }
    let mut patrimonio = vec![];
    if let (Some(a), Some(z)) = (av.first(), av.last()) {
        let dias = ((ini - 45 * DIA).max(a.0)..=fim.min(z.0)).step_by(DIA as usize);
        patrimonio.extend(dias.filter_map(|t| Some((t, arred(valor_em(av, t)?, 0)))));
        if z.0 <= fim {
            patrimonio.push((z.0, arred(z.1, 0)));
        }
    }
    (cota, patrimonio)
}

impl ForaDaAmostra {
    /// Guarda os dados de um cofre do universo, ou diz por que ele fica de fora.
    fn guardar(&mut self, a: &str, d: &Value) -> Option<&'static str> {
        if !existe(d) {
            return Some("sem dados na corretora");
        }
        let m = self.meta.get(a).cloned().unwrap_or_default();
        let linha = Linha { nome: m.n, criado: m.c, fechado: m.f, ..Default::default() };
        let inf = Detalhe::ler(d, Some(&linha));
        let (s, av) = serie_cota(d);
        if s.len() < 2 || av.is_empty() {
            return Some("sem histórico");
        }
        let ultimo = s[s.len() - 1].0;
        if ultimo < self.ini {
            return Some("acabou antes do teste");
        }
        let no_periodo = |p: &&(i64, f64)| self.ini - 30 * DIA <= p.0 && p.0 <= self.fim;
        let maior_tvl = av.iter().filter(no_periodo).map(|p| p.1).reduce(maior);
        if a != HLP && maior_tvl.is_none_or(|v| v < TVL_MIN) {
            return Some("nunca teve US$ 100 mil no período");
        }
        let (s, av) = compactar(&s, &av, self.ini, self.fim);
        let (lf, f) = if inf.fechado { (None, Some(ultimo)) } else { (Some(inf.lf), None) };
        self.dados.insert(a.into(), DadosDoCofre { n: inf.nome, com: inf.com, lf, c: inf.criado, f, s, av });
        None
    }

    fn universo(&self) -> Universo {
        let cofre = |x: &DadosDoCofre| CofrePassado {
            nome: x.n.clone(),
            com: x.com,
            lf: x.lf,
            filho_hlp: false,
            criado: x.c,
            fechado: false,
            aceita: true,
            fim_dados: x.f,
            s: x.s.clone(),
            av: x.av.clone(),
        };
        self.dados.iter().map(|(a, x)| (a.clone(), cofre(x))).collect()
    }

    /// Simula, guarda o resultado e semeia o banco da Evolução antes de jogar os detalhes fora.
    fn fechar(&mut self, est: &mut Estado, agora: i64) -> Vec<String> {
        let (contas, escolhas) = if self.dados.is_empty() {
            (IndexMap::new(), vec![])
        } else {
            simular_regras(&self.universo(), self.ini, self.fim, &[], true)
        };
        let contas: IndexMap<String, Resumo> = contas.into_iter().map(|(v, c)| (v, c.sem_acerto())).collect();
        let usados: HashSet<&String> = escolhas.iter().flat_map(|e| &e.top5).map(|x| &x.endereco).collect();
        let mut recusas: Vec<(&String, &i64)> = self.recusas.iter().collect();
        recusas.sort_by_key(|x| -x.1);
        let recusas: IndexMap<_, _> = recusas.into_iter().collect();
        let funil = json!({"lista": self.lista, "candidatos": self.candidatos, "universo": self.fila.len(),
                           "detalhados": self.i, "comDados": self.dados.len(), "recusas": recusas,
                           "fechados": self.dados.values().filter(|x| x.f.is_some()).count(), "usados": usados.len()});
        let previsto = previsto(est, self.ini, self.fim);
        let retorno = contas.get("top5").map(|c| c.retorno);
        let dizia = previsto.get("top5").copied();
        self.rodadas.push(RodadaFora {
            de: self.ini,
            ate: self.fim,
            retorno,
            previsto: dizia,
            com_dados: self.dados.len(),
        });
        self.rodadas.drain(..self.rodadas.len().saturating_sub(MAX_RODADAS));
        let n = evolucao::semear(est, &self.dados, self.ini, self.fim);
        let log = vec![
            format!("  evolução (cofres): banco semeado com {n} cofres"),
            format!(
                "  fora da amostra: pronto: {} cofres com dados; 5 melhores {} (no período da escolha: {})",
                self.dados.len(),
                retorno.map_or("—".into(), |r| format!("{:.1}%", r * 100.0)),
                dizia.map_or("None".into(), repr)
            ),
        ];
        let semanas = escolhas.len();
        self.resultado = Some(ResultadoFora {
            de: self.ini,
            ate: self.fim,
            feito_em: agora,
            semanas,
            aproximado: true,
            funil,
            contas,
            escolhas,
            previsto,
        });
        self.fase = Fase::Pronto;
        self.fila.clear();
        self.meta.clear();
        self.dados.clear();
        log
    }
}

/// O que o teste no período da escolha (otimista) dizia para o mesmo período.
fn previsto(est: &Estado, ini: i64, fim: i64) -> IndexMap<String, f64> {
    let (de, ate) = (dia_de(ini), dia_de(fim));
    let contas = est.hist.iter().flat_map(|h| &h.versoes);
    let da_conta = |c: &Resumo| {
        let ate_o_dia = |d: &String| c.serie.iter().rfind(|p| p.0 <= *d).map(|p| p.1);
        let (a, b) = (ate_o_dia(&de)?, ate_o_dia(&ate)?);
        (a > 0.0).then(|| arred(b / a - 1.0, 6))
    };
    contas.filter_map(|(v, c)| Some((v.clone(), da_conta(c)?))).collect()
}

impl Rodada<'_> {
    pub(super) fn avancar_passado(&mut self) -> Resposta<()> {
        let pronto = self.est.passado.as_ref().is_some_and(|p| p.fase == Fase::Pronto);
        let mut refazer =
            self.est.passado.as_ref().is_none_or(|p| p.v != VERSAO || (pronto && self.agora - p.criado >= REFAZER));
        // a Evolução nasce do banco que este teste semeia: sem banco, ele é refeito uma vez
        let sem_banco = self.est.banco_ev.as_ref().is_none_or(|b| b.cofres.is_empty());
        if pronto && sem_banco && self.est.banco_ev_pedido != Some(true) {
            refazer = true;
            self.est.banco_ev_pedido = Some(true);
        }
        if self.relogio.restante() < RESTANTE_MIN {
            if refazer || !pronto {
                self.nota("  fora da amostra: pouco tempo, fica para a próxima");
            }
            return Ok(());
        }
        if refazer {
            let agora = self.agora;
            let antes = self.est.passado.clone();
            let p = novo(antes, self.linhas()?, agora);
            let Tamanho { abertos, fechados } = p.candidatos;
            self.nota(format!(
                "  fora da amostra: novo teste desde {}; universo {} cofres ({abertos} abertos e {fechados} fechados candidatos)",
                dia_de(p.ini),
                p.fila.len()
            ));
            self.est.passado = Some(p);
        }
        if let Some(mut p) = self.est.passado.take() {
            if p.fase != Fase::Pronto {
                self.andar_passado(&mut p);
            }
            self.est.passado = Some(p);
        }
        Ok(())
    }

    fn andar_passado(&mut self, p: &mut ForaDaAmostra) {
        let prazo = self.relogio.agora() + menor(TEMPO_MAX, self.relogio.restante() - RESTANTE_MIN);
        let antes = p.i;
        while p.fase == Fase::Detalhar && p.i < p.fila.len() && self.relogio.agora() < prazo {
            let a = p.fila[p.i].clone();
            let recusa = match self.fonte.cofre(&a) {
                Ok(d) => p.guardar(&a, &d),
                Err(Erro(e)) => {
                    self.erros.push(format!("fora da amostra {}: {e}", curto(&a)));
                    Some("sem dados na corretora")
                }
            };
            p.i += 1;
            if let Some(m) = recusa {
                *p.recusas.entry(m.into()).or_default() += 1;
            }
        }
        if p.i >= p.fila.len() {
            p.fase = Fase::Simular;
        }
        if p.fase == Fase::Simular {
            let log = p.fechar(&mut self.est, self.agora);
            self.log.extend(log);
        } else if p.i > antes {
            self.nota(format!(
                "  fora da amostra: {} de {} cofres detalhados ({} com dados)",
                p.i,
                p.fila.len(),
                p.dados.len()
            ));
        }
    }

    /// O `passado` do cofres.json.
    pub(super) fn passado_json(&self, metricas: &dyn Fn(Resumo) -> Resumo) -> Value {
        let Some(p) = &self.est.passado else { return Value::Null };
        let pronto = p.fase == Fase::Pronto;
        let andamento = (!pronto).then(|| {
            json!({"fase": p.fase, "de": p.ini, "universo": p.fila.len(), "detalhados": p.i, "comDados": p.dados.len(), "criado": p.criado})
        });
        let resultado = p.resultado.clone().map(|mut r| {
            r.contas = r.contas.into_iter().map(|(v, c)| (v, metricas(c))).collect();
            r
        });
        json!({"aproximado": true, "semanas": SEMANAS, "andamento": andamento, "resultado": resultado, "rodadas": p.rodadas,
               "proximo": pronto.then_some(p.criado + REFAZER)})
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn compactar_guarda_um_ponto_por_dia_e_o_ultimo() {
        let s: Pontos = (0..200).map(|k| (k * DIA + 5, 1.0 + k as f64)).collect();
        let (cota, av) = compactar(&s, &s, 150 * DIA, 199 * DIA + 5);
        let corte = 50 * DIA;
        assert_eq!(cota.iter().filter(|p| p.0 < corte).count(), 8); // um por semana
        assert_eq!(cota[8].0, corte);
        assert_eq!(cota[cota.len() - 1], (199 * DIA + 5, 200.0));
        assert_eq!((av[0].0, av[av.len() - 1].0), (105 * DIA, 199 * DIA + 5));
    }
}
