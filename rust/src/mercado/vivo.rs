//! O ao vivo: as execuções novas de cada carteira seguida entram nas contas que a copiam, e os perfis se atualizam aos
//! poucos.

use super::dados::{Portfolio, Precos, dias_antes, moedas_de};
use super::estado::{Carteira, Estado, Historico, PorJeito};
use super::filtros::nota_escolha;
use super::jeitos::{PADRAO, com_historico, nova_conta, todos};
use super::risco::{Risco, moedas_boas, so_os_nomes};
use super::rodada::Ctx;
use super::{FILLS_ESCOLHA, JANELA_HIST, consenso, contrario, perfil};
use crate::fonte::{EXECUCOES_MAX, Resposta};
use crate::sim::{Conta, Execucao, Mercado, Operacao, Patrimonio, operacoes, simular};
use crate::tempo::DIA;
use crate::texto::curto;
use indexmap::IndexMap;
use std::collections::{BTreeMap, BTreeSet};

const MIN: i64 = 60_000;
/// O teste no período da escolha com as versões que param ao cair 20/25/30%.
pub const HIST_VERSAO: i64 = 3;
/// Perfis refeitos por rodada; cada carteira, no máximo uma vez por dia.
const PERFIS_POR_RODADA: usize = 3;
/// Segundos que precisam sobrar para refazer o teste de uma carteira.
const FOLGA_HIST: f64 = 240.0;

/// carteira → as operações novas dela
pub type Novas = IndexMap<String, Vec<Operacao>>;

/// De quando a quando cada moeda precisa de preço: a 1ª hora.
#[derive(Default)]
pub struct Precisa(BTreeMap<String, i64>);

impl Precisa {
    pub fn por(&mut self, moeda: &str, t: i64) {
        self.0.entry(moeda.into()).and_modify(|x| *x = t.min(*x)).or_insert(t);
    }

    pub fn das_operacoes(&mut self, ops: &[Operacao]) {
        ops.iter().for_each(|o| self.por(&o.moeda, o.t));
    }

    pub fn da_conta(&mut self, c: &Conta) {
        c.pos.keys().for_each(|m| self.por(m, c.t));
    }
}

pub struct Vivo {
    pub operacoes: usize,
    pub erros: Vec<String>,
}

