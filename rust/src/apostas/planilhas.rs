//! As planilhas gratuitas do football-data.co.uk e o teste no passado que sai delas.

use super::conta::{Conta, Jogo, Mercado, melhor_gratis, semana_de};
use super::leitura::num_texto;
use super::nomes::norm;
use super::regras::{BET365, PINNACLE, sem_margem};
use super::textos::VERSOES;
use super::{Contada, LIGAS};
use crate::conta::Resumo;
use crate::fonte::{Erro, Resposta};
use crate::num::{arred, maior};
use crate::tempo::{DIA, Dia, HORA, ano_mes_dia, dia_da_semana, dia_num, dia_utc, dia_valido, iso};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A temporada de agora e as 2 anteriores.
pub const TEMPORADAS: i64 = 3;
/// O Brasil tem um arquivo só, com todas as temporadas e só as odds de fechamento.
const DE_UM_ARQUIVO: &str = "BRA";
const MEDIA: &str = "média das casas";
const NOTA: &str = "A casa é a Bet365, no lugar da Betano (que não está nas planilhas do football-data); no Brasileirão a aposta é feita no fechamento.";

/// De quem são os preços e as colunas deles, em ordem de preferência.
type Colunas = &'static [(&'static str, &'static [&'static str])];
const COMUM: Colunas = &[
    (BET365, &["B365H", "B365D", "B365A"]),
    (MEDIA, &["AvgH", "AvgD", "AvgA"]),
    (MEDIA, &["BbAvH", "BbAvD", "BbAvA"]),
];
const JUSTA: Colunas = &[
    (PINNACLE, &["PSH", "PSD", "PSA"]),
    (PINNACLE, &["PH", "PD", "PA"]),
    (MEDIA, &["AvgH", "AvgD", "AvgA"]),
    (MEDIA, &["BbAvH", "BbAvD", "BbAvA"]),
];
const FECHAMENTO: Colunas = &[(PINNACLE, &["PSCH", "PSCD", "PSCA"]), (MEDIA, &["AvgCH", "AvgCD", "AvgCA"])];
const COMUM_GOLS: Colunas =
    &[(BET365, &["B365>2.5", "B365<2.5"]), (MEDIA, &["Avg>2.5", "Avg<2.5"]), (MEDIA, &["BbAv>2.5", "BbAv<2.5"])];
const JUSTA_GOLS: Colunas =
    &[(PINNACLE, &["P>2.5", "P<2.5"]), (MEDIA, &["Avg>2.5", "Avg<2.5"]), (MEDIA, &["BbAv>2.5", "BbAv<2.5"])];
const FECHAMENTO_GOLS: Colunas = &[(PINNACLE, &["PC>2.5", "PC<2.5"]), (MEDIA, &["AvgC>2.5", "AvgC<2.5"])];
const COMUM_BR: Colunas = &[
    (BET365, &["B365CH", "B365CD", "B365CA"]),
    (BET365, &["B365H", "B365D", "B365A"]),
    (MEDIA, &["AvgCH", "AvgCD", "AvgCA"]),
    (MEDIA, &["AvgH", "AvgD", "AvgA"]),
];
const JUSTA_BR: Colunas = &[
    (PINNACLE, &["PSCH", "PSCD", "PSCA"]),
    (PINNACLE, &["PH", "PD", "PA"]),
    (MEDIA, &["AvgCH", "AvgCD", "AvgCA"]),
    (MEDIA, &["AvgH", "AvgD", "AvgA"]),
];
/// As casas comuns, para a melhor odd (sem a Pinnacle, que é a justa, e sem a bolsa da Betfair).
const COMUNS: [[&str; 3]; 6] = [
    ["B365H", "B365D", "B365A"],
    ["BWH", "BWD", "BWA"],
    ["WHH", "WHD", "WHA"],
    ["1XBH", "1XBD", "1XBA"],
    ["IWH", "IWD", "IWA"],
    ["VCH", "VCD", "VCA"],
];

