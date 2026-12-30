//! Uma página de evento → o que o app mostra, e por que ela fica de fora.

use super::certificado::{Certificado, certificado};
use super::inscricao::{Ingresso, falado, inscricoes, ofertas, preco, preco_ate};
use super::nomes::{arrumar_titulo, padronizar_nome, siglas};
use super::odonto::{Odonto, odontologia};
use super::quando::{Atividade, Periodo, cabecalho, fuso, periodo, programacao};
use super::texto::{Rx, curto, frases, linhas, norm, regex};
use crate::tempo::{HORA, MINUTO, de_iso, iso};
use serde::Serialize;
use serde_json::Value;

const PLATAFORMAS: &[(&str, &str)] = &[
    ("YouTube", r"youtube|you tube|\byt\b"),
    ("Google Meet", r"google meet|\bmeet\b|meet\.google"),
    ("Zoom", r"\bzoom\b"),
    ("Microsoft Teams", r"\bteams\b"),
    ("StreamYard", r"streamyard"),
    ("Instagram", r"instagram|\binsta\b"),
    ("Facebook", r"facebook"),
    ("Twitch", r"twitch"),
    ("Discord", r"discord"),
    ("Jitsi", r"jitsi"),
    ("Webex", r"webex"),
    ("RNP (Conferência Web)", r"conferenciaweb|conferencia web|\brnp\b"),
    (
        "Even3 (área do participante)",
        r"(plataforma|transmissao|transmitido|ambiente|sala) (virtual )?(do |da |pelo |pela |no |na )?even3|area do participante|even3 play|ao vivo (no|pelo) even3",
    ),
    ("WhatsApp", r"whatsapp"),
    ("Moodle", r"moodle"),
];
const BRASILIA: i64 = -180;

/// O que se sabe do evento antes de abrir a página.
#[derive(Debug, Clone, Default)]
pub struct Candidato {
    pub url: String,
    pub titulo: String,
}

/// A página aberta no navegador.
#[derive(Debug, Clone, Default)]
pub struct Pagina {
    /// O texto que se vê.
    pub texto: String,
    pub url: String,
    /// O JSON-LD (schema.org Event), que manda na data, no formato e nos ingressos.
    pub ld: Value,
    /// O pedaço do código com a programação.
    pub programa: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub nome: String,
    pub resumo: String,
    pub url: String,
    pub url_final: Option<String>,
    pub data: Option<String>,
    /// O evento acontece em todos os dias até lá (o app marca cada um).
    pub data_fim: Option<String>,
    /// Mais de uma semana é curso com encontros espalhados: as datas estão na página.
    pub vai_ate: Option<String>,
    /// Sem horário na página = "" (o app instalado até 27/12/2026 lia `null` como a hora "null" e recusava o evento).
    pub inicio: String,
    pub fim: String,
    pub formato: &'static str,
    pub preco: Option<String>,
    pub gratuito: Option<bool>,
    pub preco_ate: Option<String>,
    pub ingressos: Vec<Ingresso>,
    pub plataforma: Option<String>,
    pub programacao: Vec<Atividade>,
    pub certificado: Option<Certificado>,
    pub odonto: Odonto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuso: Option<String>,
    pub ok: bool,
    pub motivo: String,
    pub avisos: Vec<&'static str>,
}

/// O que o JSON-LD diz. A hora às vezes vem torta ("2026-11-19T :00"); a data presta.
#[derive(Debug, Default, PartialEq)]
pub struct Resumo {
    pub quando: Periodo,
    /// "on", "off", "mix" ou "?"
    pub modo: &'static str,
    pub nome: String,
}

