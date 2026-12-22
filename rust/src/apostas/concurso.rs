//! O ranking de palpites do clube do Theo, no papel (tools/papel/concurso.py): só o 1X2, acerto +2 e erro −1. Em média,
//! um palpite com chance p vale 3p − 1 pontos.

use super::evolucao::Banco;
use super::mercados::{Precos, precos_em};
use super::nome_da_liga;
use super::regras::{Mk, Placar, lado, sem_margem, todos};
use super::vivo::JogoSeguido;
use crate::num::{arred, arred_int, primeiro_maior};
use crate::tempo::{DIA, HORA, dia_de, iso};
use indexmap::IndexMap;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const ACERTO: i64 = 2;
const ERRO: i64 = -1;
/// Jogos no banco para mostrar o passado, e os de um mês para ele contar.
const MIN_PASSADO: usize = 300;
const MIN_NO_MES: usize = 20;
/// O palpite usa o preço de 65 min antes (o limite do clube é 1 h).
const ANTES: i64 = 65 * 60_000;
const GUARDA_DIAS: i64 = 120;
const PREMIOS: [f64; 5] = [500.0, 250.0, 125.0, 62.5, 31.25];
const PADRAO: &str = "fav";

/// O que um jogo tem para um palpite.
struct Dados<'a> {
    mes: String,
    liga: &'a str,
    p: [f64; 3],
    saiu: usize,
    chave: String,
    theo: Option<usize>,
}

struct Estrategia {
    id: &'static str,
    nome: &'static str,
    frase: &'static str,
    grupo: &'static str,
    palpite: fn(&Dados<'_>) -> Option<usize>,
}

fn favorito(p: &[f64; 3]) -> usize {
    primeiro_maior(0..3, |k| p[*k]).unwrap_or(0)
}

fn favorito_com(j: &Dados<'_>, minimo: f64) -> Option<usize> {
    let f = favorito(&j.p);
    (j.p[f] >= minimo).then_some(f)
}

/// Um dos três ao acaso, sempre o mesmo para o mesmo jogo: o MD5 da chave, dividido por 3.
fn sorteio(chave: &str) -> usize {
    Md5::digest(chave).iter().map(|b| usize::from(*b)).sum::<usize>() % 3 // 256 ≡ 1 (mod 3)
}

const ESTRATEGIAS: [Estrategia; 10] = [
    Estrategia {
        id: "fav",
        nome: "Favorito em todos",
        frase: "Palpita em todos os jogos, sempre no mais provável pela Pinnacle.",
        grupo: "Seguir a odd",
        palpite: |j| Some(favorito(&j.p)),
    },
    Estrategia {
        id: "fav40",
        nome: "Favorito com 40%+",
        frase: "Só nos jogos em que o favorito tem 40% ou mais.",
        grupo: "Seguir a odd",
        palpite: |j| favorito_com(j, 0.40),
    },
    Estrategia {
        id: "fav50",
        nome: "Favorito com 50%+",
        frase: "Só nos jogos em que o favorito tem 50% ou mais.",
        grupo: "Seguir a odd",
        palpite: |j| favorito_com(j, 0.50),
    },
    Estrategia {
        id: "fav60",
        nome: "Favorito com 60%+",
        frase: "Só nos favoritos claros (60% ou mais): acerta muito, palpita pouco.",
        grupo: "Seguir a odd",
        palpite: |j| favorito_com(j, 0.60),
    },
    Estrategia {
        id: "empate",
        nome: "Empate nos equilibrados",
        frase: "O favorito, menos quando mandante e visitante estão a menos de 10 pontos: aí o empate.",
        grupo: "Outros fatores",
        palpite: |j| Some(if (j.p[0] - j.p[2]).abs() < 0.10 { 1 } else { favorito(&j.p) }),
    },
    Estrategia {
        id: "casa",
        nome: "Sempre o mandante",
        frase: "Palpita no time da casa em todos os jogos.",
        grupo: "Outros fatores",
        palpite: |_| Some(0),
    },
    Estrategia {
        id: "theo",
        nome: "Os palpites do Theo",
        frase: "Só os jogos em que o Theo deu palpite de 1X2, no lado dele (só ao vivo).",
        grupo: "Seguir o Theo",
        palpite: |j| j.theo,
    },
    Estrategia {
        id: "theoFav",
        nome: "Theo e o favorito",
        frase: "O palpite do Theo quando ele deu um; nos outros jogos, o favorito.",
        grupo: "Seguir o Theo",
        palpite: |j| Some(j.theo.unwrap_or_else(|| favorito(&j.p))),
    },
    Estrategia {
        id: "sorteio",
        nome: "Sorteio",
        frase: "Um dos três ao acaso: a régua do palpite sem saber nada (fica perto de zero).",
        grupo: "Referência",
        palpite: |j| Some(sorteio(&j.chave)),
    },
    Estrategia {
        id: "azarao",
        nome: "Sempre o azarão",
        frase: "O menos provável: a régua do lado errado.",
        grupo: "Referência",
        palpite: |j| primeiro_maior(0..3, |k| -j.p[*k]),
    },
];

impl Estrategia {
    fn so_ao_vivo(&self) -> bool {
        matches!(self.id, "theo" | "theoFav")
    }
}

// ---------------------------------------------------------------------------------------------- os pontos
#[derive(Clone, Copy, Default)]
struct Pontos {
    palpites: i64,
    acertos: i64,
    pontos: i64,
    esperado: f64,
}

impl Pontos {
    fn somar(&mut self, sel: usize, j: &Dados<'_>) {
        let acertou = sel == j.saiu;
        self.palpites += 1;
        self.acertos += i64::from(acertou);
        self.pontos += if acertou { ACERTO } else { ERRO };
        self.esperado += 3.0 * j.p[sel] - 1.0;
    }

