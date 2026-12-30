//! Uma rodada: o índice, as páginas online de amanhã, as dos próximos meses, as que saíram da lista e as que já passaram.

use super::analisar::{Candidato, Item, Pagina, analisar, id_do_link};
use super::indice::{self, Indice, NAVEGADOR, Rede};
use super::navegador::{PRAZO, abrir_paginas};
use super::nomes::{arrumar_titulo, padronizar_nome};
use super::{Log, Relogio};
use crate::tempo::{Dia, de_iso, iso};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const VERSAO: u32 = 1;
/// Todos os abertos (pedido dele, 27/12/2026: acompanhar todos).
const PROXIMOS_DIAS: i64 = 400;
/// Quanto um evento que passou segue em `passados`, para ele ver os em que não se inscreveu.
const PASSADOS_DIAS: i64 = 60;
/// Páginas abertas no máximo: as de amanhã e as de cada lista das próximas semanas (as mais perto primeiro).
const DO_DIA_MAX: usize = 300;
const PROXIMOS_MAX: usize = 600;
const FORA_MAX: usize = 400;
const ERROS_NO_LOG: usize = 5;
const PARALELO: usize = 6;
/// O pouco que se dá a cada passo, mesmo com o prazo no fim.
const MINIMO: Duration = Duration::from_secs(60);

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saida {
    versao: u32,
    fonte: &'static str,
    /// O dia dos `eventos`.
    pub data: String,
    gerado_em: String,
    erro: Option<String>,
    criterios: &'static str,
    total_lista: usize,
    analisados: usize,
    /// Só os do dia seguinte: é o que o app instalado lê.
    eventos: Vec<Value>,
    descartados: Conta,
    fora_lista: Vec<Fora>,
    proximos: Vec<Value>,
    proximos_dias: i64,
    acompanhados: Vec<Value>,
    passados: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aviso: Option<&'static str>,
    total_dia: usize,
    modos: Conta,
    odontologia: usize,
    proximos_conta: ProximosConta,
    #[serde(rename = "duracaoS")]
    duracao_s: u64,
}

/// Motivo → quantos.
type Conta = IndexMap<String, usize>;

#[derive(Default, Serialize)]
struct ProximosConta {
    candidatos: usize,
    descartados: Conta,
}

#[derive(Serialize)]
struct Fora {
    nome: String,
    url: String,
    motivo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    odonto: Option<bool>,
}

/// O dia em que o evento passou nos critérios pela 1ª vez ("" = já estava na 1ª busca com a novidade) e a data dele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visto {
    pub em: String,
    pub d: String,
}

pub type Vistos = IndexMap<String, Visto>;

/// O que ficou da busca anterior.
#[derive(Default)]
pub struct Estado {
    pub indice: Indice,
    pub vistos: Option<Vistos>,
    /// O `ultimo.json`.
    pub ultimo: Value,
}

fn somar(conta: &mut Conta, motivo: &str) {
    *conta.entry(motivo.into()).or_default() += 1;
}

/// "inscrições fechadas (ingressos: em breve)" conta como "inscrições fechadas".
fn sem_detalhe(motivo: &str) -> &str {
    motivo.split(" (").next().unwrap_or(motivo)
}

fn escrita(conta: &Conta) -> String {
    conta.iter().map(|(m, n)| format!("{m} {n}")).collect::<Vec<_>>().join(", ")
}

fn campo<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn lista<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

/// Sem hora vai para o fim do dia.
fn hora(v: &Value) -> &str {
    Some(campo(v, "inicio")).filter(|h| !h.is_empty()).unwrap_or("99")
}

/// Um evento por abrir e o dia em que se espera que comece.
type Espera = (Candidato, String);

/// As online com ingresso aberto que começam depois de `data`, as mais perto primeiro.
pub(super) fn separar_proximos(indice: &Indice, data: &str, hoje: Dia) -> Vec<Espera> {
    let ate = iso(hoje + PROXIMOS_DIAS);
    let serve = |e: &indice::Entrada| e.online() && e.a.is_some() && data < e.dia() && e.dia() <= ate.as_str();
    let mut xs: Vec<_> = indice.iter().filter(|(_, e)| serve(e)).collect();
    xs.sort_by_key(|(u, e)| (e.dia(), *u));
    xs.into_iter().map(|(u, e)| (Candidato { url: u.clone(), titulo: e.n.clone() }, e.dia().into())).collect()
}

