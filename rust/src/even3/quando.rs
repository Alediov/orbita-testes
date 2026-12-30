//! Quando o evento acontece: a data e a hora do texto, do cabeçalho e do JSON-LD, o fuso e a programação de cada dia.

use super::nomes::{arrumar_titulo, padronizar_nome};
use super::texto::{curto, linhas, norm, regex};
use crate::tempo::{DIA, HORA, MINUTO, dia_valido};
use serde::Serialize;
use std::collections::BTreeSet;

/// Atividades guardadas por evento (um congresso grande tem dezenas).
const PROGRAMACAO_MAX: usize = 120;
/// Quanto do código da página se percorre atrás do fim da programação.
const PROGRAMACAO_BYTES: usize = 3_000_000;

/// Dias em "AAAA-MM-DD" e horas em "HH:MM".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Periodo {
    pub data: Option<String>,
    pub ate: Option<String>,
    pub inicio: Option<String>,
    pub fim: Option<String>,
}

fn hora(h: Option<&str>, m: Option<&str>) -> Option<String> {
    let h: u32 = h?.parse().ok()?;
    (h < 24).then(|| format!("{h:02}:{}", m.unwrap_or("00")))
}

/// Todas as datas do texto, na ordem, com a hora se vier junto: "04/11/2026 19:00", "4 de novembro de 2026, 19h30". Sem o ano
/// escrito, vale o de `ano`.
fn datas_e_horas(n: &str, ano: &str) -> Vec<(String, Option<String>)> {
    const MESES: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
    let numerica = regex!(r"\b(\d{1,2})/(\d{1,2})/(\d{4})(?:[^\d\n]{0,12}?(\d{1,2})[:h](\d{2})?)?");
    let escrita = regex!(
        r"\b(\d{1,2})(?: de)? (jan|fev|mar|abr|mai|jun|jul|ago|set|out|nov|dez)[a-z]*\.?(?: de)? ?(\d{4})?(?:[^\d\n]{0,14}?(\d{1,2})[:h](\d{2})?)?"
    );
    let mut achados = vec![];
    for c in numerica.captures_iter(n).chain(escrita.captures_iter(n)) {
        let g = |k: usize| c.get(k).map(|x| x.as_str());
        let mes = MESES.iter().position(|m| *m == &c[2]).map_or_else(|| c[2].parse().unwrap_or(0), |i| i + 1);
        let dia: u32 = c[1].parse().unwrap_or(0);
        if (1..=31).contains(&dia) && (1..=12).contains(&mes) {
            let data = format!("{}-{mes:02}-{dia:02}", g(3).unwrap_or(ano));
            achados.push((c.get(0).map_or(0, |x| x.start()), data, hora(g(4), g(5))));
        }
    }
    achados.sort();
    achados.into_iter().map(|(_, d, h)| (d, h)).collect()
}

/// O período pelo texto: as primeiras datas do cabeçalho (60 linhas) ou, sem elas, da página. O fim é a data seguinte ou
/// um "às 21h" logo depois do início.
pub fn periodo(texto: &str, data: &str) -> Periodo {
    let cab = norm(&linhas(texto).take(60).collect::<Vec<_>>().join("\n"));
    let ano = &data[..4];
    let mut datas = datas_e_horas(&cab, ano);
    if datas.is_empty() {
        datas = datas_e_horas(&norm(texto), ano);
    }
    let Some((dia, inicio)) = datas.first().cloned() else { return Periodo::default() };
    let (ate, mut fim) = datas.get(1).filter(|d| d.0 >= dia).cloned().unwrap_or((dia.clone(), None));
    if let (None, Some(i)) = (&fim, &inicio) {
        let minutos = if &i[3..] == "00" { "(?:00)?" } else { &i[3..] };
        let comeco = super::texto::Rx::nova(&format!(r"\b0?{}[:h]{minutos}", i[..2].parse::<u32>().unwrap_or(0)));
        let depois = regex!(r"^\s*(?:h\s*)?(?:ate|as|a|-|–)\s*(?:as\s*)?(\d{1,2})(?:[:h](\d{2})?)");
        if let Some(c) = comeco.find(&cab).and_then(|m| depois.captures(&cab[m.end()..])) {
            fim = hora(Some(&c[1]), c.get(2).map(|x| x.as_str())).filter(|f| f > i);
        }
    }
    Periodo { data: Some(dia), ate: Some(ate), inicio, fim }
}

