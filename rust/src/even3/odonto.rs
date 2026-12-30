//! Odontologia: o que é e o que só parece ("apresentação oral", "implantação", dentistas numa lista de profissões).

use super::texto::{Padroes, Rx, depois_de, norm, regex, volta_de};
use serde::Serialize;
use std::collections::{BTreeSet, HashSet};

/// (rótulo, padrão, forte?): um forte basta no título ou no resumo; os fracos precisam de companhia.
const TERMOS: &[(&str, &str, bool)] = &[
    ("odontologia", r"odonto\w*", true),
    ("dentista", r"\b(cirurgi[aoõ]e?s?[- ])?dentistas?\b", true),
    ("dental/dentário", r"\b(dental|dentais|dentari[oa]s?|dentes?|dentina|dentic\w+)\b", true),
    ("bucal", r"\bbuca(l|is)\b|\bbucomaxil\w*|\bbuco[- ]?\w+", true),
    (
        "oral",
        r"\b(saude|cavidade|patologia|medicina|cirurgia|mucosa|higiene|lesao|lesoes|cancer|reabilitacao|radiologia|microbiota|manifestac\w+|doencas?|biologia|implantodontia|estomatologia) orai?s?\b|\borais? e maxilo|\boral (health|medicine|surgery|pathology)\b",
        true,
    ),
    ("periodontia", r"\bperiodont\w*|\bperi-?implant\w*", true),
    ("endodontia", r"\bendodont\w*", true),
    ("ortodontia", r"\bortodont\w*|ortopedia funcional dos maxilares", true),
    ("implantodontia", r"\bimplantodont\w*|\bimplantes? (dentari|osseointegr|oss|imediato|zigomatic)\w*", true),
    (
        "prótese dentária",
        r"\bprotese (dentaria|total|parcial|sobre implantes?|fixa|removivel)|\bprotesista|\bprotetic\w+",
        true,
    ),
    ("estomatologia", r"\bestomatolog\w*", true),
    ("CTBMF", r"\bctbmf\b|bucomaxilofacial|\bcirurgia (e traumatologia )?buco|maxilofacial", true),
    ("saúde bucal", r"saude bucal", true),
    ("DTM/ATM", r"\bdtm\b|temporomandibular|\bdisfunc\w+ temporo", true),
    ("harmonização orofacial", r"harmonizac\w+ orofacial|\bhof\b|\borofacia(l|is)\b", true),
    ("cárie", r"\bcaries?\b", true),
    ("gengiva", r"\bgengiv\w*", true),
    (
        "dentística",
        r"\bdentistica\b|\bclareamento dent\w*|\bfacetas? (de porcelana|em resina|dent)\w*|\bresinas? compostas?\b",
        true,
    ),
    ("odontopediatria", r"\bodontopediatr\w*|\bodontogeriatr\w*|\bodontolegal\b", true),
    ("bruxismo", r"\bbruxismo\b", true),
    ("halitose", r"\bhalitose\b", true),
    ("maloclusão", r"\bm[aá]-?oclus\w+|\boclusao\b", true),
    (
        "anestesia local odontológica",
        r"anestesia (local )?(odontolog|em odontolog)\w*|bloqueio do (nervo )?alveolar",
        true,
    ),
    ("CRO", r"\bcro-?[a-z]{2}\b|conselho (regional|federal) de odontologia|\bcfo\b", false),
    ("fluoretação", r"\bfluoretac\w+|\bfluorose\b", false),
    (
        "radiologia odontológica",
        r"\bradiografias? (panoramica|periapica|interproximal)\w*|tomografia cone beam|\bcbct\b",
        false,
    ),
];
/// Expressões que contêm um termo mas não são Odontologia.
const FALSOS: &str = r"apresentac\w+ oral|comunicac\w+ oral|prova oral|expressao oral|linguagem oral|tradic\w+ oral|historia oral|via oral|uso oral|lingua oral|producao oral|exposicao oral|comunicacao (escrita e )?oral|implantac\w+|acidente|dente de leao|dentes? de serra|dente de alho|\bdentes? do (pente|engrenagem)|servico de atendimento oral|arguic\w+ oral";
/// "médicos, enfermeiros, dentistas e fisioterapeutas" é público amplo.
const PROFISSOES: &str = r"medic|enfermeir|fisioterapeut|psicolog|nutricionist|farmaceutic|fonoaudiolog|biomedic|veterinari|educador|assistente social|terapeuta ocupacional|profissionais da saude";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Odonto {
    pub sim: bool,
    pub nivel: Option<&'static str>,
    pub motivos: Vec<String>,
    pub porque: String,
}

