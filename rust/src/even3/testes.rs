use super::analisar::{
    Candidato, Item, Pagina, analisar, em_brasilia, formato, id_do_link, jsonld, plataforma, resumo,
};
use super::certificado::{certificado, horas};
use super::indice::{Entrada, Indice};
use super::inscricao::{Ingresso, inscricoes, ofertas, preco, preco_ate};
use super::nomes::{arrumar_titulo, padronizar_nome, siglas};
use super::odonto::odontologia;
use super::quando::{Periodo, cabecalho, instante, periodo, programacao, trecho_programacao};
use super::rodada::{
    Visto, Vistos, juntar_passados, marcar_novos, separar_acompanhados, separar_proximos, velho_demais,
};
use crate::tempo::de_iso;
use serde_json::{Value, json};
use std::collections::HashSet;

const DIA: &str = "2026-11-04";
const TEXTO: &str = "Webinar de Periodontia\n04/11/2026 19:00 até 04/11/2026 21:00\nEvento Online\nSobre o evento\n\
    Transmissão pelo YouTube. Os participantes receberão certificado de 2 horas.\nREALIZAR INSCRIÇÃO";
const HTML: &str = r#"<html><head><script type="application/ld+json">{"@context":"https://schema.org","@type":"Event",
"name":"Webinar de Periodontia","startDate":"2026-11-04T :00.000-03:00","endDate":"2026-11-04T00:00 :00.000-03:00",
"eventAttendanceMode":"https://schema.org/OnlineEventAttendanceMode","offers":[
{"@type":"Offer","price":"0.00","availability":"http://schema.org/InStock","name":"Estudante","availabilityStarts":"2026-10-01T00:00","availabilityEnds":"2026-11-04T18:00"},
{"@type":"Offer","price":"30.00","availability":"http://schema.org/SoldOut","name":"Profissional"},
{"@type":"Offer","price":"1500.5","availability":"http://schema.org/InStock","name":"Lote 2","availabilityStarts":"2026-11-10T00:00"}]}
</script></head></html>"#;

fn em(quando: &str) -> i64 {
    instante(quando).unwrap()
}

/// O JSON-LD de exemplo com alguns campos trocados.
fn ld_com(campos: Value) -> Value {
    let mut ld = jsonld(HTML);
    for (k, v) in campos.as_object().unwrap() {
        ld[k.as_str()] = v.clone();
    }
    ld
}

fn evento(texto: &str, dia: &str, ld: Value) -> Item {
    let pagina = Pagina { texto: texto.into(), ld, ..Default::default() };
    analisar(&Candidato { url: "u".into(), titulo: "x".into() }, &pagina, dia, em("2026-11-03T17:00"))
}

fn s(t: &str) -> Option<String> {
    Some(t.into())
}

fn dias(data: &str, ate: &str, horas: Option<(&str, &str)>) -> Periodo {
    Periodo { data: s(data), ate: s(ate), inicio: horas.and_then(|h| s(h.0)), fim: horas.and_then(|h| s(h.1)) }
}

/// O certificado do participante × a certificação de outra coisa. As de baixo são frases de páginas reais (03/11/2026).
#[test]
fn certificado_do_participante() {
    for (t, h) in [
        ("Evento gratuito e com certificado.", None),
        ("Todos os inscritos receberão certificado de participação.", None),
        ("Certificado de 20 horas para quem assistir às duas noites.", Some(20)),
        ("Haverá emissão de certificado digital com carga horária de 4h.", Some(4)),
        ("Os certificados serão disponibilizados na área do participante.", None),
        ("Certificado: sim (2 horas)", Some(2)),
        ("O evento vale como horas complementares, com certificado de 3h.", Some(3)),
        ("Ao final, os participantes terão direito a certificado.", None),
        ("O certificado é emitido em até 7 dias.", None),
        ("Os ouvintes receberão certificado de 30 (trinta) horas/atividades", Some(30)),
        ("a participação como monitores e a obtenção de certificação com carga horária complementar.", None),
        ("Certificação condicionada ao cumprimento dos critérios de participação definidos pela organização.", None),
        ("Ao concluir a série, você poderá receber um certificado simbólico de conclusão.", None),
        ("🎓 Certificado de 12h", Some(12)),
        ("Certificado: 3 horas", Some(3)),
        ("De 04 a 06 de novembro de 2026 | 100% on-line | Inscrição gratuita | Certificação de 30 horas", Some(30)),
    ] {
        let c = certificado(&format!("Webinar\n{t}\nMinicursos de 40 h no 2º dia.")).expect(t);
        assert_eq!(c.horas.and_then(|h| h.as_i64()), h, "{t}");
    }
    for t in [
        "Com a instrutora certificada internacionalmente em Yoga.",
        "Empresa com certificação ISO 9001.",
        "Aprenda a assinar documentos com certificado digital A1 e e-CPF.",
        "Este evento não emitirá certificado.",
        "Profissional certificado pela ABRAFIT.",
        "Palestra sobre o novo sistema da clínica.",
        "Orientações sobre conhecimentos, habilidades e certificações.",
        "📃 Certificados e Materiais Didáticos",
    ] {
        assert!(certificado(&format!("Webinar\n{t}")).is_none(), "{t}");
    }
    assert!(horas("Das 19h às 21h. Com certificado.", "").is_none());
    assert_eq!(horas("Carga horária: 8 horas. Com certificado.", "").and_then(|h| h.as_i64()), Some(8));
}