/// A linha de data do cabeçalho do Even3: " 04/11/2026 – 05/11/2026 - 18:00 - 21:30 GMT-3".
pub fn cabecalho(texto: &str) -> Option<Periodo> {
    let topo = linhas(texto).take(12).collect::<Vec<_>>().join("\n");
    let c = regex!(
        r"(?m)^\s*(\d{2})/(\d{2})/(\d{4})(?:\s*[–-]\s*(\d{2})/(\d{2})/(\d{4}))?(?:\s*-\s*(\d{1,2}:\d{2})\s*-\s*(\d{1,2}:\d{2}))?\s*(?:GMT|$)"
    )
    .captures(&topo)?;
    let dia = |k: usize| Some(format!("{}-{}-{}", c.get(k + 2)?.as_str(), &c[k + 1], &c[k]));
    let hora = |k: usize| c.get(k).map(|h| format!("{:0>5}", h.as_str()));
    Some(Periodo { data: dia(1), ate: dia(4).or_else(|| dia(1)), inicio: hora(7), fim: hora(8) })
}

/// O fuso da linha de data, em minutos: "… 21:00 GMT1" → 60; "GMT-3" → -180. O JSON-LD não serve: a página escreve -03:00 em
/// todos, mesmo nos eventos de outro fuso.
pub fn fuso(texto: &str) -> Option<i64> {
    let c = regex!(r"(?m)^.*\d{2}/\d{2}/\d{4}.*?GMT *([+-]?) *(\d{1,2})(?::(\d{2}))?").captures(texto)?;
    let horas: i64 = c[2].parse().ok().filter(|h| *h <= 14)?;
    let minutos = horas * 60 + c.get(3).map_or(0, |m| m.as_str().parse().unwrap_or(0));
    Some(if &c[1] == "-" { -minutos } else { minutos })
}

/// Um instante do JSON-LD, em ms no relógio da página ("2026-11-04T18:00:00", "04/11/2026 18:00:00", "2026-11-04").
pub fn instante(v: &str) -> Option<i64> {
    let v = v.trim();
    let v = if v.contains('T') { super::texto::depois_de(v, 0, 19) } else { v };
    let c = regex!(
        r"^(?:(\d{4})-(\d{1,2})-(\d{1,2})(?:T(\d{1,2}):(\d{1,2})(?::(\d{1,2}))?)?|(\d{1,2})/(\d{1,2})/(\d{4}) (\d{1,2}):(\d{1,2}):(\d{1,2}))$"
    )
    .captures(v)?;
    let g = |a: usize, b: usize| c.get(a).or_else(|| c.get(b)).map_or(0, |x| x.as_str().parse::<i64>().unwrap_or(0));
    let (h, m, s) = (g(4, 10), g(5, 11), g(6, 12));
    (h < 24 && m < 60 && s < 60)
        .then(|| dia_valido(g(1, 9), g(2, 8), g(3, 7)))?
        .map(|d| d * DIA + h * HORA + m * MINUTO + s * 1000)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Atividade {
    pub data: String,
    pub inicio: String,
    pub fim: String,
    pub titulo: String,
}

/// A lista `programacaoAtividade:[…]` do código da página (a 1ª cópia), só até o colchete que a fecha.
pub fn trecho_programacao(html: &str) -> &str {
    const MARCA: &str = "programacaoAtividade:";
    let Some(i) = html.find("programacaoAtividade:[").map(|i| i + MARCA.len()) else { return "" };
    let b = html.as_bytes();
    let fim = b.len().min(i + PROGRAMACAO_BYTES);
    let (mut nivel, mut j) = (0, i);
    while j < fim {
        match b[j] {
            b'"' => {
                j += 1;
                while j < fim && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
            }
            b'[' | b'{' => nivel += 1,
            b']' | b'}' => {
                nivel -= 1;
                if nivel == 0 {
                    return &html[i..=j];
                }
            }
            _ => {}
        }
        j += 1;
    }
    ""
}

/// As atividades de cada dia, em ordem. Cada uma traz o título no começo e os dias e horas (`diasHorario`) no fim; é código
/// da página, não JSON, então só esses campos são lidos.
pub fn programacao(trecho: &str) -> Vec<Atividade> {
    let atividade = regex!(r#"(?s)titulo:("(?:[^"\\]|\\.)*"),descricao:(.*?)diasHorario:\[(.*?)\]"#);
    let horario = regex!(r#"data:"(\d{4}-\d{2}-\d{2})[^"]*",horaInicio:(?:"([^"]*)"|\w+),horaFim:(?:"([^"]*)"|\w+)"#);
    let mut saem = BTreeSet::new();
    for m in atividade.captures_iter(trecho) {
        let Ok(titulo) = serde_json::from_str::<String>(&m[1]) else { continue };
        let titulo = curto(&padronizar_nome(&arrumar_titulo(&titulo)), 160);
        for d in horario.captures_iter(&m[3]) {
            let h = |k: usize| {
                let certa = |h: &&str| regex!(r"^\d{2}:\d{2}$").is_match(h);
                d.get(k).map(|x| x.as_str()).filter(certa).unwrap_or("").to_string()
            };
            let (inicio, fim) = (h(2), h(3));
            let fim = if fim == inicio { String::new() } else { fim };
            saem.insert(Atividade { data: d[1].into(), inicio, fim, titulo: titulo.clone() });
        }
    }
    saem.into_iter().take(PROGRAMACAO_MAX).collect()
}