/// O primeiro Event dos `<script type="application/ld+json">`, ou nada.
pub fn jsonld(html: &str) -> Value {
    let blocos = regex!(r#"(?is)<script[^>]*type="application/ld\+json"[^>]*>(.*?)</script>"#).captures_iter(html);
    primeiro_evento(blocos.map(|c| c.get(1).map_or("", |m| m.as_str())))
}

pub fn primeiro_evento<'a>(jsons: impl Iterator<Item = &'a str>) -> Value {
    let lidos = jsons.filter_map(|j| serde_json::from_str::<Value>(j.trim()).ok());
    let objetos = lidos.flat_map(|v| if let Value::Array(l) = v { l } else { vec![v] });
    objetos.into_iter().find(|o| falado(&o["@type"]).contains("Event")).unwrap_or(Value::Null)
}

pub fn resumo(ld: &Value) -> Resumo {
    let (de, ate) = (falado(&ld["startDate"]), falado(&ld["endDate"]));
    let data = |v: &str| regex!(r"^\d{4}-\d{2}-\d{2}").find(v).map(|m| m.as_str().to_string());
    // "2026-11-04T00:0021:30:00.000" → 21:30
    let hora = |v: &str| regex!(r"(\d{2}:\d{2}):\d{2}").captures_iter(v).last().map(|c| c[1].to_string());
    let modo = norm(&falado(&ld["eventAttendanceMode"]));
    let modos = [("online", "on"), ("offline", "off"), ("mixed", "mix")];
    Resumo {
        quando: Periodo { data: data(&de), ate: data(&ate), inicio: hora(&de), fim: hora(&ate) },
        modo: modos.iter().find(|(k, _)| modo.contains(k)).map_or("?", |m| m.1),
        nome: falado(&ld["name"]).trim().chars().take(300).collect(),
    }
}

/// "online", "presencial", "hibrido" ou "?", pelo cabeçalho da página.
pub fn formato(texto: &str) -> &'static str {
    let n = norm(&linhas(texto).take(80).collect::<Vec<_>>().join("\n"));
    if n.contains("este e um evento online") {
        return "online";
    }
    let online =
        regex!(r"\b(evento )?(online|on-line|virtual|remoto|ao vivo pela internet|transmissao online)\b").is_match(&n);
    let presencial = regex!(r"\bpresencial\b").is_match(&n);
    match (online, presencial, regex!(r"\bhibrido\b").is_match(&n)) {
        (_, _, true) | (true, true, _) => "hibrido",
        (true, false, _) => "online",
        (false, true, _) => "presencial",
        _ => "?",
    }
}

pub fn plataforma(texto: &str) -> Option<String> {
    static P: super::texto::Padroes =
        super::texto::Padroes::new(|| PLATAFORMAS.iter().map(|p| Rx::nova(p.1)).collect());
    let n = norm(texto);
    // redes sociais só com cara de transmissão: "Compartilhar no Facebook" e o Instagram do rodapé não são plataforma
    let transmite = |rede: &str| {
        let cara = r"(transmi\w*|ao vivo|\blives?\b|\blink\b|sala|grupo)[^.\n]{0,60}";
        Rx::nova(&format!("{cara}{}", rede.to_lowercase())).is_match(&n)
    };
    let achou = PLATAFORMAS.iter().zip(P.iter()).filter(|(_, r)| r.is_match(&n)).map(|(p, _)| p.0);
    let achou: Vec<&str> =
        achou.filter(|p| !["Facebook", "WhatsApp", "Instagram"].contains(p) || transmite(p)).collect();
    (!achou.is_empty()).then(|| achou.join(", "))
}

pub fn id_do_link(url: &str) -> String {
    let numero =
        regex!(r"-(\d{4,})/?(?:[?#].*)?$").captures(url).or_else(|| regex!(r"/(\d{4,})/?(?:[?#].*)?$").captures(url));
    if let Some(c) = numero {
        return format!("e3-{}", &c[1]);
    }
    let caminho = regex!(r"^https?://[^/]+/").replace_all(url, "");
    let nome = regex!(r"[^a-z0-9]+").replace_all(&norm(caminho.trim_matches('/').split('?').next().unwrap_or("")), "-");
    format!("e3-{}", nome.chars().take(60).collect::<String>())
}

