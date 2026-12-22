//! Apostas de futebol no papel (tools/papel/apostas.py, onde a ideia, as suposições e o porquê dos números estão
//! explicados): aposta quando a casa comum paga mais do que a chance justa vale, segue os palpites do Theo e mede tudo
//! contra o fechamento.

mod concurso;
mod conta;
mod evolucao;
pub(crate) mod leitura;
mod mercados;
pub(crate) mod nomes;
pub(crate) mod planilhas;
mod regras;
mod textos;
mod theo;
mod vivo;

use crate::cartoes;
use crate::conta::{CAPITAL, Cdi, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::fonte::{Fonte, Relogio, Resposta};
use crate::num::arred;
use crate::tempo::{DIA, dia_de};
use crate::texto::pct_br;
use conta::{APOSTA_FIXA, APOSTA_THEO, Conta, KELLY_FRACAO, KELLY_MAX};
use evolucao::Banco;
use indexmap::IndexMap;
use regras::{GRATIS_FAIXA, GRATIS_VALOR};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use textos::VERSOES;
use theo::Palpites;

/// Um campeonato: as chaves dele no football-data (se tem planilha) e na ESPN.
pub struct Liga {
    pub id: &'static str,
    nome: &'static str,
    pub planilha: Option<&'static str>,
    pub espn: &'static str,
}

const fn liga(id: &'static str, nome: &'static str, planilha: Option<&'static str>, espn: &'static str) -> Liga {
    Liga { id, nome, planilha, espn }
}

/// Em ordem de prioridade.
pub const LIGAS: [Liga; 7] = [
    liga("bra", "Brasileirão", Some("BRA"), "bra.1"),
    liga("eng", "Premier League", Some("E0"), "eng.1"),
    liga("esp", "La Liga", Some("SP1"), "esp.1"),
    liga("ita", "Série A (Itália)", Some("I1"), "ita.1"),
    liga("ger", "Bundesliga", Some("D1"), "ger.1"),
    liga("fra", "Ligue 1", Some("F1"), "fra.1"),
    liga("lib", "Libertadores", None, "conmebol.libertadores"),
];

/// As competições em que só os jogos com palpite do Theo entram.
const LIGAS_DO_THEO: [Liga; 3] = [
    liga("ucl", "Champions League", None, "uefa.champions"),
    liga("uel", "Europa League", None, "uefa.europa"),
    liga("uecl", "Conference League", None, "uefa.europa.conf"),
];

fn nome_da_liga(id: &str) -> &str {
    let achada = LIGAS.iter().chain(&LIGAS_DO_THEO).find(|l| l.id == id);
    achada.map_or(if id == "outra" { "Outros campeonatos" } else { id }, |l| l.nome)
}

/// Mudou o teste no passado: subir para refazer.
const HIST_V: i64 = 1;
const HIST_REFAZER: i64 = 7 * DIA;
/// Segundos que precisam sobrar na rodada para refazer o teste no passado.
const HIST_TEMPO_MIN: f64 = 240.0;
/// Depois disto o jogo acabou (o fechamento e o placar existem).
const FIM_JOGO: i64 = 3 * crate::tempo::HORA;
/// Sem placar por tantos dias, a aposta é anulada.
const ANULAR_DIAS: i64 = 10;
const CDI_PADRAO: f64 = 0.149;
const PADRAO: &str = "valor3";
/// A principal das contas que seguem o Theo.
const DO_THEO: &str = "bdm";
const PENDENTES_MAX: usize = 40;
const CHAVE_ODDSPAPI: &str = "ODDSPAPI_KEY";
/// O que o robô do intervalo publica (o ramo `intervalo` deste repositório).
const URL_INTERVALO: &str = "https://raw.githubusercontent.com/Alediov/orbita-testes/intervalo/intervalo.json";

/// A fonte da rodada, contando os pedidos de cada tipo.
pub struct Contada<'a> {
    fonte: &'a mut dyn Fonte,
    feitos: IndexMap<&'static str, i64>,
}

