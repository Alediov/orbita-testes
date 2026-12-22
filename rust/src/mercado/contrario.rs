//! Copiar AO CONTRÁRIO (tools/mercado/contrario.py, onde a pergunta e a conta estão explicadas): as carteiras que perdem
//! de forma consistente, copiadas normal e do outro lado.

use super::FILLS_ESCOLHA;
use super::agregadas::{NoBanco, Regra, agregada, emendar};
use super::dados::{Portfolio, dias_antes};
use super::estado::{Encerrada, Estado, Funil, PorJeito, cortar};
use super::filtros::{FORMADOR, GIRO_MAX, GIRO_MIN, Linha, PARADA, pct};
use super::medidas::{JANELA, Medidas};
use super::rodada::{Ctx, Regua};
use super::vivo::{Novas, Precisa, operacoes_novas};
use crate::conta::CAPITAL;
use crate::fonte::Resposta;
use crate::num::{arred, arred_int, decrescente, limitar, menor, soma};
use crate::sim::{Conta, Mercado, Operacao, Patrimonio, ResumoCopia, simular};
use crate::tempo::{DIA, HORA, dia_num};
use crate::texto::curto;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const ATRASO: i64 = 60_000;
const ALVO: usize = 10;
const MINIMO: usize = 5;
const ANALISAR: usize = 25;
/// Perdeu 10% ou mais da conta nos 30 dias.
const PERDA_MIN: f64 = 0.10;
const MAX_ENCERRADAS: usize = 30;
const PADRAO: &str = "i1";
const REGRA: &str = "Toda semana, as carteiras do ranking da Hyperliquid que perdem de forma consistente (prejuízo na semana, nos 30 dias e no total; 10% ou mais da conta nos 30 dias; conta de US$ 10 mil ou mais) e que dá para copiar. Cada compra delas vira venda na cópia (e vice-versa), na mesma fração do patrimônio, 1 min depois.";

