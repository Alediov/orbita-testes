//! Os palpites do Theo Borges (config/bdm/<data>.json, extraídos no repositório do app): a leitura, o jogo de cada um,
//! as apostas das contas que os seguem e o que se conta deles.

use super::conta::{Aposta, CONFIANCA, Conta, LEITURA, Modo, Partida, Regra};
use super::leitura::{cheio, curto, em_texto, instante, num};
use super::mercados::{Precos, momentos, preco_em, precos_em, sintetico};
use super::nomes::{mesmo_time, norm};
use super::regras::{Mk, Placar, devolve, ganhou, justas, sem_margem, todos};
use super::vivo::JogoSeguido;
use crate::num::{arred, media, primeiro_maior};
use crate::tempo::{DIA, HORA, de_iso, dia_de, dia_num, ms_do_dia};
use crate::texto::num_br;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Palpites mais velhos que isto, quando aparecem, não contam.
const LER_DIAS: i64 = 10;
/// Por quantos dias os palpites já resolvidos ficam no estado (os números ficam nos contadores).
const GUARDAR_DIAS: i64 = 30;
const IGNORADOS_MAX: usize = 300;
/// Palpites mostrados no app.
const ULTIMOS: usize = 12;
/// Os dias e os palpites do theo.json (o Placar).
const PLACAR_DIAS: i64 = 21;
const PLACAR_MAX: usize = 200;

// o histórico do método dele: os últimos jogos do mandante em casa e do visitante fora e os confrontos diretos
pub const HIST_N: usize = 8;
pub const HIST_H2H: usize = 4;
/// Jogos na média da liga somados à amostra (o desconto quando ela é pequena).
pub const HIST_PESO: f64 = 6.0;
/// Jogos mínimos de cada lado.
pub const HIST_MIN: usize = 5;
/// Jogos da liga para a média (≈ uma temporada).
const HIST_BASE: usize = 380;

const DEPOIS_DO_INICIO: &str = "visto depois do início do jogo";
/// o motivo, no arquivo, do palpite tirado por correção, e como ele aparece no teste
const RETIRADO: &str = "retirado";
const SAIU_ANTES: &str = "retirado antes do jogo";
/// o motivo, no arquivo, do palpite que só a Íris leu na transcrição: fica registrado, sem aposta
const SO_IRIS: &str = "so_iris";
const SO_A_IRIS: &str = "só a Íris leu";
const SEM_ODDS: &str = "sem odds antes do jogo";
const SEM_HISTORICO: &str = "sem histórico";
const SEM_SALDO: &str = "sem saldo na conta";
const FORA_DO_TESTE: &str = "mercado fora do teste";
const APOSTADO: &str = "apostado";

impl Mk {
    fn nome(self) -> &'static str {
        match self {
            Mk::Resultado => "Resultado (1X2)",
            Mk::Dupla => "Dupla chance",
            Mk::Dnb => "Empate anula",
            Mk::Ou => "Mais/menos gols",
            Mk::Ah => "Handicap asiático",
            Mk::Btts => "Ambas marcam",
            Mk::Cartoes => "Cartões",
            Mk::Escanteios => "Escanteios",
            Mk::Outro => "Outro mercado",
        }
    }

    /// As seleções que um palpite pode ter; nos mercados com preço, na ordem dos preços.
    fn selecoes(self) -> &'static [&'static str] {
        match self {
            Mk::Resultado => &["mandante", "empate", "visitante"],
            Mk::Dupla => &["1x", "12", "x2"],
            Mk::Dnb | Mk::Ah => &["mandante", "visitante"],
            Mk::Ou => &["mais", "menos"],
            Mk::Btts => &["sim", "nao"],
            Mk::Cartoes | Mk::Escanteios => &["mais", "menos", "mandante", "visitante"],
            Mk::Outro => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Situacao {
    #[default]
    Esperando,
    Apostado,
    Liquidado,
    Anulado,
    Fora,
}

/// A chance de uma seleção pelos últimos jogos dos dois times.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chance {
    pub p: f64,
    /// a média da liga
    base: f64,
    /// no mandante em casa, no visitante fora e nos confrontos
    taxas: [Option<f64>; 3],
    n: [usize; 3],
    /// as três amostras acima da média da liga: a convergência
    forte: bool,
}

/// Um palpite, como fica no estado.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Palpite {
    id: String,
    m: Option<String>,
    v: Option<String>,
    comp: Option<String>,
    /// o início do jogo
    pub i: Option<i64>,
    pub dia: String,
    pub mk: Mk,
    /// a linha (2,5 gols)
    ln: Option<f64>,
    sel: Option<String>,
    /// a odd citada no vídeo
    oc: Option<f64>,
    vid: Option<String>,
    fora: bool,
    motivo: Option<String>,
    #[serde(default)]
    conf: Option<String>,
    /// quem leu o palpite na transcrição (LEITURA)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    leit: Option<String>,
    /// quando a rodada o viu
    #[serde(default)]
    visto: i64,
    #[serde(default)]
    pub st: Situacao,
    /// o jogo acompanhado, e se lá os lados estão trocados
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inv: Option<bool>,
    /// conta → o que aconteceu com ele nela
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    gat: IndexMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hist: Option<Chance>,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    odds: IndexMap<String, f64>,
    /// na conta "Seguir o Theo": a odd, o CLV, a justa, a do fechamento, a casa e a hora do preço
    #[serde(default, skip_serializing_if = "Option::is_none")]
    o: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pj: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pfj: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    casa: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    t: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aprox: Option<bool>,
    /// o resultado em R$ e o placar
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pl: Option<Placar>,
}