impl Contada<'_> {
    fn contar(&mut self, tipo: &'static str) {
        *self.feitos.entry(tipo).or_default() += 1;
    }

    pub fn arquivo(&mut self, url: &str, tipo: &'static str) -> Resposta<String> {
        self.contar(tipo);
        self.fonte.arquivo(url)
    }

    pub fn json(&mut self, url: &str, tipo: &'static str) -> Resposta<Value> {
        self.contar(tipo);
        self.fonte.json(url)
    }

    pub fn fdorg(&mut self, url: &str) -> Resposta<Value> {
        self.contar("fdorg");
        self.fonte.fdorg(url)
    }

    /// A resposta e quantos pedidos do mês ela gastou.
    pub fn oddspapi(&mut self, caminho: &str, params: &[(&str, Value)]) -> (Resposta<Value>, i64) {
        self.contar("oddspapi");
        self.fonte.oddspapi(caminho, params)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que o papel.py confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    hist: Option<Historico>,
    /// dia → eventos de apostas da versão padrão
    ev_dia: IndexMap<String, i64>,
    vivo: vivo::Estado,
    eventos: Vec<Evento>,
    cartoes: cartoes::Estado,
    banco_ev: evolucao::Guardado,
    evolucao: Option<crate::evolucao_series::Estado>,
}

/// O teste no passado, refeito uma vez por semana.
#[derive(Serialize, Deserialize)]
struct Historico {
    v: i64,
    em: i64,
    de: i64,
    ate: i64,
    versoes: IndexMap<String, Resumo>,
    info: Value,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a Evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
    /// os arquivos de config/bdm/
    pub bdm: Vec<Value>,
    /// os nomes das chaves que a rodada tem
    pub chaves: Vec<String>,
}

