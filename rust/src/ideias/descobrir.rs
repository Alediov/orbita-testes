//! Os canais parecidos com os seguidos (tools/ideias/descobrir.py), uma vez por semana. Só sugere: seguir ou dispensar é
//! no app.
//!
//! Os candidatos vêm dos canais em destaque nos seguidos, da busca do YouTube e dos @ citados nas descrições. A nota
//! junta o quanto os títulos se parecem com os de algum seguido, a frequência e por quantos caminhos o canal veio.

use super::pagina::{Visto, canais, dados_iniciais, id_do_canal};
use super::texto::{cortar, dobrar, regex};
use super::{Canal, Config, Fontes, Log, Pasta, feeds};
use crate::hl::na_url;
use crate::num::{arred, arred_int, decrescente, menor, primeiro_maior, soma};
use crate::tempo::{DIA, instante_iso, iso_utc};
use indexmap::{IndexMap, IndexSet};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const VERSAO: i64 = 1;
const MAX_CANDIDATOS: usize = 60;
const MAX_SUGESTOES: usize = 12;
const POR_BUSCA: usize = 12;
const NOTA_MIN: i64 = 30;
const SEM_POSTAR_DIAS: f64 = 60.0;
const GUARDAR_VISTOS: usize = 400;

/// Palavras que não dizem o assunto de um título.
static PARADAS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "a o as os um uma uns umas de da do das dos em na no nas nos por para pra com sem que se e ou mas como mais menos \
     muito muita muitos muitas seu sua seus suas meu minha voce voces ele ela eles elas isso esse essa este esta aqui \
     ali ja nao sim ate sobre entre quando onde porque pq tudo todo toda todos todas cada novo nova novos novas vai vou \
     ser ter fazer faz fiz tem foi sao esta estao era hoje agora dia dias ano anos mes video videos canal parte the and \
     for with your you this that from what how why are was not but all new now get got just one two three live ao vivo \
     shorts short reais real"
        .split_whitespace()
        .collect()
});
/// As palavras que mostram que um título está em português.
static PT: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "de que nao para com uma os no se na por mais as dos como mas ao das tem seu sua ou ja quando muito nos ja esta eu \
     tambem so pelo pela ate isso ela entre depois sem mesmo aos ter seus quem nas me esse eles voce essa num nem suas \
     meu minha numa pelos elas qual nos lhe deles essas esses pelas este dele tu te voces como ganhar dinheiro renda \
     gratis"
        .split_whitespace()
        .collect()
});

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Origem {
    Destaque,
    Citado,
    Busca,
}

impl Origem {
    const TODAS: [Self; 3] = [Self::Destaque, Self::Citado, Self::Busca];

    fn nome(self) -> &'static str {
        match self {
            Self::Destaque => "destaque",
            Self::Citado => "citado",
            Self::Busca => "busca",
        }
    }

    /// Destaque e citação valem mais que a busca.
    fn peso(self) -> f64 {
        match self {
            Self::Destaque => 1.0,
            Self::Citado => 0.9,
            Self::Busca => 0.5,
        }
    }
}

fn palavras(texto: &str) -> Vec<String> {
    let t = dobrar(texto);
    let todas = regex!("[a-z0-9]+").find_iter(&t).map(|m| m.as_str());
    let vale = |p: &&str| p.len() >= 4 && !PARADAS.contains(p) && !p.bytes().all(|b| b.is_ascii_digit());
    todas.filter(vale).map(Into::into).collect()
}

/// A fração das palavras dos títulos que são do português.
fn portugues(titulos: &[String]) -> f64 {
    let titulos: Vec<String> = titulos.iter().map(|t| dobrar(t)).collect();
    let ws: Vec<&str> = titulos.iter().flat_map(|t| regex!("[a-z]+").find_iter(t).map(|m| m.as_str())).collect();
    let pt = ws.iter().filter(|w| PT.contains(*w)).count();
    if ws.is_empty() { 0.0 } else { pt as f64 / ws.len() as f64 }
}

type Vetor = IndexMap<String, f64>;

/// O peso de cada palavra pela raridade dela entre os títulos vistos nesta rodada.
struct Corpus {
    titulos: f64,
    em: HashMap<String, usize>,
}

