//! O resumo que o Órbita 2.0 baixa (app; formato em FORMATO.md, "O resumo para o app"): lê o que as
//! rodadas gravaram nos ramos `papel` e `mercado` e devolve cada versão ao vivo já classificada, o Placar, o cemitério,
//! as campeãs da Evolução e o CDI.

mod copia;
mod evolucao;
mod medidas;
mod pools;
mod pronto;
mod reais;
mod seguir;

use crate::num::{arred, decrescente};
use copia::Mercado;
use evolucao::Evolucao;
use indexmap::IndexMap;
use medidas::{Conta, Estimativa, Ponto, Referencias, Trecho, cemiterio, nivel_risco, semaforo, semana};
use pools::Pool;
use pronto::{Checklist, Condicao, Fora, Janelas, Partidas, checklist, exame, exame_apostas};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

const VERSAO: i64 = 1;
/// Os dias de série que vão para o gráfico.
const DIAS_GRAFICO: usize = 120;
const REGUA: &str = "Referência";
const FORMAS: [&str; 11] =
    ["cofres", "funding", "robos", "bolsa", "looping", "opcoes", "pools", "memes", "apostas", "previsao", "amanha"];
const COM_EVOLUCAO: [&str; 8] = ["cofres", "funding", "opcoes", "previsao", "apostas", "looping", "pools", "memes"];
const SITUACOES: [&str; 4] = ["pronto", "quase", "teste", "cemiterio"];

#[derive(Deserialize)]
struct Indice {
    agora: Option<i64>,
    #[serde(rename = "ref", default)]
    referencias: Referencias,
    #[serde(default)]
    formas: IndexMap<String, NoIndice>,
}

#[derive(Deserialize)]
struct NoIndice {
    arquivo: Option<String>,
    #[serde(default = "sim")]
    ok: bool,
}