#[test]
fn odontologia_e_o_que_so_parece() {
    for (titulo, resumo, texto, sim, nivel, porque) in [
        ("Webinar de Periodontia Clínica", "", "", true, "forte", "periodontia"),
        ("Jornada Acadêmica", "Saúde bucal na atenção básica", "", true, "", "saúde bucal no resumo"),
        ("Simpósio de DTM e dor orofacial", "", "", true, "", ""),
        ("Curso de Harmonização Orofacial", "", "", true, "", ""),
        ("I Congresso de Cirurgia e Traumatologia Bucomaxilofacial", "", "", true, "", ""),
        ("Oficina de apresentação oral de trabalhos", "", "Como fazer uma boa comunicação oral.", false, "", ""),
        ("Implantação de sistemas ERP", "", "A implantação do sistema na empresa.", false, "", ""),
        ("Prevenção de acidentes de trabalho", "", "Acidente com dentes de serra.", false, "", ""),
        ("Farmacologia: medicamentos por via oral", "", "", false, "", ""),
        ("História oral e memória", "", "", false, "", ""),
        (
            "Congresso de Saúde da Família",
            "",
            "Público: médicos, enfermeiros, dentistas e fisioterapeutas.",
            false,
            "fraco",
            "",
        ),
        (
            "Encontro de Saúde Coletiva",
            "",
            "Mesa sobre fluorose e saúde bucal. A cárie na infância e o acesso ao dentista.",
            true,
            "",
            "",
        ),
        ("Feira de Saúde", "", "Estandes de nutrição, vacinação e saúde bucal.", false, "fraco", ""),
        (
            "Webinário - Triagem de risco na UBS",
            "",
            "Triagem de risco em saúde bucal. O cuidado em saúde bucal na escola. Indicadores de saúde bucal.",
            true,
            "",
            "",
        ),
    ] {
        let od = odontologia(titulo, resumo, texto);
        assert_eq!(od.sim, sim, "{titulo}");
        assert!(
            od.nivel.unwrap_or("").contains(nivel) && od.porque.contains(porque),
            "{titulo}: {:?} {}",
            od.nivel,
            od.porque
        );
    }
}

#[test]
fn json_ld() {
    let ld = jsonld(HTML);
    let r = resumo(&ld);
    assert_eq!((r.quando, r.modo, r.nome.as_str()), (dias(DIA, DIA, None), "on", "Webinar de Periodontia"));
    // "2026-11-04T00:0021:30:00" é o fim às 21h30
    let r = resumo(
        &json!({"@type": "Event", "startDate": "2026-11-04T18:30:00.000-03:00", "endDate": "2026-11-04T00:0021:30:00.000-03:00"}),
    );
    assert_eq!(r.quando, dias(DIA, DIA, Some(("18:30", "21:30"))));
    let of = ofertas(&ld, em("2026-11-03T17:00"));
    let of: Vec<_> = of.iter().map(|o| (o.situacao, o.valor.as_deref().unwrap())).collect();
    assert_eq!(of, [("vigente", "Gratuito"), ("não disponível", "R$ 30,00"), ("em breve", "R$ 1.500,50")]);
    assert_eq!(ofertas(&ld, em("2026-11-04T19:00"))[0].situacao, "encerrado");
    let misto = r#"<script type="application/ld+json">{"@type":"Event","startDate":"2026-11-04T19:00","eventAttendanceMode":"https://schema.org/MixedEventAttendanceMode"}</script>"#;
    assert_eq!(resumo(&jsonld(misto)).modo, "mix");
    assert!(jsonld("<html>sem nada</html>").is_null());
}