impl Corpus {
    fn novo<'a>(titulos: impl Iterator<Item = &'a String>) -> Self {
        let (mut n, mut em) = (0, HashMap::new());
        for t in titulos {
            n += 1;
            for p in palavras(t).into_iter().collect::<HashSet<_>>() {
                *em.entry(p).or_default() += 1;
            }
        }
        Corpus { titulos: n.max(1) as f64, em }
    }

    fn vetor(&self, ws: Vec<String>) -> Vetor {
        let mut v = Vetor::new();
        for w in ws {
            *v.entry(w).or_default() += 1.0;
        }
        for (w, k) in &mut v {
            *k *= (1.0 + self.titulos / (1 + self.em.get(w).unwrap_or(&0)) as f64).ln();
        }
        v
    }
}

fn cosseno(a: &Vetor, b: &Vetor) -> f64 {
    let tamanho = |x: &Vetor| soma(x.values().map(|v| v * v)).sqrt();
    let junto = soma(a.iter().map(|(w, v)| v * b.get(w).unwrap_or(&0.0)));
    let (na, nb) = (tamanho(a), tamanho(b));
    if na == 0.0 || nb == 0.0 { 0.0 } else { junto / (na * nb) }
}

/// As 3 palavras mais típicas dos títulos de um canal.
fn tipicas(titulos: &[String], corpus: &Corpus) -> Vec<String> {
    let mut v: Vec<(String, f64)> =
        corpus.vetor(titulos.iter().flat_map(|t| palavras(t)).collect()).into_iter().collect();
    v.sort_by(|a, b| decrescente(a.1, b.1));
    v.into_iter().take(3).map(|(w, _)| w).collect()
}

fn chave(handle: &str, nome: &str) -> String {
    let base = dobrar(if handle.is_empty() { nome } else { handle });
    let limpa: String = base.chars().filter(char::is_ascii_alphanumeric).take(24).collect();
    if limpa.is_empty() { "canal".into() } else { limpa }
}

struct Candidato {
    canal: Visto,
    origens: IndexSet<Origem>,
    motivos: IndexSet<String>,
    /// quantas vezes veio por cada canal seguido
    de: HashMap<String, usize>,
    peso: f64,
}

/// O que já se sabe dos canais: os seguidos e os dispensados ficam de fora.
struct Procura {
    ids_fora: HashSet<String>,
    handles_fora: HashSet<String>,
    candidatos: IndexMap<String, Candidato>,
    fontes: IndexMap<Origem, usize>,
    erros: Vec<String>,
}

impl Procura {
    fn nova(config: &Config) -> Self {
        let cheios = |x: &&String| !x.is_empty();
        let seguidos = config.canais.iter().map(|c| (&c.channel_id, &c.handle));
        let todos: Vec<_> = seguidos.chain(config.dispensados.iter().map(|d| (&d.channel_id, &d.handle))).collect();
        Procura {
            ids_fora: todos.iter().filter_map(|x| x.0.as_ref()).filter(cheios).cloned().collect(),
            handles_fora: todos.iter().filter_map(|x| x.1.as_ref()).filter(cheios).map(|h| dobrar(h)).collect(),
            candidatos: IndexMap::new(),
            fontes: IndexMap::new(),
            erros: vec![],
        }
    }

    /// `lugar`: a posição nos resultados (na busca, quem vem antes vale mais); `de`: o canal seguido que levou até ele.
    fn anotar(&mut self, c: Visto, origem: Origem, motivo: String, de: Option<&str>, lugar: usize) {
        let handle = dobrar(&c.handle);
        let vazio = c.id.is_empty() && handle.is_empty();
        if vazio || self.ids_fora.contains(&c.id) || self.handles_fora.contains(&handle) {
            return;
        }
        let k = if c.id.is_empty() { format!("@{handle}") } else { c.id.clone() };
        let x = self.candidatos.entry(k).or_insert_with(|| Candidato {
            canal: Visto::default(),
            origens: IndexSet::new(),
            motivos: IndexSet::new(),
            de: HashMap::new(),
            peso: 0.0,
        });
        x.peso += origem.peso() * (1.0 - lugar.min(POR_BUSCA) as f64 / (2 * POR_BUSCA) as f64);
        if let Some(de) = de {
            *x.de.entry(de.into()).or_default() += 1;
        }
        let completar = |tem: &mut String, novo: String| {
            if tem.is_empty() {
                *tem = novo;
            }
        };
        completar(&mut x.canal.id, c.id);
        completar(&mut x.canal.handle, c.handle);
        completar(&mut x.canal.nome, c.nome);
        x.canal.inscritos = x.canal.inscritos.filter(|n| *n != 0).or(c.inscritos);
        x.origens.insert(origem);
        x.motivos.insert(motivo);
    }