/// Uma planilha aberta: as colunas pelo nome.
pub struct Planilha {
    colunas: HashMap<String, usize>,
    linhas: Vec<csv::StringRecord>,
}

pub struct Linha<'a> {
    colunas: &'a HashMap<String, usize>,
    campos: &'a csv::StringRecord,
}

impl Planilha {
    pub fn abrir(texto: &str) -> Self {
        let mut leitor = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(texto.trim_start_matches('\u{feff}').as_bytes());
        let mut linhas = leitor.records().filter_map(Result::ok);
        let limpo = |c: &str| c.trim().trim_start_matches('\u{feff}').to_string();
        let colunas = linhas.next().map(|l| l.iter().enumerate().map(|(k, c)| (limpo(c), k)).collect());
        Planilha { colunas: colunas.unwrap_or_default(), linhas: linhas.collect() }
    }

    pub fn linhas(&self) -> impl Iterator<Item = Linha<'_>> {
        self.linhas.iter().map(|campos| Linha { colunas: &self.colunas, campos })
    }

    fn tem(&self, coluna: &str) -> bool {
        self.colunas.contains_key(coluna)
    }
}

impl<'a> Linha<'a> {
    /// O primeiro campo que não está vazio.
    pub fn campo(&self, nomes: &[&str]) -> Option<&'a str> {
        let cru = |c: &&str| self.campos.get(*self.colunas.get(*c)?).filter(|v| !v.is_empty());
        nomes.iter().find_map(cru).map(str::trim)
    }

    pub fn num(&self, nome: &str) -> Option<f64> {
        num_texto(self.campo(&[nome])?)
    }

    fn odds(&self, colunas: &[&str]) -> Option<Vec<f64>> {
        colunas.iter().map(|c| self.num(c).filter(|v| *v > 1.0)).collect()
    }

    fn primeiras(&self, grupos: Colunas) -> Option<(&'static str, Vec<f64>)> {
        grupos.iter().find_map(|(de_quem, cols)| Some((*de_quem, self.odds(cols)?)))
    }

    /// A maior odd de cada saída entre as casas comuns, ou None se só há a `base`.
    fn melhor(&self, base: &[f64]) -> Option<Vec<f64>> {
        let (mut out, mut n) = (base.to_vec(), 0);
        for vs in COMUNS.iter().filter_map(|c| self.odds(c)) {
            n += 1;
            out.iter_mut().zip(vs).for_each(|(a, b)| *a = maior(*a, b));
        }
        (n > 1 || out != base).then_some(out)
    }

    /// O dia do jogo (dd/mm/aaaa, dd/mm/aa ou aaaa-mm-dd).
    pub fn dia(&self) -> Option<Dia> {
        let s = self.campo(&["Date"])?;
        let n = |x: &str| x.bytes().all(|b| b.is_ascii_digit()).then(|| x.parse::<i64>().ok()).flatten();
        if let [d, m, a] = s.split('/').collect::<Vec<_>>()[..] {
            let ano = match (a.len(), n(a)?) {
                (4, a) => a,
                (1 | 2, a) => a + if a >= 69 { 1900 } else { 2000 },
                _ => return None,
            };
            return dia_valido(ano, n(m)?, n(d)?);
        }
        let [a, m, d] = s.split('-').collect::<Vec<_>>()[..] else { return None };
        if a.len() == 4 { dia_valido(n(a)?, n(m)?, n(d)?) } else { None }
    }

    /// O início do jogo (a hora da planilha é a do Reino Unido; sem ela, 15h).
    pub fn inicio(&self, dia: Dia) -> i64 {
        let hora = || {
            let mut p =
                self.campo(&["Time"]).filter(|x| !x.is_empty())?.split(':').map(|x| x.trim().parse::<i64>().ok());
            Some((p.next()??, p.next()??))
        };
        let (h, m) = hora().unwrap_or((15, 0));
        dia * DIA + h * HORA + m * 60_000 - if horario_de_verao(dia) { HORA } else { 0 }
    }
}

