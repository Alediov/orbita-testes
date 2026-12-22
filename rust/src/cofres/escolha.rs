//! A escolha da semana: detalha os melhores do pré-filtro, aplica a regra e atualiza os seguidos, as listas próprias, o
//! melhor da semana e os candidatos.

use super::dados::{Detalhe, Linha, Pontos, encadear, existe, janela, serie_cota};
use super::estado::{Candidato, HistoricoVersoes, NaLista};
use super::regra::{
    Condicao, Constancia, FICA, Medidas, atualizar_lista, codigo_motivo, constancia, medidas, motivo_lista,
    motivo_regra, texto_motivo,
};
use super::rodada::Rodada;
use super::simulacao::{CofrePassado, Universo, historico_versoes};
use super::{HIST_A_CADA, HLP, LISTAS, N_LISTA, SEGUIR, TVL_GRANDE};
use crate::fonte::Resposta;
use crate::num::{arred, decrescente, maior, menor};
use crate::tempo::DIA;
use crate::texto::{curto, lista_nomes, pct_br};
use indexmap::IndexMap;
use serde_json::json;
use std::collections::{BTreeSet, HashSet};

/// Quantos cofres detalhar: os melhores do mês e, a mais, os maiores.
const DETALHAR: usize = 40;
const DETALHAR_GRANDES: usize = 15;
const MAX_CANDIDATOS: usize = 40;
/// Com menos segundos que isso, a escolha usa só o que já tem; e o teste no passado fica para depois.
const TEMPO_MIN_ESCOLHA: f64 = 150.0;
const TEMPO_MIN_HIST: f64 = 90.0;
/// O teste no passado é refeito já quando falta alguma destas.
const NOVAS: [&str; 5] = ["sinais", "constancia", "grandes", "mix50", "mix25"];

/// Um cofre detalhado na escolha.
struct Meta {
    det: Detalhe,
    medidas: Option<Medidas>,
    lucro_semana: f64,
    s: Pontos,
    av: Pontos,
    /// por que não passa na regra (None = passa)
    recusa: Option<String>,
    constancia: Option<Constancia>,
}

impl Meta {
    fn ler(a: &str, d: &serde_json::Value, linha: Option<&Linha>, agora: i64) -> Meta {
        let det = Detalhe::ler(d, linha);
        let (s, av) = serie_cota(d);
        let m = medidas(&s, &av, det.criado, agora, Some(det.tvl));
        let c = Condicao {
            endereco: a,
            filho_hlp: det.filho_hlp,
            fechado: det.fechado,
            aceita: det.aceita,
            lf: Some(det.lf),
        };
        let recusa = m.as_ref().map_or_else(|| Some("sem histórico".into()), |m| motivo_regra(&c, m));
        // a semana pelos pontos finos, se houver
        let semana = janela(d, "week");
        let fina = semana.first().map(|p| encadear(&semana, p.t, 1.0).0.last().map_or(0.0, |x| x.1 - 1.0));
        let lucro_semana = fina.or(m.map(|m| m.lucro_semana)).unwrap_or(0.0);
        let constancia = if recusa.is_none() { constancia(&s, agora) } else { None };
        Meta { det, medidas: m, lucro_semana, s, av, recusa, constancia }
    }

    fn nota(&self) -> f64 {
        self.medidas.map_or(0.0, |m| m.nota)
    }

    fn texto(&self) -> String {
        self.medidas.map_or(String::new(), |m| texto_motivo(&m, self.det.com))
    }

    fn candidato(&self, a: &str) -> Candidato {
        let m = self.medidas;
        let r6 = |x: Option<f64>| x.map(|x| arred(x, 6));
        Candidato {
            endereco: a.into(),
            nome: self.det.nome.clone(),
            tvl: arred(self.det.tvl, 2),
            apr: Some(self.det.apr),
            idade_dias: m.map(|m| m.idade_dias as i64),
            lucro_mes: r6(m.map(|m| m.lucro_mes)),
            lucro_total: r6(m.map(|m| m.lucro_total)),
            pior_queda: r6(m.map(|m| m.pior_queda)),
            comissao: Some(self.det.com),
            passou: self.recusa.is_none(),
            motivo: self.recusa.clone().unwrap_or_else(|| self.texto()),
        }
    }
}

type Metas = IndexMap<String, Meta>;
type NotaDe<'a> = &'a dyn Fn(&str) -> Option<f64>;

/// O lucro do mês sobre o patrimônio de antes dele, pela lista.
fn rendimento_do_mes(l: &Linha) -> f64 {
    l.lucro_mes / maior(1.0, l.tvl - l.lucro_mes)
}

fn frase_dos_que_entraram(nomes: &[String]) -> String {
    format!("{} {}", if nomes.len() == 1 { "entrou" } else { "entraram" }, lista_nomes(nomes))
}

