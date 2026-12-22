//! Memecoins do pump.fun como OBSERVATÓRIO, no papel (tools/papel/memes.py, onde o método, as fontes e o porquê dos
//! números estão explicados). Nenhuma carteira, nenhuma ordem, nenhuma chave; os nomes dos tokens nunca são guardados.

mod analise;
mod carteiras;
mod curva;
mod evolucao;
mod fontes;
mod regras;
mod sinais;
mod textos;
mod visto;

use crate::conta::{CAPITAL, Cdi, Curva, Evento, Eventos, cdi_ano_da_serie};
use crate::fonte::{Fonte, Relogio};
use crate::num::{arred, arred_int};
use crate::tempo::{DIA, HORA, dia_de, dia_mes};
use analise::{DaSemana, Placar};
use carteiras::{COPIADAS, Carteira, Criador, Selecoes};
use curva::{GORJETA_PADRAO, K_CURVA, Lugar, REDE_BASE, TAXA_CURVA, TAXA_POOL, UNIDADES, custo_da_rede};
use fontes::Rodada;
use indexmap::IndexMap;
use regras::{ALVO, APOSTA, COPIA_ATRASO, ESPERA, SAIDA_MIN, STOP};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sinais::Token;
use textos::VERSOES;
use visto::{Observatorio, Visto, contagens, do_meio};

/// Segundos ouvindo os lançamentos, e o mínimo que vale a pena.
const OUVIR: i64 = 360;
const OUVIR_MIN: i64 = 120;
/// Segundos guardados depois de ouvir para os sinais da hora do lançamento.
const RESERVA_SINAIS: f64 = 300.0;
/// E os que sobram sempre para as amostras de 24 h e de 7 dias atrás.
const RESERVA_ANALISE: f64 = 660.0;
/// Tokens por rodada: acima disso, um sorteio simples.
const AMOSTRA: usize = 40;
const CADA_AMOSTRA: i64 = 7 * HORA;
const ANALISES: usize = 3;
/// Sem ver o que aconteceu por tanto tempo, o que falta da amostra é descartado.
const DESISTIR: i64 = 72 * HORA;
const TOKENS_MAX: usize = 3000;
const ITENS_MAX: usize = 40;
/// Rodadas guardadas do ritmo e dos custos.
const MEDIDAS: usize = 30;
const SOL_PADRAO: f64 = 150.0;
const CDI_PADRAO: f64 = 0.149;
const PADRAO: &str = "min1";