/// A linha de um mercado: "2,5"; os quartos do handicap com as duas casas ("-1,25").
fn linha(x: f64) -> String {
    num_br(x, if (x * 2.0).fract() == 0.0 { 1 } else { 2 })
}

fn eh_dia(s: &str) -> bool {
    s.len() == 10 && s.bytes().enumerate().all(|(k, b)| if k == 4 || k == 7 { b == b'-' } else { b.is_ascii_digit() })
}

impl Palpite {
    /// Um palpite do arquivo do `dia`. None se não der para usar.
    fn ler(x: &Value, dia: &str, video: Option<&str>) -> Option<Self> {
        let palavra = |k: &str| em_texto(&x[k]).trim().to_lowercase();
        let mk = Mk::da_chave(&palavra("mercado"))?;
        let inicio = if cheio(&x["inicio"]) { em_texto(&x["inicio"]) } else { String::new() };
        let do_inicio: String = inicio.chars().take(10).collect();
        Some(Palpite {
            id: curto(&x["id"], 40)?,
            m: curto(&x["mandante"], 60),
            v: curto(&x["visitante"], 60),
            comp: curto(&x["competicao"], 60),
            i: if inicio.contains('T') { instante(&x["inicio"]) } else { None },
            dia: if eh_dia(&do_inicio) { do_inicio } else { dia.into() },
            mk,
            ln: num(&x["linha"]),
            sel: Some(palavra("selecao")).filter(|s| mk.selecoes().contains(&s.as_str())),
            oc: num(&x["oddCitada"]).filter(|o| (1.01..=50.0).contains(o)).map(|o| arred(o, 3)),
            vid: video.map(Into::into),
            fora: cheio(&x["fora"]),
            motivo: x["motivo"].as_str().map(Into::into),
            conf: Some(palavra("conviccao")).filter(|c| CONFIANCA.iter().any(|k| k.0 == c)),
            leit: Some(palavra("leitura")).filter(|c| LEITURA.iter().any(|k| k.0 == c)),
            visto: 0,
            st: Situacao::Esperando,
            fx: None,
            inv: None,
            gat: IndexMap::new(),
            hist: None,
            odds: IndexMap::new(),
            o: None,
            clv: None,
            pj: None,
            pfj: None,
            casa: None,
            t: None,
            aprox: None,
            r: None,
            pl: None,
        })
    }

    /// O instante `ms` do dia do palpite.
    fn no_dia(&self, ms: i64) -> i64 {
        de_iso(&self.dia).map_or(0, |d| ms_do_dia(d) + ms)
    }

    /// O início do jogo; sem ele, o fim do dia.
    fn limite(&self) -> i64 {
        self.i.unwrap_or_else(|| self.no_dia(DIA - 60_000))
    }

    fn ordem(&self) -> (i64, &str) {
        (self.i.unwrap_or_else(|| self.no_dia(12 * HORA)), &self.id)
    }

    fn mercado(&self) -> String {
        let nome = self.mk.nome();
        match (self.mk, self.ln) {
            (Mk::Ou, Some(l)) => format!("Mais/menos de {} gols", linha(l)),
            (Mk::Ah | Mk::Cartoes | Mk::Escanteios, Some(l)) => format!("{nome} ({})", linha(l)),
            _ => nome.into(),
        }
    }

    /// "Flamengo vence", "mais de 2,5 gols"…
    fn selecao(&self) -> String {
        let Some(sel) = self.sel.as_deref() else { return self.mercado() };
        let nome = |x: &Option<String>, sem: &str| x.clone().unwrap_or_else(|| sem.into());
        let (m, v) = (nome(&self.m, "mandante"), nome(&self.v, "visitante"));
        let lado = if sel == "mandante" { &m } else { &v };
        let ln = self.ln.map_or(String::new(), |l| format!(" {}", linha(l)));
        let unidade = match self.mk {
            Mk::Ou => "gols",
            Mk::Cartoes => "cartões",
            Mk::Escanteios => "escanteios",
            _ => "",
        };
        match (self.mk, sel) {
            (Mk::Resultado, "empate") => "empate".into(),
            (Mk::Resultado, _) => format!("{lado} vence"),
            (Mk::Dupla, "1x") => format!("{m} ou empate"),
            (Mk::Dupla, "12") => format!("{m} ou {v}"),
            (Mk::Dupla, _) => format!("empate ou {v}"),
            (Mk::Dnb, _) => format!("{lado} (empate anula)"),
            (Mk::Btts, "sim") => "ambas marcam".into(),
            (Mk::Btts, _) => "não ambas marcam".into(),
            (Mk::Ah, _) if self.ln.is_some() => {
                let x = self.ln.unwrap_or(0.0);
                let sinal = if x > 0.0 {
                    "+"
                } else if x < 0.0 {
                    "−"
                } else {
                    ""
                };
                format!("{lado} {sinal}{} (handicap)", linha(x.abs()))
            }
            (_, "mais" | "menos") => format!("{sel} de{ln} {unidade}"),
            _ => format!("{lado}: {unidade}{ln}"),
        }
    }