fn primeira_descricao(texto: &str) -> &str {
    let serve =
        |f: &&str| f.chars().count() > 80 && !regex!(r"cookies|politica de privacidade|even3").is_match(&norm(f));
    frases(texto).into_iter().find(serve).unwrap_or("")
}

/// O cabeçalho manda nas horas; o JSON-LD, que é o cadastro, nas datas.
fn juntar_periodos(texto: &str, data: &str, ld: Periodo) -> Periodo {
    let mut p = cabecalho(texto).unwrap_or_else(|| {
        let p = periodo(texto, data);
        let outra_data = ld.data.is_some() && p.data != ld.data; // a hora do texto era de outra data
        if outra_data { Periodo { inicio: None, fim: None, ..p } } else { p }
    });
    if ld.data.is_some() {
        p.ate = ld.ate.or_else(|| ld.data.clone());
        p.data = ld.data;
        let marcada = |h: &String| h != "00:00";
        p.inicio = p.inicio.or(ld.inicio.filter(marcada));
        p.fim = p.fim.or(ld.fim.filter(marcada).filter(|f| p.inicio.as_ref().is_none_or(|i| f > i)));
    }
    // "19:00 - 19:00": o fim não foi informado
    let num_dia_so = p.ate.is_none() || p.ate == p.data;
    let sem_fim = p.inicio.is_some() && (p.fim == p.inicio || (p.fim < p.inicio && num_dia_so));
    if sem_fim {
        p.fim = None;
    }
    p
}

/// Mais de 7 dias?
fn longo(p: &Periodo) -> bool {
    let dia = |d: &Option<String>| d.as_deref().and_then(de_iso);
    dia(&p.data).zip(dia(&p.ate)).is_some_and(|(a, b)| b - a >= 7)
}

/// Junta tudo. `data`: o dia em que se espera o evento; `agora`: ms no relógio de Brasília.
pub fn analisar(evento: &Candidato, pagina: &Pagina, data: &str, agora: i64) -> Item {
    let texto = &pagina.texto;
    let do_ld = resumo(&pagina.ld);
    let mut titulo = evento.titulo.trim();
    if titulo.is_empty() || do_ld.nome.starts_with(titulo) {
        titulo = &do_ld.nome; // o índice corta o nome em 120 letras; o da página vem inteiro
    }
    let mut descricao = primeira_descricao(texto);
    let so_o_nome = norm(descricao);
    if norm(titulo).starts_with(so_o_nome.trim_end_matches(['.', ' '])) {
        descricao = ""; // só repete o nome (às vezes parado no ponto de "Séc.")
    }
    let p = juntar_periodos(texto, data, do_ld.quando);
    let formato = match do_ld.modo {
        "on" => "online",
        "off" => "presencial",
        "mix" => "hibrido",
        _ => formato(texto),
    };
    let inscricoes = inscricoes(texto, ofertas(&pagina.ld, agora));
    let certificado = certificado(texto);
    let mut atividades = programacao(&pagina.programa);
    let apoio: Vec<&str> = std::iter::once(descricao).chain(atividades.iter().map(|a| a.titulo.as_str())).collect();
    let nome = siglas(&padronizar_nome(&arrumar_titulo(titulo)), &apoio.join(" . "), texto);
    // atividade fora dos dias do evento é resto de data antiga (visto em 28/12/2026)
    let de = p.data.as_deref().unwrap_or(data);
    let ate = p.ate.as_deref().unwrap_or(de);
    atividades.retain(|a| de <= a.data.as_str() && a.data.as_str() <= ate);
    let motivo = match p.data.as_deref() {
        Some(d) if d > data => format!("começa em {d}"),
        Some(d) if d < data => format!("começou antes ({d})"),
        _ if formato == "presencial" || formato == "hibrido" => format!("formato {formato}"),
        _ if !inscricoes.fechadas.is_empty() => format!("inscrições fechadas ({})", inscricoes.fechadas),
        _ if certificado.is_none() => "sem certificado para o participante".into(),
        _ => String::new(),
    };
    let avisos = [
        (p.data.is_none(), "data não achada na página (vale o filtro do Even3)"),
        (formato == "?", "formato não dito na página (vale o filtro online)"),
    ];
    let (preco, gratuito) = preco(&inscricoes.ingressos);
    let mut item = Item {
        id: id_do_link(&evento.url),
        nome,
        resumo: curto(descricao, 300),
        url: evento.url.clone(),
        url_final: Some(pagina.url.clone()).filter(|u| !u.is_empty() && *u != evento.url),
        data_fim: p.ate.clone().filter(|_| p.ate != p.data && !longo(&p)),
        vai_ate: p.ate.clone().filter(|_| longo(&p)),
        inicio: p.inicio.unwrap_or_default(),
        fim: p.fim.unwrap_or_default(),
        formato,
        preco,
        gratuito,
        preco_ate: preco_ate(&inscricoes.ingressos).filter(|l| p.data.as_ref().is_some_and(|d| l < d)), // só se acaba antes
        ingressos: inscricoes.ingressos.into_iter().take(8).collect(),
        plataforma: plataforma(texto),
        programacao: atividades,
        certificado,
        odonto: odontologia(titulo, "", texto),
        fuso: None,
        ok: motivo.is_empty(),
        motivo,
        avisos: avisos.iter().filter(|a| a.0).map(|a| a.1).collect(),
        data: p.data,
    };
    em_brasilia(&mut item, fuso(texto).unwrap_or(BRASILIA)); // depois das conferências, que valem na data da página
    item
}