/// Lançamentos à espera das 24 h.
#[derive(Serialize, Deserialize)]
struct Amostra {
    t: i64,
    tokens: Vec<Token>,
    /// ouvidos
    lancamentos: usize,
    #[serde(rename = "seg")]
    segundos: i64,
    /// US$
    sol: Option<f64>,
    #[serde(rename = "prio")]
    prioridade: Option<i64>,
    gorjeta: Option<f64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que o papel.py confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    vivo: IndexMap<String, Curva>,
    inicio: Option<i64>,
    tokens: Vec<Visto>,
    pendentes: Vec<Amostra>,
    #[serde(skip_serializing_if = "zero")]
    outras_plataformas: i64,
    #[serde(skip_serializing_if = "zero")]
    ultima_amostra: i64,
    #[serde(skip_serializing_if = "zero")]
    n_amostras: i64,
    /// Cada medida leva a hora da rodada: lançamentos por minuto, prioridade, a gorjeta e o percentil 75, o SOL em
    /// US$, e quantos entraram na amostra de quantos ouvidos.
    ritmo: Vec<(i64, f64)>,
    prio: Vec<(i64, i64)>,
    gorjetas: Vec<(i64, f64, Option<f64>)>,
    sol_usd: Vec<(i64, f64)>,
    por_rodada: Vec<(i64, usize, usize)>,
    eventos: Vec<Evento>,
    sem_dados_rodada: IndexMap<String, String>,
    criadores: IndexMap<String, Criador>,
    carteiras: IndexMap<String, Carteira>,
    copia_sel: Selecoes,
    semana7: Vec<DaSemana>,
    formatos: Vec<String>,
    corrigido2212: bool,
    banco_ev: Vec<evolucao::Registro>,
    evolucoes: evolucao::Estados,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a Evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

fn zero(n: &i64) -> bool {
    *n == 0
}

/// Guarda mais uma medida, até `MEDIDAS`.
fn medir<T>(xs: &mut Vec<T>, x: T) {
    xs.push(x);
    let sobra = xs.len().saturating_sub(MEDIDAS);
    xs.drain(..sobra);
}

/// 22/12/2026, uma vez: até aqui, as velas vinham do par que aparecesse e qualquer pool contava como a graduação.
fn corrigir(est: &mut Estado, r: &mut Rodada) {
    if est.corrigido2212 {
        return;
    }
    est.corrigido2212 = true;
    let (mut escala, mut falsas) = (0, 0);
    for x in &mut est.tokens {
        let mudou = x.corrigir();
        escala += usize::from(mudou.0);
        falsas += usize::from(mudou.1);
    }
    let antes = est.banco_ev.len();
    est.banco_ev.retain(|x| !x.em_outra_moeda());
    r.anotar(format!(
        "{escala} tokens fora de escala saíram das contagens ({} do banco da Evolução) e {falsas} graduações falsas foram desfeitas",
        antes - est.banco_ev.len()
    ));
}

/// Uma amostra nova, se já é hora e se há tempo: a hora de um lançamento não volta.
fn ouvir_e_amostrar(est: &mut Estado, r: &mut Rodada) {
    let agora = r.agora;
    let ultima = est.pendentes.iter().map(|a| a.t).fold(est.ultima_amostra, i64::max);
    let segundos = OUVIR.min((r.restante() - RESERVA_ANALISE - RESERVA_SINAIS) as i64);
    if agora - ultima < CADA_AMOSTRA || segundos < OUVIR_MIN {
        return;
    }
    let ouvidos = sinais::ouvir(r, segundos);
    est.outras_plataformas += ouvidos.as_ref().map_or(0, |o| o.outros);
    let Some(mut ouvidos) = ouvidos.filter(|o| !o.lancamentos.is_empty()) else {
        r.erros.push("nenhum lançamento ouvido".into());
        return;
    };
    let (am, p75) = sinais::amostrar(&mut ouvidos, &mut est.criadores, &mut est.sem_dados_rodada, r);
    est.ultima_amostra = agora;
    let por_minuto = am.lancamentos as f64 / f64::max(1.0, am.segundos as f64 / 60.0);
    medir(&mut est.ritmo, (agora, arred(por_minuto, 2)));
    medir(&mut est.por_rodada, (agora, am.tokens.len(), am.lancamentos));
    if let Some(p) = am.prioridade {
        medir(&mut est.prio, (agora, p));
    }
    if let Some(g) = am.gorjeta {
        medir(&mut est.gorjetas, (agora, g, p75));
    }
    if let Some(s) = am.sol.filter(|s| *s != 0.0) {
        medir(&mut est.sol_usd, (agora, s));
    }
    r.anotar(format!("amostra nova: {} de {} lançamentos em {} s", am.tokens.len(), am.lancamentos, am.segundos));
    est.pendentes.push(am);
}

/// As amostras de 24 h atrás, da mais antiga para a mais nova, até a que não couber na rodada.
fn analisar_as_de_ontem(est: &mut Estado, ev: &mut Eventos, r: &mut Rodada) {
    let agora = r.agora;
    let mut pendentes = std::mem::take(&mut est.pendentes);
    let mut ordem: Vec<usize> = (0..pendentes.len()).collect();
    ordem.sort_by_key(|i| pendentes[*i].t);
    let (mut feitas, mut saem) = (0, vec![]);
    for i in ordem {
        let am = &mut pendentes[i];
        if am.t + ESPERA > agora || feitas >= ANALISES || r.restante() < 120.0 {
            continue;
        }
        let dia = dia_de(am.t);
        match analise::analisar(am, est, ev, r) {
            Ok(n) => {
                feitas += 1;
                let ficam = match am.tokens.len() {
                    0 => String::new(),
                    f => format!(", {f} ficam para a próxima rodada"),
                };
                r.anotar(format!("amostra de {dia}: {n} tokens analisados{ficam}"));
            }
            Err(e) => {
                r.erros.push(format!("análise da amostra de {dia}: {e}"));
                r.anotar(format!("a amostra de {dia} fica para a próxima rodada ({e})"));
            }
        }
        if am.tokens.is_empty() {
            est.n_amostras += 1;
            saem.push(i);
            continue;
        }
        if agora - am.t > DESISTIR {
            saem.push(i);
            let texto = format!(
                "{} lançamentos da amostra de {} foram descartados: não deu para ver o que aconteceu com eles em 3 dias.",
                am.tokens.len(),
                dia_mes(am.t)
            );
            ev.add(agora, "aviso", texto, None);
        }
        break;
    }
    let ficam = pendentes.into_iter().enumerate().filter(|(i, _)| !saem.contains(i));
    est.pendentes = ficam.map(|x| x.1).collect();
    let sobra = est.tokens.len().saturating_sub(TOKENS_MAX);
    est.tokens.drain(..sobra);
}

/// O que cada regra fez até agora.
fn placares(vivo: &IndexMap<String, Curva>) -> Vec<Value> {
    let linha = |v: &textos::Versao| {
        let c = &vivo[v.id];
        let x = Placar::da_conta(c);
        json!({"id": v.id, "nome": v.nome, "apostas": x.apostas, "acerto": x.acerto, "roi": x.roi,
               "resultado": x.resultado, "melhor": x.melhor, "pior": x.pior, "dobrou": x.dobrou, "stop": x.stop,
               "emGolpe": x.em_golpe, "resultadoGolpe": x.resultado_golpe, "custoPct": x.custo_pct,
               "custos": (!c.extra.is_empty()).then_some(x.custos)})
    };
    VERSOES.iter().map(linha).collect()
}

/// Quanto custa apostar, pelas medidas das últimas rodadas.
fn custos(est: &Estado, prioridade: Option<i64>) -> Value {
    let sol = do_meio(est.sol_usd.iter().map(|x| x.1)).filter(|s| *s != 0.0).unwrap_or(SOL_PADRAO);
    let gorjeta = do_meio(est.gorjetas.iter().map(|x| x.1));
    let operacao = custo_da_rede(prioridade, gorjeta);
    // o deslize de US$ 10 no preço do lançamento: o pior caso da curva
    let (p0, aposta) = (30.0 / (K_CURVA / 30.0), APOSTA / sol);
    let deslize = 1.0 - Lugar::Curva.comprar(aposta, p0) * p0 / aposta;
    json!({"taxaCurva": TAXA_CURVA, "taxaAmm": TAXA_POOL, "redeBaseSol": REDE_BASE, "prioridade": prioridade,
           "prioridadeSol": arred((prioridade.unwrap_or(0) * UNIDADES) as f64 / 1e15, 9), "gorjetaSol": gorjeta,
           "gorjetaP75Sol": do_meio(est.gorjetas.iter().filter_map(|x| x.2)), "gorjetaMedida": gorjeta.is_some(),
           "porOperacaoSol": arred(operacao, 6), "porOperacaoUsd": arred(operacao * sol, 4), "solUsd": arred(sol, 2),
           "porApostaPct": arred((2.0 * operacao * sol) / APOSTA + 2.0 * TAXA_CURVA, 4),
           "deslizeLancamento": arred(deslize, 5), "fontes": IndexMap::from(textos::FONTES_DOS_CUSTOS)})
}

fn observatorio(est: &Estado, r: &Rodada, prioridade: Option<i64>) -> Value {
    let agora = r.agora;
    let obs = Observatorio::novo(&est.tokens);
    let regras = placares(&est.vivo);
    let todos: Vec<&Visto> = est.tokens.iter().collect();
    let da_semana: Vec<&Visto> = todos.iter().copied().filter(|x| x.t >= agora - 8 * DIA).collect();
    let ritmo = do_meio(est.ritmo.iter().map(|x| x.1));
    let rodadas = est.por_rodada.iter().filter(|x| x.0 >= agora - 7 * DIA);
    let por_dia = (rodadas.clone().count() > 0).then(|| arred_int(rodadas.map(|x| x.1).sum::<usize>() as f64 / 7.0));
    let metodo = format!(
        "todos os lançamentos do pump.fun ouvidos em 6 min, 3 vezes por dia; acima de {AMOSTRA}, sorteio simples sem reposição"
    );
    json!({
        "tudo": contagens(&todos), "semana": contagens(&da_semana), "desde": est.tokens.first().map(|x| x.t),
        "amostras": est.n_amostras, "esperando": est.pendentes.iter().map(|a| a.tokens.len()).sum::<usize>(),
        "proxima": est.pendentes.iter().map(|a| a.t + ESPERA).min(),
        "lancamentosPorMin": ritmo.map(|x| arred(x, 1)), "lancamentosPorDia": ritmo.map(|x| arred_int(x * 1440.0)),
        "outrasPlataformas": est.outras_plataformas, "taxas": obs.taxas(), "curva": obs.curva(),
        "sinais": obs.sinais(), "graduacao": obs.graduacao(&regras), "golpe": obs.golpe(&regras),
        "cedo": carteiras::json(&est.carteiras, &est.copia_sel, agora), "custos": custos(est, prioridade),
        "esperando7d": est.semana7.len(), "regras": regras,
        "amostra": {"porRodada": AMOSTRA, "ouvirSegundos": OUVIR, "rodadasPorDia": 3, "porDia": por_dia,
                    "metodo": metodo, "pedidos": r.pedidos},
        "semDados": est.sem_dados_rodada.iter().map(|(f, m)| json!({"fonte": f, "motivo": m})).collect::<Vec<_>>(),
    })
}

/// Os números das regras, que o app mostra.
fn config(prioridade: Option<i64>) -> Value {
    json!({"frequencia": "3 vezes por dia (cada amostra é analisada 24 h depois e os vivos de novo em 7 dias)",
           "rede": "Solana", "plataforma": "pump.fun", "aposta": APOSTA, "amostra": AMOSTRA, "ouvirSegundos": OUVIR,
           "taxas": {"curva": TAXA_CURVA, "amm": TAXA_POOL, "deslizeAmm": 0.0, "redeSol": REDE_BASE + GORJETA_PADRAO},
           "prioridade": prioridade, "saida": {"alta": ALVO, "baixa": STOP, "minutos": SAIDA_MIN}, "observatorio": true,
           "amostragem": "todos os lançamentos do pump.fun numa janela de 6 min às 00h41, 08h41 e 16h41 de Brasília",
           "sinais": visto::config_dos_sinais(sinais::NOVA),
           "copia": {"carteiras": COPIADAS, "minCompras": carteiras::MIN_COMPRAS, "atrasoMin": COPIA_ATRASO}})
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resultado {
    let Entrada { estado: mut est, agora, exemplo, cdi } = entrada;
    let mut r = Rodada::nova(fonte, relogio, agora);
    r.formatos = std::mem::take(&mut est.formatos);
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    let inicio = *est.inicio.get_or_insert(agora);
    corrigir(&mut est, &mut r);
    // versão nova numa conta que já existia: começa agora
    let comeco = if est.vivo.is_empty() { inicio } else { agora };
    for v in &VERSOES {
        est.vivo.entry(v.id.into()).or_insert_with(|| {
            let mut c = Curva::nova(comeco);
            c.marcar(comeco, CAPITAL);
            c
        });
    }
    est.sem_dados_rodada.clear();

    ouvir_e_amostrar(&mut est, &mut r);
    analisar_as_de_ontem(&mut est, &mut ev, &mut r);
    let revistos = analise::olhar_7_dias(&mut est, &mut r);
    if revistos > 0 {
        r.anotar(format!("{revistos} tokens vistos de novo depois de 7 dias"));
    }

    est.eventos = ev.em_ordem();
    let mut prioridades: Vec<i64> = est.prio.iter().map(|x| x.1).collect();
    prioridades.sort_unstable();
    let prioridade = prioridades.get(prioridades.len() / 2).copied();
    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let versao = |v: &textos::Versao| {
        json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": "alto", "alav": 1,
               "grupo": if v.segura { "Referência" } else { "Regras" }, "aoVivo": est.vivo[v.id].resumo().com_metricas(cdi, ano),
               "historico": null})
    };
    let versoes: Vec<Value> = VERSOES.iter().map(versao).collect();
    let observatorio = observatorio(&est, &r, prioridade);
    let evolucao = evolucao::avancar(&mut est.evolucoes, &est.banco_ev, (agora, exemplo), cdi, &mut r.log);
    est.formatos = r.formatos;
    let saida = json!({
        "frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": PADRAO, "versoes": versoes,
        "eventos": est.eventos, "itens": Observatorio::itens(&est.tokens, ITENS_MAX), "observatorio": observatorio,
        "avisos": textos::AVISOS, "config": config(prioridade), "erros": r.erros, "evolucao": evolucao,
    });
    Resultado { saida, estado: est, log: r.log }
}