    /// Se o teste sabe precificar o palpite; senão, por que não.
    fn precificavel(&self) -> Result<(), String> {
        if self.fora {
            return Err(match self.motivo.as_deref() {
                Some("ao_vivo") => "plano para o ao vivo",
                Some("condicional") => "palpite condicional",
                Some("cartoes") => "cartões",
                Some("sem_jogo") => "sem jogo definido",
                Some(RETIRADO) => SAIU_ANTES,
                Some(SO_IRIS) => SO_A_IRIS,
                _ => "fora do plano",
            }
            .into());
        }
        if self.m.is_none() || self.v.is_none() {
            return Err("sem jogo definido".into());
        }
        let serve = match self.mk {
            Mk::Resultado | Mk::Dupla | Mk::Dnb | Mk::Btts => self.sel.is_some(),
            Mk::Ou => self.sel.is_some() && self.ln == Some(2.5),
            _ => false,
        };
        if serve { Ok(()) } else { Err(format!("{FORA_DO_TESTE}: {}", self.mercado())) }
    }

    /// Se o palpite é do jogo `casa` × `fora`: Some(lados trocados?).
    fn do_jogo(&self, casa: &str, fora: &str, inicio: i64) -> Option<bool> {
        let na_hora = match self.i {
            Some(i) => (inicio - i).abs() <= 3 * HORA,
            // sem a hora: o mesmo dia ou o seguinte (os jogos depois da meia-noite)
            None => de_iso(&self.dia).is_some_and(|d| (d..=d + 1).contains(&dia_num(inicio))),
        };
        let (m, v) = (self.m.as_deref()?, self.v.as_deref()?);
        if !na_hora {
            None
        } else if mesmo_time(m, casa) && mesmo_time(v, fora) {
            Some(false)
        } else {
            (mesmo_time(m, fora) && mesmo_time(v, casa)).then_some(true)
        }
    }

    pub fn eh_do_jogo(&self, casa: &str, fora: &str, inicio: i64) -> bool {
        self.do_jogo(casa, fora, inicio).is_some()
    }

    /// A posição da seleção nos preços do mercado, na ordem do jogo acompanhado.
    pub fn posicao(&self) -> Option<usize> {
        let sels = self.mk.selecoes();
        let k = sels.iter().position(|s| Some(*s) == self.sel.as_deref())?;
        let troca = self.inv == Some(true) && !matches!(self.mk, Mk::Ou | Mk::Btts);
        Some(if troca { sels.len() - 1 - k } else { k })
    }

    /// A competição europeia do palpite, pelo nome que o Theo deu.
    fn competicao(&self) -> Option<&'static str> {
        let c = norm(self.comp.as_deref().unwrap_or(""));
        let das: [(&str, &[&str]); 3] =
            [("ucl", &["champions"]), ("uel", &["europa league", "liga europa"]), ("uecl", &["conference"])];
        das.iter().find(|(_, frases)| frases.iter().any(|f| c.contains(f))).map(|x| x.0)
    }

    fn retirado(&self) -> bool {
        self.st == Situacao::Fora && matches!(self.motivo.as_deref(), Some(SAIU_ANTES | SO_A_IRIS))
    }

    fn vezes(&self) -> f64 {
        let conf = self.conf.as_deref().unwrap_or("normal");
        CONFIANCA.iter().find(|c| c.0 == conf).map_or(1.0, |c| c.2)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Contagem {
    vistos: i64,
    no_teste: i64,
    /// motivo → quantos
    fora: IndexMap<String, i64>,
}

impl Contagem {
    fn deixar_fora(&mut self, pk: &mut Palpite, motivo: impl Into<String>) {
        let motivo = motivo.into();
        *self.fora.entry(motivo.clone()).or_default() += 1;
        pk.st = Situacao::Fora;
        pk.motivo = Some(motivo);
    }

    fn voltar(&mut self, pk: &mut Palpite, agora: i64) {
        if let Some(n) = pk.motivo.as_ref().and_then(|m| self.fora.get_mut(m)) {
            *n -= 1;
        }
        self.fora.retain(|_, n| *n > 0);
        (pk.st, pk.motivo, pk.visto) = (Situacao::Esperando, None, agora);
    }
}

/// Os palpites no estado.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Palpites {
    pub p: IndexMap<String, Palpite>,
    cont: Contagem,
    /// os que já não valiam quando foram vistos
    ignorados: Vec<String>,
    pub desde: Option<i64>,
    /// jogo → o que aconteceu com o controle nele
    #[serde(skip_serializing_if = "Option::is_none")]
    fav: Option<IndexMap<String, String>>,
    /// o ambas marcam já entrou no teste
    #[serde(skip_serializing_if = "Option::is_none")]
    btts_v: Option<i64>,
}

impl Palpites {
    /// Guarda os palpites novos dos arquivos, com a hora em que a rodada os viu, e separa os que ficam fora.
    pub fn ver(&mut self, arquivos: &[Value], agora: i64) {
        let comeco = self.desde.is_none();
        self.desde.get_or_insert(agora);
        if self.btts_v.is_none() {
            self.btts_v = Some(1);
            for pk in self.p.values_mut() {
                let so_por_isso = pk.motivo.as_deref().is_some_and(|m| m.starts_with(FORA_DO_TESTE));
                let volta = pk.st == Situacao::Fora && pk.mk == Mk::Btts && so_por_isso && pk.precificavel().is_ok();
                if volta && pk.i.is_some_and(|i| i > agora) {
                    self.cont.voltar(pk, agora);
                }
            }
        }
        for arq in arquivos {
            let dia: String = em_texto(&arq["data"]).chars().take(10).collect();
            if !eh_dia(&dia) {
                continue;
            }
            let video = curto(&arq["video"]["id"], 20);
            for bruto in crate::fonte::lista(&arq["palpites"]) {
                let Some(mut pk) = Palpite::ler(bruto, &dia, video.as_deref()) else { continue };
                if let Some(visto) = self.p.get_mut(&pk.id) {
                    // a conferência pode vir depois da 1ª leitura
                    if pk.leit.is_some() {
                        visto.leit.clone_from(&pk.leit);
                    }
                    // o arquivo corrigido tira o palpite que ainda espera, só antes do jogo
                    let retirado = match pk.motivo.as_deref().filter(|_| pk.fora) {
                        Some(RETIRADO) => Some(SAIU_ANTES),
                        Some(SO_IRIS) => Some(SO_A_IRIS),
                        _ => None,
                    };
                    if let Some(motivo) = retirado.filter(|_| visto.st == Situacao::Esperando && visto.limite() > agora) {
                        self.cont.deixar_fora(visto, motivo);
                    }
                    continue;
                }
                if self.ignorados.contains(&pk.id) {
                    continue;
                }
                let fim = pk.limite();
                if (comeco && fim <= agora) || fim < agora - LER_DIAS * DIA {
                    self.ignorados.push(pk.id);
                    continue;
                }
                pk.visto = agora;
                self.cont.vistos += 1;
                if let Err(motivo) = pk.precificavel() {
                    self.cont.deixar_fora(&mut pk, motivo);
                } else if pk.i.is_some_and(|i| i <= agora) {
                    self.cont.deixar_fora(&mut pk, DEPOIS_DO_INICIO);
                }
                self.p.insert(pk.id.clone(), pk);
            }
        }
    }