#[test]
fn inscricoes_pelo_texto() {
    let i = inscricoes("Ingressos\nEstudante\nGratuito\nProfissional\nR$ 30,00\nEsgotado\nREALIZAR INSCRIÇÃO", vec![]);
    assert_eq!((i.fechadas.as_str(), i.ingressos.len()), ("", 2));
    assert_eq!(preco(&i.ingressos), (s("Gratuito"), Some(true)));
    assert!(
        inscricoes("Ingressos\nEstudante\nGratuito\nEncerrado\nREALIZAR INSCRIÇÃO", vec![])
            .fechadas
            .contains("encerrado")
    );
    assert!(inscricoes("Ingressos\nEstudante\nGratuito\n", vec![]).fechadas.contains("botão"));
    let i = inscricoes("Inscrições\nEstudantes\nGrátis\naté 04/11/2026\nREALIZAR INSCRIÇÃO", vec![]);
    assert_eq!(i.ingressos[0].valor, s("Gratuito"));
}

/// Até quando vale o preço: o fim do lote vigente, se a página diz.
#[test]
fn o_preco_vale_ate() {
    let lote = |valor: &str, situacao, ate: Option<&str>| Ingresso {
        nome: "Lote".into(),
        valor: s(valor),
        situacao,
        ate: Some(ate.map(String::from)),
    };
    let um = lote("R$ 40,70", "vigente", Some("2027-01-04"));
    assert_eq!(preco_ate(&[um.clone(), lote("R$ 51,70", "em breve", Some("2027-01-10"))]), s("2027-01-04"));
    assert_eq!(preco_ate(&[lote("R$ 40,70", "vigente", None)]), None);
    assert_eq!(preco_ate(&[lote("Gratuito", "vigente", None), um]), None);
}

#[test]
fn data_e_horario() {
    let p = periodo("Webinar\n04/11/2026 19:00 até 04/11/2026 21:00\nOnline", DIA);
    assert_eq!(p, dias(DIA, DIA, Some(("19:00", "21:00"))));
    let p = periodo("Webinar\n4 de novembro de 2026, 19h30 às 21h\nOnline", DIA);
    assert_eq!((p.inicio, p.fim), (s("19:30"), s("21:00")));
    let p = periodo("Curso\n02/11/2026 08:00 até 06/11/2026 18:00", DIA);
    assert_eq!((p.data, p.ate), (s("2026-11-02"), s("2026-11-06")));
    for (linha, certo) in [
        ("04/11/2026 - 18:30 - 21:30 GMT-3\n Este é um evento online", dias(DIA, DIA, Some(("18:30", "21:30")))),
        ("04/11/2026 – 05/11/2026 - 18:00 - 21:30 GMT-3", dias(DIA, "2026-11-05", Some(("18:00", "21:30")))),
        ("04/11/2026 – 06/11/2026\n Este é um evento online", dias(DIA, "2026-11-06", None)),
    ] {
        assert_eq!(cabecalho(&format!("LOGIN\nX\n {linha}")), Some(certo));
    }
    // 19h às 19h: o fim não foi preenchido
    let texto = "LOGIN\nX\n 09/11/2026 – 12/11/2026 - 19:00 - 19:00 GMT-3\n Este é um evento online";
    let x = evento(texto, "2026-11-09", Value::Null);
    assert_eq!((x.inicio.as_str(), x.fim.as_str()), ("19:00", ""));
}