    fn json(&self) -> Value {
        let por_palpite = |x: i64, casas| (self.palpites > 0).then(|| arred(x as f64 / self.palpites as f64, casas));
        json!({"palpites": self.palpites, "acertos": self.acertos, "pontos": self.pontos,
            "esperado": arred(self.esperado, 1), "aproveitamento": por_palpite(self.acertos, 4),
            "porPalpite": por_palpite(self.pontos, 3)})
    }
}

/// Os pontos de uma estratégia: no total, por mês e por campeonato.
struct Contas {
    total: Pontos,
    meses: BTreeMap<String, Pontos>,
    ligas: BTreeMap<String, Pontos>,
}

impl Contas {
    fn de(e: &Estrategia, jogos: &[Dados<'_>]) -> Self {
        let mut c = Contas { total: Pontos::default(), meses: BTreeMap::new(), ligas: BTreeMap::new() };
        for j in jogos {
            let Some(sel) = (e.palpite)(j) else { continue };
            c.total.somar(sel, j);
            c.meses.entry(j.mes.clone()).or_default().somar(sel, j);
            c.ligas.entry(j.liga.into()).or_default().somar(sel, j);
        }
        c
    }

    fn json(&self) -> Value {
        let cada = |m: &BTreeMap<String, Pontos>| -> Value {
            Value::Object(m.iter().map(|(k, p)| (k.clone(), p.json())).collect())
        };
        json!({"total": self.total.json(), "meses": cada(&self.meses), "ligas": cada(&self.ligas)})
    }

    /// A média, o pior e o melhor mês.
    fn por_mes(&self) -> Value {
        let n = self.meses.len() as f64;
        let pontos = || self.meses.values().map(|m| m.pontos);
        let (Some(pior), Some(melhor)) = (pontos().min(), pontos().max()) else { return Value::Null };
        let palpites = self.meses.values().map(|m| m.palpites).sum::<i64>() as f64;
        json!({"meses": self.meses.len(), "media": arred(pontos().sum::<i64>() as f64 / n, 1), "pior": pior,
            "melhor": melhor, "palpitesPorMes": arred_int(palpites / n)})
    }
}

// ---------------------------------------------------------------------------------------------- ao vivo
/// O que saiu: o lado do 1X2, ou "anulado" se o placar não veio.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum Saiu {
    Lado(usize),
    Nada(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Jogo {
    i: i64,
    l: String,
    c: String,
    f: String,
    p: [f64; 3],
    /// o lado do Theo
    t: Option<usize>,
    r: Option<Saiu>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pl: Option<Placar>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ranking {
    jogos: IndexMap<String, Jogo>,
}

impl Ranking {
    /// Guarda o jogo com a chance justa de 65 min antes (ou 6 h antes); sem ela, ele não entra.
    pub fn anotar(&mut self, f: &JogoSeguido, pinnacle: &Precos, theo: Option<usize>) {
        let em = |t| todos(&precos_em(pinnacle.de(Mk::Resultado)?, t));
        let Some(p) = em(f.inicio - ANTES).or_else(|| em(f.inicio - 6 * HORA)).and_then(|o| sem_margem(&o)) else {
            return;
        };
        let p = [arred(p[0], 4), arred(p[1], 4), arred(p[2], 4)];
        let jogo = Jogo {
            i: f.inicio,
            l: f.liga.clone(),
            c: f.casa.clone(),
            f: f.fora.clone(),
            p,
            t: theo,
            r: None,
            pl: None,
        };
        self.jogos.insert(f.id.clone(), jogo);
    }

    /// Põe o resultado nos jogos que acabaram e esquece os velhos. `placar`: do jogo (id, liga, início, "casa × fora").
    pub fn liquidar(&mut self, agora: i64, placar: &mut dyn FnMut(&str, &str, i64, &str) -> Option<Placar>) {
        for (id, j) in &mut self.jogos {
            if j.r.is_some() || j.i + super::FIM_JOGO > agora {
                continue;
            }
            j.pl = placar(id, &j.l, j.i, &format!("{} × {}", j.c, j.f));
            j.r = match j.pl {
                Some(pl) => Some(Saiu::Lado(lado(pl))),
                None => (j.i < agora - 10 * DIA).then(|| Saiu::Nada("anulado".into())),
            };
        }
        self.jogos.retain(|_, j| j.i >= agora - GUARDA_DIAS * DIA);
    }

    fn dados(&self) -> Vec<Dados<'_>> {
        let do_jogo = |(k, j): (&String, &'_ Jogo)| {
            let Some(Saiu::Lado(saiu)) = j.r else { return None };
            Some((k.clone(), saiu, dia_de(j.i)[..7].to_string(), j.p, j.t))
        };
        let com_liga = self.jogos.iter().filter_map(|x| Some((do_jogo(x)?, x.1.l.as_str())));
        com_liga.map(|((chave, saiu, mes, p, theo), liga)| Dados { mes, liga, p, saiu, chave, theo }).collect()
    }
}

// ---------------------------------------------------------------------------------------------- a saída
/// Os jogos do banco da Evolução nos meses com jogos bastantes.
fn do_passado(banco: &Banco) -> Vec<Dados<'_>> {
    let mes = |d| iso(d)[..7].to_string();
    let mut no_mes: HashMap<String, usize> = HashMap::new();
    for j in &banco.jogos {
        *no_mes.entry(mes(j.dia)).or_default() += 1;
    }
    let dos_meses = banco.jogos.iter().filter(|j| no_mes[&mes(j.dia)] >= MIN_NO_MES);
    let dados = dos_meses.map(|j| Dados {
        mes: mes(j.dia),
        liga: &j.liga,
        p: [j.resultado.justa[0], j.resultado.justa[1], j.resultado.justa[2]],
        saiu: lado(j.placar),
        chave: format!("{}|{}|({}, {})", iso(j.dia), j.liga, j.placar[0], j.placar[1]),
        theo: None,
    });
    let dados: Vec<_> = dados.collect();
    if dados.len() < MIN_PASSADO { vec![] } else { dados }
}

/// O bloco `concurso` do apostas.json.
pub fn resumo(ranking: &Ranking, banco: &Banco) -> Value {
    let (passado, vivo) = (do_passado(banco), ranking.dados());
    let mut ligas: BTreeSet<String> = BTreeSet::new();
    let mut estrategias = vec![];
    for e in &ESTRATEGIAS {
        let c = Contas::de(e, &vivo);
        ligas.extend(c.ligas.keys().cloned());
        let mut x = json!({"id": e.id, "nome": e.nome, "frase": e.frase, "grupo": e.grupo,
            "soAoVivo": e.so_ao_vivo(), "aoVivo": c.json()});
        if !passado.is_empty() && !e.so_ao_vivo() {
            let c = Contas::de(e, &passado);
            ligas.extend(c.ligas.keys().cloned());
            x["passado"] = c.json();
            x["passado"]["porMes"] = c.por_mes();
        }
        estrategias.push(x);
    }
    let do_banco = banco.jogos.first().zip(banco.jogos.last()).filter(|_| !passado.is_empty());
    let ligas: IndexMap<&str, &str> = ligas.iter().map(|l| (l.as_str(), nome_da_liga(l))).collect();
    json!({
        "frase": "Palpites de 1X2 no papel, contados como no ranking do clube do Theo: acerto +2, erro −1.",
        "regra": {"acerto": ACERTO, "erro": ERRO, "ate": "1 h antes do jogo", "mercado": "1X2 dos 90 minutos",
            "desempate": ["aproveitamento", "acertos"], "premios": PREMIOS},
        "conta": "Em média, um palpite com chance p vale 3p − 1 pontos: o favorito (p ≥ 1/3) nunca perde em média, \
                  então quanto mais jogos, mais pontos.",
        "padrao": PADRAO,
        "estrategias": estrategias,
        "passado": do_banco.map(|(a, b)| json!({"jogos": passado.len(), "de": iso(a.dia), "ate": iso(b.dia)})),
        "aoVivo": {"jogos": vivo.len(), "esperando": ranking.jogos.values().filter(|j| j.r.is_none()).count()},
        "ligas": ligas,
        "avisos": ["Só no papel: nenhum palpite é enviado ao clube.",
            "O passado é aproximado (a chance das planilhas, não a de 1 h antes) e conta todos os jogos dos campeonatos \
             do banco; o clube pode liberar outros. Os pontos por palpite servem para qualquer lista."],
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_estrategias() {
        let j = Dados {
            mes: "2026-12".into(),
            liga: "eng",
            p: [0.38, 0.29, 0.33],
            saiu: 1,
            chave: "x".into(),
            theo: Some(2),
        };
        let palpites: Vec<_> = ESTRATEGIAS.iter().map(|e| (e.palpite)(&j)).collect();
        // o MD5 de "x" (9dd4e461268c8034f5c8564e155c67a6) dividido por 3 deixa resto 0
        let certo = [Some(0), None, None, None, Some(1), Some(0), Some(2), Some(2), Some(0), Some(1)];
        assert_eq!(palpites, certo);
        let c = Contas::de(&ESTRATEGIAS[4], &[j]);
        assert_eq!((c.total.pontos, c.total.json()["esperado"].as_f64()), (2, Some(-0.1)));
    }
}