/// Põe `novoEm` em cada evento e devolve os vistos em dia. Sem arquivo (a 1ª vez), nada é novo: tudo já estava lá.
pub(super) fn marcar_novos<'a>(
    eventos: impl Iterator<Item = &'a mut Value>,
    vistos: Option<Vistos>,
    hoje: &str,
) -> Vistos {
    let de_hoje = if vistos.is_some() { hoje } else { "" };
    let mut vistos = vistos.unwrap_or_default();
    for e in eventos {
        let data = e["data"].as_str().map(String::from);
        let v = vistos.entry(campo(e, "id").into()).or_insert_with(|| Visto { em: de_hoje.into(), d: hoje.into() });
        v.d = data.unwrap_or_else(|| v.d.clone());
        e["novoEm"] = json!(v.em);
    }
    vistos.retain(|_, v| v.d.as_str() >= hoje); // o que já passou sai
    vistos
}

/// Os que já estiveram na lista e saíram dela (inscrição encerrada, data adiada) mas ainda vão acontecer: ele pode ter posto
/// na Agenda, e o app confere se a data ou a hora mudou.
pub(super) fn separar_acompanhados(
    indice: &Indice,
    vistos: &Vistos,
    na_lista: &HashSet<String>,
    hoje: &str,
) -> Vec<Espera> {
    let por_id: HashMap<String, _> = indice.iter().map(|(u, e)| (id_do_link(u), (u, e))).collect();
    let espera = |(id, v): (&String, &Visto)| {
        let (u, e) = por_id.get(id).filter(|_| !na_lista.contains(id))?;
        let ainda = v.d.as_str().max(e.dia()) >= hoje;
        let data = if e.dia().is_empty() { v.d.clone() } else { e.dia().into() };
        ainda.then(|| (Candidato { url: u.to_string(), titulo: e.n.clone() }, data))
    };
    vistos.iter().filter_map(espera).collect()
}

/// Os que estiveram na lista e já começaram, do mais novo para o mais velho: só o que a aba Passados mostra.
pub(super) fn juntar_passados(velho: &Value, hoje: &str, corte: &str) -> Vec<Value> {
    let mut todos: IndexMap<&str, &Value> = IndexMap::new();
    for e in ["passados", "eventos", "proximos"].iter().flat_map(|k| lista(velho, k)) {
        if !campo(e, "id").is_empty() {
            todos.insert(campo(e, "id"), e);
        }
    }
    let mut passados: Vec<&Value> = todos.into_values().filter(|e| (corte..hoje).contains(&campo(e, "data"))).collect();
    passados.sort_by_key(|e| std::cmp::Reverse((campo(e, "data"), campo(e, "id"))));
    let so_o_que_mostra = |e: &Value| {
        json!({
            "id": e["id"], "nome": padronizar_nome(&arrumar_titulo(campo(e, "nome"))), "url": e["url"], "data": e["data"],
            "dataFim": e["dataFim"], "vaiAte": e["vaiAte"], "inicio": e["inicio"], "fim": e["fim"],
            "odonto": { "sim": e["odonto"]["sim"] == true },
        })
    };
    passados.into_iter().map(so_o_que_mostra).collect()
}

struct Rodada<'a> {
    relogio: &'a Relogio,
    limite: Instant,
    log: &'a mut Log,
}

