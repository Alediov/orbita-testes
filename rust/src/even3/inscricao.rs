//! As inscrições: os ingressos lidos do texto da página e os do JSON-LD (que valem mais), e o preço.

use super::quando::instante;
use super::texto::{curto, linhas, norm, regex};
use crate::tempo::iso;
use crate::texto::num_br;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

const FECHADO: &str = r"\b(nao disponivel|encerrad[oa]s?|esgotad[oa]s?|em breve|inscricoes (fechadas|encerradas)|vagas esgotadas|indisponivel)\b";
const VALOR: &str = r"(?i)(gratuit[oa]|gr[aá]tis|free|r\$ ?\d{1,3}(?:\.\d{3})*(?:,\d{2})?)";
pub const VIGENTE: &str = "vigente";
const GRATUITO: &str = "Gratuito";
const SEM_BOTAO: &str = "sem o botão REALIZAR INSCRIÇÃO";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ingresso {
    pub nome: String,
    pub valor: Option<String>,
    pub situacao: &'static str,
    /// O último dia desse preço; só o JSON-LD diz (nele, `null` = sem data).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ate: Option<Option<String>>,
}

#[derive(Debug, PartialEq)]
pub struct Inscricoes {
    pub ingressos: Vec<Ingresso>,
    /// Por que não dá para se inscrever ("" = dá).
    pub fechadas: String,
}

/// Com o botão "REALIZAR INSCRIÇÃO" e um ingresso vigente. Sem lista de ingressos legível, vale o botão.
pub fn inscricoes(texto: &str, ofertas: Vec<Ingresso>) -> Inscricoes {
    let n = norm(texto);
    let botao = regex!(r"realizar inscricao|realizar minha inscricao|inscreva-se agora").is_match(&n);
    let ingressos = if ofertas.is_empty() { ingressos(texto) } else { ofertas };
    let fechadas = if !botao {
        SEM_BOTAO.into()
    } else if ingressos.is_empty() {
        let encerrou = regex!(r"inscricoes (encerradas|fechadas|esgotadas)|evento encerrado").is_match(&n);
        if encerrou { "inscrições encerradas".into() } else { String::new() }
    } else if ingressos.iter().any(|i| i.situacao == VIGENTE) {
        String::new()
    } else {
        let situacoes: BTreeSet<&str> = ingressos.iter().map(|i| i.situacao).collect();
        format!("ingressos: {}", situacoes.into_iter().collect::<Vec<_>>().join(", "))
    };
    Inscricoes { ingressos, fechadas }
}

/// O bloco de ingressos do texto: do título "Ingressos" ou "Inscrições" até o botão (ou 40 linhas). Em cada linha, o nome, o
/// valor ou a situação.
fn ingressos(texto: &str) -> Vec<Ingresso> {
    let linhas: Vec<&str> = linhas(texto).map(str::trim).filter(|l| !l.is_empty()).collect();
    let ln: Vec<String> = linhas.iter().map(|l| norm(l)).collect();
    let titulo =
        regex!(r"^(ingressos?|inscricoes|inscricao|valores|investimento|categorias de inscricao)( e valores)?:?$");
    let Some(ini) = ln.iter().rposition(|l| titulo.is_match(l)).map(|i| i + 1) else { return vec![] };
    let botao = regex!(r"realizar (minha )?inscricao");
    let fim = (ini..linhas.len().min(ini + 60)).find(|&j| botao.is_match(&ln[j])).unwrap_or(linhas.len().min(ini + 40));
    let mut res: Vec<Ingresso> = vec![];
    for (l, o) in ln[ini..fim].iter().zip(&linhas[ini..fim]) {
        let fechado = regex!(FECHADO).find(l).map(|m| situacao(m.as_str()));
        if let Some(m) = regex!(VALOR).find(o) {
            let valor = match norm(m.as_str()).as_str() {
                "gratuito" | "gratuita" | "gratis" | "free" => GRATUITO.into(),
                _ => m.as_str().to_uppercase().replace("R$", "R$ ").replace("  ", " "),
            };
            match res.last_mut().filter(|a| a.valor.is_none()) {
                Some(atual) => atual.valor = Some(valor),
                None => {
                    let nome = regex!(VALOR).replace_all(o, "");
                    let nome = nome.trim_matches([' ', '-', '–', ':', '|']);
                    let nome = curto(if nome.is_empty() { "Ingresso" } else { nome }, 80);
                    res.push(Ingresso { nome, valor: Some(valor), situacao: VIGENTE, ate: None });
                }
            }
        } else if fechado.is_none() {
            // o nome do próximo ingresso, se for curto e não for data nem descrição
            let descricao = regex!(r"\d{2}/\d{2}|\bate\b|lote|vagas? ?:|^(valor|preco|ingresso|tipo)$");
            if o.chars().count() <= 80 && !descricao.is_match(l) {
                res.push(Ingresso { nome: curto(o, 80), valor: None, situacao: VIGENTE, ate: None });
            }
        }
        if let (Some(s), Some(atual)) = (fechado, res.last_mut()) {
            atual.situacao = s;
        }
    }
    // nome solto, sem valor nem situação, não é ingresso
    res.retain(|r| r.valor.is_some() || r.situacao != VIGENTE);
    res
}