pub struct Resultado {
    /// O `apostas.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

pub fn rodar(e: Entrada<'_>, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, exemplo, cdi, bdm, chaves } = e;
    let (mut log, mut erros) = (vec![], vec![]);
    let mut fonte = Contada { fonte, feitos: IndexMap::new() };
    let tem_chave = chaves.iter().any(|c| c == CHAVE_ODDSPAPI);

    // ------------------------------------------------------------------ o teste no passado e a Evolução
    let jogos = refazer_passado(&mut est.hist, &mut fonte, agora, relogio, &mut log, &mut erros)?;
    est.banco_ev.atualizar(&mut fonte, agora, &jogos, &mut log, &mut erros);
    let banco = Banco::novo(&est.banco_ev, exemplo);
    let evolucao = evolucao::avancar(&mut est.evolucao, &banco, (agora, exemplo), cdi, &mut log);

    // ------------------------------------------------------------------ ao vivo
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    let v = &mut est.vivo;
    let contas = if tem_chave {
        let mut contas = abrir_contas(v, agora, &mut ev);
        vivo::Vivo {
            fonte: &mut fonte,
            v,
            agora,
            contas: &mut contas,
            ev: &mut ev,
            ev_dia: &mut est.ev_dia,
            log: &mut log,
            erros: &mut erros,
            palpites: &bdm,
            lidos: vivo::Lidos::default(),
        }
        .rodar();
        for c in &mut contas {
            c.virar(agora, &mut ev);
            c.marcar(agora);
        }
        v.sem_chave = None;
        Some(contas)
    } else {
        v.sem_chave = Some(true);
        log.push("  apostas: falta a chave gratuita da OddsPapi (ODDSPAPI_KEY); só o teste no passado".into());
        // a chave sumiu depois de começar: as contas ficam paradas onde estavam
        let inicio = v.inicio.unwrap_or(agora);
        (!v.contas.is_empty())
            .then(|| VERSOES.iter().map(|x| Conta::nova(x, inicio, v.contas.get(x.id).cloned())).collect())
    };
    let v = &est.vivo;

    // ------------------------------------------------------------------ os cartões no intervalo e o ranking
    let tem_fdorg = chaves.iter().any(|c| c == cartoes::CHAVE_FDORG);
    cartoes::coletar(&mut est.cartoes, &mut fonte, (agora, tem_fdorg), relogio, &mut log, &mut erros);
    let robo = cartoes::Robo::ler(fonte.json(URL_INTERVALO, "raw").ok());
    est.cartoes.apostar_no_intervalo(&robo);
    let d0 = dia_de(agora - 10 * DIA);
    est.ev_dia.retain(|d, _| *d >= d0);
    let ranking = concurso::resumo(&v.concurso, &banco);

    // ------------------------------------------------------------------ a saída
    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let vazios = Palpites::default();
    let theo = v.theo.as_ref().unwrap_or(&vazios);
    let ao_vivo = |c: &Conta| {
        let mut curva = c.e.curva.clone();
        curva.extra = c.extra(v.casa_usada().map(|x| x.1).filter(|_| tem_chave));
        curva.extra.extend(theo.resumo(c));
        curva
    };
    let curvas: Option<Vec<_>> = contas.as_ref().map(|cs: &Vec<Conta>| cs.iter().map(ao_vivo).collect());
    let versoes: Vec<Value> = VERSOES
        .iter()
        .enumerate()
        .map(|(k, x)| {
            let conta = curvas.as_ref().map(|cs| cs[k].resumo().com_metricas(cdi, ano));
            let passado = est.hist.as_ref().filter(|_| !x.so_ao_vivo()).and_then(|h| h.versoes.get(x.id)).cloned();
            let mut out = json!({"id": x.id, "nome": x.nome, "frase": x.frase, "risco": x.risco, "alav": 1,
                "grupo": x.grupo, "aoVivo": conta, "historico": passado.map(|h| h.com_metricas(cdi, ano))});
            if x.so_ao_vivo() {
                out["soAoVivo"] = json!(true);
            }
            out
        })
        .collect();
    let eventos = ev.em_ordem();
    let info = est.hist.as_ref().map_or(&Value::Null, |h| &h.info);
    let contas = contas.as_deref().unwrap_or_default();
    let saida = json!({
        "frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": PADRAO, "versoes": versoes,
        "eventos": eventos, "itens": pendentes(contas), "avisos": avisos(tem_chave, info),
        "config": config(v, theo, info, agora, tem_chave, &fonte.feitos), "erros": erros,
        "cartoes": est.cartoes.resumo(agora, &robo), "evolucao": evolucao, "concurso": ranking,
        "_arquivos": {"theo.json": theo.placar(contas, agora)},
    });
    if tem_chave && let Some(curvas) = curvas {
        // o estado leva os números próprios de cada conta, como a saída
        for (c, curva) in contas.iter().zip(curvas) {
            let mut e = c.e.clone();
            e.curva = curva;
            est.vivo.contas.insert(c.v.id.into(), e);
        }
    }
    est.eventos = eventos;
    Ok(Resultado { saida, estado: est, log })
}

/// Refaz o teste no passado, se é hora. Devolve os jogos baixados.
fn refazer_passado(
    hist: &mut Option<Historico>,
    fonte: &mut Contada<'_>,
    agora: i64,
    relogio: &mut dyn Relogio,
    log: &mut Vec<String>,
    erros: &mut Vec<String>,
) -> Resposta<Vec<conta::Jogo>> {
    if hist.as_ref().is_some_and(|h| h.v == HIST_V && agora - h.em < HIST_REFAZER) {
        return Ok(vec![]);
    }
    if relogio.restante() < HIST_TEMPO_MIN {
        let resta = relogio.restante();
        log.push(format!("  apostas: pouco tempo na rodada ({resta:.0} s); o teste no passado fica para a próxima"));
        return Ok(vec![]);
    }
    let (jogos, info) = match planilhas::baixar(fonte, agora, planilhas::TEMPORADAS, log, erros) {
        Ok(x) => x,
        Err(e) if hist.is_none() => return Err(e), // nada para mostrar: fica o arquivo anterior, se houver
        Err(e) => {
            erros.push(format!("teste no passado: {e}"));
            log.push(format!("  apostas: teste no passado não refeito ({e}); fica o anterior"));
            return Ok(vec![]);
        }
    };
    let Some(primeiro) = jogos.first() else {
        erros.push("as planilhas vieram sem jogos".into());
        return Ok(jogos);
    };
    let de = primeiro.inicio - DIA; // a curva parte de 1.000 na véspera do primeiro jogo
    let versoes = planilhas::simular_passado(&jogos, de, agora);
    log.push(format!(
        "  apostas: teste no passado refeito ({} jogos, {} a {})",
        jogos.len(),
        dia_de(de),
        dia_de(agora)
    ));
    *hist = Some(Historico { v: HIST_V, em: agora, de, ate: agora, versoes, info });
    Ok(jogos)
}

/// As contas ao vivo, do estado; uma versão nova começa na rodada em que aparece.
fn abrir_contas(v: &mut vivo::Estado, agora: i64, ev: &mut Eventos) -> Vec<Conta> {
    let inicio = *v.inicio.get_or_insert(agora);
    let primeira = v.contas.is_empty();
    if primeira {
        let texto = "Começou o acompanhamento ao vivo pela OddsPapi: até 8 jogos por dia, começando pelo Brasileirão.";
        ev.add(agora, "aviso", texto.into(), None);
    }
    let abrir = |x: &'static conta::Versao| {
        let guardada: Option<conta::Estado> = v.contas.get(x.id).cloned();
        let mut c = Conta::nova(x, if primeira { inicio } else { agora }, guardada);
        c.datar_recortes(agora);
        c
    };
    VERSOES.iter().map(abrir).collect()
}

