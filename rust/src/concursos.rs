//! Os concursos de Cascavel (concursos.yml): os que estão com a inscrição aberta e são daqui, ou citam a cidade, lidos do PCI
//! Concursos (aberto a robôs no robots.txt; os PDFs e os .php ficam de fora). De cada um saem os cargos com a escolaridade, a
//! taxa, a data da prova e o material para estudar. As regras em docs/regras/concursos.md.

use crate::even3::texto::regex;
use crate::tempo::{de_iso, dia_valido, iso};
use fancy_regex::escape;
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const VERSAO: u32 = 1;
const BASE: &str = "https://www.pciconcursos.com.br";
/// Páginas de provas de um órgão, no máximo.
const PROVAS_PAG: usize = 5;
/// Prorrogação e retificação mudam a notícia: ela é relida depois disso.
const RELER_DIAS: i64 = 3;
/// Notícias lidas no máximo por rodada.
const LER_MAX: usize = 150;

pub enum Erro {
    NaoExiste,
    Outro(String),
}

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Erro::NaoExiste => f.write_str("a página não existe"),
            Erro::Outro(e) => f.write_str(e),
        }
    }
}

/// De onde vêm as páginas (nos testes, de um mapa).
pub trait Site {
    fn pegar(&mut self, url: &str) -> Result<String, Erro>;
}

