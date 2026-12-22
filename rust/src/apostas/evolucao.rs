//! A Evolução das Apostas (tools/papel/apostas_evolucao.py): a espécie "valor", refeita sobre um banco compacto dos
//! jogos das planilhas. Não gasta nenhum pedido da OddsPapi.

use super::conta::{Jogo, KELLY_MAX, Mercado};
use super::regras::{Mk, Placar, ganhou, kelly, sem_margem, valor};
use super::textos::{AVISOS_EVOLUCAO, FRASE_EVOLUCAO};
use super::{Contada, LIGAS, nome_da_liga, planilhas};
use crate::conta::{CAPITAL, Cdi, Resumo, cdi_ano_da_serie};
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Estado, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, arred_int, maior, menor};
use crate::tempo::{DIA, Dia, HORA, dia_num};
use crate::texto::num_br;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const VERSAO: i64 = 2;
/// Menos jogos que isto no banco: sem a espécie ainda.
const MIN_JOGOS: usize = 300;
/// No laboratório, uma versão com menos apostas fica sem nota (no mercado de mentira, bem menos).
const MIN_APOSTAS: i64 = 20;
const MIN_APOSTAS_EXEMPLO: i64 = 3;
const BANCO_DIAS: i64 = 1100;
const ATUALIZAR: i64 = DIA;
const ESPECIE: &str = include_str!("especie.json");

/// Odds como inteiros (centésimos ou milésimos), ou 0 quando não há.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum Odds {
    Ha(Vec<i64>),
    Nada(i64),
}

impl Odds {
    fn novas(odds: Option<&[f64]>, vezes: f64) -> Self {
        let inteiros = |xs: &[f64]| Odds::Ha(xs.iter().map(|x| arred_int(x * vezes)).collect());
        odds.map_or(Odds::Nada(0), inteiros)
    }

    fn ler(&self, vezes: f64) -> Option<Vec<f64>> {
        let Odds::Ha(xs) = self else { return None };
        Some(xs.iter().map(|x| *x as f64 / vezes).collect())
    }
}

/// [dia em que é liquidado, campeonato, gols da casa, gols de fora, odds do 1X2 na casa ×100, as de onde sai a justa
/// ×1000, a melhor comum ×100, as do mais/menos ×100, as da justa dele ×1000]
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Linha(Dia, String, i64, i64, Odds, Odds, Odds, Odds, Odds);

fn dia_do_jogo(inicio: i64) -> Dia {
    dia_num(inicio + 2 * HORA)
}

impl Linha {
    fn nova(j: &Jogo, m: &Mercado) -> Self {
        let odds = |m: &Mercado| m.odds.iter().copied().collect::<Option<Vec<f64>>>();
        Linha(
            dia_do_jogo(j.inicio),
            j.liga.clone(),
            j.placar[0],
            j.placar[1],
            Odds::novas(odds(m).as_deref(), 100.0),
            Odds::novas(Some(&m.da_justa), 1000.0),
            Odds::novas(m.melhor.as_deref(), 100.0),
            Odds::novas(j.gols.as_ref().and_then(odds).as_deref(), 100.0),
            Odds::novas(j.gols.as_ref().map(|g| g.da_justa.as_slice()), 1000.0),
        )
    }
}

/// O banco no estado: CRC-32 do id → o jogo.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Guardado {
    jogos: IndexMap<String, Linha>,
    em: Option<i64>,
}

fn crc32(s: &str) -> String {
    let mut c = flate2::Crc::new();
    c.update(s.as_bytes());
    format!("{:08x}", c.sum())
}

impl Guardado {
    fn guardar(&mut self, jogos: &[Jogo], agora: i64) {
        for j in jogos.iter().filter(|j| LIGAS.iter().any(|l| l.id == j.liga && l.planilha.is_some())) {
            if let Some(m) = &j.resultado {
                self.jogos.insert(crc32(&j.id), Linha::nova(j, m));
            }
        }
        let corte = dia_do_jogo(agora - BANCO_DIAS * DIA);
        self.jogos.retain(|_, x| x.0 >= corte);
        self.em = Some(agora);
    }

    /// Põe o banco em dia: com os `jogos` do teste no passado, se ele acabou de baixá-los, ou, uma vez por dia, com a
    /// temporada de agora.
    pub fn atualizar(
        &mut self,
        fonte: &mut Contada<'_>,
        agora: i64,
        jogos: &[Jogo],
        log: &mut Vec<String>,
        erros: &mut Vec<String>,
    ) {
        if !jogos.is_empty() {
            self.guardar(jogos, agora);
            log.push(format!("  apostas: evolução: banco com {} jogos (as 3 temporadas)", self.jogos.len()));
            return;
        }
        if agora - self.em.unwrap_or(0) < ATUALIZAR {
            return;
        }
        let temporadas = if self.jogos.is_empty() { planilhas::TEMPORADAS } else { 1 };
        match planilhas::baixar(fonte, agora, temporadas, log, erros) {
            Ok((novos, _)) => {
                self.guardar(&novos, agora);
                log.push(format!(
                    "  apostas: evolução: banco posto em dia ({} jogos da temporada de agora; {} no total)",
                    novos.len(),
                    self.jogos.len()
                ));
            }
            Err(e) => erros.push(format!("evolução: planilhas ({e})")),
        }
    }
}