fn sim() -> bool {
    true
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Forma {
    nome: Option<String>,
    agora: Value,
    frase: Value,
    padrao: Value,
    versoes: Vec<Versao>,
    pools: Vec<Pool>,
    /// O teste fora da amostra dos Cofres.
    passado: Option<Passado>,
    /// O do Funding.
    fora_da_amostra: Option<ForaDaAmostra>,
    evolucao: Option<Evolucao>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Versao {
    id: String,
    nome: String,
    grupo: Option<String>,
    risco: Option<String>,
    alav: Option<f64>,
    medida: Option<String>,
    /// O id da pool; no Looping, os dados dela.
    pool: Option<Value>,
    sem_dados: Value,
    aproximado: Option<bool>,
    ao_vivo: Option<Conta>,
    historico: Option<Historico>,
    partidas: Option<Partidas>,
}

#[derive(Deserialize)]
struct Historico {
    janelas: Option<Janelas>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Passado {
    resultado: Option<Resultado>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Resultado {
    contas: HashMap<String, Conta>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ForaDaAmostra {
    regras: Vec<Regra>,
}

#[derive(Deserialize)]
struct Regra {
    id: String,
    conta: Option<Conta>,
}

/// O que uma versão mostra ao vivo.
struct Vivo {
    t: Trecho,
    e: Option<Estimativa>,
    sharpe: Option<f64>,
    semaforo: &'static str,
    risco: String,
    /// Na frente do CDI no período.
    frente: bool,
    aproximado: bool,
}

/// Uma versão na lista do app.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Linha {
    forma: String,
    nome_forma: String,
    id: String,
    nome: String,
    grupo: Option<String>,
    situacao: &'static str,
    selo: &'static str,
    passam: usize,
    total: usize,
    condicoes: Vec<Condicao>,
    dias: Option<i64>,
    cedo: Option<bool>,
    periodo: Option<f64>,
    mes: Option<f64>,
    faixa_mes: Option<[f64; 2]>,
    ano: Option<f64>,
    retorno: f64,
    queda: f64,
    n_liq: i64,
    semaforo: &'static str,
    risco: String,
    frente: bool,
    aproximado: bool,
    placar: bool,
    semana: Option<f64>,
    ordem: f64,
    sharpe: Option<f64>,
    serie: Vec<Ponto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cemiterio: Option<Cemiterio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pool: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    carteiras: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    partidas: Option<DasPartidas>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reais: Option<reais::EmReais>,
    /// a série inteira, para as contas daqui
    #[serde(skip)]
    pts: Vec<Ponto>,
}

/// Começando em cada dia do passado, 30 dias de cada vez.
#[derive(Serialize)]
struct DasPartidas {
    n: i64,
    vence: i64,
    mediana: f64,
    pior: f64,
    melhor: f64,
}

#[derive(Serialize)]
struct Cemiterio {
    tipo: &'static str,
    motivo: String,
}

fn seis(x: f64) -> f64 {
    arred(x, 6)
}

/// A série para o gráfico: os últimos dias, com 2 casas.
fn curta(pts: &[Ponto]) -> Vec<Ponto> {
    pts[pts.len().saturating_sub(DIAS_GRAFICO)..].iter().map(|(d, v)| (d.clone(), arred(*v, 2))).collect()
}

/// De quem é a linha: a forma, a versão e se ela disputa o Placar.
struct Quem {
    forma: String,
    nome_forma: String,
    id: String,
    nome: String,
    grupo: Option<String>,
    placar: bool,
}

impl Linha {
    fn nova(quem: Quem, v: Vivo, ck: Checklist, cdi_ano: f64) -> Self {
        let cem = if quem.placar { cemiterio(&v.t, cdi_ano) } else { None };
        let e = v.e.as_ref();
        let p = e.and_then(|e| e.projecao.as_ref());
        // quem já tem estimativa ao mês fica sempre na frente de quem só tem o período
        let ordem = p.map_or_else(|| e.map_or(v.t.retorno, |e| e.periodo) - 100.0, |p| p.mes);
        Linha {
            forma: quem.forma,
            nome_forma: quem.nome_forma,
            id: quem.id,
            nome: quem.nome,
            grupo: quem.grupo,
            situacao: match (&cem, ck.selo) {
                (Some(_), _) => "cemiterio",
                (None, "ainda") => "teste",
                (None, selo) => selo,
            },
            selo: ck.selo,
            passam: ck.passam,
            total: ck.total,
            condicoes: ck.itens,
            dias: e.map(|e| e.dias),
            cedo: e.map(Estimativa::cedo),
            periodo: e.map(|e| seis(e.periodo)),
            mes: p.map(|p| seis(p.mes)),
            faixa_mes: p.map(|p| p.faixa_mes.map(seis)),
            ano: p.map(|p| seis(p.ano)),
            retorno: seis(v.t.retorno),
            queda: seis(v.t.queda),
            n_liq: v.t.n_liq,
            semaforo: v.semaforo,
            risco: v.risco,
            frente: v.frente,
            aproximado: v.aproximado,
            placar: quem.placar,
            semana: semana(&v.t.pts).map(seis),
            ordem: seis(ordem),
            sharpe: v.sharpe.map(seis),
            serie: curta(&v.t.pts),
            cemiterio: cem.map(|(tipo, motivo)| Cemiterio { tipo, motivo }),
            pool: None,
            carteiras: None,
            partidas: None,
            reais: None,
            pts: v.t.pts,
        }
    }
}

impl Conta {
    /// O retorno da conta de um teste fora da amostra.
    fn fora(conta: Option<&Conta>) -> Fora {
        match conta.filter(|c| !c.serie.is_empty()) {
            Some(c) => Fora::Retorno(c.trecho().retorno),
            None => Fora::SemResultado,
        }
    }
}

impl Forma {
    fn fora(&self, id: &str) -> Fora {
        if let Some(p) = &self.passado {
            return Conta::fora(p.resultado.as_ref().and_then(|r| r.contas.get(id)));
        }
        let regras = self.fora_da_amostra.iter().flat_map(|f| &f.regras);
        regras.into_iter().find(|r| r.id == id).map_or(Fora::NaoTem, |r| Conta::fora(r.conta.as_ref()))
    }

    fn pool(&self, v: &Versao) -> Option<&Pool> {
        let id = v.pool.as_ref()?.as_str()?;
        self.pools.iter().find(|p| p.id == id)
    }

    /// As réguas, as contas medidas em moeda, as sem dados e as pools só observadas ficam fora.
    fn entra_no_placar(&self, v: &Versao) -> bool {
        let em_moeda = |m: &Option<String>| matches!(m.as_deref(), Some("ether" | "btc"));
        v.grupo.as_deref() != Some(REGUA)
            && !em_moeda(&v.medida)
            && !tem(&v.sem_dados)
            && !self.pool(v).is_some_and(|p| em_moeda(&p.medida) || p.observado)
    }

    fn nome_da_versao(&self, v: &Versao) -> String {
        match self.pool(v).filter(|_| self.pools.len() > 1) {
            Some(p) => format!("{} · {}", v.nome, p.nome_curto()),
            None => v.nome.clone(),
        }
    }
}

/// O valor existe e não é falso, zero nem vazio.
fn tem(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => false,
        Value::String(s) => !s.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::Bool(true) => true,
    }
}

impl Versao {
    /// As apostas são em reais, e algumas contas do Looping e das Pools são medidas na própria moeda.
    fn em_dolar(&self, forma: &str, pool: Option<&Pool>) -> bool {
        let em_moeda = |m: &Option<String>| matches!(m.as_deref(), Some("ether" | "btc"));
        forma != "apostas" && !em_moeda(&self.medida) && !pool.is_some_and(|p| em_moeda(&p.medida))
    }

    fn vivo(&self, cdi_mes: f64) -> Option<Vivo> {
        let a = self.ao_vivo.as_ref()?;
        let t = a.trecho();
        let mut e = Estimativa::nova(&t.pts, t.retorno);
        if let Some(m) = &a.metricas {
            e = e.map(|e| e.com_metricas(m));
        }
        let risco = self.risco.clone();
        Some(Vivo {
            sharpe: a.metricas.as_ref().and_then(|m| m.sharpe),
            semaforo: semaforo(e.as_ref(), cdi_mes, true),
            risco: risco.unwrap_or_else(|| nivel_risco(t.queda, t.n_liq, self.alav.unwrap_or(1.0)).into()),
            frente: a.metricas.as_ref().is_some_and(|m| m.vence_cdi),
            aproximado: self.aproximado == Some(true) || a.aproximado == Some(true),
            t,
            e,
        })
    }
}

/// As formas do ramo `papel`, na ordem do app (as que ele não conhece vão no fim).
fn em_ordem(formas: &IndexMap<String, Forma>) -> Vec<(&str, &Forma)> {
    let novas = formas.keys().map(String::as_str).filter(|k| !FORMAS.contains(k));
    let todas = FORMAS.into_iter().chain(novas).filter_map(|k| Some((k, formas.get(k)?)));
    todas.filter(|(_, f)| !f.versoes.is_empty()).collect()
}

fn ler<T: DeserializeOwned>(caminho: &Path) -> Result<T, Box<dyn Error>> {
    let arquivo = File::open(caminho).map_err(|e| format!("{}: {e}", caminho.display()))?;
    Ok(serde_json::from_reader(BufReader::new(arquivo)).map_err(|e| format!("{}: {e}", caminho.display()))?)
}

/// O resumo das pastas dos ramos (sem a do `mercado`, sai sem o copy trading).
pub fn resumo(papel: &Path, mercado: Option<&Path>) -> Result<Value, Box<dyn Error>> {
    let indice: Indice = ler(&papel.join("indice.json"))?;
    let mut formas = IndexMap::new();
    let mut evolucao = Evolucao::default();
    for (k, i) in &indice.formas {
        let Some(caminho) = i.arquivo.as_ref().map(|a| papel.join(a)).filter(|a| a.exists()) else { continue };
        if k == "evolucao" {
            evolucao = ler(&caminho)?;
        } else {
            formas.insert(k.clone(), ler::<Forma>(&caminho)?);
        }
    }
    let mercado = mercado.map(|m| m.join("resumo.json")).filter(|m| m.exists());
    let mercado: Option<Mercado> = mercado.map(|m| ler(&m)).transpose()?;
    Ok(montar(&indice, &formas, &evolucao, mercado.as_ref()))
}

fn montar(indice: &Indice, formas: &IndexMap<String, Forma>, evolucao: &Evolucao, mercado: Option<&Mercado>) -> Value {
    let cdi = indice.referencias.cdi();
    let mut linhas = vec![];
    let mut cabecalhos = serde_json::Map::new();
    if let Some(m) = mercado.filter(|m| !m.carteiras.is_empty()) {
        cabecalhos.insert(
            "copia".into(),
            json!({"nome": "Copy trading", "arquivo": "resumo.json", "ramo": "mercado", "agora": m.agora}),
        );
        linhas.extend(m.linhas(&indice.referencias));
    }
    for (k, f) in em_ordem(formas) {
        let nome = f.nome.as_deref().unwrap_or(k);
        let i = &indice.formas[k];
        cabecalhos.insert(
            k.into(),
            json!({"nome": nome, "arquivo": i.arquivo, "ramo": "papel", "agora": f.agora, "ok": i.ok,
                   "frase": f.frase, "padrao": f.padrao}),
        );
        for v in &f.versoes {
            let Some(vivo) = v.vivo(cdi.mes) else { continue };
            let extra = v.ao_vivo.as_ref().and_then(|a| a.extra.as_ref());
            let sorte = if k == "apostas" {
                extra.filter(|x| x.ganho_gratis.unwrap_or(0.0) == 0.0).map(exame_apostas)
            } else {
                vivo.e.as_ref().map(|e| exame(e.dias, vivo.sharpe))
            };
            let janelas = v.historico.as_ref().and_then(|h| h.janelas.as_ref());
            let ck = checklist(
                &k,
                vivo.e.as_ref(),
                &vivo.t,
                vivo.semaforo,
                (janelas, v.partidas.as_ref()),
                &f.fora(&v.id),
                sorte,
            );
            let quem = Quem {
                forma: k.into(),
                nome_forma: nome.into(),
                id: v.id.clone(),
                nome: f.nome_da_versao(v),
                grupo: v.grupo.clone(),
                placar: f.entra_no_placar(v),
            };
            let partidas = v.partidas.as_ref().map(|p| DasPartidas {
                n: p.n,
                vence: p.vence,
                mediana: p.mediana,
                pior: p.pior.retorno,
                melhor: p.melhor.retorno,
            });
            let reais = v.em_dolar(k, f.pool(v)).then(|| reais::em_reais(&vivo.t, &indice.referencias)).flatten();
            linhas.push(Linha { pool: v.pool.clone(), partidas, reais, ..Linha::nova(quem, vivo, ck, cdi.ano) });
        }
    }
    let contagem: serde_json::Map<String, Value> = SITUACOES
        .iter()
        .map(|s| ((*s).into(), linhas.iter().filter(|x| x.placar && x.situacao == *s).count().into()))
        .collect();
    let dos_ramos = std::iter::once(("evolucao.json".to_string(), "papel", Some(evolucao)))
        .chain(std::iter::once(("resumo.json".into(), "mercado", mercado.and_then(|m| m.evolucao.as_ref()))))
        .chain(
            COM_EVOLUCAO
                .iter()
                .map(|k| (format!("{k}.json"), "papel", formas.get(*k).and_then(|f| f.evolucao.as_ref()))),
        );
    json!({
        "v": VERSAO, "agora": indice.agora.unwrap_or(0), "agoraCopia": mercado.map(|m| &m.agora),
        "cdi": {"ano": seis(cdi.ano), "mes": seis(cdi.mes)},
        "formas": cabecalhos,
        "placar": placar(&linhas),
        "contagem": contagem,
        "seguir": seguir::seguir(&linhas, &indice.referencias),
        "evolucao": evolucao::campeas(dos_ramos.filter_map(|(a, r, e)| Some((a, r, e?)))),
        "versoes": linhas,
    })
}

/// A melhor versão de cada forma, do maior % ao mês para o menor.
fn placar(linhas: &[Linha]) -> Vec<Value> {
    let mut melhor: IndexMap<&str, &Linha> = IndexMap::new();
    for x in linhas.iter().filter(|x| x.placar) {
        let m = melhor.entry(&x.forma).or_insert(x);
        if x.ordem > m.ordem {
            *m = x;
        }
    }
    let mut melhores: Vec<_> = melhor.into_values().collect();
    melhores.sort_by(|a, b| decrescente(a.ordem, b.ordem));
    melhores.into_iter().map(|x| json!({"forma": x.forma, "id": x.id})).collect()
}

#[cfg(test)]
impl Linha {
    /// Uma versão do Placar só com a série.
    fn de_teste(forma: &str, id: &str, pts: Vec<Ponto>) -> Self {
        let retorno = pts[pts.len() - 1].1 / 1000.0 - 1.0;
        let t = Trecho { pts, retorno, queda: 0.0, ops: 1, n_liq: 0 };
        let ck = checklist(forma, None, &t, "cedo", (None, None), &Fora::NaoTem, None);
        let quem = Quem {
            forma: forma.into(),
            nome_forma: forma.into(),
            id: id.into(),
            nome: id.into(),
            grupo: None,
            placar: true,
        };
        let e = Estimativa::nova(&t.pts, retorno);
        let vivo =
            Vivo { t, e, sharpe: None, semaforo: "cedo", risco: "baixo".into(), frente: true, aproximado: false };
        Linha::nova(quem, vivo, ck, 0.12)
    }
}