fn situacao(t: &str) -> &'static str {
    if t.contains("breve") {
        "em breve"
    } else if t.contains("esgot") {
        "esgotado"
    } else if t.contains("encerr") || t.contains("fechad") {
        "encerrado"
    } else {
        "não disponível"
    }
}

/// Os ingressos do JSON-LD, pela `availability` e pela janela de venda. `agora`: ms no relógio de Brasília.
pub fn ofertas(ld: &Value, agora: i64) -> Vec<Ingresso> {
    let lista = ld["offers"].as_array().map_or(&[][..], Vec::as_slice);
    let uma = |o: &Value| {
        let disponivel = norm(&falado(&o["availability"]));
        let (ini, fim) = (instante(&falado(&o["availabilityStarts"])), instante(&falado(&o["availabilityEnds"])));
        let preco: f64 = falado(&o["price"]).replace(',', ".").trim().parse().unwrap_or(0.0);
        // a janela primeiro: o Even3 marca SoldOut também o ingresso "Em breve" e o que já fechou
        let situacao = if ini.is_some_and(|i| agora < i) {
            "em breve"
        } else if fim.is_some_and(|f| agora > f) {
            "encerrado"
        } else {
            match disponivel.rsplit('/').next().unwrap_or("") {
                "preorder" | "presale" => "em breve",
                "discontinued" => "encerrado",
                "instock" | "limitedavailability" | "onlineonly" | "instoreonly" | "" => VIGENTE,
                _ => "não disponível",
            }
        };
        let nome = falado(&o["name"]);
        Ingresso {
            nome: curto(if nome.is_empty() { "Ingresso" } else { &nome }, 80),
            valor: Some(if preco <= 0.0 { GRATUITO.into() } else { format!("R$ {}", num_br(preco, 2)) }),
            situacao,
            ate: Some(fim.map(|f| iso(f.div_euclid(crate::tempo::DIA)))),
        }
    };
    lista.iter().filter(|o| o.is_object()).map(uma).collect()
}

/// O valor como texto ("" se vazio).
pub fn falado(v: &Value) -> String {
    match v {
        Value::Null | Value::Bool(false) => String::new(),
        Value::String(s) => s.clone(),
        v if v.as_f64() == Some(0.0) => String::new(),
        v => v.to_string(),
    }
}

fn valor(v: &str) -> f64 {
    let Some(m) = regex!(r"(\d{1,3}(?:\.\d{3})*)(?:,(\d{2}))?").captures(v) else { return 0.0 };
    format!("{}.{}", m[1].replace('.', ""), m.get(2).map_or("00", |c| c.as_str())).parse().unwrap_or(0.0)
}

fn vigentes(ing: &[Ingresso]) -> Vec<(&Ingresso, &str, f64)> {
    let vig = ing.iter().filter(|i| i.situacao == VIGENTE);
    vig.filter_map(|i| i.valor.as_deref().map(|v| (i, v, if v == GRATUITO { 0.0 } else { valor(v) }))).collect()
}

/// O preço que o app mostra e se dá para ir de graça.
pub fn preco(ing: &[Ingresso]) -> (Option<String>, Option<bool>) {
    let mut vig = vigentes(ing);
    if vig.is_empty() {
        return (None, None);
    }
    if vig.iter().any(|v| v.1 == GRATUITO) {
        let pagos = vig.iter().any(|v| v.1 != GRATUITO);
        return (Some(format!("{GRATUITO}{}", if pagos { " (há ingressos pagos)" } else { "" })), Some(true));
    }
    vig.sort_by(|a, b| a.2.total_cmp(&b.2));
    let (menor, maior) = (vig[0], vig[vig.len() - 1]);
    (Some(if maior.2 > menor.2 { format!("{} a {}", menor.1, maior.1) } else { menor.1.into() }), Some(false))
}

/// Até quando vale o preço mostrado: o fim do lote vigente mais barato, se a página diz.
pub fn preco_ate(ing: &[Ingresso]) -> Option<String> {
    let vig = vigentes(ing);
    let menor = vig.iter().map(|v| v.2).min_by(f64::total_cmp)?;
    vig.iter().filter(|v| v.2 == menor).filter_map(|v| v.0.ate.clone().flatten()).max()
}
