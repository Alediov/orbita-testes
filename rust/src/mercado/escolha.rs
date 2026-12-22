//! A escolha semanal das carteiras a seguir (o `escolher` do tools/mercado/mercado.py).

use super::dados::{Portfolio, Precos, dias_antes};
use super::estado::{Carteira, Encerrada, Estado, Funil, Historico, PorJeito, cortar, retorno_padrao};
use super::filtros::{Linha, motivos, nota_escolha};
use super::jeitos::{PADRAO, nova_conta, todos};
use super::medidas::Medidas;
use super::risco::{MoedaBoa, Risco, moedas_boas, so_os_nomes};
use super::rodada::Ctx;
use super::vivo::{HIST_VERSAO, teste_historico};
use super::{ALVO, ANALISAR, FILLS_ESCOLHA, JANELA_HIST, MINIMO, perfil};
use crate::fonte::Resposta;
use crate::num::decrescente;
use crate::tempo::DIA;
use crate::texto::curto;
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::HashMap;

/// As seguidas há menos que isso não são reavaliadas.
const FICA: i64 = 4 * 7 * DIA;
const QUARENTENA: i64 = 7 * DIA;
const MAX_ENCERRADAS: usize = 50;
const QUASE_NUNCA_PERDE: &str = "quase nunca perde";

/// O que a análise de uma carteira aprovada achou.
struct Analise {
    linha: Linha,
    medidas: Medidas,
    papel: Option<String>,
    eq: Vec<(i64, f64)>,
    historico: Option<PorJeito<Historico>>,
    risco: Risco,
    boas: Vec<MoedaBoa>,
    perfil: Value,
}

impl Analise {
    fn retorno(&self) -> Option<f64> {
        retorno_padrao(self.historico.as_ref())
    }

    fn nota(&self) -> f64 {
        nota_escolha(self.retorno(), self.medidas.passivo_pct, self.risco.alertas.len())
    }

    /// Entra no teste: as contas começam em `inicio`.
    fn entrar(self, inicio: i64, agora: i64) -> Carteira {
        let (retorno, nota, boas) = (self.retorno(), self.nota(), so_os_nomes(&self.boas));
        Carteira {
            endereco: self.linha.endereco.clone(),
            desde: inicio,
            cursor: inicio,
            motivos: motivos(&self.linha, &self.medidas, retorno),
            ranking: Some(self.linha),
            medidas: Some(self.medidas),
            papel: self.papel,
            eq: Some(self.eq),
            historico: self.historico,
            hist_versao: Some(HIST_VERSAO),
            risco: Some(self.risco),
            nota: Some(nota),
            perfil: Some(self.perfil),
            perfil_em: Some(agora),
            moedas_boas: Some(self.boas),
            contas: todos().into_iter().map(|k| (k.clone(), nova_conta(&k, inicio, &boas))).collect(),
            resumo: None,
        }
    }
}

/// Os números e os preços de uma escolha.
struct Escolha<'a, 'b> {
    ctx: &'a mut Ctx<'b>,
    est: &'a mut Estado,
    precos: Precos,
    funil: Funil,
    /// o fim das velas e o começo das cópias novas
    inicio_vivo: i64,
    prazo: f64,
}

impl Escolha<'_, '_> {
    fn recusar(&mut self, e: &str, motivo: &str, guardado: String) {
        self.funil.recusar(motivo);
        self.est.recusadas.insert(e.into(), self.ctx.agora);
        self.est.recusa_motivo.insert(e.into(), guardado);
    }