    fn contar(&mut self, origem: Origem, n: usize) {
        *self.fontes.entry(origem).or_default() += n;
    }

    fn falhou(&mut self, onde: String, e: &str, log: &mut Log) {
        self.erros.push(format!("{onde}: {}", cortar(e, 120)));
        log.dizer(format!("{onde}: {e}"));
    }

    /// Os canais em destaque nos seguidos.
    fn em_destaque(&mut self, seguidos: &[Canal], fontes: &mut dyn Fontes, log: &mut Log) {
        for c in seguidos {
            let Some(h) = c.handle.as_deref().filter(|h| !h.is_empty()) else { continue };
            let mut outros = |url: String| -> Result<Vec<Visto>, String> {
                let mut v = canais(&dados_iniciais(&fontes.pagina(&url)?).unwrap_or_default());
                v.retain(|x| Some(&x.id) != c.channel_id.as_ref());
                Ok(v)
            };
            let h = na_url(h);
            // muitos canais não têm mais a aba "Canais": os em destaque ficam na página inicial
            let achados = outros(format!("https://www.youtube.com/@{h}/channels?hl=pt-BR&gl=BR"))
                .and_then(|v| if v.is_empty() { outros(pagina(&h)) } else { Ok(v) });
            let onde = format!("destaque {}", c.chave);
            match achados {
                Ok(achados) => {
                    self.contar(Origem::Destaque, achados.len());
                    log.dizer(format!("{onde}: {}", achados.len()));
                    for x in achados {
                        self.anotar(x, Origem::Destaque, format!("em destaque no {}", c.nome), Some(&c.chave), 0);
                    }
                }
                Err(e) => self.falhou(onde, &e, log),
            }
        }
    }

    fn buscar(&mut self, buscas: &IndexMap<String, (String, Option<String>)>, fontes: &mut dyn Fontes, log: &mut Log) {
        for (busca, de) in buscas.values() {
            let consulta = na_url(busca).replace("%20", "+");
            // sp: só canais
            let url =
                format!("https://www.youtube.com/results?search_query={consulta}&sp=EgIQAg%253D%253D&hl=pt-BR&gl=BR");
            let onde = format!("busca “{busca}”");
            match fontes.pagina(&url) {
                Ok(p) => {
                    let mut achados = canais(&dados_iniciais(&p).unwrap_or_default());
                    achados.truncate(POR_BUSCA);
                    self.contar(Origem::Busca, achados.len());
                    log.dizer(format!("{onde}: {}", achados.len()));
                    for (k, x) in achados.into_iter().enumerate() {
                        self.anotar(x, Origem::Busca, onde.clone(), de.as_deref(), k);
                    }
                }
                Err(e) => self.falhou(onde, &e, log),
            }
        }
    }

    /// Os canais citados nas descrições dos vídeos guardados.
    fn citados(&mut self, pasta: &Pasta, nomes: &IndexMap<&str, &str>) {
        for v in pasta.do_youtube() {
            let de = v.canal.as_str();
            // depois de uma letra é um e-mail
            for c in regex!(r"(?:^|[^\w.])@([A-Za-z0-9_.-]{3,40})").captures_iter(&v.descricao) {
                let h = c[1].trim_end_matches(['.', '-']);
                if h.len() < 3 {
                    continue;
                }
                let motivo = format!("citado num vídeo do {}", nomes.get(de).unwrap_or(&de));
                self.anotar(Visto { handle: h.into(), ..Default::default() }, Origem::Citado, motivo, Some(de), 0);
                self.contar(Origem::Citado, 1);
            }
            for c in regex!(r"youtube\.com/channel/(UC[\w-]{22})").captures_iter(&v.descricao) {
                let canal = Visto { id: c[1].into(), ..Default::default() };
                self.anotar(canal, Origem::Citado, "citado numa descrição".into(), Some(de), 0);
                self.contar(Origem::Citado, 1);
            }
        }
    }
}

fn pagina(handle: &str) -> String {
    format!("https://www.youtube.com/@{handle}?hl=pt-BR&gl=BR")
}