    /// Liga cada palpite que espera a um jogo acompanhado e marca o jogo, para ir primeiro na fila.
    pub fn casar(&mut self, jogos: &mut IndexMap<String, JogoSeguido>) {
        for pk in self.p.values_mut().filter(|pk| pk.st == Situacao::Esperando && pk.fx.is_none()) {
            let mut achados = jogos.values().filter_map(|f| Some((&f.id, pk.do_jogo(&f.casa, &f.fora, f.inicio)?)));
            let mut trocado = None;
            let direto = achados.find(|x| {
                if x.1 && trocado.is_none() {
                    trocado = Some(*x);
                }
                !x.1
            });
            let Some((id, inv)) = direto.or(trocado).map(|x| (x.0.clone(), x.1)) else { continue };
            let f = &mut jogos[&id];
            if f.inicio <= pk.visto {
                self.cont.deixar_fora(pk, DEPOIS_DO_INICIO);
                continue;
            }
            (pk.fx, pk.inv, pk.i) = (Some(id), Some(inv), Some(f.inicio));
            f.do_theo = true;
        }
    }

    /// Os palpites que esperam um jogo da competição `liga` nos próximos dias.
    pub fn esperando_jogo(&self, liga: &str, agora: i64, ate: i64) -> Vec<Palpite> {
        let espera = |pk: &&Palpite| {
            pk.st == Situacao::Esperando
                && pk.fx.is_none()
                && pk.competicao() == Some(liga)
                && (agora - DIA..=ate).contains(&pk.limite())
        };
        self.p.values().filter(espera).cloned().collect()
    }

    /// O lado do palpite de 1X2 do Theo no jogo.
    pub fn lado_no_jogo(&self, jogo: &str) -> Option<usize> {
        let vale = |pk: &&Palpite| pk.fx.as_deref() == Some(jogo) && pk.mk == Mk::Resultado && !pk.retirado();
        self.p.values().find(vale)?.posicao()
    }