/// (id, alavancagem, do outro lado, nome)
const CONTAS: [(&str, i64, bool, &str); 3] =
    [("n1", 1, false, "Copiando normal 1×"), ("i1", 1, true, "Ao contrário 1×"), ("i3", 3, true, "Ao contrário 3×")];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contrario {
    carteiras: IndexMap<String, Carteira>,
    ultima_escolha: Option<i64>,
    tentou: Option<i64>,
    encerradas: Vec<Encerrada>,
    /// conta → carteira → a série dela
    pub banco: PorJeito<IndexMap<String, NoBanco>>,
    funil: Option<Funil>,
    inicio: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct Carteira {
    endereco: String,
    desde: i64,
    cursor: i64,
    ranking: Option<Linha>,
    medidas: Option<Medidas>,
    eq: Option<Vec<(i64, f64)>>,
    contas: PorJeito<Conta>,
    resumo: Option<PorJeito<ResumoCopia>>,
}

impl Carteira {
    fn retorno(&self) -> Option<f64> {
        Some(self.resumo.as_ref()?.get(PADRAO)?.retorno)
    }
}

impl Default for Contrario {
    fn default() -> Self {
        Contrario {
            carteiras: IndexMap::new(),
            ultima_escolha: None,
            tentou: None,
            encerradas: vec![],
            banco: CONTAS.iter().map(|c| (c.0.into(), IndexMap::new())).collect(),
            funil: None,
            inicio: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------- escolha
/// O motivo da recusa só pelo ranking.
fn recusa(l: &Linha) -> Option<&'static str> {
    l.recusa_basica()
        .or((l.mes.pnl >= 0.0).then_some("não perdeu em 30 dias"))
        .or((l.semana.pnl >= 0.0).then_some("não perdeu na semana"))
        .or((l.total.pnl >= 0.0).then_some("não perdeu no total"))
        .or((-l.ganho_mes() < PERDA_MIN).then_some("perdeu pouco no mês"))
        .or((l.giro() < GIRO_MIN).then_some(PARADA))
        .or((l.giro() > GIRO_MAX).then_some(FORMADOR))
}

/// Quem mais perdeu, pesado pelo tamanho da conta, mais um pouco da semana.
fn nota(l: &Linha) -> f64 {
    menor(1.0, -l.ganho_mes()) * l.peso_da_conta() + 0.3 * limitar(-l.ganho(l.semana), 0.0, 0.3)
}

/// Uma vez por semana (a cada 6 h enquanto não der certo) ou, com poucas carteiras, uma vez por dia.
pub fn precisa_escolher(est: &mut Estado, agora: i64) -> bool {
    let ct = est.contrario.get_or_insert_default();
    let ha = |t: Option<i64>| agora - t.unwrap_or(0);
    if ha(ct.ultima_escolha) >= 7 * DIA {
        return ha(ct.tentou) >= 6 * HORA;
    }
    ct.carteiras.len() < MINIMO && ha(ct.tentou) >= DIA
}

pub fn escolher(ctx: &mut Ctx, est: &mut Estado, inicio_vivo: i64, prazo: f64) -> Resposta<()> {
    let agora = ctx.agora;
    let ct = est.contrario.get_or_insert_default();
    ct.tentou = Some(agora);
    let linhas: Vec<Linha> = ctx.fonte.ranking()?.iter().map(Linha::ler).collect();
    let mut funil = Funil { ranking: linhas.len(), ..Default::default() };
    let mut candidatas = vec![];
    for l in &linhas {
        match recusa(l) {
            Some(m) => funil.recusar(m),
            None => candidatas.push(l),
        }
    }
    funil.pre_filtro = candidatas.len();
    let por_endereco: IndexMap<&str, &Linha> = linhas.iter().map(|l| (l.endereco.as_str(), l)).collect();
    // as que já estão: saem se voltaram a ganhar nos 30 dias ou sumiram do ranking
    let mut ficam = IndexMap::new();
    for (e, mut c) in std::mem::take(&mut ct.carteiras) {
        let l = por_endereco.get(e.as_str()).copied();
        let motivo = match l {
            None => "saiu do ranking",
            Some(l) if l.mes.pnl >= 0.0 => "voltou a ganhar nos 30 dias",
            Some(l) => {
                c.ranking = Some(l.clone());
                ficam.insert(e, c);
                continue;
            }
        };
        ctx.nota(format!("  ao contrário: sai {}: {motivo}", curto(&e)));
        let retorno = c.retorno();
        ct.encerradas.push(Encerrada { endereco: e, desde: c.desde, ate: agora, motivo: motivo.into(), retorno });
        cortar(&mut ct.encerradas, MAX_ENCERRADAS);
    }
    let sem_candidatas = candidatas.is_empty();
    candidatas.sort_by(|a, b| decrescente(nota(a), nota(b)));
    for l in candidatas {
        if ficam.len() >= ALVO || funil.analisadas >= ANALISAR {
            break;
        }
        if ctx.passou(prazo) {
            ctx.nota("  ao contrário: tempo esgotado na escolha");
            break;
        }
        let e = &l.endereco;
        if ficam.contains_key(e) || est.carteiras.contains_key(e) {
            continue; // já é copiada normalmente: não entra dos dois lados
        }
        match analisar(ctx, l, inicio_vivo, &mut funil) {
            Ok(Some(c)) => {
                funil.aprovadas += 1;
                ficam.insert(e.clone(), c);
                let perdeu = pct(-l.ganho_mes());
                ctx.nota(format!("  ao contrário: entra {} (perdeu {perdeu} da conta em 30 dias)", curto(e)));
            }
            Ok(None) => {}
            Err(er) => ctx.nota(format!("  ao contrário: {}: {er}", curto(e))),
        }
    }
    (funil.seguidas, funil.em) = (ficam.len(), agora);
    if ficam.len() >= MINIMO || sem_candidatas {
        ct.ultima_escolha = Some(agora);
    }
    if !ficam.is_empty() {
        ct.inicio = ct.inicio.or(Some(inicio_vivo));
    }
    ct.carteiras = ficam;
    ct.funil = Some(funil);
    Ok(())
}

/// Os mesmos filtros finos da cópia; None se não passa.
fn analisar(ctx: &mut Ctx, l: &Linha, inicio_vivo: i64, funil: &mut Funil) -> Resposta<Option<Carteira>> {
    let (e, agora) = (l.endereco.as_str(), ctx.agora);
    let medidas = Medidas::novas(&ctx.execucoes(e, dias_antes(agora, JANELA), agora, FILLS_ESCOLHA)?, agora);
    let mut motivo = medidas.recusa(None);
    if motivo.is_none() {
        motivo = medidas.recusa(ctx.fonte.papel(e)?.as_deref());
    }
    funil.analisadas += 1;
    if let Some(m) = motivo {
        funil.recusar(m);
        return Ok(None);
    }
    let eq = Portfolio::ler(ctx, e)?.patrimonio_recente();
    let conta = |c: &(&str, i64, bool, &str)| (c.0.to_string(), Conta::nova(c.1, ATRASO, CAPITAL, inicio_vivo));
    Ok(Some(Carteira {
        endereco: e.into(),
        desde: inicio_vivo,
        cursor: inicio_vivo,
        ranking: Some(l.clone()),
        medidas: Some(medidas),
        eq: Some(eq),
        contas: CONTAS.iter().map(conta).collect(),
        resumo: None,
    }))
}

// ---------------------------------------------------------------------------------------------- ao vivo
/// (cursor, contas) de uma carteira.
pub fn contas<'a>(est: &'a Estado, e: &str) -> Option<(i64, &'a PorJeito<Conta>)> {
    est.contrario.as_ref()?.carteiras.get(e).map(|c| (c.cursor, &c.contas))
}

/// As operações novas de cada carteira do teste; as moedas que precisam de preço vão para `precisa`.
pub fn coletar(ctx: &mut Ctx, est: &mut Estado, fim_ops: i64, prazo: f64, precisa: &mut Precisa) -> Novas {
    let mut novas = Novas::new();
    for (e, c) in &mut est.contrario.get_or_insert_default().carteiras {
        if ctx.passou(prazo) {
            ctx.nota("  ao contrário: tempo esgotado nas execuções");
            break;
        }
        if c.cursor >= fim_ops {
            continue;
        }
        let quem = format!("  ao contrário: {}", curto(e));
        let Some(ops) = operacoes_novas(ctx, e, c.cursor, fim_ops, &mut c.eq, &quem) else { continue };
        precisa.das_operacoes(&ops);
        c.contas.values().for_each(|x| precisa.da_conta(x));
        novas.insert(e.clone(), ops);
    }
    novas
}

/// Cada operação com o lado trocado (a mesma fração do patrimônio, do outro lado).
fn inverter(ops: &[Operacao]) -> Vec<Operacao> {
    ops.iter().map(|o| Operacao { pos: -o.pos, antes: -o.antes, ..o.clone() }).collect()
}

/// As contas de cada carteira lida andam até `ate`. Devolve quantas operações.
pub fn simular_rodada(est: &mut Estado, novas: &Novas, merc: &Mercado, ate: i64, agora: i64, fim_ops: i64) -> usize {
    let ct = est.contrario.get_or_insert_default();
    let mut n = 0;
    for (e, ops) in novas {
        let Some(c) = ct.carteiras.get_mut(e) else { continue };
        let pat = Patrimonio::novo(c.eq.clone().unwrap_or_default());
        let invertidas = inverter(ops);
        for (k, conta) in &mut c.contas {
            let do_outro_lado = CONTAS.iter().any(|x| x.0 == k && x.2);
            simular(if do_outro_lado { &invertidas } else { ops }, &pat, merc, conta, ate);
        }
        c.cursor = fim_ops;
        c.resumo = Some(c.contas.iter().map(|(k, x)| (k.clone(), x.resumo(Some(merc), ate))).collect());
        n += ops.len();
    }
    ct.atualizar_banco(agora);
    n
}

impl Contrario {
    /// A série de cada conta de toda carteira que já passou pelo teste.
    fn atualizar_banco(&mut self, agora: i64) {
        for (k, ..) in CONTAS {
            let banco = self.banco.entry(k.into()).or_default();
            for (e, c) in &self.carteiras {
                let b = banco.entry(e.clone()).or_insert_with(|| NoBanco::novo(c.desde));
                let serie = c.resumo.as_ref().and_then(|r| r.get(k)).map_or(&[][..], |r| &r.serie);
                emendar(&mut b.serie, serie, c.desde);
                b.ate = None;
                b.selo = c.medidas.as_ref().map(|m| m.selo().into()).or(b.selo.take());
            }
            for (e, b) in banco {
                if !self.carteiras.contains_key(e) {
                    b.ate = b.ate.or(Some(agora));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- resumo
/// Uma conta com os custos separados do resultado (o financiamento recebido conta como custo negativo).
struct ComCustos<'a> {
    conta: &'a ResumoCopia,
    custos: f64,
    antes: f64,
}

impl<'a> ComCustos<'a> {
    fn novo(conta: &'a ResumoCopia) -> Self {
        let custos = arred(conta.taxas + conta.deslize + conta.funding, 2);
        ComCustos { conta, custos, antes: arred(conta.patrimonio - CAPITAL + custos, 2) }
    }

    fn json(&self, desde: i64, regua: Regua) -> Value {
        let mut x = json!(self.conta);
        x["custos"] = json!(self.custos);
        x["antesDosCustos"] = json!(self.antes);
        x["retornoAntes"] = json!(arred(self.antes / CAPITAL, 4));
        x["metricas"] = regua.metricas(&self.conta.serie, desde, self.conta.pior_queda);
        x
    }
}

fn carteira_json(e: &str, c: &Carteira, regua: Regua) -> Value {
    let vazia = Linha::default();
    let l = c.ranking.as_ref().unwrap_or(&vazia);
    let contas: Map<String, Value> =
        c.resumo.iter().flatten().map(|(k, r)| (k.clone(), ComCustos::novo(r).json(c.desde, regua))).collect();
    json!({"endereco": e, "curto": curto(e), "desde": c.desde, "conta": arred_int(l.conta), "pnlMes": arred_int(l.mes.pnl),
           "ganhoMes": c.ranking.as_ref().map(|l| arred(l.ganho_mes(), 4)), "pnlSemana": arred_int(l.semana.pnl),
           "pnlTotal": arred_int(l.total.pnl), "medidas": c.medidas, "contas": contas})
}

/// O bloco `contrario` do resumo.json.
pub fn resumo(est: &Estado, agora: i64, regua: Regua) -> Value {
    let Some(ct) = est.contrario.as_ref().filter(|c| !c.carteiras.is_empty() || !c.encerradas.is_empty()) else {
        return Value::Null;
    };
    let mut carteiras: Vec<(&String, &Carteira)> = ct.carteiras.iter().collect();
    carteiras.sort_by(|a, b| decrescente(a.1.retorno().unwrap_or(0.0), b.1.retorno().unwrap_or(0.0)));
    let (mut todas, mut somas) = (Map::new(), Map::new());
    for (k, _, _, nome) in CONTAS {
        if let Some(a) = ct.banco.get(k).and_then(|b| agregada(b, dia_num(agora), Regra::Todas)) {
            let mut x = json!(a);
            x["nome"] = json!(nome);
            x["metricas"] = regua.metricas(&a.serie, a.inicio, a.pior_queda);
            todas.insert(k.into(), x);
        }
        // somando todas as carteiras: quanto a conta fez antes e depois dos custos
        let xs: Vec<ComCustos> =
            carteiras.iter().filter_map(|(_, c)| c.resumo.as_ref()?.get(k)).map(ComCustos::novo).collect();
        if !xs.is_empty() {
            let total = |f: &dyn Fn(&ComCustos) -> f64| arred(soma(xs.iter().map(f)), 2);
            let x = json!({"resultado": total(&|x| x.conta.patrimonio - CAPITAL), "custos": total(&|x| x.custos),
                           "antesDosCustos": total(&|x| x.antes), "n": xs.len()});
            somas.insert(k.into(), x);
        }
    }
    let nomes: Map<String, Value> = CONTAS.iter().map(|c| (c.0.into(), json!(c.3))).collect();
    let encerradas = super::saida::encerradas_json(&ct.encerradas, 15);
    json!({"regra": REGRA, "nomes": nomes, "padrao": PADRAO, "inicio": ct.inicio, "funil": ct.funil,
           "proximaEscolha": ct.ultima_escolha.map(|t| t + 7 * DIA),
           "carteiras": carteiras.iter().map(|(e, c)| carteira_json(e, c, regua)).collect::<Vec<_>>(),
           "todas": todas, "soma": somas, "encerradas": encerradas,
           "config": {"alvo": ALVO, "minimo": MINIMO, "perdaMesMin": PERDA_MIN, "atrasoMin": 1,
                      "contas": CONTAS.iter().map(|c| c.0).collect::<Vec<_>>()}})
}

#[cfg(test)]
mod testes {
    use super::super::filtros::Janela;
    use super::*;

    #[test]
    fn so_quem_perde_sempre() {
        let j = |pnl| Janela { pnl, roi: 0.0, vlm: 1e6 };
        let l = Linha {
            endereco: format!("0x{:040}", 1),
            conta: 20_000.0,
            nome: None,
            dia: j(0.0),
            semana: j(-500.0),
            mes: j(-4_000.0),
            total: j(-9_000.0),
        };
        assert_eq!(recusa(&l), None);
        assert_eq!(recusa(&Linha { mes: j(-100.0), ..l.clone() }), Some("perdeu pouco no mês"));
        assert_eq!(recusa(&Linha { semana: j(5.0), ..l }), Some("não perdeu na semana"));
    }

    #[test]
    fn os_custos_separados() {
        let c = ResumoCopia { patrimonio: 950.0, taxas: 20.0, deslize: 10.0, funding: -5.0, ..Default::default() };
        let x = ComCustos::novo(&c);
        assert_eq!((x.custos, x.antes), (25.0, -25.0));
    }
}