/// As buscas de cada seguido (sem elas, o foco e as palavras típicas dele) e as gerais, sem repetir.
fn buscas(config: &Config, titulos: &IndexMap<&str, Vec<String>>) -> IndexMap<String, (String, Option<String>)> {
    let corpus = Corpus::novo(titulos.values().flatten());
    let mut todas = vec![];
    for c in &config.canais {
        let mut bs = c.buscas.clone();
        if bs.is_empty() {
            let foco = c.assunto().split(['(', ';', ',']).next().unwrap_or("").trim();
            bs.extend((!foco.is_empty()).then(|| foco.to_string()));
            let tipicas = titulos.get(c.chave.as_str()).map_or(vec![], |t| tipicas(t, &corpus));
            bs.extend((tipicas.len() >= 2).then(|| tipicas.join(" ")));
        }
        todas.extend(bs.into_iter().take(3).map(|b| (b, Some(c.chave.clone()))));
    }
    todas.extend(config.buscas.iter().map(|b| (b.clone(), None)));
    let mut unicas = IndexMap::new();
    for x in todas {
        unicas.entry(dobrar(&x.0)).or_insert(x);
    }
    unicas
}

/// Um candidato com o feed dele.
struct Avaliado {
    c: Candidato,
    titulos: Vec<String>,
    datas: Vec<i64>,
}

/// Os vídeos do feed de um candidato, que fica com o id e o nome que faltavam (None: é um seguido ou dispensado).
fn feed_de(c: &mut Visto, p: &Procura, fontes: &mut dyn Fontes) -> Result<Option<Vec<feeds::DoCanal>>, String> {
    if c.id.is_empty() {
        let id = id_do_canal(&fontes.pagina(&pagina(&na_url(&c.handle)))?);
        let Some(id) = id.filter(|id| !p.ids_fora.contains(id)) else { return Ok(None) };
        c.id = id;
    }
    let (nome, videos) = feeds::do_canal(fontes, &c.id)?;
    if c.nome.is_empty() {
        c.nome = nome;
    }
    Ok(Some(videos))
}

fn avaliar(mut c: Candidato, p: &mut Procura, fontes: &mut dyn Fontes) -> Option<Avaliado> {
    let videos = feed_de(&mut c.canal, p, fontes).unwrap_or_else(|e| {
        let quem = if c.canal.handle.is_empty() { &c.canal.id } else { &c.canal.handle };
        p.erros.push(format!("feed {quem}: {}", cortar(&e, 120)));
        None
    })?;
    let datas = videos.iter().filter_map(|v| instante_iso(v.publicado.as_deref()?)).collect();
    Some(Avaliado { c, datas, titulos: videos.into_iter().map(|v| v.titulo).collect() })
}

/// O que ficou da descoberta anterior.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Anterior {
    em: Option<String>,
    canais: Vec<Sugerido>,
    /// channel_id → a 1ª vez que foi sugerido
    vistos: Option<IndexMap<String, Option<String>>>,
}

#[derive(Deserialize)]
struct Sugerido {
    channel_id: Option<String>,
    #[serde(rename = "primeiraVez")]
    primeira_vez: Option<String>,
}

/// A última descoberta tem `cada` dias ou mais?
pub fn precisa(sugestoes: &Value, cada: f64, agora: i64) -> bool {
    let em = sugestoes["em"].as_str().and_then(instante_iso);
    em.is_none_or(|em| (agora - em) as f64 >= (cada - 0.05) * DIA as f64)
}