/// As execuções novas de cada carteira (até `fim_ops`) e as contas levadas até `ate`.
pub fn andar(ctx: &mut Ctx, est: &mut Estado, fim_ops: i64, ate: i64, prazo: f64) -> Vivo {
    let (mut novas, mut precisa) = (Novas::new(), Precisa::default());
    for (e, c) in &mut est.carteiras {
        if ctx.passou(prazo) {
            ctx.nota("  tempo da rodada esgotado nas execuções");
            break;
        }
        if c.cursor >= fim_ops {
            continue;
        }
        let falta_hist = c.hist_versao != Some(HIST_VERSAO) && c.falta_historico();
        if c.contas.len() < todos().len() || (falta_hist && ctx.da_tempo(prazo - FOLGA_HIST)) {
            completar(ctx, c, &est.max_lev, prazo - FOLGA_HIST);
        }
        let quem = format!("  {}", curto(e));
        let Some(ops) = operacoes_novas(ctx, e, c.cursor, fim_ops, &mut c.eq, &quem) else { continue };
        precisa.das_operacoes(&ops);
        c.contas.values().for_each(|x| precisa.da_conta(x));
        novas.insert(e.clone(), ops);
    }
    let cons = est.consenso.get_or_insert_with(|| consenso::Consenso::novo(fim_ops));
    precisa.da_conta(&cons.conta);
    // o Ao contrário: as carteiras que perdem, copiadas também do outro lado
    let mut novas_ct = contrario::coletar(ctx, est, fim_ops, prazo, &mut precisa);
    let mut precos = Precos::novos(ctx.agora, &est.max_lev);
    let mut faltam = precisa.0.into_iter();
    while let Some((m, t)) = faltam.next() {
        if ctx.passou(prazo) {
            precos.sem.insert(m);
            precos.sem.extend(faltam.map(|x| x.0));
            break;
        }
        precos.buscar(ctx, &m, t - 2 * MIN, ate);
    }
    if !precos.sem.is_empty() {
        let n = adiar(&mut novas, |e| est.carteiras.get(e).map(|c| (c.cursor, &c.contas)), &precos.sem, ctx.agora)
            + adiar(&mut novas_ct, |e| contrario::contas(est, e), &precos.sem, ctx.agora);
        let sem: Vec<&str> = precos.sem.iter().map(String::as_str).collect();
        ctx.nota(format!("  sem preços de {}: {n} carteiras ficam para a próxima rodada", sem.join(", ")));
    }
    let merc = &precos.merc;
    for (e, ops) in &novas {
        let Some(c) = est.carteiras.get_mut(e) else { continue };
        let pat = Patrimonio::novo(c.eq.clone().unwrap_or_default());
        c.contas.values_mut().for_each(|x| simular(ops, &pat, merc, x, ate));
        c.cursor = fim_ops;
        c.resumo = Some(c.contas.iter().map(|(k, x)| (k.clone(), x.resumo(Some(merc), ate))).collect());
    }
    consenso::andar(est, &novas, merc, ate);
    let nct = contrario::simular_rodada(est, &novas_ct, merc, ate, ctx.agora, fim_ops);
    if nct > 0 {
        ctx.nota(format!("  ao contrário: {nct} operações"));
    }
    Vivo { operacoes: novas.values().map(Vec::len).sum(), erros: precos.erros }
}

/// As operações de uma carteira depois do `cursor`, com o patrimônio dela anotado em `eq`; None se não deu para ler.
/// `quem`: o começo das linhas do log.
pub fn operacoes_novas(
    ctx: &mut Ctx,
    e: &str,
    cursor: i64,
    fim: i64,
    eq: &mut Option<Vec<(i64, f64)>>,
    quem: &str,
) -> Option<Vec<Operacao>> {
    let fills = ctx.execucoes(e, cursor + 1, fim, EXECUCOES_MAX);
    let ops = operacoes(&fills.map_err(|er| ctx.nota(format!("{quem}: {er}"))).ok()?);
    if !ops.is_empty() {
        ctx.anotar_patrimonio(e, eq, quem);
    }
    Some(ops)
}

/// Tira de `novas` as carteiras com operação ou posição numa moeda sem preço: o cursor delas não anda e a rodada
/// seguinte refaz o trecho. Depois de 1 dia parada, segue assim mesmo. `contas`: (cursor, contas) de uma carteira.
fn adiar<'a>(
    novas: &mut Novas,
    contas: impl Fn(&str) -> Option<(i64, &'a PorJeito<Conta>)>,
    sem: &BTreeSet<String>,
    agora: i64,
) -> usize {
    let n = novas.len();
    novas.retain(|e, ops| {
        let Some((cursor, contas)) = contas(e) else { return true };
        let falta = ops.iter().any(|o| sem.contains(&o.moeda))
            || contas.values().any(|c| c.pos.keys().any(|m| sem.contains(m)));
        agora - cursor >= DIA || !falta
    });
    n - novas.len()
}