impl Rodada<'_> {
    /// `semana_nova` falso: só as listas próprias, que nascem fora da segunda uma vez.
    pub(super) fn escolher(&mut self, semana_nova: bool) -> Resposta<()> {
        let agora = self.agora;
        let linhas = self.linhas()?.clone();
        let (mut pre, mut recusas): (Vec<&Linha>, IndexMap<String, usize>) = (vec![], IndexMap::new());
        for l in linhas.values() {
            match motivo_lista(l, agora) {
                Some(m) => *recusas.entry(m).or_default() += 1,
                None => pre.push(l),
            }
        }
        pre.sort_by(|a, b| decrescente(menor(0.3, rendimento_do_mes(a)), menor(0.3, rendimento_do_mes(b))));
        let analisar = self.a_detalhar(&pre);
        self.detalhar(&analisar);
        let quais: BTreeSet<&String> = analisar.iter().chain(self.est.seguidos.keys()).chain(&self.fixos).collect();
        let hlp = HLP.to_string();
        let quais: BTreeSet<&String> = quais.into_iter().chain([&hlp]).collect();
        let metas: Metas = quais
            .into_iter()
            .filter_map(|a| Some((a.clone(), Meta::ler(a, self.dets.get(a)?, linhas.get(a), agora))))
            .collect();
        let mut passam: Vec<String> =
            metas.iter().filter(|(_, m)| m.recusa.is_none()).map(|(a, _)| a.clone()).collect();
        passam.sort_by(|a, b| decrescente(metas[a].nota(), metas[b].nota()));

        self.listas_proprias(&metas, &passam);
        if !semana_nova {
            let n = |id: &str| self.est.listas.get(id).map_or(0, IndexMap::len);
            let texto = format!("  listas novas: grandes {}, constância {}", n("grandes"), n("constancia"));
            self.nota(texto);
            self.historico_da_semana(metas);
            return Ok(());
        }
        let (sairam, entraram) = self.trocar_seguidos(&metas, &passam, &linhas);
        self.melhor_da_semana(&metas, &passam);
        self.est.selecao_em = Some(agora);
        self.est.candidatos = candidatos(&metas, &passam, &linhas, agora);
        self.est.funil = Some(json!({"lista": linhas.len(), "preFiltro": pre.len(), "detalhados": metas.len(),
                                     "passaram": passam.len(), "recusas": recusas}));
        self.nota(format!(
            "  escolha: {} cofres na lista, {} no pré-filtro, {} detalhados, {} passaram; saíram {sairam}, entraram {entraram}",
            linhas.len(),
            pre.len(),
            metas.len(),
            passam.len()
        ));
        self.historico_da_semana(metas);
        Ok(())
    }

    /// Os melhores do mês, os maiores e os que já estão em alguma lista.
    fn a_detalhar(&self, pre: &[&Linha]) -> Vec<String> {
        let mut out: Vec<String> = pre.iter().take(DETALHAR).map(|l| l.endereco.clone()).collect();
        let mut maiores: Vec<&&Linha> = pre.iter().filter(|l| l.tvl >= TVL_GRANDE).collect();
        maiores.sort_by(|a, b| decrescente(a.tvl, b.tvl));
        let das_listas = self.est.listas.values().flat_map(|l| l.keys());
        let mais = maiores
            .into_iter()
            .take(DETALHAR_GRANDES)
            .map(|l| &l.endereco)
            .chain(self.est.seguidos.keys())
            .chain(das_listas);
        for a in mais {
            if !out.contains(a) {
                out.push(a.clone());
            }
        }
        out
    }

    /// O `vaultDetails` do que falta, enquanto houver tempo (a rodada é dividida com as outras formas).
    fn detalhar(&mut self, quais: &[String]) {
        for a in quais {
            if self.dets.contains_key(a) {
                continue;
            }
            if self.relogio.restante() < TEMPO_MIN_ESCOLHA {
                self.nota("  pouco tempo: a escolha usa só os cofres já detalhados");
                break;
            }
            match self.fonte.cofre(a) {
                Ok(d) if existe(&d) => {
                    self.dets.insert(a.clone(), d);
                }
                Ok(_) => {}
                Err(e) => self.erros.push(format!("vaultDetails {}: {e}", curto(a))),
            }
        }
    }

    /// Por que um cofre tem que sair de qualquer lista.
    fn motivo_fora(&self, a: &str, metas: &Metas) -> Option<String> {
        let (c, m) = (self.est.cofres.get(a), metas.get(a).map(|m| &m.det));
        Some(if c.is_some_and(|c| c.fechado) || m.is_some_and(|m| m.fechado) {
            "o cofre fechou".into()
        } else if c.is_some_and(|c| c.sumiu.is_some()) {
            "o cofre sumiu da corretora".into()
        } else if m.is_some_and(|m| !m.aceita) || c.is_some_and(|c| !c.aceita) {
            "parou de aceitar depósitos".into()
        } else {
            return None;
        })
    }

    /// Só cofres grandes (pela nota) e Constância (pelo retorno ÷ oscilação de 90 dias).
    fn listas_proprias(&mut self, metas: &Metas, passam: &[String]) {
        let grandes = passam.iter().filter(|a| metas[*a].det.tvl >= TVL_GRANDE).cloned().collect();
        let razao = |a: &str| metas.get(a)?.constancia.filter(Constancia::ok).map(|c| c.razao);
        let mut constantes: Vec<String> = passam.iter().filter(|a| razao(a).is_some()).cloned().collect();
        constantes.sort_by(|a, b| decrescente(razao(a).unwrap_or(0.0), razao(b).unwrap_or(0.0)));
        let nota = |a: &str| metas.get(a).filter(|m| m.recusa.is_none()).map(Meta::nota);
        let quais: [(Vec<String>, NotaDe); 2] = [(grandes, &nota), (constantes, &razao)];
        for ((id, nome), (ok, nota)) in LISTAS.into_iter().zip(quais) {
            let mut l = self.est.listas.get(id).cloned().unwrap_or_default();
            let sem_dados: HashSet<String> = l.keys().filter(|a| !metas.contains_key(*a)).cloned().collect();
            let fora = |a: &str| self.motivo_fora(a, metas);
            let (sairam, entraram) = atualizar_lista(&mut l, &ok, self.agora, N_LISTA, nota, &fora, &sem_dados);
            for (a, motivo) in sairam {
                let nome_dele = match metas.get(&a) {
                    Some(m) if !self.est.cofres.contains_key(&a) => m.det.nome.clone(),
                    _ => self.nome_de(&a),
                };
                let texto = format!("O cofre {nome_dele} saiu da lista ({nome}): {motivo}.");
                self.ev.com_motivo(self.agora, "saiu", texto, Some(id), Some(codigo_motivo(&motivo)));
                self.motivos.entry(a).or_insert(motivo);
            }
            for a in &entraram {
                let m = &metas[a];
                let motivo =
                    if id == "grandes" { m.texto() } else { m.constancia.map_or(String::new(), |c| c.texto()) };
                l[a].motivo = Some(motivo.clone());
                if !self.est.cofres.contains_key(a) {
                    self.acompanhar(a, motivo);
                }
            }
            self.est.listas.insert(id.into(), l);
            if !entraram.is_empty() {
                let nomes: Vec<String> = entraram.iter().map(|a| metas[a].det.nome.clone()).collect();
                let texto = format!("Escolha ({nome}): {}.", frase_dos_que_entraram(&nomes));
                self.ev.add(self.agora, "entrou", texto, Some(id));
            }
        }
    }

    /// Os seguidos: os de menos de 4 semanas ficam (menos os fechados, sem depósito ou sumidos); os outros, se passam.
    fn trocar_seguidos(
        &mut self,
        metas: &Metas,
        passam: &[String],
        linhas: &IndexMap<String, Linha>,
    ) -> (usize, usize) {
        let mut sairam: HashSet<String> = HashSet::new();
        for a in self.est.seguidos.keys().cloned().collect::<Vec<_>>() {
            let m = metas.get(&a);
            let recusa = m.and_then(|m| m.recusa.as_ref());
            let venceu = self.agora - self.est.seguidos[&a].desde >= FICA;
            let motivo = self
                .motivo_fora(&a, metas)
                .or_else(|| recusa.filter(|_| venceu).map(|r| format!("não passa mais na regra ({r})")));
            if let Some(motivo) = motivo {
                self.motivos.insert(a.clone(), motivo.clone());
                self.sair_dos_seguidos(&a, &motivo);
                sairam.insert(a);
            } else if let Some(m) = m.filter(|m| m.recusa.is_none()) {
                self.est.seguidos[&a].nota = Some(m.nota());
            }
        }
        let mut entraram = vec![];
        for a in passam {
            if self.est.seguidos.len() >= SEGUIR {
                break;
            }
            if self.est.seguidos.contains_key(a) || sairam.contains(a) {
                continue;
            }
            let m = &metas[a];
            let motivo = Some(m.texto());
            self.est
                .seguidos
                .insert(a.clone(), NaLista { desde: self.agora, nota: Some(m.nota()), motivo: motivo.clone() });
            match self.est.cofres.get_mut(a) {
                Some(c) => c.motivo = motivo,
                None => self.acompanhar(a, m.texto()),
            }
            self.est.saidos.retain(|x| x.endereco != *a);
            entraram.push(m.det.nome.clone());
        }
        for a in self.est.seguidos.keys() {
            let (Some(m), Some(c)) = (metas.get(a), self.est.cofres.get_mut(a)) else { continue };
            c.lucro_mes = m.medidas.map(|m| m.lucro_mes);
            c.lucro_total = m.medidas.map(|m| m.lucro_total);
            c.pior_queda = m.medidas.map(|m| m.pior_queda);
            c.criado = linhas.get(a).and_then(|l| l.criado).or(c.criado);
        }
        if !entraram.is_empty() {
            let texto =
                format!("Escolha da semana: {} na lista dos {SEGUIR} seguidos.", frase_dos_que_entraram(&entraram));
            self.ev.add(self.agora, "entrou", texto, None);
        }
        (sairam.len(), entraram.len())
    }

    /// O cofre que mais rendeu na semana passada, entre os que passam na regra.
    fn melhor_da_semana(&mut self, metas: &Metas, passam: &[String]) {
        let Some(alvo) = crate::num::primeiro_maior(passam, |a| metas[*a].lucro_semana) else { return };
        let m = &metas[alvo];
        if !self.est.cofres.contains_key(alvo) {
            self.acompanhar(alvo, m.texto());
        }
        if let Some(c) = self.est.cofres.get_mut(alvo) {
            c.lucro_mes = m.medidas.map(|m| m.lucro_mes);
        }
        let antes = self.est.semana_alvo.replace(alvo.clone());
        if antes.as_ref() != Some(alvo) {
            let sinal = if m.lucro_semana >= 0.0 { "+" } else { "" };
            let texto = format!(
                "O melhor da semana passada é {} ({sinal}{} em 7 dias).",
                m.det.nome,
                pct_br(m.lucro_semana, 1)
            );
            self.ev.add(self.agora, "aviso", texto, Some("semana"));
        }
    }

    /// O teste no período da escolha (otimista), a cada 7 dias ou quando faltam as versões novas.
    fn historico_da_semana(&mut self, metas: Metas) {
        let feito =
            |h: &HistoricoVersoes| self.agora - h.em < HIST_A_CADA && NOVAS.iter().all(|v| h.versoes.contains_key(*v));
        if self.est.hist.as_ref().is_some_and(feito) {
            return;
        }
        if self.relogio.restante() < TEMPO_MIN_HIST {
            self.nota("  pouco tempo: teste no passado fica para a próxima");
            return;
        }
        let cofres: Universo = metas.into_iter().map(|(a, m)| (a, m.into())).collect();
        let versoes = historico_versoes(&cofres, self.agora, &self.fixos);
        self.est.hist = Some(HistoricoVersoes { em: self.agora, versoes });
    }
}