    /// A análise fina de uma carteira; None se ela não passa. `nova`: ainda não é seguida (o "quase nunca perde" só
    /// recusa as novas; nas outras vira um alerta).
    fn analisar(&mut self, l: &Linha, nova: bool) -> Resposta<Option<Analise>> {
        let (agora, vivo, e) = (self.ctx.agora, self.inicio_vivo, l.endereco.as_str());
        let ini = dias_antes(agora, JANELA_HIST);
        let fills = self.ctx.execucoes(e, ini, agora, FILLS_ESCOLHA)?;
        let medidas = Medidas::novas(&fills, agora);
        // o papel custa caro: só de quem passou no resto
        let mut papel = None;
        let mut motivo = medidas.recusa(None);
        if motivo.is_none() {
            papel = self.ctx.fonte.papel(e)?;
            motivo = medidas.recusa(papel.as_deref());
        }
        self.funil.analisadas += 1;
        self.est.analisadas_semana.insert(e.into(), agora);
        if let Some(m) = motivo {
            self.recusar(e, m, m.into());
            return Ok(None);
        }
        let pf = Portfolio::ler(self.ctx, e)?;
        let eq = pf.patrimonio();
        let da_conta = if eq.is_empty() { vec![(agora, l.conta)] } else { eq.clone() };
        let historico = teste_historico(self.ctx, &fills, da_conta, agora, vivo, &mut self.precos, self.prazo, "15m");
        let mut risco = Risco::medir(&fills, l.conta, &pf.lucro_do_mes(), &self.precos.merc.velas, vivo);
        if let Some(r) = risco.recusa.clone().filter(|_| nova) {
            self.funil.exemplos.get_or_insert_default().insert(curto(e), r.clone());
            self.recusar(e, QUASE_NUNCA_PERDE, format!("{QUASE_NUNCA_PERDE}: {r}"));
            return Ok(None);
        }
        risco.sem_recusar();
        self.funil.aprovadas += 1;
        let copia = historico.as_ref().and_then(|h| Some(h.get(PADRAO)?.serie.as_slice()));
        let perfil = perfil::calcular(&fills, &eq, &self.precos.merc, ini, vivo, copia);
        Ok(Some(Analise {
            linha: l.clone(),
            medidas,
            papel,
            boas: moedas_boas(&fills, vivo),
            eq: pf.patrimonio_recente(),
            historico,
            risco,
            perfil,
        }))
    }

    /// As seguidas há 4 semanas ou mais passam de novo pelos filtros; as mais novas ficam. Devolve as que ficam e quantas
    /// foram reavaliadas.
    fn reavaliar(&mut self, linhas: &HashMap<&str, &Linha>) -> (IndexMap<String, Carteira>, usize) {
        let agora = self.ctx.agora;
        let (mut ficam, velhas): (IndexMap<_, _>, IndexMap<String, Carteira>) =
            std::mem::take(&mut self.est.carteiras).into_iter().partition(|(_, c)| agora - c.desde < FICA);
        let n = velhas.len();
        for (e, mut c) in velhas {
            let l = linhas.get(e.as_str());
            let mut motivo = l.map_or(Some("saiu do ranking"), |l| l.recusa());
            if let Some(l) = l.filter(|_| motivo.is_none())
                && self.ctx.da_tempo(self.prazo)
            {
                match self.analisar(l, false) {
                    Ok(Some(r)) => {
                        (c.ranking, c.medidas, c.risco) = (Some(r.linha), Some(r.medidas), Some(r.risco));
                        (c.perfil, c.perfil_em) = (Some(r.perfil), Some(agora));
                    }
                    Ok(None) => motivo = Some("não passa mais nos filtros"),
                    Err(er) => self.ctx.nota(format!("  {}: {er}", curto(&e))), // sem dados agora: fica
                }
            }
            let Some(motivo) = motivo else {
                ficam.insert(e, c);
                continue;
            };
            self.ctx.nota(format!("  sai {}: {motivo}", curto(&e)));
            let retorno = c.ao_vivo(PADRAO).map(|r| r.retorno);
            let saiu = Encerrada { endereco: e, desde: c.desde, ate: agora, motivo: motivo.into(), retorno };
            self.est.encerradas.push(saiu);
            cortar(&mut self.est.encerradas, MAX_ENCERRADAS);
        }
        (ficam, n)
    }