/// Os botões de compartilhar e o rodapé não são plataforma.
#[test]
fn formato_e_plataforma() {
    assert_eq!(formato("LOGIN\nX\n 04/11/2026\n Este é um evento online"), "online");
    assert_eq!(plataforma("Transmissão ao vivo pelo YouTube. Compartilhar no Facebook"), s("YouTube"));
    assert_eq!(plataforma("Organizado por\nSecretaria\n ENTRAR EM CONTATO  INSTAGRAM"), None);
    assert_eq!(plataforma("Live no Instagram @evento às 19h"), s("Instagram"));
    assert!(plataforma("O link do Google Meet será enviado por e-mail.").unwrap().contains("Google Meet"));
}

#[test]
fn tudo_junto() {
    let agora = em("2026-11-03T17:00");
    let bom = Candidato { url: "https://www.even3.com.br/webinar-perio-805123/".into(), titulo: String::new() };
    let x = analisar(&bom, &Pagina { texto: TEXTO.into(), ld: jsonld(HTML), ..Default::default() }, DIA, agora);
    assert!(x.ok, "{}", x.motivo);
    assert_eq!((x.id.as_str(), x.nome.as_str()), ("e3-805123", "Webinar de Periodontia"));
    assert_eq!((x.inicio.as_str(), x.fim.as_str(), x.formato), ("19:00", "21:00", "online"));
    assert!(x.preco.unwrap().starts_with("Gratuito") && x.odonto.sim);
    assert_eq!(x.plataforma, s("YouTube"));
    assert_eq!(x.certificado.and_then(|c| c.horas?.as_i64()), Some(2));

    let fora = ld_com(json!({"eventAttendanceMode": "https://schema.org/OfflineEventAttendanceMode"}));
    assert_eq!(evento(TEXTO, DIA, fora).motivo, "formato presencial");
    let sem = TEXTO.replace(" Os participantes receberão certificado de 2 horas.", "");
    assert_eq!(evento(&sem, DIA, jsonld(HTML)).motivo, "sem certificado para o participante");
    let mut esgotado = jsonld(HTML);
    for o in esgotado["offers"].as_array_mut().unwrap() {
        o["availability"] = json!("http://schema.org/SoldOut");
    }
    assert!(evento(TEXTO, DIA, esgotado).motivo.starts_with("inscrições fechadas"));
    assert_eq!(id_do_link("https://www.even3.com.br/ICONAFROEDU-764690/"), "e3-764690");
    assert_eq!(id_do_link("https://eventos.foar.unesp.br/jornada/"), "e3-jornada");
}

/// O horário de outro fuso vem para Brasília (a página diz GMT1, e o JSON-LD, -03:00 em todos).
#[test]
fn outro_fuso() {
    for (linha, ini, fim, dia_fim, certo) in [
        (
            "04/11/2026 – 05/11/2026 - 18:00 - 21:00 GMT1",
            "18:00",
            "21:00",
            "2026-11-05",
            ("2026-11-04", s("2026-11-05"), "14:00", "17:00", s("GMT+1")),
        ),
        ("04/11/2026 - 19:00 - 21:00 GMT-4", "19:00", "21:00", DIA, ("2026-11-04", None, "20:00", "22:00", s("GMT-4"))),
        ("04/11/2026 - 02:00 - 05:00 GMT1", "02:00", "05:00", DIA, ("2026-11-03", None, "22:00", "01:00", s("GMT+1"))),
        ("04/11/2026 - 15:00 - 16:00 GMT0", "15:00", "16:00", DIA, ("2026-11-04", None, "12:00", "13:00", s("GMT+0"))),
        ("04/11/2026 - 19:00 - 21:00 GMT-3", "19:00", "21:00", DIA, ("2026-11-04", None, "19:00", "21:00", None)),
    ] {
        let ld = ld_com(
            json!({"startDate": format!("{DIA}T{ini}:00.000-03:00"), "endDate": format!("{dia_fim}T00:00{fim}:00.000-03:00")}),
        );
        let texto = format!(
            "LOGIN\nAula\n {linha}\nEste é um evento online\nOs participantes receberão certificado de 2 horas.\nREALIZAR INSCRIÇÃO"
        );
        let x = evento(&texto, DIA, ld);
        assert!(x.ok, "{linha}: {}", x.motivo);
        assert_eq!(x.resumo.contains("Na página"), x.fuso.is_some(), "{linha}");
        assert_eq!(
            (x.data.as_deref().unwrap(), x.data_fim, x.inicio.as_str(), x.fim.as_str(), x.fuso),
            certo,
            "{linha}"
        );
    }
}