    /// As apostas das contas do Theo no jogo `f`, já terminado. `passado`: os jogos da liga, das planilhas.
    pub fn apostar(
        &mut self,
        contas: &mut [Conta],
        f: &JogoSeguido,
        (pinnacle, casa, rotulo): (&Precos, &Precos, &str),
        passado: &mut dyn FnMut() -> std::rc::Rc<Vec<JogoPassado>>,
    ) {
        let Palpites { p, cont, fav, .. } = self;
        let onde = Partida { id: &f.id, liga: &f.liga, casa: &f.casa, fora: &f.fora, inicio: f.inicio };
        let mut primeiro_visto = None;
        for pk in p.values_mut().filter(|pk| pk.fx.as_deref() == Some(&f.id) && pk.st == Situacao::Esperando) {
            primeiro_visto = Some(primeiro_visto.map_or(pk.visto, |t: i64| t.min(pk.visto)));
            let (mk, visto, fim) = (pk.mk, pk.visto, f.inicio);
            let (ph, sh) = if mk.sintetico() {
                (pinnacle.de(Mk::Resultado), casa.de(Mk::Resultado).and_then(|h| sintetico(mk, h)))
            } else {
                (pinnacle.de(mk), casa.de(mk).map(<[_]>::to_vec))
            };
            let (Some(ph), Some(sh)) = (ph, sh) else {
                cont.deixar_fora(pk, "sem odds desse mercado");
                continue;
            };
            let Some(s) = pk.posicao() else { continue };
            let da_casa = &sh[s];
            // o preço da casa e as chances justas em cada momento, do palpite visto ao início do jogo
            let com_preco = |t: i64| Some((t, preco_em(da_casa, t)?, todos(&precos_em(ph, t))?));
            let cada_momento = || momentos(ph.iter().chain([da_casa]), visto, fim).into_iter();
            let na_hora = cada_momento()
                .find_map(com_preco)
                .and_then(|(t, o, po)| Some((t, o, justas(mk, &po.into_iter().map(Some).collect::<Vec<_>>())?)));
            let Some(na_hora) = na_hora else {
                cont.deixar_fora(pk, SEM_ODDS);
                continue;
            };
            let justa_em = |t: i64| justas(mk, &precos_em(ph, t));
            let fechamento = justa_em(fim).map(|p| p[s]);
            let hist = chance_historico(&passado(), (&f.casa, &f.fora), visto, (mk, s));
            if hist.is_some() {
                pk.hist.clone_from(&hist);
            }
            for c in contas.iter_mut() {
                let Regra::Theo { modo, confianca } = c.v.regra else { continue };
                let preco = match (modo, &hist) {
                    (Modo::Favorito, _) => continue,
                    (Modo::Historico(_) | Modo::Convergencia, None) => Err(SEM_HISTORICO),
                    (Modo::Historico(g), Some(h)) => {
                        let minima = 1.0 / h.p * (1.0 + g);
                        momentos([da_casa], visto, fim)
                            .into_iter()
                            .find_map(|t| Some((t, preco_em(da_casa, t).filter(|o| *o >= minima - 1e-9)?)))
                            .map(|(t, o)| (t, o, justa_em(t).unwrap_or_else(|| na_hora.2.clone())))
                            .ok_or("não chegou à odd mínima")
                    }
                    (Modo::Convergencia, Some(h)) => match h {
                        h if !h.forte => Err("histórico não concorda"),
                        h if h.p * na_hora.1 < 1.0 => Err("histórico diz que a odd não paga"),
                        _ => Ok(na_hora.clone()),
                    },
                    (Modo::Gatilho(g), _) => cada_momento()
                        .find_map(|t| {
                            let (o, p) = (preco_em(da_casa, t)?, justa_em(t)?);
                            (p[s] > 0.0 && o >= 1.0 / p[s] * (1.0 + g) - 1e-9).then_some((t, o, p))
                        })
                        .ok_or("não chegou ao gatilho"),
                    (Modo::NaHora, _) => Ok(na_hora.clone()),
                };
                let a_principal = c.v.id == super::DO_THEO;
                let feita = preco.and_then(|(t, o, p)| {
                    let st = c.quanto(o, p[s], if confianca { pk.vezes() } else { 1.0 });
                    if st > 0.0 { Ok((t, o, p[s], st)) } else { Err(SEM_SALDO) }
                });
                let (t, o, p, st) = match feita {
                    Ok(x) => x,
                    Err(motivo) if a_principal => {
                        cont.deixar_fora(pk, motivo);
                        continue;
                    }
                    Err(motivo) => {
                        pk.gat.insert(c.v.id.into(), motivo.into());
                        continue;
                    }
                };
                let ap = Aposta {
                    oc: pk.oc,
                    pk: Some(pk.id.clone()),
                    t: Some(t),
                    aprox: mk.sintetico().then_some(true),
                    conf: confianca.then(|| pk.conf.clone().unwrap_or_else(|| "normal".into())),
                    leit: pk.leit.clone(),
                    ph: hist.as_ref().filter(|_| matches!(modo, Modo::Historico(_))).map(|h| h.p),
                    ..Aposta::nova(&onde, (mk, s), (o, p), fechamento, st, rotulo)
                };
                pk.odds.insert(c.v.id.into(), ap.o);
                if a_principal {
                    let odd_justa = |p: f64| (p > 0.0).then(|| arred(1.0 / p, 3));
                    (pk.o, pk.clv, pk.t) = (Some(ap.o), ap.clv, Some(t));
                    (pk.pj, pk.pfj) = (odd_justa(p), fechamento.and_then(odd_justa));
                    (pk.casa, pk.aprox) = (Some(rotulo.into()), Some(mk.sintetico()));
                    cont.no_teste += 1;
                } else {
                    pk.gat.insert(c.v.id.into(), APOSTADO.into());
                }
                c.abrir(ap);
            }
            if pk.st == Situacao::Esperando {
                pk.st = Situacao::Apostado;
            }
        }
        let fav = fav.get_or_insert_default();
        if let Some(visto) = primeiro_visto.filter(|_| !fav.contains_key(&f.id)) {
            fav.insert(f.id.clone(), no_favorito(contas, &onde, (pinnacle, casa, rotulo), visto).into());
        }
    }

    /// O resultado do palpite na conta "Seguir o Theo".
    pub fn liquidou(&mut self, ap: &Aposta, res: f64, placar: Placar) {
        if let Some(pk) = ap.pk.as_ref().and_then(|k| self.p.get_mut(k)) {
            (pk.st, pk.r, pk.pl) = (Situacao::Liquidado, Some(arred(res, 2)), Some(placar));
        }
    }

    pub fn anulou(&mut self, ap: &Aposta) {
        if let Some(pk) = ap.pk.as_ref().and_then(|k| self.p.get_mut(k)) {
            pk.st = Situacao::Anulado;
        }
    }

    /// Os palpites que não vão mais virar aposta deixam de esperar, com o motivo.
    pub fn fechar(&mut self, jogos: &IndexMap<String, JogoSeguido>, agora: i64) {
        use super::vivo::Andamento::{Novo, Pulado};
        for pk in self.p.values_mut().filter(|pk| pk.st == Situacao::Esperando) {
            let motivo = match &pk.fx {
                Some(id) => match jogos.get(id).map(|f| f.st) {
                    None => "jogo saiu da lista",
                    Some(Pulado) => "limite gratuito da OddsPapi",
                    Some(Novo) => continue,
                    Some(_) => SEM_ODDS,
                },
                None => {
                    let ini = pk.i.unwrap_or_else(|| pk.limite() + DIA);
                    if ini + super::FIM_JOGO >= agora {
                        continue;
                    }
                    "jogo fora dos campeonatos acompanhados"
                }
            };
            self.cont.deixar_fora(pk, motivo);
        }
    }