/// No Reino Unido, do último domingo de março ao de outubro.
fn horario_de_verao(d: Dia) -> bool {
    let (ano, ..) = ano_mes_dia(d);
    let ultimo_domingo = |mes| dia_valido(ano, mes, 31).map(|x| x - (dia_da_semana(x) + 1) % 7);
    ultimo_domingo(3).is_some_and(|x| d >= x) && ultimo_domingo(10).is_some_and(|x| d < x)
}

fn mercado(
    ln: &Linha<'_>,
    comum: Colunas,
    justa: Colunas,
    fechamento: Colunas,
) -> Option<(Mercado, [Option<&'static str>; 3])> {
    let (da_casa, odds) = ln.primeiras(comum)?;
    let (da_justa, preco) = ln.primeiras(justa)?;
    let p = sem_margem(&preco)?;
    let fim = ln.primeiras(fechamento);
    let m = Mercado {
        odds: odds.into_iter().map(Some).collect(),
        justa: p,
        fechamento: fim.as_ref().and_then(|f| sem_margem(&f.1)),
        da_justa: preco,
        melhor: None,
        em: 0,
    };
    Some((m, [Some(da_casa), Some(da_justa), fim.map(|f| f.0)]))
}

/// Os jogos de uma planilha com placar e odds, entre `desde` e `ate`.
pub fn jogos_da_planilha(texto: &str, liga: &str, desde: i64, ate: i64) -> Vec<Jogo> {
    let p = Planilha::abrir(texto);
    let so_fechamento = !p.tem("HomeTeam") && p.tem("Home");
    let ler = |ln: Linha<'_>| {
        let time = |nomes: &[&str]| ln.campo(nomes).filter(|x| !x.is_empty());
        let (casa, fora) = (time(&["HomeTeam", "Home", "HT"])?, time(&["AwayTeam", "Away", "AT"])?);
        let gols = |nomes: &[&str]| ln.campo(nomes).and_then(num_texto).map(|g| g as i64);
        let placar = [gols(&["FTHG", "HG"])?, gols(&["FTAG", "AG"])?];
        let dia = ln.dia()?;
        let inicio = ln.inicio(dia);
        if inicio < desde || inicio > ate {
            return None;
        }
        let ((mut resultado, [comum, da_justa, do_fechamento]), gols) = if so_fechamento {
            (mercado(&ln, COMUM_BR, JUSTA_BR, &[])?, None)
        } else {
            (mercado(&ln, COMUM, JUSTA, FECHAMENTO)?, mercado(&ln, COMUM_GOLS, JUSTA_GOLS, FECHAMENTO_GOLS))
        };
        if !so_fechamento {
            resultado.melhor = ln.melhor(&resultado.odds.iter().flatten().copied().collect::<Vec<_>>());
        }
        Some(Jogo {
            id: format!("{liga}-{}-{}-{}", iso(dia), norm(casa), norm(fora)),
            liga: liga.into(),
            casa: casa.into(),
            fora: fora.into(),
            inicio,
            placar,
            resultado: Some(resultado),
            gols: gols.map(|g| g.0),
            comum: comum.map(Into::into),
            da_justa,
            do_fechamento,
        })
    };
    p.linhas().filter_map(ler).collect()
}

/// Os códigos das últimas `n` temporadas europeias ("2627") e o começo da mais antiga.
pub fn temporadas(agora: i64, n: i64) -> (Vec<String>, i64) {
    let (ano, mes, _) = ano_mes_dia(dia_utc(agora));
    let atual = if mes >= 7 { ano } else { ano - 1 };
    let codigos = (atual - n + 1..=atual).map(|a| format!("{:02}{:02}", a % 100, (a + 1) % 100)).collect();
    (codigos, dia_valido(atual - n + 1, 7, 1).unwrap_or(0) * DIA)
}

