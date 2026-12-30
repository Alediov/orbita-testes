use super::*;
use std::collections::HashMap;

fn cartao(slug: &str, orgao: &str, quando: &str, uf: &str) -> String {
    format!(
        r#"<div class="na" onclick="myClick(event)" data-url="x"><div class="ca"><a href="{BASE}/noticias/{slug}" title="{orgao} abre &amp; chama" rel="bookmark" style="display:block;">{orgao}</a><div class="cb"></div><div class="cc">{uf}</div><div class="cd">10 vagas até R$ 2.500,10<br><span>Vários Cargos<br><span>Médio / Superior</span></span>
</div><div class="ce"><span>{quando}</span></div><div class="clear"></div></div>&nbsp;</div>"#
    )
}

fn noticia(corpo: &str) -> String {
    format!(
        r#"<abbr class="published" title="2026-12-22T12:07:12-03:00">x</abbr><div itemprop="articleBody">{corpo}</div></article><p>Cascavel no rodapé</p>"#
    )
}

const DAQUI: &str = "<p>Em Cascavel (PR), a prefeitura abriu concurso.</p><p>Segundo o edital, as oportunidades são para os cargos de:</p>\
    <p>Nível fundamental</p><ul><li>Pedreiro (2 vagas e cadastro de reserva)</li></ul><p>Nível médio e técnico</p>\
    <ul><li>Agente Funerário (cadastro de reserva)</li><li>Professor de Educação Infantil (cadastro de reserva)</li>\
    <li>Técnico em Farmácia (cadastro de reserva)</li></ul><p>Nível superior</p><ul><li>Professor (cadastro de reserva)</li></ul>\
    <p>A taxa é de R$ 60,00 para nível fundamental. O pagamento poderá ser feito até 1º de fevereiro de 2027.</p>\
    <p>A seleção terá prova objetiva, prevista para 28 de fevereiro de 2027, em Cascavel (PR). Os horários e locais das \
    provas escritas serão divulgados em 23 de fevereiro de 2027.</p>";
const CRO: &str = "<p>Os cargos são:</p><p>Curitiba</p><ul><li>Contador (1 vaga)</li></ul><p>Cascavel</p>\
    <ul><li>Fiscal (2 vagas)</li></ul><p>A prova objetiva será em 28/02/2027.</p>";

fn lida(corpo: &str) -> Noticia {
    ler_noticia(&noticia(corpo)).unwrap()
}

/// O site de mentira: as páginas do mapa e as que estão fora do ar.
#[derive(Default)]
struct Falso(HashMap<String, String>, Vec<String>);

impl Site for Falso {
    fn pegar(&mut self, url: &str) -> Result<String, Erro> {
        if self.1.iter().any(|u| u == url) {
            return Err(Erro::Outro("fora do ar".into()));
        }
        self.0.get(url).cloned().ok_or(Erro::NaoExiste)
    }
}

fn u(caminho: &str) -> String {
    format!("{BASE}/{caminho}")
}

#[test]
fn le_o_prazo() {
    for (texto, de, ate) in [
        ("01 a<br>31/01/2027", "2027-01-01", "2027-01-31"),
        ("30/12 a 01/02/2027", "2026-12-30", "2027-02-01"),
        ("30/12/2026 a 01/02/2027", "2026-12-30", "2027-02-01"),
        ("Prorrogado até 14/01/2027", "", "2027-01-14"),
        ("Suspenso", "", ""),
    ] {
        assert_eq!(prazo(texto), (de.to_string(), ate.to_string()), "{texto}");
    }
}

#[test]
fn le_a_lista_do_estado() {
    let pagina = cartao("a", "Órgão", "12/01/2027", "PR") + &cartao("b", "Outro", "12/01/2027", "SC");
    let [c] = &ler_lista(&pagina, "PR")[..] else { panic!("só o do Paraná") };
    assert_eq!((c.id.as_str(), c.titulo.as_str()), ("a", "Órgão abre & chama"));
    assert_eq!((c.vagas, c.salario_ate), (Some(10), Some(2500.10)));
    assert_eq!(c.niveis, ["medio", "superior"]);
}