    pub fn limpar(&mut self, jogos: &IndexMap<String, JogoSeguido>, agora: i64) {
        let corte = dia_de(agora - GUARDAR_DIAS * DIA);
        self.p.retain(|_, pk| pk.dia >= corte || matches!(pk.st, Situacao::Esperando | Situacao::Apostado));
        let sobra = self.ignorados.len().saturating_sub(IGNORADOS_MAX);
        self.ignorados.drain(..sobra);
        if let Some(fav) = &mut self.fav {
            fav.retain(|k, _| jogos.contains_key(k));
        }
    }

    // ------------------------------------------------------------------------------------------ o que se conta
    fn em_ordem(&self) -> Vec<&Palpite> {
        let mut ps: Vec<&Palpite> = self.p.values().collect();
        ps.sort_by(|a, b| a.ordem().cmp(&b.ordem()));
        ps
    }

    /// Os números próprios de cada conta do Theo.
    pub fn resumo(&self, c: &Conta) -> Map<String, Value> {
        let Regra::Theo { modo, confianca } = c.v.regra else { return Map::new() };
        let x = match modo {
            Modo::NaHora if !confianca => self.resumo_da_principal(),
            Modo::Favorito => {
                let f = self.fav.iter().flatten();
                json!({"jogos": f.clone().count(), "jogosApostados": f.filter(|x| x.1 == APOSTADO).count()})
            }
            _ => {
                let mut quantos: IndexMap<&str, i64> = IndexMap::new();
                for m in self.p.values().filter_map(|pk| pk.gat.get(c.v.id)) {
                    *quantos.entry(m).or_default() += 1;
                }
                let mut x = json!({"situacoes": por_motivo(quantos.into_iter())});
                if matches!(modo, Modo::Historico(_) | Modo::Convergencia) {
                    let hs = self.p.values().filter_map(|pk| pk.hist.as_ref());
                    x["comHistorico"] = json!(hs.clone().count());
                    x["convergentes"] = json!(hs.filter(|h| h.forte).count());
                }
                x
            }
        };
        super::leitura::objeto(x)
    }

    fn resumo_da_principal(&self) -> Value {
        let ps = self.em_ordem();
        let ultimo = |x: &&Palpite| {
            json!({"jogo": format!("{} × {}", x.m.as_deref().unwrap_or("?"), x.v.as_deref().unwrap_or("?")),
                "competicao": x.comp, "inicio": x.i, "dia": x.dia, "mercado": x.mercado(), "selecao": x.selecao(),
                "oddCitada": x.oc, "odd": x.o, "situacao": x.st,
                "motivo": x.motivo.as_ref().filter(|_| x.st == Situacao::Fora), "resultado": x.r, "placar": x.pl,
                "clv": x.clv, "chanceHistorico": x.hist.as_ref().map(|h| h.p),
                "convergencia": x.hist.as_ref().map(|h| h.forte)})
        };
        let citadas: Vec<(f64, f64)> = ps.iter().filter_map(|x| Some((x.oc?, x.o?))).collect();
        let das = |f: fn(&(f64, f64)) -> f64| {
            (!citadas.is_empty()).then(|| arred(media(&citadas.iter().map(f).collect::<Vec<_>>()), 3))
        };
        let Contagem { vistos, no_teste, fora } = &self.cont;
        json!({"palpitesVistos": vistos, "noTeste": no_teste,
            "cobertura": (*vistos > 0).then(|| arred(*no_teste as f64 / *vistos as f64, 4)),
            "esperando": ps.iter().filter(|x| matches!(x.st, Situacao::Esperando | Situacao::Apostado)).count(),
            "fora": por_motivo(fora.iter().map(|(m, n)| (m.as_str(), *n))),
            "oddCitadaMedia": das(|x| x.0), "oddPegaMedia": das(|x| x.1),
            "ultimos": ps.iter().rev().take(ULTIMOS).map(ultimo).collect::<Vec<_>>(), "desde": self.desde})
    }

    /// O theo.json (o Placar do app): cada palpite dos últimos dias com o que o teste sabe dele, e as contas.
    pub fn placar(&self, contas: &[Conta], agora: i64) -> Value {
        let corte = dia_de(agora - PLACAR_DIAS * DIA);
        let do_theo = || contas.iter().filter(|c| c.v.do_theo());
        let nas_contas = |x: &Palpite| -> Map<String, Value> {
            let na_conta = |c: &Conta| {
                let id = c.v.id;
                let o = x.odds.get(id);
                let st = match (o, id == super::DO_THEO) {
                    (Some(_), _) => APOSTADO,
                    (None, true) => (x.st == Situacao::Fora).then_some("fora")?,
                    (None, false) => x.gat.get(id)?,
                };
                Some((id.to_string(), json!({"st": st, "o": o})))
            };
            do_theo().filter(|c| c.v.id != "bdmFav").filter_map(na_conta).collect()
        };
        let palpite = |x: &&Palpite| {
            let mut v = json!({"id": x.id, "dia": x.dia, "video": x.vid, "mandante": x.m, "visitante": x.v, "competicao": x.comp,
                "inicio": x.i, "mk": x.mk, "mercado": x.mercado(), "selecao": x.selecao(), "linha": x.ln,
                "oddCitada": x.oc, "conviccao": x.conf, "situacao": x.st, "motivo": x.motivo, "visto": x.visto,
                "odd": x.o, "casa": x.casa, "oddEm": x.t, "justa": x.pj,
                "valor": x.o.zip(x.pj).map(|(o, j)| arred(o / j - 1.0, 4)), "fechamento": x.pfj, "clv": x.clv,
                "aprox": x.aprox.unwrap_or(false), "resultado": x.r, "placar": x.pl, "historico": x.hist,
                "contas": nas_contas(x), "agora": null});
            if let Some(l) = &x.leit {
                v["leitura"] = json!(l);
            }
            v
        };
        let conta = |c: &Conta| {
            let x = c.extra(None);
            json!({"id": c.v.id, "nome": c.v.nome, "apostas": x["apostas"], "acerto": x["acerto"],
                "acertoEmpate": x["acertoEmpate"], "roi": x["roi"], "resultado": arred(c.e.acc.resultado, 2),
                "clv": x["clvMedio"], "abertas": c.e.abertas.len()})
        };
        let ps = self.em_ordem();
        let recentes = ps.iter().rev().filter(|x| x.dia >= corte).take(PLACAR_MAX);
        let mut v = json!({"v": 1, "agora": agora, "dias": PLACAR_DIAS, "palpites": recentes.map(palpite).collect::<Vec<_>>(),
            "contas": do_theo().map(conta).collect::<Vec<_>>(),
            "nota": "Depois do jogo, a conta do teste: a odd da casa na hora em que o palpite apareceu, a justa pela \
                     Pinnacle sem a margem, o fechamento e o CLV."});
        // por quem leu o palpite, na conta "Seguir o Theo"
        let principal = contas.iter().find(|c| c.v.id == super::DO_THEO);
        if let Some(l) = principal.and_then(|c| c.extra(None).get("recortes")?.get("leitura").cloned()) {
            v["leituras"] = l;
        }
        v
    }
}