/// Os endereços das planilhas de uma divisão nas temporadas dadas.
pub fn enderecos(div: &str, temporadas: &[String]) -> Vec<String> {
    if div == DE_UM_ARQUIVO {
        return vec![format!("https://www.football-data.co.uk/new/{div}.csv")];
    }
    temporadas.iter().map(|t| endereco(div, t)).collect()
}

pub fn endereco(div: &str, temporada: &str) -> String {
    format!("https://www.football-data.co.uk/mmz4281/{temporada}/{div}.csv")
}

/// A temporada que ainda não começou dá 404: não é erro.
pub fn ainda_nao_comecou(e: &Erro, url: &str, div: &str, temporadas: &[String]) -> bool {
    e.codigo() == Some(404) && temporadas.last().is_some_and(|t| url.ends_with(&format!("{t}/{div}.csv")))
}

/// Os jogos das últimas `n` temporadas, em ordem e sem repetir, e o que veio. Erro se nenhuma planilha veio.
pub fn baixar(
    fonte: &mut Contada<'_>,
    agora: i64,
    n: i64,
    log: &mut Vec<String>,
    erros: &mut Vec<String>,
) -> Resposta<(Vec<Jogo>, Value)> {
    let (temps, ini) = temporadas(agora, n);
    let (mut jogos, mut vieram, mut falhas) = (vec![], 0, vec![]);
    for liga in &LIGAS {
        let Some(div) = liga.planilha else { continue };
        for url in enderecos(div, &temps) {
            match fonte.arquivo(&url, "csv") {
                Ok(texto) => {
                    jogos.extend(jogos_da_planilha(&texto, liga.id, ini, agora));
                    vieram += 1;
                }
                Err(e) if ainda_nao_comecou(&e, &url, div, &temps) => {}
                Err(e) => {
                    let partes: Vec<&str> = url.split('/').collect();
                    falhas.push(format!("{}: {e}", partes[partes.len() - 2..].join("/")));
                }
            }
        }
    }
    if vieram == 0 {
        falhas.truncate(3);
        return Err(Erro(format!("nenhuma planilha do football-data veio: {}", falhas.join("; "))));
    }
    for f in falhas {
        erros.push(format!("planilha {f}"));
        log.push(format!("  apostas: planilha {f}"));
    }
    jogos.sort_by_key(|j| j.inicio);
    let mut vistos = HashSet::new();
    jogos.retain(|j| vistos.insert(j.id.clone()));
    let total = jogos.len().max(1) as f64;
    let quantos = |f: &dyn Fn(&&Jogo) -> bool| jogos.iter().filter(f).count();
    let parte = |f: &dyn Fn(&&Jogo) -> bool| arred(quantos(f) as f64 / total, 3);
    let por_liga: IndexMap<&str, usize> =
        LIGAS.iter().map(|l| (l.id, quantos(&|j| j.liga == l.id))).filter(|x| x.1 > 0).collect();
    let info = json!({"jogos": jogos.len(), "planilhas": vieram, "temporadas": temps, "porLiga": por_liga,
        "justaPinnacle": parte(&|j| j.da_justa == Some(PINNACLE)),
        "fechamentoPinnacle": parte(&|j| j.do_fechamento == Some(PINNACLE)),
        "casaBet365": parte(&|j| j.comum.as_deref() == Some(BET365)),
        "comGols": parte(&|j| j.gols.is_some()), "fonte": "football-data.co.uk"});
    Ok((jogos, info))
}