#[test]
fn le_a_noticia() {
    let n = lida(DAQUI);
    let cargos: Vec<_> = n.cargos.iter().map(|c| (c.nome.as_str(), c.nivel.as_str())).collect();
    let certos = [
        ("Pedreiro", "fundamental"),
        ("Agente Funerário", "medio"),
        ("Professor de Educação Infantil", "magisterio"),
        ("Técnico em Farmácia", "tecnico"),
        ("Professor", "superior"),
    ];
    assert_eq!(cargos, certos);
    assert_eq!((n.cargos[0].vagas, n.cargos[0].reserva), (Some(2), true));
    assert_eq!((n.prova.as_str(), n.publicado_em.as_str()), ("2027-02-28", "2026-12-22"));
    assert!(n.taxa.contains("R$ 60,00"));
}

#[test]
fn cidade_do_cargo() {
    let n = lida(CRO);
    let cargos: Vec<_> = n.cargos.iter().map(|c| (c.nome.as_str(), c.local.as_str(), c.nivel.as_str())).collect();
    assert_eq!(cargos, [("Contador", "Curitiba", ""), ("Fiscal", "Cascavel", "")]);
    assert!(!n.cita_cascavel.is_empty());
    assert!(lida("<p>Prova em Cascavel - CE.</p>").cita_cascavel.is_empty());
    assert!(ler_noticia("<p>outra coisa</p>").is_err());
}