impl Rodada<'_> {
    /// Abre as páginas e lê cada uma, na ordem dos candidatos. `parte`: quanto do tempo que resta.
    fn ler(&mut self, esperam: &[Espera], parte: f64) -> Vec<Result<Item, String>> {
        let resta = self.limite.saturating_duration_since(Instant::now()).mul_f64(parte);
        let urls: Vec<&str> = esperam.iter().map(|e| e.0.url.as_str()).collect();
        let mut paginas = abrir_paginas(&urls, NAVEGADOR, PARALELO, Instant::now() + resta.max(MINIMO));
        let agora = self.relogio.agora();
        let analise = |(c, data): &Espera| {
            let pagina: Pagina = paginas.remove(&c.url).unwrap_or(Err("não abriu".into()))?;
            Ok(analisar(c, &pagina, data, agora))
        };
        let lidas: Vec<_> = esperam.iter().map(analise).collect();
        for ((c, _), e) in
            esperam.iter().zip(&lidas).filter_map(|(c, l)| Some((c, l.as_ref().err()?))).take(ERROS_NO_LOG)
        {
            self.log.diz(format!("  {}: {e}", c.url));
        }
        lidas
    }

    fn do_dia(&mut self, indice: &Indice, saida: &mut Saida) {
        let mut esperam: Vec<Espera> = vec![];
        for (u, e) in indice.iter().filter(|(_, e)| e.dia() == saida.data) {
            somar(&mut saida.modos, &e.m);
            saida.total_dia += 1;
            match e.m.as_str() {
                "on" | "?" => esperam.push((Candidato { url: u.clone(), titulo: e.n.clone() }, saida.data.clone())),
                "off" => somar(&mut saida.descartados, "formato presencial"),
                _ => somar(&mut saida.descartados, "formato híbrido"),
            }
        }
        saida.total_lista = esperam.len();
        self.log.diz(format!(
            "{}: {} eventos ({}); abro {}",
            saida.data,
            saida.total_dia,
            escrita(&saida.modos),
            esperam.len()
        ));
        esperam.truncate(DO_DIA_MAX);
        for ((c, _), lida) in esperam.iter().zip(self.ler(&esperam, 0.6)) {
            let item = match lida {
                Ok(item) => item,
                Err(e) => {
                    let motivo = if e == PRAZO { "prazo acabou" } else { "página não abriu" };
                    somar(&mut saida.descartados, motivo);
                    let (nome, url) = (c.titulo.clone(), c.url.clone());
                    saida.fora_lista.push(Fora { nome, url, motivo: format!("{motivo}: {e}"), odonto: None });
                    if e == PRAZO {
                        saida.erro = Some("O prazo acabou antes de abrir todas as páginas do dia.".into());
                    }
                    continue;
                }
            };
            saida.analisados += 1;
            let nome = item.nome.clone();
            if item.ok {
                self.log.diz(format!(
                    "✓ {nome}: {}–{}, {}",
                    item.inicio,
                    item.fim,
                    item.preco.as_deref().unwrap_or("sem preço")
                ));
                saida.eventos.push(json!(item));
            } else {
                self.log.diz(format!("· {nome}: {}", item.motivo));
                somar(&mut saida.descartados, sem_detalhe(&item.motivo));
                if saida.fora_lista.len() < FORA_MAX {
                    saida.fora_lista.push(Fora {
                        nome,
                        url: item.url,
                        motivo: item.motivo,
                        odonto: Some(item.odonto.sim),
                    });
                }
            }
        }
        let odonto = |e: &Value| e["odonto"]["sim"] == true;
        saida.eventos.sort_by_cached_key(|e| (!odonto(e), hora(e).to_string(), campo(e, "nome").to_lowercase()));
        saida.odontologia = saida.eventos.iter().filter(|e| odonto(e)).count();
    }

    /// Página que não abriu hoje: vale o que se sabia dela na busca anterior.
    fn proximos(&mut self, indice: &Indice, antes: &[Value], saida: &mut Saida) {
        let mut esperam = separar_proximos(indice, &saida.data, self.relogio.dia());
        let conta = &mut saida.proximos_conta;
        conta.candidatos = esperam.len();
        esperam.truncate(PROXIMOS_MAX);
        let antes: HashMap<&str, &Value> = antes.iter().map(|e| (campo(e, "id"), e)).collect();
        for ((c, _), lida) in esperam.iter().zip(self.ler(&esperam, 1.0)) {
            match lida {
                Ok(item) if item.ok => {
                    let mut e = json!(item);
                    e.as_object_mut().map(|o| o.shift_remove("ingressos")); // o app só mostra o preço
                    saida.proximos.push(e);
                }
                Ok(item) => somar(&mut conta.descartados, sem_detalhe(&item.motivo)),
                Err(_) => {
                    let velho = antes.get(id_do_link(&c.url).as_str());
                    saida
                        .proximos
                        .extend(velho.filter(|e| campo(e, "data") > saida.data.as_str()).map(|e| (*e).clone()));
                    somar(&mut conta.descartados, "página não abriu");
                }
            }
        }
        saida.proximos.sort_by_cached_key(|e| {
            (campo(e, "data").to_string(), hora(e).to_string(), campo(e, "nome").to_lowercase())
        });
        self.log.diz(format!(
            "próximas semanas: {} aceitos de {} com ingresso aberto; fora: {}",
            saida.proximos.len(),
            conta.candidatos,
            escrita(&conta.descartados)
        ));
    }

    /// Só a data e a hora de cada um; página que não abriu fica de fora (nada muda na Agenda).
    fn acompanhados(&mut self, esperam: &[Espera]) -> Vec<Value> {
        let so_quando = |i: Item| {
            i.data.as_ref()?;
            Some(json!({
                "id": i.id, "nome": i.nome, "url": i.url, "data": i.data, "dataFim": i.data_fim, "vaiAte": i.vai_ate,
                "inicio": i.inicio, "fim": i.fim, "fuso": i.fuso, "programacao": i.programacao,
            }))
        };
        let saem: Vec<Value> = self.ler(esperam, 1.0).into_iter().flatten().filter_map(so_quando).collect();
        self.log.diz(format!("acompanhados: {} de {} que saíram da lista", saem.len(), esperam.len()));
        saem
    }
}

