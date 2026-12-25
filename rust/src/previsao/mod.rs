//! Mercados de previsão no papel (docs/regras/previsao.md, onde as versões e o porquê dos números estão explicados).
//! Só observação: a Polymarket e a Kalshi estão bloqueadas no Brasil desde abril de 2026. Só dados públicos.

mod calibracao;
mod casas;
pub mod conta;
mod evolucao;
mod fontes;
pub mod leitura;
mod passado;
mod seguir;
mod textos;

use crate::conta::{CAPITAL, Cdi, CdiDoDia, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::fonte::{Fonte, Relogio};
use crate::janelas;
use crate::num::{arred, decrescente};
use crate::tempo::{DIA, dia_num};
use crate::texto::moeda_br;
use casas::Outro;
use conta::{APOSTA, Conta, Posicao, comprar_no_livro};
use fontes::{LIQUIDEZ_MIN, Rodada};
use indexmap::IndexMap;
use leitura::{EM_COMUM, ESPORTES, FIM_DIAS, Mercado, curta, do_lado};
use passado::Regra;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use textos::VERSOES;

const FAV_DIAS: i64 = 7;
const FAV_MAX: f64 = 0.99;
const AZ_MIN: f64 = 0.02;
const AZ_MAX: f64 = 0.10;
const AZ_DIAS: i64 = 30;
/// 5 pontos de diferença, já com o deslize.
const DIF_MIN: f64 = 0.05;
const VOL24_MIN: f64 = 1000.0;
/// Posições novas por versão por rodada.
const MAX_NOVAS: usize = 8;
const EVENTOS_MAX: usize = 25;
const ITENS_MAX: usize = 80;
const PARES_MAX: usize = 30;
const CDI_PADRAO: f64 = 0.149;
const PADRAO: &str = "fav90";
/// As versões que são só uma referência.
const REGUAS: [&str; 2] = ["cdi", "usdc"];

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que a rodada confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    contas: IndexMap<String, Conta>,
    seguir: seguir::Seguir,
    cal: calibracao::Observatorio,
    eventos: Vec<Evento>,
    estruturas: Vec<String>,
    /// o jeito de pedir o histórico de preços que funcionou
    #[serde(rename = "histJeitoV2", skip_serializing_if = "Option::is_none")]
    jeito: Option<usize>,
    evolucao: Option<crate::evolucao_series::Estado>,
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

/// Os eventos da rodada: as entradas e as cópias têm um limite; as resoluções, não.
#[derive(Default)]
struct Novidades {
    eventos: Eventos,
    contadas: usize,
}

impl Novidades {
    fn anotar(&mut self, em: i64, tipo: &str, texto: impl FnOnce() -> String, versao: &str) {
        if self.contadas < EVENTOS_MAX {
            self.eventos.add(em, tipo, texto(), Some(versao));
            self.contadas += 1;
        }
    }
}

/// 0,956 → "95,6" (o preço em centavos)
fn cent(p: f64) -> String {
    format!("{:.1}", p * 100.0).replace('.', ",")
}

/// O que se guarda de um mercado numa posição nova.
fn posicao(m: &Mercado, lado: usize) -> Posicao {
    Posicao {
        mid: m.id.clone(),
        lado,
        nome: m.nomes[lado].clone(),
        q: curta(&m.pergunta, 90),
        cat: m.categoria.into(),
        fim: m.fim,
        tok: m.tokens[lado].clone(),
        ..Default::default()
    }
}

/// Uma compra que uma versão quer fazer.
struct Compra<'a> {
    m: &'a Mercado,
    lado: usize,
    faixa: RangeInclusive<f64>,
    /// a outra casa e o preço dela
    contra: Option<(&'static str, f64)>,
}

/// Compra US$ 20 pelo livro, se o preço médio couber na faixa.
fn entrar(r: &mut Rodada, conta: &mut Conta, c: &Compra, versao: &str, novidades: &mut Novidades) -> bool {
    let (m, lado) = (c.m, c.lado);
    if conta.tem(&m.id, 0) || conta.tem(&m.id, 1) {
        return false;
    }
    let preco = comprar_no_livro(r.livro(&m.tokens[lado]), APOSTA);
    let Some(preco) = preco.filter(|p| c.faixa.contains(&p.medio)) else { return false };
    let p = Posicao {
        outra: c.contra.map(|x| x.0.into()),
        outra_preco: c.contra.map(|x| arred(x.1, 4)),
        ..posicao(m, lado)
    };
    if !conta.comprar(p, preco, r.agora, m.taxa) {
        return false;
    }
    let texto = || {
        let (nome, pergunta) = (&m.nomes[lado], curta(&m.pergunta, 70));
        format!("Comprou “{nome}” a {} centavos em “{pergunta}” ({}).", cent(preco.medio), moeda_br(APOSTA))
    };
    novidades.anotar(r.agora, "entrou", texto, versao);
    true
}

/// Os lados com a melhor oferta na faixa, nos mercados com movimento que acabam em até `dias`.
fn candidatos(abertos: &[Mercado], agora: i64, dias: i64, faixa: &RangeInclusive<f64>) -> Vec<(usize, usize)> {
    let serve = |m: &Mercado| {
        let perto = m.fim.is_some_and(|f| f > agora && f <= agora + dias * DIA);
        perto && m.vol24 >= VOL24_MIN && m.liquidez >= LIQUIDEZ_MIN
    };
    let na_faixa = |m: &Mercado, l: usize| m.oferta(l).is_some_and(|o| faixa.contains(&o));
    let com_ordem = abertos.iter().enumerate().filter(|(_, m)| serve(m));
    com_ordem.flat_map(|(k, m)| [0, 1].map(|l| (k, l)).into_iter().filter(|x| na_faixa(m, x.1))).collect()
}

/// O Favorito e o Azarão compram os candidatos, na ordem.
fn comprar_os_candidatos(
    r: &mut Rodada,
    conta: &mut Conta,
    versao: &str,
    abertos: &[Mercado],
    (candidatos, faixa): (Vec<(usize, usize)>, RangeInclusive<f64>),
    novidades: &mut Novidades,
) {
    let mut novas = 0;
    for (k, lado) in candidatos {
        if novas >= MAX_NOVAS || !r.da_tempo(150.0) || conta.caixa < APOSTA {
            break;
        }
        let c = Compra { m: &abertos[k], lado, faixa: faixa.clone(), contra: None };
        novas += usize::from(entrar(r, conta, &c, versao, novidades));
    }
}

/// Resolve ou marca as posições de todas as contas.
fn marcar(r: &mut Rodada, est: &mut Estado, abertos: &[Mercado], novidades: &mut Novidades) {
    let mut por_id: HashMap<&str, &Mercado> = abertos.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut vistos = HashSet::new();
    let posicoes = est.contas.values().flat_map(|c| c.pos.values());
    let faltam: Vec<&String> =
        posicoes.map(|p| &p.mid).filter(|m| vistos.insert(*m) && !por_id.contains_key(m.as_str())).collect();
    let buscados = if !faltam.is_empty() && r.da_tempo(60.0) { r.por_ids(&faltam) } else { HashMap::new() };
    por_id.extend(buscados.iter().map(|(k, m)| (k.as_str(), m)));
    for (versao, conta) in &mut est.contas {
        for (k, mut p) in std::mem::take(&mut conta.pos) {
            let m = por_id.get(p.mid.as_str());
            let Some(resultado) = m.and_then(|m| m.resultado) else {
                if let Some(m) = m {
                    p.marcar(arred(m.marca(p.lado), 5));
                }
                conta.pos.insert(k, p);
                continue;
            };
            let paga = do_lado(resultado, p.lado);
            let deu = conta.resolver(&p, paga);
            if let Some(carteira) = &p.de {
                est.seguir.fechou(carteira, deu);
            }
            let tipo = if deu > 0.0 {
                "ganhou"
            } else if deu < 0.0 {
                "perdeu"
            } else {
                "anulou"
            };
            let (fim, pagou) = match paga {
                x if x > 0.5 => ("a favor", "pagou US$ 1 por cota"),
                x if x < 0.5 => ("contra", "não pagou"),
                _ => ("anulado", "devolveu 50 centavos"),
            };
            let texto = format!("“{}” terminou {fim}: “{}” {pagou} ({}).", curta(&p.q, 70), p.nome, moeda_br(deu));
            novidades.eventos.add(r.agora, tipo, texto, Some(versao));
        }
    }
}

/// A diferença entre casas: compra o lado que está mais barato na Polymarket. Devolve o bloco `casas` da saída.
fn entre_casas(
    r: &mut Rodada,
    contas: &mut IndexMap<String, Conta>,
    abertos: &[Mercado],
    novidades: &mut Novidades,
) -> Value {
    if abertos.is_empty() {
        return json!({"pares": [], "fontes": {}});
    }
    let base: Vec<&Mercado> = abertos.iter().filter(|m| m.fim.is_some_and(|f| f > r.agora + DIA)).collect();
    let kalshi = if r.da_tempo(120.0) { casas::da_kalshi(r) } else { None };
    let mut fontes = Map::new();
    let mut anotar = |r: &Rodada, nome: &str, fonte: &str, veio: &Option<Vec<Outro>>| {
        let motivo = veio.is_none().then(|| r.sem.get(fonte).map_or("sem tempo na rodada", String::as_str));
        let quantos = veio.as_ref().map_or(0, Vec::len);
        fontes.insert(nome.into(), json!({"ok": veio.is_some(), "mercados": quantos, "motivo": motivo}));
    };
    anotar(r, "Kalshi", "kalshi", &kalshi);
    let mut sem_esporte: Vec<&Mercado> = base.iter().copied().filter(|m| m.categoria != ESPORTES).collect();
    sem_esporte.sort_by(|a, b| decrescente(a.vol24, b.vol24));
    let perguntas = sem_esporte.iter().map(|m| m.pergunta.as_str());
    let manifold = if r.da_tempo(110.0) { casas::da_manifold(r, perguntas) } else { None };
    anotar(r, "Manifold", "manifold", &manifold);
    let mut pares: Vec<(f64, Value)> = vec![];
    for (versao, casa, outros) in [("difK", "Kalshi", kalshi), ("difM", "Manifold", manifold)] {
        let (outros, conta, mut novas) = (outros.unwrap_or_default(), &mut contas[versao], 0);
        for par in casas::pares(&base, &outros) {
            let (m, p) = (par.mercado, par.outro.p);
            let barato = |l: &usize| m.oferta(*l).is_some_and(|o| do_lado(p, *l) - o >= DIF_MIN);
            let lado = [0, 1].into_iter().find(barato);
            let ja = [0, 1].into_iter().find(|l| conta.tem(&m.id, *l));
            let mut comprou = ja.map(|l| m.nomes[l].as_str());
            if let Some(lado) = lado
                && ja.is_none()
                && novas < MAX_NOVAS
                && r.da_tempo(80.0)
                && conta.caixa >= APOSTA
            {
                let la = do_lado(p, lado);
                let c = Compra { m, lado, faixa: 0.01..=la - DIF_MIN, contra: Some((casa, la)) };
                if entrar(r, conta, &c, versao, novidades) {
                    novas += 1;
                    comprou = Some(&m.nomes[lado]);
                }
            }
            let diferenca = arred(p - m.precos[0].unwrap_or(0.0), 4);
            let linha = json!({
                "pergunta": curta(&m.pergunta, 90), "outra": casa, "outraPergunta": curta(&par.outro.pergunta, 90),
                "polymarket": m.precos[0].map(|x| arred(x, 4)), "outraPreco": arred(p, 4), "diferenca": diferenca,
                "nota": par.nota, "fim": m.fim, "cat": m.categoria, "comprou": comprou,
            });
            pares.push((diferenca.abs(), linha));
        }
    }
    pares.sort_by(|a, b| decrescente(a.0, b.0));
    let pares: Vec<Value> = pares.into_iter().take(PARES_MAX).map(|x| x.1).collect();
    json!({"pares": pares, "fontes": fontes,
           "regra": {"diferenca": DIF_MIN, "fimDias": FIM_DIAS, "palavras": EM_COMUM,
                     "manifoldApostadores": casas::APOSTADORES_MIN}})
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resultado {
    let Entrada { estado: mut est, agora, exemplo, cdi } = entrada;
    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let mut r = Rodada::nova(fonte, relogio, agora);
    r.vistas = est.estruturas.drain(..).collect();
    r.jeito = est.jeito;
    let mut n = Novidades { eventos: Eventos(std::mem::take(&mut est.eventos)), contadas: 0 };
    let comeco = est.contas.is_empty();
    for v in &VERSOES {
        if !est.contas.contains_key(v.id) {
            est.contas.insert(v.id.into(), Conta::nova(agora));
            if !comeco {
                n.eventos.add(agora, "aviso", format!("Versão nova: {} começa hoje.", v.nome), Some(v.id));
            }
        }
    }
    if comeco {
        let texto =
            "Começou o teste dos mercados de previsão, só no papel (Polymarket e Kalshi estão bloqueadas no Brasil).";
        n.eventos.add(agora, "aviso", texto.into(), None);
    }

    // ------------------------------------------------------------------ as posições e as compras
    let abertos = r.abertos();
    marcar(&mut r, &mut est, &abertos, &mut n);
    for (versao, minimo) in [("fav90", 0.90), ("fav95", 0.95)] {
        let faixa = minimo..=FAV_MAX;
        let mut quais = candidatos(&abertos, agora, FAV_DIAS, &faixa);
        quais.sort_by(|a, b| {
            let (a, b) = (&abertos[a.0], &abertos[b.0]);
            a.fim.cmp(&b.fim).then(decrescente(a.vol24, b.vol24))
        });
        comprar_os_candidatos(&mut r, &mut est.contas[versao], versao, &abertos, (quais, faixa), &mut n);
    }
    let faixa = AZ_MIN..=AZ_MAX;
    let mut quais = candidatos(&abertos, agora, AZ_DIAS, &faixa);
    quais.sort_by(|a, b| decrescente(abertos[a.0].vol24, abertos[b.0].vol24));
    comprar_os_candidatos(&mut r, &mut est.contas["azarao"], "azarao", &abertos, (quais, faixa), &mut n);
    let casas = entre_casas(&mut r, &mut est.contas, &abertos, &mut n);
    est.seguir.escolher(&mut r, &mut n.eventos);
    est.seguir.copiar(&mut r, &mut est.contas["seguir"], &mut n);

    // ------------------------------------------------------------------ as réguas, o observatório e o teste no passado
    let regua = &mut est.contas["cdi"];
    let do_dia = CdiDoDia::novo(cdi, ano);
    regua.caixa = CAPITAL * (dia_num(regua.curva.inicio)..dia_num(agora)).fold(1.0, |v, d| v * (1.0 + do_dia.taxa(d)));
    est.contas["usdc"].caixa = CAPITAL;
    let andamento = if r.da_tempo(40.0) { est.cal.coletar(&mut r) } else { json!({"lidosAgora": 0}) };
    let unicos = calibracao::um_por_evento(&est.cal.mercados);
    let calibracao = est.cal.json(&unicos, andamento, &mut r);
    let mut versoes = vec![];
    for v in &VERSOES {
        let c = &mut est.contas[v.id];
        c.curva.marcar(agora, c.valor());
        let regua = REGUAS.contains(&v.id);
        let ao_vivo = Resumo { extra: (!regua).then(|| c.extra()), ..c.curva.resumo() }.com_metricas(cdi, ano);
        let historico = Regra::da_versao(v.id).map(|x| passado::simular(&unicos, x, cdi, ano));
        let mut out = json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": v.risco, "grupo": v.grupo,
                             "alav": 1, "aoVivo": ao_vivo, "historico": historico});
        if v.id == "seguir" {
            out["aproximado"] = true.into();
            out["aoVivo"]["aproximado"] = true.into();
            out["soAoVivo"] = true.into();
        }
        versoes.push(out);
    }
    let evolucao = evolucao::avancar(&mut est.evolucao, &unicos, (agora, exemplo), cdi, &mut r.log);

    // ------------------------------------------------------------------ a saída
    let seguir = est.seguir.json(&r, &est.contas["seguir"]);
    let mut sem_dados: Vec<Value> = r.sem.iter().map(|(f, m)| json!({"fonte": f, "motivo": m})).collect();
    if abertos.is_empty() && !r.sem.contains_key("gamma") {
        sem_dados.push(json!({"fonte": "gamma", "motivo": "nenhum mercado aberto veio"}));
    }
    let mut categorias: IndexMap<&str, i64> = IndexMap::new();
    abertos.iter().for_each(|m| *categorias.entry(m.categoria).or_default() += 1);
    est.estruturas = r.vistas.into_iter().collect();
    est.jeito = r.jeito;
    est.eventos = n.eventos.em_ordem();
    let saida = json!({
        "frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": PADRAO, "versoes": versoes,
        "eventos": est.eventos, "itens": itens(&est.contas), "avisos": textos::AVISOS, "calibracao": calibracao,
        "casas": casas, "seguir": seguir, "semDados": sem_dados, "evolucao": evolucao,
        "abertos": {"lidos": abertos.len(), "porCategoria": conta::por_tamanho(categorias)},
        "config": config(), "erros": [],
    });
    Resultado { saida, estado: est, log: r.log }
}