struct Achado {
    termo: &'static str,
    dito: String,
    forte: bool,
}

/// Forte: um termo no título ou no resumo, ou 2 termos diferentes no corpo (ou o mesmo 3 vezes), fora de lista de profissões.
/// Fraco: uma menção só no corpo (o app não destaca).
pub fn odontologia(titulo: &str, resumo: &str, texto: &str) -> Odonto {
    static P: Padroes = Padroes::new(|| TERMOS.iter().map(|t| Rx::nova(t.1)).collect());
    let (mut profissoes, mut mencoes) = (false, 0);
    let mut procurar = |t: &str, corpo: bool| {
        let n = norm(t);
        let n = regex!(FALSOS).replace_all(&n, " ");
        let mut achados = vec![];
        for (&(termo, _, forte), r) in TERMOS.iter().zip(P.iter()) {
            let Some(m) = r.find(&n) else { continue };
            if corpo && termo == "dentista" {
                let (antes, depois) = (volta_de(&n, m.start(), 90), depois_de(&n, m.end(), 90));
                let viz = format!("{antes}{}{depois}", m.as_str());
                if regex!(PROFISSOES).is_match(&viz) && !viz.contains("odonto") {
                    profissoes = true;
                    continue;
                }
            }
            achados.push(Achado { termo, dito: m.as_str().trim().into(), forte });
            if corpo && forte {
                mencoes += r.find_iter(&n).count();
            }
        }
        achados
    };
    let (no_titulo, no_resumo, no_texto) = (procurar(titulo, false), procurar(resumo, false), procurar(texto, true));
    let mut corpo: BTreeSet<&str> = no_texto.iter().map(|a| a.termo).collect();
    if corpo.contains("saúde bucal") {
        corpo.remove("bucal"); // é o mesmo achado
    }
    let corpo_forte = no_texto.iter().any(|a| a.forte && corpo.contains(a.termo));
    let mut motivos = vec![];
    for (onde, achados) in [("título", &no_titulo), ("resumo", &no_resumo), ("texto", &no_texto)] {
        let mut vistos = HashSet::new();
        motivos.extend(
            achados.iter().filter(|a| vistos.insert(a.termo)).map(|a| format!("{onde}: “{}” ({})", a.dito, a.termo)),
        );
    }
    motivos.truncate(6);
    let junto = |n: usize| corpo.iter().take(n).copied().collect::<Vec<_>>().join(", ");
    // o mais específico: "saúde bucal", e não "bucal"
    let mais_dito = |achados: &[Achado]| {
        let mut melhor: Option<(&'static str, usize)> = None;
        for a in achados.iter().filter(|a| a.forte) {
            let n = a.dito.chars().count();
            if melhor.is_none_or(|m| n > m.1) {
                melhor = Some((a.termo, n));
            }
        }
        melhor.map(|m| m.0)
    };
    let titulo_ou_resumo = mais_dito(&no_titulo)
        .map(|t| format!("{t} no título"))
        .or_else(|| mais_dito(&no_resumo).map(|t| format!("{t} no resumo")));
    if let Some(porque) = titulo_ou_resumo {
        return Odonto { sim: true, nivel: Some("forte"), motivos, porque };
    }
    if corpo_forte && (corpo.len() >= 2 || mencoes >= 3) {
        return Odonto { sim: true, nivel: Some("forte"), motivos, porque: format!("o texto fala de {}", junto(3)) };
    }
    if corpo.is_empty() && !profissoes {
        return Odonto { sim: false, nivel: None, motivos: vec![], porque: String::new() };
    }
    let porque = if corpo.is_empty() {
        "cita dentistas numa lista de profissões".into()
    } else {
        format!("uma menção só no texto: {}", junto(usize::MAX))
    };
    if motivos.is_empty() {
        motivos.push("texto: dentistas entre outras profissões".into());
    }
    Odonto { sim: false, nivel: Some("fraco"), motivos, porque }
}