/// As contas que faltam numa carteira começam agora (no cursor); as moedas boas e o teste no período da escolha saem das
/// execuções dos 30 dias antes do começo da cópia.
fn completar(ctx: &mut Ctx, c: &mut Carteira, max_lev: &BTreeMap<String, i64>, prazo: f64) {
    let falta_hist = c.falta_historico();
    let mut boas = c.moedas_boas.take();
    if boas.is_none() || falta_hist {
        let lidas = ctx.execucoes(&c.endereco, dias_antes(c.desde, JANELA_HIST), c.desde - 1, FILLS_ESCOLHA);
        let fills = match lidas {
            Ok(f) => f,
            Err(er) => {
                c.moedas_boas = boas;
                return ctx.nota(format!("  {}: execuções de antes da cópia: {er}", curto(&c.endereco)));
            }
        };
        boas = boas.or_else(|| Some(moedas_boas(&fills, c.desde)));
        if falta_hist && ctx.da_tempo(prazo) {
            // preços próprios: a janela é a de antes do começo da cópia DESTA carteira
            let mut precos = Precos::novos(ctx.agora, max_lev);
            let conta = c.ranking.as_ref().map_or(0.0, |l| l.conta);
            let eq = c.eq.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| vec![(c.desde, conta)]);
            let feito = teste_historico(ctx, &fills, eq, c.desde, c.desde, &mut precos, prazo, "15m");
            let mut h = feito.unwrap_or_default();
            h.extend(c.historico.take().unwrap_or_default());
            c.historico = Some(h);
            c.hist_versao = Some(HIST_VERSAO); // tentou: não busca de novo, mesmo sem operações no período
        }
    }
    let nomes = so_os_nomes(boas.as_deref().unwrap_or(&[]));
    c.moedas_boas = boas;
    for k in todos() {
        c.contas.entry(k).or_insert_with_key(|k| nova_conta(k, c.cursor, &nomes));
    }
}

/// A cópia nos 30 dias antes de `agora`, com as velas até `ate`: o período da escolha, otimista, porque a carteira foi
/// escolhida por ter ido bem nele. None sem operações.
pub fn teste_historico(
    ctx: &mut Ctx,
    fills: &[Execucao],
    eq: Vec<(i64, f64)>,
    agora: i64,
    ate: i64,
    precos: &mut Precos,
    prazo: f64,
    intervalo: &str,
) -> Option<PorJeito<Historico>> {
    let ini = dias_antes(agora, JANELA_HIST);
    let mut ops = operacoes(fills);
    ops.retain(|o| (ini..=ate - 5 * MIN).contains(&o.t));
    let de = ops.first()?.t;
    for m in ops.iter().map(|o| o.moeda.as_str()).collect::<BTreeSet<_>>() {
        if !precos.tem(m) && ctx.da_tempo(prazo) {
            precos.buscar_em(ctx, m, ini - DIA, ate, intervalo, true);
        }
    }
    let pat = Patrimonio::novo(eq);
    let testar = |k: String| {
        let mut c = nova_conta(&k, de - 1, &[]);
        simular(&ops, &pat, &precos.merc, &mut c, ate);
        let r = c.resumo(Some(&precos.merc), ate);
        let h = Historico {
            retorno: r.retorno,
            pior_queda: r.pior_queda,
            ops: r.ops,
            acerto: r.acerto,
            gm: r.gm,
            pm: r.pm,
            n_liq: r.n_liq,
            taxas: r.taxas,
            funding: r.funding,
            serie: r.serie,
            de,
            ate,
            resolucao: intervalo.into(),
            saidas: r.saidas,
            parou: r.parou.flatten(),
        };
        (k, h)
    };
    Some(com_historico().map(testar).collect())
}