/// O nome no padrão dele (os mesmos casos de regras/src/nomes.rs, no app).
#[test]
fn nome_no_padrao() {
    for (antes, depois) in [
        ("JANEIRO ROXO - 2027", "Janeiro Roxo — 2027"),
        (
            "Ciclo de Palestras em Dermatologia: Janeiro Roxo - combate à Hanseníase",
            "Ciclo de Palestras em Dermatologia: Janeiro Roxo — Combate à Hanseníase",
        ),
        (
            "Curso de Pós-graduação On-line Da Clínica-Escola (6ª edição)",
            "Curso de Pós-graduação On-line da Clínica-Escola (6ª Edição)",
        ),
        ("Atenção À Saúde", "Atenção à Saúde"),
        (
            "A clínica com pessoas superdotadas/que têm hepatite A",
            "A Clínica com Pessoas Superdotadas/que Têm Hepatite A",
        ),
        ("XV CONGRESSO DE ODONTOLOGIA DO CRTR", "XV Congresso de Odontologia do CRTR"),
        ("Imersão Online – Do Prompt ao Agente de IA", "Imersão Online — Do Prompt ao Agente de IA"),
        ("CRF TO Ensina + O Farmacêutico na Gestão", "CRF TO Ensina + O Farmacêutico na Gestão"),
        ("ODONTOLOGIA 360°", "Odontologia 360°"),
        ("Encontro 1: do neurônio ao cérebro", "Encontro 1: Do Neurônio ao Cérebro"),
        ("Os Sistemas Coloniais Na África (Séc. Xvi Ao Xx)", "Os Sistemas Coloniais na África (Séc. XVI ao XX)"),
        ("Endodontia ii: o que eu vi", "Endodontia II: O que Eu Vi"),
        ("IV COBPIT", "IV COBPIT"),
        ("IV MOSTRA", "IV Mostra"),
    ] {
        assert_eq!(padronizar_nome(antes), depois);
        assert_eq!(padronizar_nome(depois), depois);
    }
}

/// O que o organizador digitou torto e as siglas (vistos no celular em 28/12/2026).
#[test]
fn nome_digitado_torto() {
    for (antes, depois) in [
        ("_ 8ª Jornada de Educação _ IFMS Campus Jardim", "8ª Jornada de Educação — IFMS Campus Jardim"),
        ("Jogo de Pintar _ Turma 35", "Jogo de Pintar — Turma 35"),
        ("Palestra:Do Solo ao Silo", "Palestra: Do Solo ao Silo"),
        ("Palestra-O Professor", "Palestra: O Professor"),
        (
            "Transição Econômica, A Política, as Fronteiras E os Desafios",
            "Transição Econômica, a Política, as Fronteiras e os Desafios",
        ),
        ("Resistências E A Formação", "Resistências e a Formação"),
        ("Vitamina E na Saúde", "Vitamina E na Saúde"),
        ("Hepatite A e B", "Hepatite A e B"),
        ("Mesa-redonda às 19:30", "Mesa-redonda às 19:30"),
        ("Veja https://x.br", "Veja https://x.br"),
    ] {
        assert_eq!(arrumar_titulo(antes), depois);
    }
    for (nome, apoio, depois) in [
        ("IV Cobpit", "O COBPIT — Congresso Brasileiro de Pesquisa chega à sua quarta edição.", "IV COBPIT"),
        (
            "Hemorragias no Aph",
            "Técnicas de Controle de Hemorragias — Dos Primeiros Socorros ao APH",
            "Hemorragias no APH",
        ),
        (
            "CONTEAUNILOGOS2027",
            "A UniLogos®, em parceria, convida você para o CONTEA UNILOGOS 2027 – Congresso Internacional de Autismo.",
            "CONTEA UniLogos 2027",
        ),
        (
            "Congresso de Ciência",
            "A CIÊNCIA CHEGA À ESCOLA. MAS A ESCOLA CHEGA À CIÊNCIA? A prática",
            "Congresso de Ciência",
        ),
        ("Curso de Gestão", "O melhor CURSO para você. Este curso é online.", "Curso de Gestão"),
    ] {
        assert_eq!(siglas(nome, apoio, &format!("{apoio} unilogos.org")), depois);
    }
    // o nome inteiro, não o cortado do índice
    let longo = "A Liberalização Econômica, a Transição Política, as Fronteiras e os Desafios da Integração Regional na África Centro-Oeste (Séc. XX ao XXI)";
    let candidato =
        Candidato { url: "https://www.even3.com.br/x-1/".into(), titulo: longo.chars().take(120).collect() };
    let ld = json!({"name": longo, "startDate": "2027-04-03T09:00:00-03:00"});
    let x = analisar(&candidato, &Pagina { ld, ..Default::default() }, "2027-04-03", em("2026-11-03T17:00"));
    assert!(x.nome.ends_with("Centro-Oeste (Séc. XX ao XXI)"), "{}", x.nome);
}