#[test]
fn provas_passadas() {
    assert_eq!(paginas_de_provas("Prefeitura de Cascavel"), ["pref-cascavel-pr"]);
    assert_eq!(paginas_de_provas("CRO/PR - Conselho Regional de Odontologia do Paraná"), ["cro-pr"]);
    let prova = |n: &str| format!(r#"<a href="/provas/download/{n}">x</a>"#);
    let um = prova("agente-de-combate-a-endemias-prefeitura-cascavel-pr-consulplan-2014")
        + &prova("medico-prefeitura-cascavel-pr-consulplan-2016");
    let dois = prova("agente-comunitario-de-saude-prefeitura-cascavel-pr-objetiva-concursos-2020");
    let pagina = |n: &str| u(&format!("provas/pref-cascavel-pr{n}"));
    let mut site = Falso([(pagina(""), um), (pagina("/2"), dois), (pagina("/3"), String::new())].into(), vec![]);
    let nomes = provas_do_orgao("Prefeitura de Cascavel", &mut site).unwrap_or_default();
    assert_eq!(nomes.len(), 3);
    let cargo =
        |nome: &str| Cargo { nome: nome.into(), nivel: "".into(), vagas: None, reserva: false, local: "".into() };
    let cargos = [cargo("Agente Comunitário de Saúde, área Palmeiras"), cargo("Agente de Combate às Endemias")];
    let p = provas_dos_cargos("Prefeitura de Cascavel", &cargos, &nomes);
    let achadas: Vec<_> = p.iter().map(|x| (x["cargo"].as_str().unwrap(), x["ano"].as_i64().unwrap())).collect();
    assert_eq!(achadas, [("Agente Comunitário de Saúde", 2020), ("Agente de Combate às Endemias", 2014)]);
    assert!(p[0]["url"].as_str().unwrap().ends_with("objetiva-concursos-2020"));
}

#[test]
fn noticia_nova_do_mesmo_concurso_guarda_o_id() {
    let mut c = ler_lista(&cartao("b", "CRO", "14/01/2027", "PR"), "").remove(0);
    let velho = |prova: &str| IndexMap::from([("a".to_string(), json!({"id": "a", "orgao": "CRO", "prova": prova}))]);
    let cands = |ids: &[&str]| ids.iter().map(|i| i.to_string()).collect::<HashSet<_>>();
    c.id = "b".into();
    assert_eq!(mesmo_de_antes(&c, "2027-02-28", &velho("2027-02-28"), &cands(&["b"])), "a");
    assert_eq!(mesmo_de_antes(&c, "2027-02-28", &velho("2027-02-28"), &cands(&["a", "b"])), "b");
    assert_eq!(mesmo_de_antes(&c, "2027-02-28", &velho("2027-03-01"), &cands(&["b"])), "b");
}

#[test]
fn os_materiais_daqui_estao_certos() {
    let mut log = vec![];
    let pasta = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../espelho/tools/concursos/materiais"));
    let lidos = ler_materiais(&[pasta], &mut log);
    assert!(log.is_empty(), "{log:?}");
    assert!(!lidos.is_empty() && lidos.iter().all(|m| m.mostra.contains_key("resumo")));
}

#[test]
fn material_torto_fica_de_fora() {
    let bom = json!({"orgao": "X", "prova": "2027-02-28", "resumo": ["Oi."],
        "arquivos": [{"tipo": "edital", "nome": "E", "url": "https://x/e"}]});
    assert_eq!(defeito(&bom), Ok(()));
    let com = |campo: &str, v: Value| {
        let mut m = bom.clone();
        m[campo] = v;
        m
    };
    for torto in [
        json!([]),
        json!({}),
        com("prova", json!("28/02")),
        com("resumo", json!([])),
        com("resumo", json!("Oi")),
        com("cargos", json!([{"nome": "A", "materias": [{"nome": "P", "questoes": "5"}]}])),
        com("arquivos", json!([{"tipo": "edital", "nome": "E", "url": "http://x"}])),
        com("prazos", json!([{"nome": "P", "ate": "amanhã"}])),
    ] {
        assert!(defeito(&torto).is_err(), "{torto}");
    }
    let pasta = std::env::temp_dir().join(format!("materiais-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("a.json"), com("resumo", json!([])).to_string()).unwrap();
    std::fs::write(pasta.join("b.json"), com("outra", json!(1)).to_string()).unwrap();
    let mut log = vec![];
    let lidos = ler_materiais(std::slice::from_ref(&pasta), &mut log);
    std::fs::remove_dir_all(&pasta).unwrap();
    assert_eq!(log, ["material a.json recusado: resumo"]);
    assert_eq!(lidos.len(), 1);
    assert_eq!(lidos[0].mostra.keys().collect::<BTreeSet<_>>(), BTreeSet::from([&"arquivos".into(), &"resumo".into()]));
}

#[test]
fn rodadas_seguidas() {
    let (cascavel, sul) = (u("concursos/pr/cascavel"), u("concursos/sul/"));
    let mut estado = Estado { ultimo: Value::Null, indice: IndexMap::new() };
    let mut rodada = |hoje: &str, prazo: &str, cair: Vec<String>| {
        let paginas = [
            (
                cascavel.clone(),
                cartao("daqui", "Prefeitura de Cascavel", prazo, "PR") + &cartao("velho", "X", "10/10/2020", "PR"),
            ),
            (sul.clone(), cartao("cro", "CRO", "14/01/2027", "PR") + &cartao("longe", "Y", "14/01/2027", "PR")),
            (u("concursos/nacional/"), String::new()),
            (u("noticias/daqui"), noticia(DAQUI)),
            (u("noticias/cro"), noticia(CRO)),
            (u("noticias/longe"), noticia("<p>Em Londrina.</p>")),
        ];
        let antes = std::mem::replace(&mut estado, Estado { ultimo: Value::Null, indice: IndexMap::new() });
        estado = rodar(hoje, "agora", antes, &[], &mut Falso(paginas.into(), cair), &mut vec![]);
        estado.ultimo.clone()
    };
    let resumo = |v: &Value, campos: &[&str]| -> Vec<Vec<String>> {
        let lista = v["concursos"].as_array().unwrap();
        lista.iter().map(|c| campos.iter().map(|k| campo(c, k).to_string()).collect()).collect()
    };
    let um = rodada("2026-12-29", "31/01/2027", vec![]);
    assert_eq!(resumo(&um, &["id", "onde", "novoEm"]), [["daqui", "sede", ""], ["cro", "citado", ""]]);
    let dois = rodada("2026-12-30", "10/02/2027", vec![]);
    assert_eq!(dois["concursos"][0]["prorrogadoDe"], "2027-01-31");
    let caiu = rodada("2026-12-31", "31/01/2027", vec![cascavel.clone(), sul.clone()]);
    assert_ne!(caiu["erro"], "");
    assert_eq!(resumo(&caiu, &["id"]).len(), 2);
    let fim = rodada("2027-01-20", "31/01/2027", vec![cascavel.clone()]);
    assert_eq!(resumo(&fim, &["id"]), [["daqui"]]);
}