/// A busca inteira: o que o app lê e o estado para a próxima. `prazo`: quanto ela pode durar.
pub fn rodar(data: Dia, estado: Estado, relogio: &Relogio, prazo: Duration, log: &mut Log) -> (Saida, Estado) {
    let comeco = Instant::now();
    let mut saida = Saida {
        versao: VERSAO,
        fonte: "even3",
        data: iso(data),
        gerado_em: relogio.gerado_em(),
        criterios: "online, começa na data, inscrições abertas (REALIZAR INSCRIÇÃO e um ingresso vigente), certificado para o \
            participante dito na página",
        proximos_dias: PROXIMOS_DIAS,
        ..Default::default()
    };
    let (hoje, rede) = (iso(relogio.dia()), Rede::nova());
    let urls = rede.sitemap(log).unwrap_or_else(|e| {
        // sem o sitemap, o índice guardado ainda serve: só os eventos criados depois dele ficam de fora
        log.diz(format!("ERRO no sitemap: {e}; uso o índice guardado"));
        saida.aviso = Some(
            "O sitemap do Even3 não veio como antes; usei os eventos já conhecidos (os criados nos últimos dias podem ficar de fora).",
        );
        let ainda = |e: &indice::Entrada| e.d.is_none() || e.dia() >= saida.data.as_str();
        estado.indice.iter().filter(|(_, e)| ainda(e)).map(|(u, _)| u.clone()).collect()
    });
    if urls.is_empty() {
        saida.aviso = None;
        saida.erro = Some("Não consegui ler o sitemap do Even3.".into());
    }
    let ate = iso(relogio.dia() + PROXIMOS_DIAS);
    let ler_ate = (comeco + prazo.mul_f64(0.55), PARALELO * 3);
    let indice = indice::atualizar(&rede, &urls, &estado.indice, (data, &ate), relogio, ler_ate, log);
    let mut rodada = Rodada { relogio, limite: comeco + prazo, log };
    rodada.do_dia(&indice, &mut saida);
    let velho = &estado.ultimo;
    let corte = iso(relogio.dia() - PASSADOS_DIAS);
    saida.passados = juntar_passados(velho, &hoje, &corte);
    rodada.proximos(&indice, lista(velho, "proximos"), &mut saida);
    let mut vistos = marcar_novos(saida.eventos.iter_mut().chain(&mut saida.proximos), estado.vistos, &hoje);
    let na_lista = saida.eventos.iter().chain(&saida.proximos).map(|e| campo(e, "id").to_string()).collect();
    let mut esperam = separar_acompanhados(&indice, &vistos, &na_lista, &hoje);
    esperam.truncate(PROXIMOS_MAX);
    saida.acompanhados = rodada.acompanhados(&esperam);
    for e in &saida.acompanhados {
        // adiado: continua acompanhado até a data nova
        if let Some(v) = vistos.get_mut(campo(e, "id")) {
            v.d = campo(e, "data").max(hoje.as_str()).into();
        }
    }
    saida.duracao_s = comeco.elapsed().as_secs();
    let erro = saida.erro.as_deref().unwrap_or("nenhum");
    log.diz(format!("fim: {} eventos do dia, {} próximos; erro: {erro}", saida.eventos.len(), saida.proximos.len()));
    (saida, Estado { indice, vistos: Some(vistos), ultimo: Value::Null })
}

/// Os arquivos de dias que já não interessam.
pub fn velho_demais(arquivo: &str, hoje: Dia) -> bool {
    const GUARDAR_DIAS: i64 = 14;
    arquivo.strip_suffix(".json").and_then(de_iso).is_some_and(|d| d < hoje - GUARDAR_DIAS)
}