/// [{motivo, n}], do mais comum ao mais raro.
fn por_motivo<'a>(quantos: impl Iterator<Item = (&'a str, i64)>) -> Vec<Value> {
    let mut xs: Vec<_> = quantos.collect();
    xs.sort_by_key(|x| -x.1);
    xs.iter().map(|(m, n)| json!({"motivo": m, "n": n})).collect()
}

/// O controle: uma aposta por jogo, no favorito do 1X2, na hora do 1º palpite do Theo nele. Devolve o que aconteceu.
fn no_favorito(
    contas: &mut [Conta],
    onde: &Partida<'_>,
    (pinnacle, casa, rotulo): (&Precos, &Precos, &str),
    visto: i64,
) -> &'static str {
    let (Some(ph), Some(sh)) = (pinnacle.de(Mk::Resultado), casa.de(Mk::Resultado)) else {
        return "sem odds do 1X2";
    };
    let favorito = |t: i64| {
        let (so, po) = (todos(&precos_em(sh, t))?, todos(&precos_em(ph, t))?);
        let p = sem_margem(&po)?;
        let s = primeiro_maior(0..p.len(), |k| p[*k])?;
        Some((t, s, so[s], p[s]))
    };
    let Some((t, s, o, p)) = momentos(sh.iter().chain(ph), visto, onde.inicio).into_iter().find_map(favorito) else {
        return SEM_ODDS;
    };
    let da_regra = |c: &&mut Conta| matches!(c.v.regra, Regra::Theo { modo: Modo::Favorito, .. });
    let Some(c) = contas.iter_mut().find(da_regra) else { return SEM_ODDS };
    let st = c.quanto(o, p, 1.0);
    if st == 0.0 {
        return SEM_SALDO;
    }
    let fechamento = todos(&precos_em(ph, onde.inicio)).and_then(|f| sem_margem(&f)).map(|p| p[s]);
    c.abrir(Aposta { t: Some(t), ..Aposta::nova(onde, (Mk::Resultado, s), (o, p), fechamento, st, rotulo) });
    APOSTADO
}

// ---------------------------------------------------------------------------------------------- o histórico dos times
/// Um jogo das planilhas do football-data.
#[derive(Clone, Debug)]
pub struct JogoPassado {
    pub inicio: i64,
    pub casa: String,
    pub fora: String,
    pub placar: Placar,
}

/// O nome do time nas planilhas; None se nenhum ou mais de um bate.
fn nas_planilhas<'a>(nome: &str, jogos: &[&'a JogoPassado]) -> Option<&'a str> {
    let nomes: std::collections::BTreeSet<&str> = jogos.iter().flat_map(|j| [j.casa.as_str(), &j.fora]).collect();
    let n = norm(nome);
    nomes.iter().find(|x| norm(x) == n).copied().or_else(|| {
        let mut batem = nomes.iter().filter(|x| mesmo_time(nome, x));
        batem.next().filter(|_| batem.next().is_none()).copied()
    })
}