/// "AAAA-MM-DD" e "HH:MM" → os dois, `minutos` depois.
fn somar(data: &str, hora: &str, minutos: i64) -> Option<(String, String)> {
    let (h, m) = hora.split_once(':')?;
    let total = de_iso(data)? * 1440 + h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()? + minutos;
    let resto = total.rem_euclid(1440);
    Some((iso(total.div_euclid(1440)), format!("{:02}:{:02}", resto / 60, resto % 60)))
}

/// Passa a hora (e o dia, se virar) do evento para Brasília e diz no resumo como está na página.
pub fn em_brasilia(item: &mut Item, minutos: i64) {
    let Some(data) = item.data.clone().filter(|_| minutos != BRASILIA) else { return };
    let muda = BRASILIA - minutos;
    let so_hora = |h: &str| somar("2000-01-02", h, muda).map_or(String::new(), |x| x.1);
    for a in &mut item.programacao {
        if let Some((d, h)) = somar(&a.data, &a.inicio, muda) {
            (a.data, a.inicio, a.fim) = (d, h, so_hora(&a.fim));
        }
    }
    let Some((nova, inicio)) = somar(&data, &item.inicio, muda) else { return };
    let fim = if item.fim.is_empty() { String::new() } else { format!("–{}", item.fim) };
    let como_esta = format!("{}{fim}", item.inicio);
    let dias = de_iso(&nova).unwrap_or(0) - de_iso(&data).unwrap_or(0);
    for d in [&mut item.data, &mut item.data_fim, &mut item.vai_ate].into_iter().flatten() {
        *d = iso(de_iso(d).unwrap_or(0) + dias);
    }
    (item.inicio, item.fim) = (inicio, so_hora(&item.fim));
    let (ms, sinal) = (minutos.abs() * MINUTO, if minutos < 0 { '-' } else { '+' });
    let (h, m) = (ms / HORA, ms % HORA / MINUTO);
    let fuso = format!("GMT{sinal}{h}{}", if m > 0 { format!(":{m:02}") } else { String::new() });
    let resumo = format!("Na página: {como_esta} ({fuso}); aqui, no horário de Brasília. {}", item.resumo);
    (item.resumo, item.fuso) = (resumo.trim().into(), Some(fuso));
}