impl From<Meta> for CofrePassado {
    fn from(m: Meta) -> Self {
        CofrePassado {
            nome: m.det.nome,
            com: m.det.com,
            lf: Some(m.det.lf),
            filho_hlp: m.det.filho_hlp,
            criado: m.det.criado,
            fechado: m.det.fechado,
            aceita: m.det.aceita,
            fim_dados: None,
            s: m.s,
            av: m.av,
        }
    }
}

/// Os detalhados (os que passam primeiro) e, se sobrar espaço, os maiores abertos.
fn candidatos(metas: &Metas, passam: &[String], linhas: &IndexMap<String, Linha>, agora: i64) -> Vec<Candidato> {
    let mut recusados: Vec<&String> = metas.iter().filter(|(_, m)| m.recusa.is_some()).map(|(a, _)| a).collect();
    recusados.sort_by(|a, b| decrescente(metas[*a].det.tvl, metas[*b].det.tvl));
    let mut out: Vec<Candidato> = passam.iter().chain(recusados).map(|a| metas[a].candidato(a)).collect();
    let mut abertos: Vec<&Linha> = linhas.values().filter(|l| !l.fechado && !metas.contains_key(&l.endereco)).collect();
    abertos.sort_by(|a, b| decrescente(a.tvl, b.tvl));
    out.extend(abertos.into_iter().take(MAX_CANDIDATOS).map(|l| Candidato {
        endereco: l.endereco.clone(),
        nome: l.nome.clone(),
        tvl: arred(l.tvl, 2),
        apr: Some(l.apr),
        idade_dias: l.criado.map(|c| (agora - c) / DIA),
        lucro_mes: Some(arred(rendimento_do_mes(l), 6)),
        lucro_total: None,
        pior_queda: None,
        comissao: None,
        passou: false,
        motivo: motivo_lista(l, agora).unwrap_or_else(|| "não ficou entre os detalhados nesta semana".into()),
    }));
    out.truncate(MAX_CANDIDATOS);
    out
}