/// Refaz o perfil das carteiras sem perfil ou com ele há mais de 1 dia, as mais atrasadas primeiro. As escolhidas antes
/// da medida de risco têm o risco medido junto.
pub fn atualizar_perfis(ctx: &mut Ctx, est: &mut Estado, prazo: f64) {
    let agora = ctx.agora;
    let velho = |c: &Carteira| {
        let atual = c.perfil.as_ref().is_some_and(|p| p["v"] == perfil::VERSAO);
        !atual || agora - c.perfil_em.unwrap_or(0) >= DIA || c.risco.is_none()
    };
    let mut fila: Vec<(bool, i64, String)> = est
        .carteiras
        .iter()
        .filter(|(_, c)| velho(c))
        .map(|(e, c)| (c.risco.is_some(), c.perfil_em.unwrap_or(0), e.clone()))
        .collect();
    fila.sort();
    let mut precos = Precos::novos(agora, &est.max_lev);
    let (ini, mut feitas) = (dias_antes(agora, JANELA_HIST), 0);
    for (_, _, e) in fila.into_iter().take(PERFIS_POR_RODADA) {
        if ctx.passou(prazo) {
            break;
        }
        let Some(c) = est.carteiras.get_mut(&e) else { continue };
        let fills = match ctx.execucoes(&e, ini, agora, FILLS_ESCOLHA) {
            Ok(f) => f,
            Err(er) => {
                ctx.nota(format!("  {}: perfil: {er}", curto(&e)));
                continue;
            }
        };
        for m in moedas_de(&fills) {
            if !precos.tem(&m) && ctx.da_tempo(prazo) {
                precos.buscar_em(ctx, &m, ini - DIA, agora, "15m", false);
            }
        }
        if c.risco.is_none()
            && let Err(er) = medir_risco(ctx, c, &fills, &precos.merc)
        {
            ctx.nota(format!("  {}: risco: {er}", curto(&e)));
        }
        let ao_vivo = c.ao_vivo(PADRAO).map(|r| r.serie.as_slice()).filter(|s| !s.is_empty());
        let copia = ao_vivo.or_else(|| Some(c.historico.as_ref()?.get(PADRAO)?.serie.as_slice()));
        let eq = c.eq.as_deref().unwrap_or(&[]);
        let novo = perfil::calcular(&fills, eq, &precos.merc, ini, agora, copia);
        (c.perfil, c.perfil_em) = (Some(novo), Some(agora));
        feitas += 1;
    }
    if feitas > 0 {
        ctx.nota(format!("  perfis refeitos: {feitas}"));
    }
}

/// O risco e a nota de uma carteira escolhida antes dessa medida existir. Só ganha o alerta, nunca sai por isso.
fn medir_risco(ctx: &mut Ctx, c: &mut Carteira, fills: &[Execucao], merc: &Mercado) -> Resposta<()> {
    let agora = ctx.agora;
    let pf = Portfolio::ler(ctx, &c.endereco)?;
    let do_ranking = c.ranking.as_ref().map(|l| l.conta).filter(|x| *x != 0.0);
    let ultimo = || c.eq.as_ref().and_then(|l| l.last()).map(|x| x.1);
    let conta = do_ranking.or_else(ultimo).unwrap_or(0.0);
    let mut rk = Risco::medir(fills, conta, &pf.lucro_do_mes(), &merc.velas, agora);
    rk.sem_recusar();
    (rk.recusa, rk.reavaliado) = (None, Some(agora));
    let passivo = c.medidas.as_ref().and_then(|m| m.passivo_pct);
    let nota = nota_escolha(c.retorno_na_escolha(), passivo, rk.alertas.len());
    c.nota = Some(nota);
    ctx.nota(format!(
        "  {}: risco reavaliado ({} alertas), nota {}",
        curto(&c.endereco),
        rk.alertas.len(),
        crate::num::repr(nota)
    ));
    c.risco = Some(rk);
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_carteira_sem_preco_espera_ate_um_dia() {
        let op = |m: &str| vec![Operacao { t: 1, moeda: m.into(), pos: 1.0, px: 1.0, ..Default::default() }];
        let contas = PorJeito::new();
        let sem = BTreeSet::from(["ETH".to_string()]);
        for (agora, ficam) in [(DIA - 1, 1), (DIA, 2)] {
            let mut novas = Novas::from([("a".to_string(), op("BTC")), ("b".to_string(), op("ETH"))]);
            let fora = adiar(&mut novas, |_| Some((0, &contas)), &sem, agora);
            assert_eq!((novas.len(), fora), (ficam, 2 - ficam));
        }
    }
}