    /// Analisa as candidatas, da melhor nota do ranking para a pior: (as aprovadas, se olhou todas ou encheu as vagas).
    fn procurar(
        &mut self,
        candidatas: &[&Linha],
        ficam: &IndexMap<String, Carteira>,
        vagas: usize,
        maximo: usize,
    ) -> (Vec<Analise>, bool) {
        let mut aprovadas = vec![];
        for l in candidatas {
            if vagas == 0 || aprovadas.len() >= (vagas * 2).max(10) || self.funil.analisadas >= maximo {
                return (aprovadas, vagas == 0);
            }
            if self.ctx.passou(self.prazo) {
                self.ctx.nota("  tempo da rodada esgotado na escolha");
                return (aprovadas, false);
            }
            if ficam.contains_key(&l.endereco) || self.est.recusadas.contains_key(&l.endereco) {
                continue;
            }
            match self.analisar(l, true) {
                Ok(r) => aprovadas.extend(r),
                Err(er) => self.ctx.nota(format!("  {}: {er}", curto(&l.endereco))),
            }
        }
        (aprovadas, true)
    }
}

pub fn escolher(ctx: &mut Ctx, est: &mut Estado, inicio_vivo: i64, prazo: f64) -> Resposta<()> {
    let agora = ctx.agora;
    est.tentou_escolha = Some(agora);
    let linhas: Vec<Linha> = ctx.fonte.ranking()?.iter().map(Linha::ler).collect();
    let mut funil = Funil { ranking: linhas.len(), semana: Some(0), ..Default::default() };
    let mut candidatas: Vec<&Linha> = vec![];
    for l in &linhas {
        match l.recusa() {
            Some(m) => funil.recusar(m),
            None => candidatas.push(l),
        }
    }
    candidatas.sort_by(|a, b| decrescente(a.nota(), b.nota()));
    funil.pre_filtro = candidatas.len();
    let por_endereco = linhas.iter().map(|l| (l.endereco.as_str(), l)).collect();
    let precos = Precos::novos(agora, &est.max_lev);
    let mut x = Escolha { ctx, est, precos, funil, inicio_vivo, prazo };
    let (mut ficam, reavaliadas) = x.reavaliar(&por_endereco);
    let vagas = ALVO.saturating_sub(ficam.len());
    let recente = |t: &i64| agora - t < QUARENTENA;
    x.est.recusadas.retain(|_, t| recente(t));
    let recusadas = &x.est.recusadas;
    x.est.recusa_motivo.retain(|e, _| recusadas.contains_key(e));
    x.est.analisadas_semana.retain(|_, t| recente(t));
    let (mut aprovadas, esgotou) = x.procurar(&candidatas, &ficam, vagas, ANALISAR + reavaliadas);
    aprovadas.sort_by(|a, b| decrescente(a.nota(), b.nota()));
    for a in aprovadas.into_iter().take(vagas) {
        let c = a.entrar(inicio_vivo, agora);
        x.ctx.nota(format!("  entra {}: {}", curto(&c.endereco), c.motivos[..2].join("; ")));
        ficam.insert(c.endereco.clone(), c);
    }
    let Escolha { ctx, est, mut funil, .. } = x;
    let (n, semana) = (ficam.len(), est.analisadas_semana.len());
    (funil.seguidas, funil.semana, funil.em) = (n, Some(semana), agora);
    if n >= MINIMO || esgotou {
        est.ultima_escolha = Some(agora);
    }
    if n > 0 {
        est.inicio = est.inicio.or(Some(inicio_vivo));
    }
    ctx.nota(format!(
        "  escolha: {} no ranking, {} no pré-filtro, {} analisadas ({semana} em 7 dias), {} aprovadas; {n} seguidas",
        funil.ranking, funil.pre_filtro, funil.analisadas, funil.aprovadas
    ));
    est.carteiras = ficam;
    est.funil = Some(funil);
    Ok(())
}