/// As apostas esperando o placar: uma linha por seleção, com as versões que apostaram.
fn pendentes(contas: &[Conta]) -> Vec<Value> {
    let mut linhas: IndexMap<(&str, regras::Mk, usize), (&conta::Aposta, Vec<&str>)> = IndexMap::new();
    for c in contas {
        for ap in &c.e.abertas {
            linhas.entry((&ap.j, ap.mk, ap.s)).or_insert((ap, vec![])).1.push(c.v.id);
        }
    }
    let mut linhas: Vec<_> = linhas.into_values().collect();
    linhas.sort_by_key(|x| x.0.i);
    let linha = |(ap, versoes): &(&conta::Aposta, Vec<&str>)| {
        json!({"jogo": ap.jogo, "liga": nome_da_liga(&ap.l), "inicio": ap.i, "selecao": ap.sel, "odd": ap.o,
            "justa": arred(1.0 / ap.p, 3), "valor": ap.v, "casa": ap.c, "versoes": versoes})
    };
    linhas.iter().take(PENDENTES_MAX).map(linha).collect()
}

fn avisos(tem_chave: bool, info: &Value) -> Vec<String> {
    let mut out: Vec<String> = textos::AVISOS.iter().map(|a| (*a).into()).collect();
    if !tem_chave {
        let sem = "O acompanhamento ao vivo está parado: falta a chave gratuita da OddsPapi (o Alediov cria a conta, sem \
                   cartão, e põe a chave no segredo ODDSPAPI_KEY deste repositório). Por enquanto, só o teste no passado.";
        out.insert(0, sem.into());
    }
    let pinnacle = info["justaPinnacle"].as_f64().unwrap_or(1.0);
    if leitura::cheio(&info["jogos"]) && pinnacle < 0.9 {
        out.push(format!(
            "Em {} dos jogos do teste no passado as planilhas não tinham as odds da Pinnacle; neles a chance justa veio da média das casas, que é menos precisa.",
            pct_br(1.0 - pinnacle, 0)
        ));
    }
    out
}

fn config(
    v: &vivo::Estado,
    theo: &Palpites,
    info: &Value,
    agora: i64,
    tem_chave: bool,
    pedidos: &IndexMap<&'static str, i64>,
) -> Value {
    let situacao = if tem_chave {
        "ligado"
    } else if v.contas.is_empty() {
        "falta a chave gratuita da OddsPapi"
    } else {
        "parado: falta a chave gratuita da OddsPapi (as contas ficam onde estavam)"
    };
    json!({
        "frequencia": "a cada 6 h", "moeda": "R$", "unidade": "R$ fictícios", "saldoInicial": "1.000 = saldo fictício",
        "esporte": "futebol", "ligas": LIGAS.each_ref().map(|l| l.nome),
        "metodo": "potência (odds da Pinnacle sem a margem)", "faixaOdds": [1.5, 4.0],
        "apostaFixa": arred(APOSTA_FIXA * CAPITAL, 2), "kelly": {"fracao": KELLY_FRACAO, "maximo": KELLY_MAX},
        "gratis": {"valor": GRATIS_VALOR, "faixa": GRATIS_FAIXA, "porSemana": 1},
        "horaAposta": format!(
            "{} h antes do jogo (ou o último preço até {} h antes)", mercados::ANTES_H, mercados::ULTIMO_H
        ),
        "aoVivo": situacao,
        "fonteSoft": v.casa_usada().map(|(id, nome)| format!("{nome} ({id})")),
        "softDescartadas": v.casas_descartadas(),
        "orcamento": v.orcamento(agora, tem_chave),
        "campeonatosAoVivo": v.campeonatos(),
        "historico": info,
        "pedidosRodada": pedidos,
        "bdm": {"aposta": arred(APOSTA_THEO * CAPITAL, 2),
            "mercados": ["1X2", "mais/menos de 2,5 gols", "dupla chance", "empate anula", "ambas marcam"],
            "fonte": "config/bdm/<data>.json (palpites extraídos no repositório do app)",
            "desde": theo.desde,
            "historico": {"fonte": "football-data.co.uk", "jogosEmCasa": theo::HIST_N, "jogosFora": theo::HIST_N,
                "confrontos": theo::HIST_H2H, "pesoDaMedia": theo::HIST_PESO, "minimo": theo::HIST_MIN}},
    })
}