/// Os preços de um mercado: as odds da casa, a melhor entre as comuns e a chance justa.
pub struct Precos {
    odds: Vec<f64>,
    melhor: Option<Vec<f64>>,
    pub justa: Vec<f64>,
}

pub struct JogoDoBanco {
    pub dia: Dia,
    pub liga: String,
    pub placar: Placar,
    pub resultado: Precos,
    gols: Option<Precos>,
}

/// O banco pronto para o simulador, em ordem.
pub struct Banco {
    pub jogos: Vec<JogoDoBanco>,
    min_apostas: i64,
}

impl Banco {
    pub fn novo(g: &Guardado, exemplo: bool) -> Self {
        let mut linhas: Vec<&Linha> = g.jogos.values().collect();
        linhas.sort_by_key(|x| x.0);
        let ler = |x: &&Linha| {
            let Linha(dia, liga, gc, gf, odds, justa, melhor, gols, justa_gols) = *x;
            let precos = |odds: &Odds, justa: &Odds, melhor: Option<Vec<f64>>| {
                Some(Precos { odds: odds.ler(100.0)?, melhor, justa: sem_margem(&justa.ler(1000.0)?)? })
            };
            Some(JogoDoBanco {
                dia: *dia,
                liga: liga.clone(),
                placar: [*gc, *gf],
                resultado: precos(odds, justa, melhor.ler(100.0))?,
                gols: precos(gols, justa_gols, None),
            })
        };
        let min_apostas = if exemplo { MIN_APOSTAS_EXEMPLO } else { MIN_APOSTAS };
        Banco { jogos: linhas.iter().filter_map(ler).collect(), min_apostas }
    }
}

/// Os genes, lidos uma vez por conta.
struct Regra<'a> {
    limiar: f64,
    faixa: (f64, f64),
    mercados: &'a str,
    /// a fração de Kelly, ou None na aposta fixa
    kelly: Option<f64>,
    aposta: f64,
    na_melhor: bool,
    liga: &'a str,
}

impl<'a> Regra<'a> {
    fn de(g: &'a Genes) -> Self {
        let num = |k: &str| g.get(k).and_then(numero).unwrap_or(0.0);
        let op = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or("");
        Regra {
            limiar: num("limiar"),
            faixa: (num("de"), num("ate")),
            mercados: op("mercados"),
            kelly: (op("stake") == "kelly").then(|| num("kf")),
            aposta: num("aposta"),
            na_melhor: op("casa") == "melhor",
            liga: op("liga"),
        }
    }

    /// (mercado, seleção, odd, chance) de cada aposta no jogo, no máximo uma por mercado: a de mais valor.
    fn apostas(&self, j: &JogoDoBanco) -> Vec<(Mk, usize, f64, f64)> {
        let na_liga = match self.liga {
            "todas" => true,
            "europa" => j.liga != "bra",
            l => j.liga == l,
        };
        let mercados = [(Mk::Resultado, Some(&j.resultado)), (Mk::Ou, j.gols.as_ref())];
        let da_regra = mercados.into_iter().filter(|m| na_liga && ["ambos", m.0.chave()].contains(&self.mercados));
        let melhor = |(mk, m): (Mk, Option<&Precos>)| {
            let m = m?;
            let odds = m.melhor.as_ref().filter(|_| self.na_melhor).unwrap_or(&m.odds);
            let mut melhor: Option<(usize, f64, f64, f64)> = None;
            for (s, (o, p)) in odds.iter().zip(&m.justa).enumerate() {
                let v = valor(*o, *p);
                let serve = self.faixa.0 <= *o && *o <= self.faixa.1 && v >= self.limiar - 1e-12;
                if serve && melhor.is_none_or(|x| v > x.3) {
                    melhor = Some((s, *o, *p, v));
                }
            }
            melhor.map(|(s, o, p, _)| (mk, s, o, p))
        };
        da_regra.filter_map(melhor).collect()
    }
}

impl Dados for Banco {
    fn tem_dados(&self) -> bool {
        self.jogos.len() >= MIN_JOGOS
    }

