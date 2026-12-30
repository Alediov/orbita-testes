//! O certificado: só vale o que é do PARTICIPANTE e dito com todas as letras ("com certificado", "certificado de 20 horas"),
//! nunca "instrutora certificada" ou "certificação ISO". Os textos já vêm sem acento e em minúsculas.

use super::texto::{Padroes, Rx, algum, curto, depois_de, frases, norm, regex, volta_de};
use serde::Serialize;
use serde_json::Number;

const SIM: &[&str] = &[
    r"com (emissao de )?certificad",
    r"certificad[oa]s? (digita(l|is) |simbolico |online |gratuito |eletronico )?(de|da|para) (participa|ouvinte|presenca|conclusao|frequencia)",
    r"(obtencao de|com|direito a|emissao de|emite|emitira) certificac",
    r"certificac\w* (de |da )?(participac|ouvinte|presenca|conclusao)|certificac\w* (com|de) (carga horaria|\d{1,3} ?(h|horas))|certificac\w* condicionad",
    r"certificad[oa]s? (digita(l|is) )?de \d{1,3} ?(h\b|hs\b|hrs?\b|horas?)",
    r"certificad[oa]s? (digita(l|is) )?(com|de|da) (carga horaria|\d{1,3} ?(h|horas))",
    r"certificad[oa]s? (sera|serao|vai ser|vao ser)\b",
    r"certificad[oa]s? (e|sao) (emitid|enviad|disponibilizad|gratuit|digita|online|garantid|entregue|concedid|valid|liberad|inclus|para todos)",
    r"(emissao|emite|emitira|emitirao|emitimos|emitido|emitidos) (de |o |os |um )?certificad",
    r"certificad[oa]s? (emitid|disponibilizad|enviad|liberad|gratuit|incluso|inclusos|online|on-line|digita(l|is)(?! (e-?cpf|e-?cnpj|a1|a3|icp)))",
    r"(recebe|receber|recebera|receberao|recebem|ganha|ganhara|garanta|garante|direito (a|ao)|tera direito|terao direito|acesso (a|ao)|faz jus) (o |um |seu |ao |a |os |seus )?certificad",
    r"certificad[oa]s? (aos|para os|para todos|a todos|ao|para o|para) (os )?(participante|inscrit|ouvinte|presente|aluno|estudante)",
    r"(vale|valem|conta|contam|validos? como) (como )?(certificad|horas complementares|atividades? complementar)",
    r"certificad[oa]s? (de|com) horas complementares",
    r"^certificad[oa]s?\s*[:\-–]\s*(sim|\d|gratuit|incluso|digital)",
];
const NAO: &[&str] = &[
    r"(instrutor|instrutora|professor|professora|palestrante|profissional|terapeuta|coach|consultor|consultora|especialista|personal|treinador|treinadora|nutricionista|psicologa|psicologo|empresa|instituicao|clinica|laboratorio|produto|organico|organica) (internacionalmente |e |ja )?certificad",
    r"certificacao (iso|internacional|profissional|pmp|ona|lgpd|organica|ambiental|de qualidade)",
    r"certificad[oa]s? (pela|pelo|pelas|pelos|internacionalmente|em (yoga|coaching|pnl|terapia))",
    r"(e-?cpf|e-?cnpj|icp-?brasil|certificado digital a[13]|assinatura (com|por) certificado)",
    r"(nao|sem) (havera |ha |tera |emite |emitira |emissao de |direito a )?certificad",
    r"nao (sera|serao|e|sao) (emitid|fornecid|disponibilizad)[oa]s? certificad",
    r"certificad[oa]s? (nao|so para|apenas para|somente para) (sera|serao|palestrante|organiza|apresentador|autor|monitor)",
];
const HORAS: &[&str] = &[
    r"certifica(?:do|da|dos|das|cao|coes)\b[^.\n|]{0,40}?\b(\d{1,3}(?:[.,]\d)?) ?(?:\([a-z ]+\) ?)?(?:h\b|hs\b|hrs?\b|horas?\b)",
    r"\b(\d{1,3}(?:[.,]\d)?) ?(?:h|hs|horas?)\b(?: \w+){0,3} (?:de )?certifica(?:do|cao)",
    r"carga horaria(?: total)?(?: do certificado)?(?: de| :|:|=| e de| sera de)? ?(\d{1,3}(?:[.,]\d)?) ?(?:h\b|hs\b|hrs?\b|horas?\b)",
    r"\b(\d{1,3}(?:[.,]\d)?) ?(?:h|horas?) (?:complementares|de atividades? complementar)",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Certificado {
    pub trecho: String,
    pub horas: Option<Number>,
}

/// O trecho que promete certificado ao participante; nada, se a página não diz.
pub fn certificado(texto: &str) -> Option<Certificado> {
    static P: Padroes = Padroes::new(|| SIM.iter().map(|p| Rx::nova(p)).collect());
    static N: Padroes = Padroes::new(|| NAO.iter().map(|p| Rx::nova(p)).collect());
    let promete = |f: &&str| {
        let n = norm(f);
        n.contains("certific") && !algum(&N, &n) && algum(&P, &n)
    };
    let achado = frases(texto).into_iter().find(promete)?;
    Some(Certificado { trecho: curto(achado, 220), horas: horas(texto, achado) })
}

/// As horas: primeiro no próprio trecho, depois "carga horária" ou "N horas complementares" na página.
pub fn horas(texto: &str, trecho: &str) -> Option<Number> {
    static H: Padroes = Padroes::new(|| HORAS.iter().map(|p| Rx::nova(p)).collect());
    for alvo in [norm(trecho), norm(texto)] {
        for m in H.iter().flat_map(|r| r.captures_iter(&alvo)) {
            let (Some(tudo), Some(numero)) = (m.get(0), m.get(1)) else { continue };
            // "das 19h às 21h" não é carga horária
            let antes = volta_de(&alvo, numero.start(), 6);
            let depois = depois_de(&alvo, tudo.end(), 6);
            if regex!(r"(das|as|a partir das|ate as|inicio)\s*$").is_match(antes)
                || regex!(r"^\s*(as|a)\s+\d").is_match(depois)
                || regex!(r"^\d{1,2}:\d").is_match(depois_de(&alvo, numero.start(), 5))
            {
                continue;
            }
            let v: f64 = numero.as_str().replace(',', ".").parse().unwrap_or(0.0);
            if v > 0.0 && v <= 500.0 {
                return if v.fract() == 0.0 { Some((v as i64).into()) } else { Number::from_f64(v) };
            }
        }
    }
    None
}