/// Todas as versões (menos as que só existem ao vivo) nos jogos do passado, em contas novas.
pub fn simular_passado(jogos: &[Jogo], ini: i64, fim: i64) -> IndexMap<String, Resumo> {
    let mut semanas: BTreeMap<i64, Vec<&Jogo>> = BTreeMap::new();
    for j in jogos {
        semanas.entry(semana_de(j.inicio)).or_default().push(j);
    }
    let da_versao = |v| {
        let mut c = Conta::nova(v, ini, None);
        c.marcar(ini);
        if c.gratis() {
            for (j, ap) in semanas.values().filter_map(|s| {
                let ap = melhor_gratis(s.iter().copied())?.1;
                Some((s.iter().find(|j| j.id == ap.j)?, ap))
            }) {
                c.abrir(ap.clone());
                c.liquidar(&ap, j.placar, j.inicio + 2 * HORA, None);
            }
        } else {
            for j in jogos {
                let t = j.inicio + 2 * HORA;
                for ap in c.decidir(j) {
                    c.abrir(ap.clone());
                    c.liquidar(&ap, j.placar, t, None);
                }
                c.marcar(t);
            }
        }
        completar(&mut c, fim);
        c.e.curva.extra = c.extra(None);
        (v.id.to_string(), Resumo { nota: Some(NOTA.into()), ..c.e.curva.resumo().no_periodo(ini, fim, false) })
    };
    VERSOES.iter().filter(|v| !v.so_ao_vivo()).map(da_versao).collect()
}

/// Um ponto por dia na série: os dias sem aposta repetem o anterior.
fn completar(c: &mut Conta, ate: i64) {
    let curva = &mut c.e.curva;
    let mut ultimo = curva.capital;
    for d in dia_num(curva.inicio)..=dia_num(ate) {
        ultimo = *curva.serie.entry(iso(d)).or_insert_with(|| arred(ultimo, 4));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const EUROPA: &str = "\u{feff}Div,Date,Time,HomeTeam,AwayTeam,FTHG,FTAG,B365H,B365D,B365A,BWH,BWD,BWA,PSH,PSD,PSA,PSCH,PSCD,PSCA\n\
        E0,16/08/2025,12:30,Liverpool,Bournemouth,4,2,1.30,6.0,8.5,1.28,6.5,9.0,1.31,6.1,9.2,1.29,6.3,9.8\n\
        E0,31/02/2025,12:30,Leeds,Everton,1,0,2,3,4,2,3,4,2,3,4,2,3,4\n\
        E0,17/08/2025,,Arsenal,Man United,1,0,2.0,,3.9,,,,2.0,3.5,4.0\n\
        E0,17/01/26,,Fulham,Leeds,1,1,2.1,3.4,3.6\n";

    #[test]
    fn le_a_planilha() {
        let js = jogos_da_planilha(EUROPA, "eng", 0, i64::MAX);
        assert_eq!(js.len(), 1); // o dia que não existe, a odd que falta e o jogo sem a justa ficam de fora
        let (j, m) = (&js[0], js[0].resultado.as_ref().unwrap());
        assert_eq!((j.id.as_str(), j.placar), ("eng-2025-08-16-liverpool-bournemouth", [4, 2]));
        assert_eq!(j.inicio, crate::tempo::instante_iso("2025-08-16T11:30:00Z").unwrap()); // horário de verão
        assert_eq!((j.comum.as_deref(), j.da_justa, j.do_fechamento), (Some(BET365), Some(PINNACLE), Some(PINNACLE)));
        assert_eq!(m.melhor, Some(vec![1.3, 6.5, 9.0]));
        assert!(jogos_da_planilha("", "eng", 0, i64::MAX).is_empty());
        let br = "Country,Home,Away,Date,Time,HG,AG,PSCH,PSCD,PSCA,B365CH,B365CD,B365CA\n\
            Brazil,Flamengo RJ,Bahia,02/11/2026,21:30,2,0,1.5,4.2,7.0,1.52,4.0,6.5\n";
        let j = &jogos_da_planilha(br, "bra", 0, i64::MAX)[0];
        assert!(j.gols.is_none() && j.resultado.as_ref().unwrap().fechamento.is_none());
        assert_eq!(j.inicio, crate::tempo::instante_iso("2026-11-02T21:30:00Z").unwrap());
    }

    #[test]
    fn as_temporadas() {
        let em = |s| temporadas(crate::tempo::instante_iso(s).unwrap(), 2).0;
        assert_eq!(
            (em("2026-12-22"), em("2026-06-30")),
            (vec!["2526".into(), "2627".to_string()], vec!["2425".into(), "2526".to_string()])
        );
    }
}