    fn primeiro(&self) -> Option<Dia> {
        self.jogos.first().map(|j| j.dia - 1)
    }

    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let regra = Regra::de(genes);
        let mut caixa = CAPITAL;
        let (mut serie, mut ops, mut acertos) = (vec![], 0, 0);
        let (mut pico, mut queda) = (caixa, 0.0);
        let mut jogos = self.jogos.iter().filter(|j| j.dia >= inicio).peekable();
        for dia in inicio..=hoje {
            while let Some(j) = jogos.next_if(|j| j.dia <= dia) {
                for (mk, s, o, p) in regra.apostas(j) {
                    let st = match regra.kelly {
                        Some(kf) => menor(kf * kelly(o, p), KELLY_MAX) * caixa,
                        None => regra.aposta * CAPITAL,
                    };
                    let st = arred(st, 2);
                    if st < 0.01 || st > caixa {
                        continue;
                    }
                    ops += 1;
                    if ganhou(mk, s, j.placar) {
                        caixa += st * (o - 1.0);
                        acertos += 1;
                    } else {
                        caixa -= st;
                    }
                }
            }
            serie.push((dia, arred(caixa, 2)));
            pico = maior(pico, caixa);
            queda = maior(queda, if pico > 0.0 { 1.0 - caixa / pico } else { 0.0 });
        }
        let x = json!({"membros": [], "custos": 0.0, "largadas": 0, "acertos": acertos, "resolvidas": ops});
        ContaRefeita {
            retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 5),
            pior_queda: arred(queda, 4),
            ops,
            montou: ops >= self.min_apostas,
            extras: super::leitura::objeto(x),
            serie,
        }
    }
}

fn descrever(g: &Genes) -> String {
    let r = Regra::de(g);
    let mut out = vec![
        format!("Valor ≥ {}%", arred_int(r.limiar * 100.0)),
        format!("odd {} a {}", num_br(r.faixa.0, 2), num_br(r.faixa.1, 2)),
    ];
    match r.mercados {
        "1x2" => out.push("só 1X2".into()),
        "ou" => out.push("só gols".into()),
        _ => {}
    }
    out.push(match r.kelly {
        Some(kf) => format!("Kelly {}", kf.to_string().replace('.', ",")),
        None => format!("R$ {}", arred_int(r.aposta * CAPITAL)),
    });
    if r.na_melhor {
        out.push("melhor casa".into());
    }
    match r.liga {
        "todas" => {}
        "europa" => out.push("Só a Europa".into()),
        l => out.push(nome_da_liga(l).into()),
    }
    out.join(" · ")
}

fn da_especie<T: serde::de::DeserializeOwned>() -> T {
    serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"))
}

/// O laboratório e a liga do valor. Null enquanto o banco não tem jogos bastantes.
pub fn avancar(
    estado: &mut Option<Estado>,
    banco: &Banco,
    (agora, exemplo): (i64, bool),
    cdi: &Cdi,
    log: &mut Vec<String>,
) -> Value {
    if !banco.tem_dados() {
        return Value::Null;
    }
    let dela: Value = da_especie();
    let esp: Especie = da_especie();
    let com = |mudancas: &[(&str, Value)]| esp.reparar(&esp.com(mudancas));
    let df = Definicao {
        versao: VERSAO,
        especie: &esp,
        genes_json: &dela["genes"],
        nome_controle: "Valor 3%",
        da_liga: "do valor",
        rotulo: "apostas",
        controle: com(&[]),
        sementes: vec![
            ("valor5", com(&[("limiar", json!(0.05))])),
            ("valor8", com(&[("limiar", json!(0.08))])),
            ("kelly", com(&[("stake", json!("kelly"))])),
            ("favoritos", com(&[("ate", json!(2.2))])),
            ("azaroes", com(&[("de", json!(3.0)), ("ate", json!(6.0))])),
            ("valor3m", com(&[("casa", json!("melhor"))])),
            ("valor5m", com(&[("limiar", json!(0.05)), ("casa", json!("melhor"))])),
        ],
        descrever: &descrever,
    };
    let p = if exemplo { Parametros::de_exemplo() } else { Parametros::reais() };
    let ano = cdi_ano_da_serie(cdi, super::CDI_PADRAO);
    let mut ev = Evolucao::nova(estado.take(), &df, agora, p);
    ev.rodar(banco, &mut |x| log.push(x));
    let metricas = |r: Resumo| r.com_metricas(cdi, ano);
    let mut out = ev.resumo(banco, ("apostas", "Apostas"), FRASE_EVOLUCAO, &AVISOS_EVOLUCAO, &metricas);
    *estado = Some(ev.estado());
    out["regras"]["jogos"] = json!(banco.jogos.len());
    out["regras"]["moeda"] = json!("R$");
    out
}