/// A chance da seleção pelos jogos de antes de `antes`: a frequência nos últimos do mandante em casa, do visitante fora
/// e dos confrontos diretos, puxada para a média da liga. None sem histórico suficiente.
pub fn chance_historico(
    jogos: &[JogoPassado],
    (casa, fora): (&str, &str),
    antes: i64,
    (mk, s): (Mk, usize),
) -> Option<Chance> {
    let js: Vec<&JogoPassado> = jogos.iter().filter(|j| j.inicio < antes).collect();
    let (tc, tf) = (nas_planilhas(casa, &js)?, nas_planilhas(fora, &js)?);
    if tc == tf {
        return None;
    }
    let ultimos = |n: usize, f: &dyn Fn(&JogoPassado) -> bool| -> Vec<&JogoPassado> {
        let mut xs: Vec<_> = js.iter().rev().filter(|j| f(j)).take(n).copied().collect();
        xs.reverse();
        xs
    };
    let em_casa = ultimos(HIST_N, &|j| j.casa == tc);
    let de_fora = ultimos(HIST_N, &|j| j.fora == tf);
    if em_casa.len() < HIST_MIN || de_fora.len() < HIST_MIN {
        return None;
    }
    let diretos = ultimos(HIST_H2H, &|j| (j.casa == tc && j.fora == tf) || (j.casa == tf && j.fora == tc));
    // (quantos deram a seleção, quantos contam); `virar`: o placar do ponto de vista do mandante de hoje
    let quantos = |lista: &[&JogoPassado], virar: bool| {
        let placares = lista.iter().map(|j| {
            let [h, a] = j.placar;
            if virar && j.casa != tc { [a, h] } else { [h, a] }
        });
        let contam: Vec<bool> = placares.filter(|p| !devolve(mk, *p)).map(|p| ganhou(mk, s, p)).collect();
        (contam.iter().filter(|x| **x).count() as f64, contam.len())
    };
    let (kb, nb) = quantos(&js[js.len().saturating_sub(HIST_BASE)..], false);
    if nb == 0 {
        return None;
    }
    let base = kb / nb as f64;
    let amostras = [quantos(&em_casa, false), quantos(&de_fora, false), quantos(&diretos, true)];
    if amostras[..2].iter().any(|a| a.1 < HIST_MIN - 2) {
        return None;
    }
    let [(kc, nc), (kf, nf), (kh, nh)] = amostras;
    let p = (kc + kf + kh + base * HIST_PESO) / ((nc + nf + nh) as f64 + HIST_PESO);
    if p <= 0.0 {
        return None;
    }
    let taxa = |(k, n): (f64, usize), minimo: usize| (n >= minimo).then(|| k / n as f64);
    let taxas = [taxa(amostras[0], 1), taxa(amostras[1], 1), taxa(amostras[2], 2)];
    Some(Chance {
        p: arred(p, 4),
        base: arred(base, 4),
        taxas: taxas.map(|t| t.map(|t| arred(t, 3))),
        n: [em_casa.len(), de_fora.len(), diretos.len()],
        forte: taxas.iter().flatten().all(|t| *t > base),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn arquivo(motivo: Option<&str>) -> Value {
        let p = |id: &str, mk: &str, sel: &str, motivo: Option<&str>| {
            json!({"id": id, "mandante": "Coventry City", "visitante": "Chelsea", "competicao": "Premier League",
                "inicio": "2026-12-27T11:00:00-03:00", "mercado": mk, "selecao": sel, "fora": motivo.is_some(),
                "motivo": motivo})
        };
        json!({"data": "2026-12-27", "video": {"id": "v"},
            "palpites": [p("v-1", "1x2", "visitante", motivo), p("v-2", "btts", "sim", None)]})
    }

    fn visto_com(motivo: &str, segunda: i64) -> Palpites {
        let jogo = instante(&json!("2026-12-27T11:00:00-03:00")).unwrap();
        let mut t = Palpites::default();
        t.ver(&[arquivo(None)], jogo - 3 * HORA);
        t.p.values_mut().for_each(|pk| pk.fx = Some("j".into()));
        assert_eq!(t.lado_no_jogo("j"), Some(2));
        t.ver(&[arquivo(Some(motivo))], jogo + segunda);
        t
    }

    #[test]
    fn retirado_antes_do_jogo_sai() {
        let mut t = visto_com(RETIRADO, -HORA);
        assert_eq!((t.p["v-1"].st, t.p["v-1"].motivo.as_deref()), (Situacao::Fora, Some(SAIU_ANTES)));
        assert_eq!(t.p["v-2"].st, Situacao::Esperando);
        assert_eq!(t.lado_no_jogo("j"), None);
        // ver de novo não conta duas vezes
        t.ver(&[arquivo(Some(RETIRADO))], t.p["v-1"].i.unwrap() - HORA / 2);
        assert_eq!(t.cont.fora[SAIU_ANTES], 1);
    }

    #[test]
    fn a_conferencia_marca_quem_leu() {
        let jogo = instante(&json!("2026-12-27T11:00:00-03:00")).unwrap();
        let mut t = Palpites::default();
        t.ver(&[arquivo(None)], jogo - 3 * HORA);
        assert_eq!(t.p["v-1"].leit, None);
        let mut a = arquivo(Some(SO_IRIS));
        a["palpites"][0]["leitura"] = json!("iris");
        a["palpites"][1]["leitura"] = json!("duas");
        let mut novo = a["palpites"][1].clone();
        (novo["id"], novo["leitura"]) = (json!("v-c1"), json!("claude"));
        a["palpites"].as_array_mut().unwrap().push(novo);
        t.ver(&[a], jogo - HORA);
        let de = |id: &str| (t.p[id].st, t.p[id].leit.as_deref(), t.p[id].motivo.as_deref());
        assert_eq!(de("v-1"), (Situacao::Fora, Some("iris"), Some(SO_A_IRIS)));
        assert_eq!(de("v-2"), (Situacao::Esperando, Some("duas"), None));
        assert_eq!(de("v-c1"), (Situacao::Esperando, Some("claude"), None));
        let placar = t.placar(&[], jogo);
        assert_eq!(placar["palpites"].as_array().unwrap().iter().filter(|p| p["leitura"] == "duas").count(), 1);
        // o arquivo de antes, sem a marca, não apaga a que já veio
        t.ver(&[arquivo(None)], jogo - HORA / 2);
        assert_eq!(t.p["v-2"].leit.as_deref(), Some("duas"));
    }

    #[test]
    fn depois_do_inicio_ou_por_outro_motivo_fica() {
        assert_eq!(visto_com(RETIRADO, HORA).p["v-1"].st, Situacao::Esperando);
        assert_eq!(visto_com("ao_vivo", -HORA).p["v-1"].st, Situacao::Esperando);
    }
}