/// As posições abertas de todas as versões, das que acabam antes para as que acabam depois.
fn itens(contas: &IndexMap<String, Conta>) -> Vec<Value> {
    let mut out: Vec<(i64, Value)> = vec![];
    for (v, p) in VERSOES.iter().flat_map(|v| contas[v.id].pos.values().map(move |p| (v, p))) {
        let mut x = json!({"versao": v.id, "mercado": p.mid, "pergunta": p.q, "lado": p.nome, "preco": p.ent,
                           "agora": p.vale(), "valor": APOSTA, "em": p.em, "fim": p.fim, "cat": p.cat});
        if let Some(outra) = &p.outra {
            x["outra"] = outra.as_str().into();
            x["outraPreco"] = p.outra_preco.into();
        }
        if let Some(carteira) = &p.carteira {
            x["carteira"] = carteira.as_str().into();
        }
        out.push((p.fim.unwrap_or(i64::MAX), x));
    }
    out.sort_by_key(|x| x.0);
    out.into_iter().take(ITENS_MAX).map(|x| x.1).collect()
}

/// Os números das regras, que o app mostra.
fn config() -> Value {
    json!({"frequencia": "a cada 6 h", "moeda": "US$", "aposta": APOSTA, "bloqueio": "abril de 2026",
           "soObservacao": true, "fav": {"dias": FAV_DIAS, "limiares": [0.90, 0.95], "max": FAV_MAX},
           "azarao": {"min": AZ_MIN, "max": AZ_MAX, "dias": AZ_DIAS},
           "dif": {"min": DIF_MIN, "fimDias": FIM_DIAS, "palavras": EM_COMUM},
           "filtros": {"liquidezMin": LIQUIDEZ_MIN, "volume24hMin": VOL24_MIN, "maxNovas": MAX_NOVAS},
           "taxas": {"formula": "cotas × taxa × preço × (1 − preço)", "fonte": "feeSchedule.rate do mercado"},
           "janelas": {"dias": janelas::DIAS, "passo": janelas::PASSO}})
}