#[test]
fn sem_horario_e_varias_semanas() {
    let ld = ld_com(json!({"startDate": "2026-11-04T :00.000-03:00", "endDate": "2026-12-16T :00.000-03:00"}));
    let x = evento("Webinar\nOs participantes receberão certificado de 2 horas.\nREALIZAR INSCRIÇÃO", DIA, ld);
    assert!(x.ok, "{}", x.motivo);
    assert_eq!((x.inicio.as_str(), x.fim.as_str(), x.data_fim, x.vai_ate), ("", "", None, s("2026-12-16")));
    let x = evento(TEXTO, DIA, ld_com(json!({"endDate": "2026-11-06T21:00:00"})));
    assert_eq!((x.data_fim, x.vai_ate), (s("2026-11-06"), None));
}

fn no_indice(d: Option<&str>, m: &str, a: Option<u8>, n: &str) -> Entrada {
    Entrada { d: d.map(String::from), m: m.into(), a, n: n.into(), ..Default::default() }
}

#[test]
fn proximas_semanas() {
    let indice: Indice = [
        ("u/dia-1000/", Some("2026-12-28"), "on", Some(1)),
        ("u/longe-1001/", Some("2027-01-20"), "on", Some(1)),
        ("u/perto-1002/", Some("2026-12-29"), "on", Some(1)),
        ("u/fechado-1003/", Some("2027-01-05"), "on", None),
        ("u/presencial-1004/", Some("2027-01-05"), "off", Some(1)),
        ("u/demais-1005/", Some("2028-02-20"), "on", Some(1)),
        ("u/sem-data-1006/", None, "?", Some(1)),
    ]
    .into_iter()
    .map(|(u, d, m, a)| (u.to_string(), no_indice(d, m, a, "x")))
    .collect();
    let ps = separar_proximos(&indice, "2026-12-28", de_iso("2026-12-27").unwrap());
    assert_eq!(ps.iter().map(|p| p.0.url.as_str()).collect::<Vec<_>>(), ["u/perto-1002/", "u/longe-1001/"]);
}