/// Um cartão da página de lista.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cartao {
    pub id: String,
    link: String,
    titulo: String,
    pub orgao: String,
    pub vagas: Option<u32>,
    pub salario_ate: Option<f64>,
    pub niveis: Vec<&'static str>,
    pub inscricao_de: String,
    pub inscricao_ate: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cargo {
    pub nome: String,
    pub nivel: String,
    pub vagas: Option<u32>,
    pub reserva: bool,
    pub local: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Noticia {
    pub cargos: Vec<Cargo>,
    pub prova: String,
    pub taxa: String,
    pub publicado_em: String,
    pub cita_cascavel: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NoticiaLida {
    #[serde(flatten)]
    noticia: Noticia,
    lida_em: String,
    /// O fim da inscrição quando foi lida: mudou, lê de novo.
    ate: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProvasLidas {
    lida_em: String,
    provas: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Concurso {
    #[serde(flatten)]
    cartao: Cartao,
    /// "sede" (o órgão é daqui) ou "citado" (a notícia cita Cascavel: pode ser vaga ou prova aqui).
    onde: &'static str,
    #[serde(flatten)]
    noticia: Option<Noticia>,
    novo_em: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    prorrogado_de: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    material: Option<Value>,
}

/// O texto de um pedaço de HTML, numa linha.
fn limpo(t: &str) -> String {
    let t = regex!(r"<[^>]+>").replace_all(t, " ");
    html_escape::decode_html_entities(&t).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "" se a data não existe.
fn data(d: &str, m: &str, a: &str) -> String {
    let n = |x: &str| x.parse::<i64>().unwrap_or(0);
    dia_valido(n(a), n(m), n(d)).map_or(String::new(), iso)
}

/// "01 a 31/01/2027" → (2027-01-01, 2027-01-31); "12/01/2027" → ("", 2027-01-12).
pub fn prazo(texto: &str) -> (String, String) {
    let t = limpo(texto);
    let cheias: Vec<_> = regex!(r"(\d{1,2})/(\d{1,2})/(\d{4})").captures_iter(&t).collect();
    let (Some(primeira), Some(ultima)) = (cheias.first(), cheias.last()) else { return Default::default() };
    let fim = data(&ultima[1], &ultima[2], &ultima[3]);
    if cheias.len() > 1 {
        return (data(&primeira[1], &primeira[2], &primeira[3]), fim);
    }
    let comeco = regex!(r"^(\d{1,2})(?:/(\d{1,2}))?\s*a\s").captures(&t).filter(|_| !fim.is_empty());
    let de = comeco.map(|c| {
        let mes = c.get(2).map_or(&ultima[2], |m| m.as_str());
        let n = |x: &str| x.parse::<i64>().unwrap_or(0);
        let ano = n(&ultima[3]) - i64::from(n(mes) > n(&ultima[2]));
        data(&c[1], mes, &ano.to_string())
    });
    (de.unwrap_or_default(), fim)
}

pub fn niveis(texto: &str) -> Vec<&'static str> {
    let t = texto.to_lowercase();
    let achados: Vec<&str> = [
        ("fundamental", regex!(r"fundamental|alfabetizad")),
        ("medio", regex!(r"m[ée]dio")),
        ("tecnico", regex!(r"t[ée]cnic")),
        ("magisterio", regex!(r"magist[ée]rio")),
        ("superior", regex!(r"superior|gradua[çc]")),
    ]
    .into_iter()
    .filter(|(_, r)| r.is_match(&t))
    .map(|(n, _)| n)
    .collect();
    let um_so = achados == ["medio", "tecnico"] && regex!(r"m[ée]dio[- ]t[ée]cnico|m[ée]dio completo com").is_match(&t);
    if um_so { vec!["tecnico"] } else { achados }
}

/// Os cartões de uma página de lista; com `uf`, só os desse estado.
pub fn ler_lista(pagina: &str, uf: &str) -> Vec<Cartao> {
    let blocos = regex!(r#"<div class="[a-z]a" onclick="myClick"#).split(pagina).into_iter().skip(1);
    let cartao = |b: &str| {
        let link = regex!(r#"(?s)<div class="ca"><a href="([^"]+)" title="([^"]*)"[^>]*>(.*?)</a>"#).captures(b)?;
        let cd = regex!(r#"(?s)<div class="cd">(.*?)</div>"#).captures(b)?;
        let ce = regex!(r#"(?s)<div class="ce">(.*?)</div>"#).captures(b)?;
        let cc = regex!(r#"(?s)<div class="cc">(.*?)</div>"#).captures(b);
        let daqui = uf.is_empty() || cc.is_some_and(|c| limpo(&c[1]) == uf);
        let noticia = link[1].strip_prefix(BASE).is_some_and(|l| l.starts_with("/noticias/"));
        if !daqui || !noticia {
            return None;
        }
        let partes: Vec<String> = regex!(r"<br\s*/?>").split(&cd[1]).into_iter().map(limpo).collect();
        let (inscricao_de, inscricao_ate) = prazo(&ce[1]);
        let salario = regex!(r"R\$\s*([\d.]+,\d{2})").captures(&partes[0]);
        let vagas = regex!(r"([\d.]+)\s+vagas?").captures(&partes[0]);
        Some(Cartao {
            id: link[1].rsplit('/').next().unwrap_or("").into(),
            link: link[1].into(),
            titulo: html_escape::decode_html_entities(&link[2]).into_owned(),
            orgao: limpo(&link[3]),
            vagas: vagas.and_then(|v| v[1].replace('.', "").parse().ok()),
            salario_ate: salario.and_then(|s| s[1].replace('.', "").replace(',', ".").parse().ok()),
            niveis: if partes.len() > 1 { niveis(&partes[partes.len() - 1]) } else { vec![] },
            inscricao_de,
            inscricao_ate,
        })
    };
    blocos.filter_map(cartao).collect()
}

/// A escolaridade de um cargo: o que o nome diz vale mais que o título do grupo ("Nível médio e técnico").
pub fn nivel_do_cargo(nome: &str, titulo: &[&'static str]) -> &'static str {
    let n = nome.to_lowercase();
    let tem = |x: &str| titulo.contains(&x);
    if tem("tecnico") && regex!(r"^(?:t[ée]cnic|auxiliar (em|de) sa[úu]de bucal)").is_match(&n) {
        return "tecnico";
    }
    if tem("magisterio") || (n.starts_with("professor") && !tem("superior") && tem("medio")) {
        return "magisterio";
    }
    let so: Vec<&str> = titulo.iter().copied().filter(|x| titulo.len() == 1 || *x != "tecnico").collect();
    if let [um] = so[..] { um } else { "" }
}

fn datas(texto: &str) -> Vec<String> {
    const MESES: [&str; 12] = [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ];
    let t = texto.to_lowercase();
    let escritas = regex!(r"(\d{1,2})º?\s+de\s+([a-zç]+)\s+de\s+(\d{4})").captures_iter(&t).filter_map(|c| {
        let mes = MESES.iter().position(|m| *m == &c[2])? + 1;
        Some(data(&c[1], &mes.to_string(), &c[3]))
    });
    let numericas = regex!(r"(\d{1,2})/(\d{1,2})/(\d{4})").captures_iter(texto).map(|c| data(&c[1], &c[2], &c[3]));
    escritas.chain(numericas).filter(|d| !d.is_empty()).collect()
}

fn cortar(t: &str, n: usize) -> String {
    t.chars().take(n).collect()
}

pub fn ler_noticia(pagina: &str) -> Result<Noticia, String> {
    let corpo = pagina.find(r#"itemprop="articleBody""#).map(|i| &pagina[i..]).ok_or("a notícia mudou de formato")?;
    let corpo = corpo.split("</article>").next().unwrap_or(corpo);
    let (mut cargos, mut grupo, mut local) = (vec![], vec![], String::new());
    for c in regex!(r"(?s)<(p|ul|h[2-4])\b[^>]*>(.*?)</\1>").captures_iter(corpo) {
        if &c[1] != "ul" {
            // só um título curto muda o grupo; "...para os cargos de:" não diz a escolaridade e o zera
            let t = limpo(&c[2]);
            let n = t.chars().count();
            grupo = if n < 90 || t.ends_with(':') { niveis(&t) } else { vec![] };
            local = if n < 60 && grupo.is_empty() { t.trim_end_matches(':').into() } else { String::new() };
            continue;
        }
        for li in regex!(r"(?s)<li[^>]*>(.*?)</li>").captures_iter(&c[2]) {
            let nome = limpo(&li[1]);
            let nome = nome.trim_end_matches([';', '.']);
            let baixo = nome.to_lowercase();
            let proprio = if regex!(r"n[íi]vel|ensino").is_match(&baixo) { niveis(nome) } else { vec![] };
            let vagas = regex!(r"\((\d+)\s+vagas?").captures(nome);
            cargos.push(Cargo {
                nome: cortar(&regex!(r"\s*\((\d+ vagas?|cadastro)[^)]*\)").replace_all(nome, ""), 160),
                nivel: nivel_do_cargo(nome, if proprio.is_empty() { &grupo } else { &proprio }).into(),
                vagas: vagas.and_then(|v| v[1].parse().ok()),
                reserva: baixo.contains("reserva"),
                local: local.clone(),
            });
        }
    }
    let paragrafos: Vec<String> =
        regex!(r"(?s)<p\b[^>]*>(.*?)</p>").captures_iter(corpo).map(|c| limpo(&c[1])).collect();
    let texto = paragrafos.join(" ");
    let frases = regex!(r"(?<=[.;])\s+(?=[A-ZÀ-Ú])").split(&texto);
    // "os locais das provas serão divulgados em 23 de fevereiro" não é a data da prova
    let da_prova = |f: &&&str| {
        regex!(r"(?i)prova (escrita|objetiva)|provas (escritas|objetivas)").is_match(f)
            && !regex!(r"(?i)divulgad|publicad|gabarito|pagamento|inscri[çc][õo]es").is_match(f)
    };
    let prova = frases.iter().filter(da_prova).flat_map(|f| datas(f)).min();
    let taxa = frases.iter().find(|f| f.contains("R$") && regex!(r"(?i)\btaxas?\b").is_match(f));
    let cita = |f: &&str| regex!(r"(?i)\bcascavel\b(?!\s*[-(/]\s*CE)").is_match(f);
    let publicado = regex!(r#"class="published" title="(\d{4}-\d{2}-\d{2})"#).captures(pagina);
    Ok(Noticia {
        prova: prova.unwrap_or_default(),
        taxa: taxa.map_or(String::new(), |t| cortar(t, 400)),
        publicado_em: publicado.map_or(String::new(), |c| c[1].into()),
        cita_cascavel: frases
            .iter()
            .copied()
            .chain(cargos.iter().map(|c: &Cargo| c.nome.as_str()))
            .filter(cita)
            .take(3)
            .map(|f| cortar(f, 300))
            .collect(),
        cargos,
    })
}

/// "Prefeitura de Cascavel" → "prefeitura-de-cascavel"
fn sigla(t: &str) -> String {
    let t: String = t.to_lowercase().nfd().filter(char::is_ascii).collect();
    regex!(r"[^a-z0-9]+").replace_all(&t, "-").trim_matches('-').into()
}

/// Os endereços possíveis do órgão nas provas do PCI: prefeitura vira "pref-cascavel-pr"; os outros, a sigla.
pub fn paginas_de_provas(orgao: &str) -> Vec<String> {
    if let Some(m) = regex!(r"(?i)^prefeitura (?:municipal )?d[eo] (.+)").captures(orgao) {
        return vec![format!("pref-{}-pr", sigla(&m[1]))];
    }
    let curto = sigla(regex!(r"\s+[-–]\s+").split(orgao)[0]);
    if curto.ends_with("-pr") { vec![curto] } else { vec![curto.clone(), format!("{curto}-pr")] }
}

/// Só as palavras que contam: "agente-de-combate-a-endemias" e "Agente de Combate às Endemias" são o mesmo.
fn chave_do_cargo(s: &str) -> String {
    const LIGACAO: [&str; 11] = ["a", "as", "o", "os", "e", "de", "da", "do", "das", "dos", "em"];
    sigla(s).split('-').filter(|p| !LIGACAO.contains(p)).collect::<Vec<_>>().join("-")
}

/// Os nomes das páginas de prova do órgão ("agente-funerario-prefeitura-cascavel-pr-consulplan-2014").
fn provas_do_orgao(orgao: &str, site: &mut impl Site) -> Result<Vec<String>, Erro> {
    for pagina in paginas_de_provas(orgao) {
        let mut achadas = IndexSet::new();
        for n in 1..=PROVAS_PAG {
            let fim = if n > 1 { format!("/{n}") } else { String::new() };
            let html = match site.pegar(&format!("{BASE}/provas/{pagina}{fim}")) {
                Err(Erro::NaoExiste) => break,
                r => r?,
            };
            let antes = achadas.len();
            let nomes = regex!(r#"/provas/download/([a-z0-9-]+-\d{4})""#).captures_iter(&html);
            achadas.extend(nomes.map(|c| c[1].to_string()));
            if achadas.len() == antes {
                break;
            }
        }
        if !achadas.is_empty() {
            return Ok(achadas.into_iter().collect());
        }
    }
    Ok(vec![])
}

/// As provas dos mesmos cargos, as mais novas primeiro. Aqui vai só o endereço: o arquivo original fica no PCI.
pub fn provas_dos_cargos(orgao: &str, cargos: &[Cargo], nomes: &[String]) -> Vec<Value> {
    let meio: Vec<String> = paginas_de_provas(orgao)
        .iter()
        .map(|p| escape(&p.strip_prefix("pref-").map_or_else(|| p.clone(), |r| format!("prefeitura-{r}"))).into_owned())
        .collect();
    let do_orgao = crate::even3::texto::Rx::nova(&format!(r"^(.+?)-(?:{})-(.+)-(\d{{4}})$", meio.join("|")));
    let antes_da_virgula = |c: &'_ Cargo| c.nome.split(',').next().unwrap_or("").to_string();
    let quero: IndexMap<String, String> =
        cargos.iter().map(antes_da_virgula).map(|n| (chave_do_cargo(&n), n.trim().to_string())).collect();
    let mut provas: Vec<(i64, &String, &String)> = vec![];
    for nome in nomes {
        let Some(m) = do_orgao.captures(nome) else { continue };
        if let Some(cargo) = quero.get(&chave_do_cargo(&m[1])) {
            provas.push((m[3].parse().unwrap_or(0), cargo, nome));
        }
    }
    provas.sort_by_key(|&(ano, cargo, _)| (-ano, cargo));
    let prova = |(ano, cargo, nome): (i64, &String, &String)| {
        json!({
            "tipo": "prova", "cargo": cargo, "ano": ano, "nome": format!("{cargo} · {ano} · Prova e gabarito"),
            "url": format!("{BASE}/provas/download/{nome}"),
        })
    };
    provas.into_iter().map(prova).collect()
}

/// O que há de errado num material: vale para os daqui e para os que chegam pelo ramo cue-concursos.
pub fn defeito(m: &Value) -> Result<(), String> {
    let data = |v: &Value| v.as_str().is_some_and(|d| d.len() == 10 && regex!(r"^\d{4}-\d\d-\d\d$").is_match(d));
    let frase = |v: &Value, n: usize| v.as_str().is_some_and(|t| !t.is_empty() && t.chars().count() <= n);
    // o campo que falta vale vazio; o que não é lista, um item errado
    let lista = |v: &Value, k: &str| match v.get(k) {
        None => vec![],
        Some(Value::Array(l)) => l.clone(),
        Some(_) => vec![Value::Null],
    };
    let certo = |ok: bool, erro: &str| if ok { Ok(()) } else { Err(erro.to_string()) };
    certo(frase(&m["orgao"], 400) && data(&m["prova"]), "falta orgao ou prova")?;
    let resumo = lista(m, "resumo");
    certo(!resumo.is_empty() && resumo.iter().all(|x| frase(x, 400)), "resumo")?;
    let vazio = |v: &Value| v.is_null() || v == "";
    let prazo = |p: &Value| frase(&p["nome"], 400) && data(&p["ate"]) && (vazio(&p["de"]) || data(&p["de"]));
    certo(lista(m, "prazos").iter().all(prazo), "prazos")?;
    for c in lista(m, "cargos") {
        const NIVEIS: [&str; 6] = ["", "fundamental", "medio", "tecnico", "magisterio", "superior"];
        let nivel = c.get("nivel").is_none_or(|n| n.as_str().is_some_and(|n| NIVEIS.contains(&n)));
        certo(frase(&c["nome"], 400) && nivel, "cargos")?;
        let nome = c["nome"].as_str().unwrap_or("");
        certo(lista(&c, "exige").iter().all(|x| frase(x, 80)), &format!("exige de {nome}"))?;
        let materia = |x: &Value| {
            let texto = x.get("texto").is_none_or(|t| frase(t, 400));
            frase(&x["nome"], 400) && x["questoes"].as_i64().is_some_and(|q| q >= 1) && texto
        };
        certo(lista(&c, "materias").iter().all(materia), &format!("materias de {nome}"))?;
    }
    let arquivo = |a: &Value| {
        let tipo = ["edital", "prova", "gabarito", "conteudo"].iter().any(|t| a["tipo"] == *t);
        let url = a["url"].as_str().is_some_and(|u| regex!(r"^https://[^\s]+$").is_match(u));
        tipo && frase(&a["nome"], 400) && url
    };
    certo(lista(m, "arquivos").iter().all(arquivo), "arquivos")
}

/// Um edital já lido: do arquivo, o que o app mostra.
pub struct Material {
    orgao: Value,
    prova: Value,
    mostra: Map<String, Value>,
}

/// Os editais explicados das pastas (um arquivo por concurso; o formato no LEIA-ME de materiais/). Os recusados vão ao log.
pub fn ler_materiais(pastas: &[PathBuf], log: &mut Vec<String>) -> Vec<Material> {
    let mut materiais = vec![];
    for pasta in pastas {
        let arquivos = std::fs::read_dir(pasta).into_iter().flatten().filter_map(|a| Some(a.ok()?.path()));
        let mut arquivos: Vec<_> = arquivos.filter(|a| a.extension().is_some_and(|x| x == "json")).collect();
        arquivos.sort();
        for a in arquivos {
            let m: Value =
                std::fs::read_to_string(&a).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if let Err(e) = defeito(&m) {
                log.push(format!("material {} recusado: {e}", a.file_name().unwrap_or_default().display()));
                continue;
            }
            const MOSTRA: [&str; 5] = ["resumo", "prazos", "cargos", "arquivos", "conferidoEm"];
            let campos = m.as_object().into_iter().flatten().filter(|(k, _)| MOSTRA.contains(&k.as_str()));
            let mostra = campos.map(|(k, v)| (k.clone(), v.clone())).collect();
            materiais.push(Material { orgao: m["orgao"].clone(), prova: m["prova"].clone(), mostra });
        }
    }
    materiais
}

fn campo<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// Notícia nova de um concurso conhecido (prorrogou, retificou) muda o endereço; o id continua o de antes, para as escolhas
/// feitas no app não se perderem.
fn mesmo_de_antes(c: &Cartao, prova: &str, velhos: &IndexMap<String, Value>, cands: &HashSet<String>) -> String {
    if velhos.contains_key(&c.id) || prova.is_empty() {
        return c.id.clone();
    }
    let igual =
        |(k, v): &(&String, &Value)| !cands.contains(*k) && campo(v, "orgao") == c.orgao && campo(v, "prova") == prova;
    let iguais: Vec<_> = velhos.iter().filter(igual).collect();
    if let [(k, _)] = iguais[..] { k.clone() } else { c.id.clone() }
}

/// O que fica no ramo `concursos`: o que o app lê e o índice (o link → a notícia já lida; "provas:<órgão>" → as provas dele).
pub struct Estado {
    pub ultimo: Value,
    pub indice: IndexMap<String, Value>,
}

pub fn rodar(
    hoje: &str,
    gerado_em: &str,
    antes: Estado,
    materiais: &[Material],
    site: &mut impl Site,
    log: &mut Vec<String>,
) -> Estado {
    let Estado { ultimo, mut indice } = antes;
    let primeira = ultimo.is_null();
    let velhos = ultimo["concursos"].as_array().into_iter().flatten();
    let velhos: IndexMap<String, Value> = velhos.map(|c| (campo(c, "id").to_string(), c.clone())).collect();
    let mut erros = vec![];
    let (mut cands, mut vistos, mut conta) = (vec![], HashSet::new(), [0, 0]);
    for (n, (caminho, uf)) in [("pr/cascavel", ""), ("sul/", "PR"), ("nacional/", "")].into_iter().enumerate() {
        let url = format!("{BASE}/concursos/{caminho}");
        let lista = match site.pegar(&url) {
            Ok(pagina) => ler_lista(&pagina, uf),
            Err(e) => {
                erros.push(format!("{url}: {e}"));
                continue;
            }
        };
        if n == 0 && lista.is_empty() {
            erros.push("a página de Cascavel veio sem nenhum concurso".into());
        }
        conta[n.min(1)] += lista.len();
        let abertos = lista.into_iter().filter(|c| c.inscricao_ate.as_str() >= hoje && vistos.insert(c.id.clone()));
        cands.extend(abertos.map(|c| (c, if n == 0 { "sede" } else { "citado" })));
    }
    log.push(format!(
        "{} na página de Cascavel, {} no Paraná e nacionais; {} no prazo",
        conta[0],
        conta[1],
        cands.len()
    ));
    let limite = iso(de_iso(hoje).unwrap_or(0) - RELER_DIAS);
    let mut links: HashSet<String> = cands.iter().map(|c| c.0.link.clone()).collect();
    let (mut lidas, mut saida) = (0, vec![]);
    for (mut c, onde) in cands {
        let guardada = |indice: &IndexMap<String, Value>| {
            indice.get(&c.link).and_then(|v| serde_json::from_value::<NoticiaLida>(v.clone()).ok())
        };
        let em_dia = guardada(&indice).is_some_and(|g| g.lida_em > limite && g.ate == c.inscricao_ate);
        if !em_dia && lidas < LER_MAX {
            lidas += 1;
            match site.pegar(&c.link).map_err(|e| e.to_string()).and_then(|p| ler_noticia(&p)) {
                Ok(noticia) => {
                    let lida = NoticiaLida { noticia, lida_em: hoje.into(), ate: c.inscricao_ate.clone() };
                    indice.insert(c.link.clone(), json!(lida));
                }
                Err(e) => erros.push(format!("{}: {e}", c.id)),
            }
        }
        let noticia = guardada(&indice).map(|g| g.noticia);
        if onde == "citado" && noticia.as_ref().is_none_or(|n| n.cita_cascavel.is_empty()) {
            continue;
        }
        let prova = noticia.as_ref().map_or("", |n| n.prova.as_str());
        c.id = mesmo_de_antes(&c, prova, &velhos, &vistos);
        let velho = velhos.get(&c.id);
        let prorrogado_de = velho.and_then(|v| {
            let ate = campo(v, "inscricaoAte");
            let de = if ate != c.inscricao_ate { ate } else { campo(v, "prorrogadoDe") };
            Some(de.to_string()).filter(|d| !d.is_empty())
        });
        let novo_em = velho.and_then(|v| v["novoEm"].as_str()).unwrap_or(if primeira { "" } else { hoje }).to_string();
        let chave = format!("provas:{}", c.orgao);
        let guardadas = |indice: &IndexMap<String, Value>| {
            indice.get(&chave).and_then(|v| serde_json::from_value::<ProvasLidas>(v.clone()).ok())
        };
        if guardadas(&indice).is_none_or(|g| g.lida_em <= limite) {
            match provas_do_orgao(&c.orgao, site) {
                Ok(provas) => {
                    log.push(format!("{}: {} provas passadas", c.orgao, provas.len()));
                    indice.insert(chave.clone(), json!(ProvasLidas { lida_em: hoje.into(), provas }));
                }
                Err(e) => log.push(format!("provas de {}: {e}", c.orgao)), // sem elas, o concurso vai do mesmo jeito
            }
        }
        let provas = guardadas(&indice).map_or(vec![], |g| g.provas);
        let cargos = noticia.as_ref().map_or(&[][..], |n| &n.cargos);
        // o edital já lido deste concurso: o mesmo órgão e a mesma data da prova
        let explicado = materiais.iter().find(|m| m.orgao == c.orgao && m.prova == prova);
        let mut material = explicado.map_or(Map::new(), |m| m.mostra.clone());
        let mut arquivos = material.get("arquivos").and_then(Value::as_array).cloned().unwrap_or_default();
        arquivos.extend(provas_dos_cargos(&c.orgao, cargos, &provas));
        let tem = !material.is_empty() || !arquivos.is_empty();
        material.insert("arquivos".into(), json!(arquivos));
        let material = tem.then_some(Value::Object(material));
        links.insert(chave);
        saida.push(json!(Concurso { cartao: c, onde, noticia, novo_em, prorrogado_de, material }));
    }
    if !erros.is_empty() {
        // o que a falha escondeu continua até o prazo acabar
        let ja: BTreeSet<String> = saida.iter().map(|c| campo(c, "id").to_string()).collect();
        let ainda = velhos.into_iter().filter(|(k, v)| campo(v, "inscricaoAte") >= hoje && !ja.contains(k));
        for (_, v) in ainda {
            links.extend([campo(&v, "link").to_string(), format!("provas:{}", campo(&v, "orgao"))]);
            saida.push(v);
        }
    }
    saida.sort_by_cached_key(|c| {
        (campo(c, "onde") != "sede", campo(c, "inscricaoAte").to_string(), campo(c, "id").to_string())
    });
    indice.retain(|k, _| links.contains(k));
    log.push(format!("{lidas} notícias lidas; {} concursos; {} erros", saida.len(), erros.len()));
    log.extend(erros.iter().map(|e| format!("  {e}")));
    let ultimo = json!({
        "versao": VERSAO, "data": hoje, "geradoEm": gerado_em, "fonte": "PCI Concursos",
        "erro": cortar(&erros.join("; "), 600), "concursos": saida,
    });
    Estado { ultimo, indice }
}

/// As pastas dos editais explicados que existem.
pub fn pastas<'a>(args: impl Iterator<Item = &'a String>) -> Vec<PathBuf> {
    args.map(PathBuf::from).filter(|p: &PathBuf| Path::is_dir(p)).collect()
}

#[cfg(test)]
mod testes;