/// Procura os canais parecidos e devolve o `sugestoes.json`.
pub fn rodada(pasta: &Pasta, config: &Config, fontes: &mut dyn Fontes, agora: i64, log: &mut Log) -> Value {
    let agora = agora / 1000 * 1000;
    let anterior: Anterior = serde_json::from_value(pasta.sugestoes.clone()).unwrap_or_default();
    let vistos = anterior.vistos.unwrap_or_default();
    let mut ja_sugeridos: HashMap<String, Option<String>> = HashMap::new();
    for c in anterior.canais {
        if let Some(id) = c.channel_id {
            ja_sugeridos.insert(id, c.primeira_vez.or_else(|| anterior.em.clone()));
        }
    }
    ja_sugeridos.extend(vistos.clone());

    let nomes: IndexMap<&str, &str> = config.canais.iter().map(|c| (c.chave.as_str(), c.nome.as_str())).collect();
    let mut titulos: IndexMap<&str, Vec<String>> = IndexMap::new();
    for v in pasta.do_youtube().filter(|v| !v.canal.is_empty()) {
        titulos.entry(&v.canal).or_default().push(v.titulo.clone());
    }

    let mut p = Procura::nova(config);
    p.em_destaque(&config.canais, fontes, log);
    let buscas = buscas(config, &titulos);
    p.buscar(&buscas, fontes, log);
    p.citados(pasta, &nomes);
    let conta = |o: Origem| format!("{} {}", o.nome(), p.fontes.get(&o).unwrap_or(&0));
    log.dizer(format!("{} candidatos ({})", p.candidatos.len(), Origem::TODAS.map(conta).join(", ")));

    // os que vieram por mais caminhos primeiro
    let quantos = p.candidatos.len();
    let mut ordem: Vec<Candidato> = std::mem::take(&mut p.candidatos).into_values().collect();
    ordem.sort_by(|a, b| decrescente(a.peso, b.peso).then_with(|| a.canal.nome.cmp(&b.canal.nome)));
    ordem.truncate(MAX_CANDIDATOS);
    let perfis: Vec<Avaliado> = ordem.into_iter().filter_map(|c| avaliar(c, &mut p, fontes)).collect();

    let corpus = Corpus::novo(titulos.values().flatten().chain(perfis.iter().flat_map(|x| &x.titulos)));
    let seguido = |c: &Canal| {
        let mut ws: Vec<String> =
            titulos.get(c.chave.as_str()).into_iter().flatten().flat_map(|t| palavras(t)).collect();
        // o foco e as buscas dizem o assunto: valem 3 vezes
        let assunto = palavras(&format!("{} {}", c.assunto(), c.buscas.join(" ")));
        (0..3).for_each(|_| ws.extend(assunto.iter().cloned()));
        (c.chave.clone(), corpus.vetor(ws))
    };
    let seguidos: IndexMap<String, Vetor> = config.canais.iter().map(seguido).collect();

    let idiomas = config.idiomas.as_deref().filter(|i| !i.is_empty());
    let tem = |x: &str| idiomas.is_some_and(|i| i.iter().any(|y| y == x));
    let so_portugues = (idiomas.is_none() || tem("pt")) && !tem("en");
    let (mut sem_postar, mut outro_idioma) = (0, 0);
    let (mut avaliados, mut achados) = (vec![], vec![]);
    for x in &perfis {
        let dias: Vec<f64> = x.datas.iter().map(|d| (agora - d) as f64 / 1000.0 / 86400.0).collect();
        let Some(ultimo) = dias.iter().copied().reduce(menor).filter(|d| *d <= SEM_POSTAR_DIAS) else {
            sem_postar += 1;
            continue;
        };
        let pt = portugues(&x.titulos);
        if so_portugues && pt < 0.06 {
            outro_idioma += 1;
            continue;
        }
        let videos30 = dias.iter().filter(|d| **d <= 30.0).count();
        let vetor = corpus.vetor(x.titulos.iter().flat_map(|t| palavras(t)).collect());
        // o seguido mais parecido; quem levou até ele desempata
        let sims = seguidos.iter().map(|(k, v)| (k, cosseno(&vetor, v)));
        let de = |k: &String| x.c.de.get(k).copied().unwrap_or(0).min(2) as f64;
        let perto = primeiro_maior(sims, |(k, s)| s + 0.06 * de(k));
        let sim = perto.map_or(0.0, |x| x.1);
        let perto = perto.map(|x| x.0);
        let nota = 45.0 * menor(1.0, sim / 0.22)
            + 20.0 * menor(1.0, videos30 as f64 / 8.0)
            + 15.0 * (1.0 - ultimo / 30.0).max(0.0)
            + 20.0 * menor(1.0, x.c.peso);
        let (nota, sim, canal) = (arred_int(nota), arred(sim, 3), &x.c.canal);
        avaliados.push((
            nota,
            json!({"nome": canal.nome, "nota": nota, "parecenca": sim, "perto": perto, "videos30": videos30,
                   "pt": arred(pt, 2), "peso": arred(x.c.peso, 2)}),
        ));
        let url = if canal.handle.is_empty() {
            format!("https://www.youtube.com/channel/{}", canal.id)
        } else {
            format!("https://www.youtube.com/@{}", canal.handle)
        };
        let primeira_vez = ja_sugeridos.get(&canal.id).cloned().flatten().unwrap_or_else(|| iso_utc(agora));
        let mut origens: Vec<&str> = x.c.origens.iter().map(|o| o.nome()).collect();
        origens.sort();
        let motivos: Vec<&str> = x.c.motivos.iter().take(3).map(String::as_str).collect();
        achados.push((
            nota,
            &canal.id,
            primeira_vez.clone(),
            json!({
                "chave": chave(&canal.handle, &canal.nome), "nome": canal.nome, "handle": canal.handle,
                "channel_id": canal.id, "url": url, "nota": nota,
                "parecidoCom": perto.and_then(|k| nomes.get(k.as_str())), "parecidoComChave": perto, "parecenca": sim,
                "videos30": videos30, "ultimo": arred(ultimo, 1), "inscritos": canal.inscritos, "origens": origens,
                "motivo": motivos.join("; "), "titulos": x.titulos.iter().take(4).collect::<Vec<_>>(),
                "primeiraVez": primeira_vez, "novo": !ja_sugeridos.contains_key(&canal.id),
            }),
        ));
    }
    achados.sort_by_key(|a| -a.0);
    avaliados.sort_by_key(|a| -a.0);
    let nota_baixa = achados.iter().filter(|a| a.0 < NOTA_MIN).count();
    achados.retain(|a| a.0 >= NOTA_MIN);
    achados.truncate(MAX_SUGESTOES);
    let mut vistos = vistos;
    for (_, id, primeira_vez, _) in &achados {
        vistos.entry(id.to_string()).or_insert_with(|| Some(primeira_vez.clone()));
    }
    let sobra = vistos.len().saturating_sub(GUARDAR_VISTOS);
    let ids: HashSet<&String> = config.dispensados.iter().filter_map(|d| d.channel_id.as_ref()).collect();
    log.dizer(format!("{} sugestões; {} erros", achados.len(), p.erros.len()));
    json!({
        "versao": VERSAO, "em": iso_utc(agora), "proxima": iso_utc(agora + 7 * DIA),
        "sobre": "Canais parecidos com os que a antena segue (tools/ideias/descobrir.py, 1×/semana). Só sugestões: \
                  seguir ou dispensar é no app.",
        "buscas": buscas.values().map(|b| &b.0).collect::<Vec<_>>(),
        "fontes": p.fontes.iter().map(|(o, n)| (o.nome(), n)).collect::<IndexMap<_, _>>(),
        "candidatos": quantos,
        "canais": achados.into_iter().map(|a| a.3).collect::<Vec<_>>(),
        "ignorados": {"sem postar": sem_postar, "outro idioma": outro_idioma, "nota baixa": nota_baixa},
        "avaliados": avaliados.into_iter().take(30).map(|a| a.1).collect::<Vec<_>>(),
        "dispensados": ids.iter().filter(|i| !i.is_empty()).count(),
        "vistos": vistos.into_iter().skip(sobra).collect::<IndexMap<_, _>>(),
        "erros": p.erros.iter().take(20).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn parecidos() {
        let titulos = ["Airdrop novo da rede Base", "Faucet de bitcoin", "Como fazer pão"].map(String::from);
        let corpus = Corpus::novo(titulos.iter());
        let v = |t: &str| corpus.vetor(palavras(t));
        assert_eq!(palavras("Hoje: AIRDROP nº 2026 é já"), ["airdrop"]);
        assert!(cosseno(&v("airdrop na Base"), &v("novo airdrop")) > cosseno(&v("pão de queijo"), &v("novo airdrop")));
        assert_eq!(cosseno(&v(""), &v("airdrop")), 0.0);
        assert!(portugues(&["Como ganhar dinheiro".into()]) > 0.9 && portugues(&["How to win".into()]) < 0.06);
        assert_eq!(
            (chave("Crypto.BR", ""), chave("", "Ação já"), chave("", "日本")),
            ("cryptobr".into(), "acaoja".into(), "canal".into())
        );
    }

    #[test]
    fn quando_procurar() {
        let ontem = json!({"em": "2026-12-20T00:00:00Z"});
        let agora = instante_iso("2026-12-22T00:00:00Z").unwrap();
        assert_eq!(
            (precisa(&ontem, 7.0, agora), precisa(&ontem, 2.0, agora), precisa(&Value::Null, 7.0, agora)),
            (false, true, true)
        );
    }
}
