//! Uma rodada do copy trading (o `rodar` do tools/mercado/mercado.py): cada parte que falha vira um erro da rodada, e as
//! outras seguem.

use super::dados::{alavancagem_maxima, dias_antes};
use super::estado::Estado;
use super::{JANELA_HIST, MINIMO, agregadas, contrario, escolha, evolucao, jeitos, passado, saida, vivo};
use crate::conta::{Cdi, Resumo, cdi_ano_da_serie};
use crate::fonte::{Fonte, Relogio, Resposta, inteiro, numero};
use crate::num::menor;
use crate::tempo::{DIA, dia_de};
use serde_json::{Value, json};

const MIN: i64 = 60_000;
/// Segundos: o fim da rodada fica para gravar e para as partes de antes; o começo do que é opcional espera mais.
const FOLGA: f64 = 180.0;
const FOLGA_ESCOLHA: f64 = 240.0;
/// Segundos por rodada para o teste no passado.
const TEMPO_PASSADO: f64 = 420.0;

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a Evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `resumo.json`, sem os campos que o mercado.py põe.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

/// O que toda parte da rodada usa: a rede, o relógio e o log.
pub struct Ctx<'a> {
    pub fonte: &'a mut dyn Fonte,
    pub relogio: &'a mut dyn Relogio,
    pub agora: i64,
    pub log: Vec<String>,
}

impl Ctx<'_> {
    pub fn nota(&mut self, texto: impl Into<String>) {
        self.log.push(texto.into());
    }

    /// Se ainda dá tempo até `prazo`.
    pub fn da_tempo(&mut self, prazo: f64) -> bool {
        self.relogio.agora() < prazo
    }

    pub fn passou(&mut self, prazo: f64) -> bool {
        self.relogio.agora() > prazo
    }
}

/// O CDI para as métricas das contas.
#[derive(Clone, Copy)]
pub struct Regua<'a> {
    pub cdi: &'a Cdi,
    pub ano: f64,
}

impl Regua<'_> {
    /// As métricas de uma conta (null sem série).
    pub fn metricas(&self, serie: &[(String, f64)], inicio: i64, pior_queda: f64) -> Value {
        json!(crate::conta::metricas(serie, inicio, pior_queda, self.cdi, self.ano))
    }

    pub fn por_metricas(&self, r: Resumo) -> Resumo {
        r.com_metricas(self.cdi, self.ano)
    }
}

/// O que deu errado em cada parte.
#[derive(Default)]
struct Erros(Vec<String>);

impl Erros {
    fn tentar<T>(&mut self, o_que: &str, r: Resposta<T>) -> Option<T> {
        r.map_err(|e| self.0.push(format!("{o_que}: {e}"))).ok()
    }
}

pub fn rodar(e: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, exemplo, cdi } = e;
    let regua = Regua { cdi, ano: cdi_ano_da_serie(cdi, super::CDI_PADRAO) };
    let mut ctx = Ctx { fonte, relogio, agora, log: vec![] };
    let prazo = ctx.relogio.agora() + ctx.relogio.restante();
    let ate = agora - 3 * MIN; // velas de 1 min já fechadas
    let fim_ops = ate - 5 * MIN; // a operação mais o maior atraso cabe na janela
    let tirou = enxugar(&mut est);
    if tirou > 0 {
        ctx.nota(format!("  contas que saíram (10×, 5 min fora do controle): {tirou}"));
    }
    let mut erros = Erros::default();
    let vencida = est.ultima_escolha.is_none_or(|t| t == 0 || agora - t >= 7 * DIA);
    if est.max_lev.is_empty() || vencida {
        let novas = erros.tentar("meta", ctx.fonte.meta()).map(|m| alavancagem_maxima(&m));
        est.max_lev = novas.filter(|m| !m.is_empty()).unwrap_or(est.max_lev);
    }
    let vivo = vivo::andar(&mut ctx, &mut est, fim_ops, ate, prazo);
    erros.0.extend(vivo.erros);
    ctx.nota(format!("  ao vivo: {} operações novas copiadas", vivo.operacoes));
    let escolhe = vencida || (est.carteiras.len() < MINIMO && agora - est.tentou_escolha.unwrap_or(0) >= DIA);
    if escolhe {
        erros.tentar("escolha", escolha::escolher(&mut ctx, &mut est, fim_ops, prazo));
    }
    if contrario::precisa_escolher(&mut est, agora) && ctx.da_tempo(prazo - FOLGA_ESCOLHA) {
        erros.tentar("ao contrário", contrario::escolher(&mut ctx, &mut est, fim_ops, prazo - FOLGA));
    }
    if ctx.da_tempo(prazo - FOLGA) {
        vivo::atualizar_perfis(&mut ctx, &mut est, prazo - FOLGA);
    }
    agregadas::atualizar(&mut est, agora);
    // depois das agregadas: usa o banco delas (o começo, a saída e o selo de cada carteira)
    let evolucao = evolucao::rodar(&mut est, agora, exemplo, regua, &mut |x| ctx.log.push(x));
    if ctx.da_tempo(prazo - FOLGA) {
        let ate_quando = menor(prazo - FOLGA, ctx.relogio.agora() + TEMPO_PASSADO);
        erros.tentar("passado", passado::avancar(&mut ctx, &mut est, ate_quando));
    }
    ler_btc(&mut ctx, &mut est);
    let mut saida = saida::resumo(&est, agora, regua);
    saida["evolucao"] = evolucao;
    saida["erros"] = json!(erros.0);
    saida["operacoes"] = json!(vivo.operacoes);
    saida["escolha"] = json!(escolhe);
    Ok(Resultado { saida, estado: est, log: ctx.log })
}

/// As contas que saíram do teste somem do estado. Devolve quantas.
fn enxugar(est: &mut Estado) -> usize {
    fn tirar<T>(d: &mut indexmap::IndexMap<String, T>, ficam: &[String]) -> usize {
        let n = d.len();
        d.retain(|k, _| ficam.contains(k));
        n - d.len()
    }
    let ficam = jeitos::todos();
    let da_carteira = |c: &mut super::estado::Carteira| {
        tirar(&mut c.contas, &ficam)
            + c.resumo.as_mut().map_or(0, |d| tirar(d, &ficam))
            + c.historico.as_mut().map_or(0, |d| tirar(d, &ficam))
    };
    est.carteiras.values_mut().map(da_carteira).sum()
}

/// O bitcoin por dia, para a referência "comprar e segurar".
fn ler_btc(ctx: &mut Ctx, est: &mut Estado) {
    let agora = ctx.agora;
    let ini = dias_antes(est.inicio.filter(|t| *t != 0).unwrap_or(agora), JANELA_HIST + 5);
    match ctx.fonte.velas("BTC", "1d", ini, agora) {
        Ok(l) => est.btc.extend(l.iter().filter_map(|c| Some((dia_de(inteiro(&c["T"])?), numero(&c["c"])?)))),
        Err(e) => ctx.nota(format!("  bitcoin: {e}")),
    }
}