#[test]
fn novidades() {
    let lista = |xs: &[(&str, &str)]| xs.iter().map(|(id, d)| json!({"id": id, "data": d})).collect::<Vec<_>>();
    let novos = |evs: &[Value]| evs.iter().map(|e| e["novoEm"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let mut evs = lista(&[("e3-1", "2027-01-10")]);
    let v = marcar_novos(evs.iter_mut(), None, "2026-12-27");
    assert_eq!(novos(&evs), [""], "na 1ª busca nada é novo");
    let mut evs = lista(&[("e3-1", "2027-01-10"), ("e3-2", "2026-12-29")]);
    let v = marcar_novos(evs.iter_mut(), Some(v), "2026-12-28");
    assert_eq!(novos(&evs), ["", "2026-12-28"]);
    let v = marcar_novos(evs.iter_mut(), Some(v), "2026-12-29");
    assert_eq!(novos(&evs), ["", "2026-12-28"], "o dia da novidade não muda");
    let v = marcar_novos([].iter_mut(), Some(v), "2026-12-30");
    assert_eq!(v.keys().collect::<Vec<_>>(), ["e3-1"], "o que já passou sai");
}

/// Os que saíram da lista e ainda vão acontecer: na lista, passado e nunca visto ficam fora; adiado para longe entra.
#[test]
fn acompanhados() {
    let url = |n: u32| format!("https://www.even3.com.br/x-{n}000/");
    let quando = [(1, "2027-01-10"), (2, "2027-01-12"), (3, "2026-12-20"), (4, "2027-04-01"), (5, "2027-01-11")];
    let indice: Indice = quando.map(|(n, d)| (url(n), no_indice(Some(d), "on", None, &format!("E{n}")))).into();
    let visto = |n| Visto { em: "".into(), d: if n == 3 { "2026-12-20" } else { "2027-01-05" }.into() };
    let vistos: Vistos = (1..=4).map(|n| (id_do_link(&url(n)), visto(n))).collect();
    let ac = separar_acompanhados(&indice, &vistos, &HashSet::from([id_do_link(&url(1))]), "2026-12-28");
    let ac: Vec<_> = ac.iter().map(|(c, d)| (c.titulo.as_str(), d.as_str())).collect();
    assert_eq!(ac, [("E2", "2027-01-12"), ("E4", "2027-04-01")]);
}

/// A programação de cada dia, do código da página.
#[test]
fn programacao_dos_dias() {
    let pagina = r#"x={programacaoAtividade:[{data:"quarta, 06/01",atividades:[{titulo:"WEBNÁRIO DE ABERTURA",descricao:"a ] \"b\"",palestrantes:[{nome:"X"}],diasHorario:[{data:"2027-01-06T00:00:00",horaInicio:"10:00",horaFim:"11:30"}]}]},{data:"quarta, 13/01",atividades:[{titulo:"O diagnóstico - parte 1",descricao:null,diasHorario:[{data:"2027-01-13T00:00:00",horaInicio:"15:00",horaFim:"16:30"},{data:"2027-01-20T00:00:00",horaInicio:null,horaFim:null}]}]}]};y={programacaoAtividade:[{titulo:"OUTRA CÓPIA",descricao:"",diasHorario:[{data:"2027-02-01T00:00:00",horaInicio:"10:00",horaFim:"11:00"}]}]}"#;
    let trecho = trecho_programacao(pagina);
    let pr = programacao(trecho);
    let vi: Vec<_> =
        pr.iter().map(|a| (a.data.as_str(), a.inicio.as_str(), a.fim.as_str(), a.titulo.as_str())).collect();
    let certo = [
        ("2027-01-06", "10:00", "11:30", "Webnário de Abertura"),
        ("2027-01-13", "15:00", "16:30", "O Diagnóstico — Parte 1"),
        ("2027-01-20", "", "", "O Diagnóstico — Parte 1"),
    ];
    assert_eq!(vi, certo);
    assert!(programacao(trecho_programacao("sem nada")).is_empty());
    let ld = json!({"startDate": "2027-01-06T10:00:00-03:00", "endDate": "2027-01-13T17:00:00-03:00"});
    let pagina = Pagina { ld, programa: trecho.into(), ..Default::default() };
    let mut x =
        analisar(&Candidato { url: "u".into(), titulo: "x".into() }, &pagina, "2027-01-06", em("2026-11-03T17:00"));
    let datas: Vec<_> = x.programacao.iter().map(|a| a.data.as_str()).collect();
    assert_eq!(datas, ["2027-01-06", "2027-01-13"], "a atividade fora dos dias do evento sai");
    em_brasilia(&mut x, 60);
    assert_eq!((x.programacao[0].inicio.as_str(), x.programacao[0].fim.as_str()), ("06:00", "07:30"));
}

#[test]
fn os_que_ja_passaram() {
    let velho = json!({
        "eventos": [{"id": "a", "nome": "A", "data": "2026-12-27", "odonto": {"sim": true}}],
        "proximos": [{"id": "b", "data": "2027-01-04"}],
        "passados": [{"id": "c", "data": "2026-12-01"}, {"id": "d", "data": "2026-10-01"}],
    });
    let ps = juntar_passados(&velho, "2026-12-28", "2026-10-29");
    assert_eq!(ps.iter().map(|e| e["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "c"]);
    assert_eq!(ps[0]["odonto"]["sim"], true);
    let hoje = de_iso("2026-12-28").unwrap();
    assert!(
        velho_demais("2026-12-01.json", hoje)
            && !velho_demais("2026-12-20.json", hoje)
            && !velho_demais("ultimo.json", hoje)
    );
}
