//! A Evolução do copy trading (tools/mercado/evolucao_copia.py): a espécie "carteira de carteiras", refeita pelas séries
//! diárias das cópias. Cada versão escolhe o jeito de copiar, quem, quantas, a troca, a hora de largar e o lado.

use super::agregadas::{CUSTO_LADO, NoBanco, Periodo, Valores, emendar, quanto_mexe};
use super::estado::{Estado, PorJeito, Serie};
use super::jeitos::PADRAO;
use super::rodada::Regua;
use crate::conta::CAPITAL;
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, arred_int, decrescente, maior, ou, pot, soma};
use crate::tempo::Dia;
use crate::texto::curto;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

const VERSAO: i64 = 1;
/// As contas do `contrario.rs` que o gene `alavC` escolhe.
const CONTRARIO: [&str; 2] = ["i1", "i3"];
const FRASE: &str = "Carteiras de carteiras que evoluem: toda semana as piores regras saem, as melhores se cruzam e, às vezes, um gene muda. Só no papel.";
const AVISOS: [&str; 4] = [
    "Só simulação, com saldo fictício: nenhuma ordem, nenhuma conta.",
    "As contas são refeitas pelas séries diárias das cópias; cada troca de carteira paga 0,15% de cada lado (aproximação).",
    "O selo de robô ou pessoa é o de hoje, não o de cada semana.",
    "O laboratório só começa com 4 semanas de cópias guardadas: com poucos dias, a nota seria sorte.",
];
/// A espécie como o app lê (os genes com os rótulos).
const ESPECIE: &str = include_str!("especie.json");

// ---------------------------------------------------------------------------------------------- os dados
/// Uma carteira de um dos lados, com a série de cada jeito.
struct Copiada<'a> {
    periodo: Periodo,
    selo: Option<&'a str>,
    series: HashMap<&'a str, Valores>,
}

/// endereço → a carteira, em ordem alfabética
type Lado<'a> = BTreeMap<&'a str, Copiada<'a>>;

struct DasCopias<'a> {
    normal: Lado<'a>,
    contrario: Lado<'a>,
}

fn copiada<'a>(b: &'a NoBanco, series: impl Iterator<Item = (&'a str, &'a Serie)>) -> Copiada<'a> {
    Copiada {
        periodo: Periodo::novo(b),
        selo: b.selo.as_deref(),
        series: series.filter(|x| !x.1.is_empty()).map(|(j, s)| (j, Valores::from(s))).collect(),
    }
}

impl<'a> DasCopias<'a> {
    fn novas(est: &'a Estado) -> Self {
        let do_banco = |(e, b): (&'a String, &'a NoBanco)| {
            let todas = est.banco_ev.get(e).into_iter().flatten().map(|(j, s)| (j.as_str(), s));
            // as que saíram antes de existir a Evolução só têm a série do jeito padrão, das agregadas
            (e.as_str(), copiada(b, std::iter::once((PADRAO, &b.serie)).chain(todas)))
        };
        let mut contrario = Lado::new();
        let bancos = est.contrario.as_ref().map(|c| &c.banco);
        for (e, b) in CONTRARIO.iter().filter_map(|k| bancos?.get(*k)).flatten() {
            let serie = |j: &'static str| Some((j, &bancos?.get(j)?.get(e)?.serie));
            contrario.entry(e.as_str()).or_insert_with(|| copiada(b, CONTRARIO.into_iter().filter_map(serie)));
        }
        DasCopias { normal: est.banco.iter().map(do_banco).collect(), contrario }
    }
}

// ---------------------------------------------------------------------------------------------- o simulador
#[derive(Clone, Copy, PartialEq)]
enum Quem {
    Melhores,
    Robos,
    Pessoas,
    Todas,
}

/// Os genes de uma versão.
struct Regra<'a> {
    contrario: bool,
    /// a conta seguida: um jeito de copiar ou, no outro lado, "i1"/"i3"
    jeito: &'a str,
    quem: Quem,
    n: usize,
    min_dias: Dia,
    olhar: Dia,
    troca: Dia,
    largar: f64,
}

impl<'a> Regra<'a> {
    fn ler(g: &'a Genes) -> Self {
        let num = |k: &str| g.get(k).and_then(numero).unwrap_or(0.0);
        let texto = |k: &str| g.get(k).and_then(Value::as_str);
        let contrario = texto("lado") == Some("contrario");
        Regra {
            contrario,
            jeito: if contrario { texto("alavC").unwrap_or(CONTRARIO[0]) } else { texto("jeito").unwrap_or(PADRAO) },
            quem: match texto("quem") {
                Some("robos") => Quem::Robos,
                Some("humanos") => Quem::Pessoas,
                Some("todas") => Quem::Todas,
                _ => Quem::Melhores,
            },
            n: num("n") as usize,
            min_dias: num("minDias") as Dia,
            olhar: num("olhar") as Dia,
            troca: num("troca") as Dia,
            largar: num("largar"),
        }
    }

    /// As carteiras da regra num dia: só as que estão no teste e têm série naquele jeito.
    fn escolher<'b>(&self, lado: &Lado<'b>, dia: Dia) -> Vec<&'b str> {
        let ativas = lado.iter().filter_map(|(e, c)| {
            let v = c.series.get(self.jeito)?;
            c.periodo.ativa(v, dia).then_some((*e, c, v))
        });
        let com_selo = |s: &str| ativas.clone().filter(|x| x.1.selo == Some(s)).map(|x| x.0).collect();
        match self.quem {
            Quem::Robos => com_selo("robo"),
            Quem::Pessoas => com_selo("humano"),
            Quem::Todas => ativas.map(|x| x.0).collect(),
            Quem::Melhores => {
                let mut notas: Vec<(f64, &str)> =
                    ativas.filter_map(|(e, c, v)| Some((self.nota(c.periodo.ini, v, dia)?, e))).collect();
                notas.sort_by(|a, b| decrescente(a.0, b.0).then(b.1.cmp(a.1)));
                notas.into_iter().take(self.n).map(|x| x.1).collect()
            }
        }
    }

    /// O retorno ao mês da cópia, olhando `olhar` dias para trás (0 = desde o começo).
    fn nota(&self, ini: Dia, valores: &Valores, dia: Dia) -> Option<f64> {
        let (mut n, mut base, v) = (dia - ini, CAPITAL, valores.em(dia));
        if n < self.min_dias || v <= 0.0 {
            return None;
        }
        if self.olhar != 0 && n > self.olhar {
            (base, n) = (ou(Some(valores.em(dia - self.olhar)), CAPITAL), self.olhar);
        }
        (base > 0.0).then(|| pot(v / base, 30.0 / n.max(1) as f64) - 1.0)
    }
}

struct Fatia {
    v0: f64,
    base: f64,
    pico: f64,
    /// o dinheiro parado de quem largou ou saiu do teste, até a próxima troca
    fora: Option<f64>,
}

impl Dados for DasCopias<'_> {
    fn tem_dados(&self) -> bool {
        !self.normal.is_empty() || !self.contrario.is_empty()
    }

    fn primeiro(&self) -> Option<Dia> {
        self.normal.values().chain(self.contrario.values()).map(|c| c.periodo.ini).min()
    }

    /// Antes de a regra achar alguma carteira, o dinheiro fica parado.
    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let r = Regra::ler(genes);
        let lado = if r.contrario { &self.contrario } else { &self.normal };
        let vale = |e: &str, f: &Fatia, dia: Dia| {
            f.fora.unwrap_or_else(|| f.v0 * ou(Some(lado[e].series[r.jeito].em(dia)), f.base) / f.base)
        };
        let mut fatias: IndexMap<&str, Fatia> = IndexMap::new();
        let (mut caixa, mut proxima) = (CAPITAL, None);
        let (mut serie, mut ops, mut custos, mut largadas) = (vec![], 0, 0.0, 0);
        let (mut pico, mut queda) = (CAPITAL, 0.0);
        for dia in inicio..=hoje {
            for (e, f) in fatias.iter_mut().filter(|(_, f)| f.fora.is_none()) {
                let v = vale(e, f, dia);
                f.pico = maior(f.pico, v);
                if r.largar != 0.0 && v <= f.pico * (1.0 - r.largar) {
                    custos += v * CUSTO_LADO; // largou: fecha a cópia e espera a troca
                    f.fora = Some(v * (1.0 - CUSTO_LADO));
                    largadas += 1;
                } else if !lado[e].periodo.ativa(&lado[e].series[r.jeito], dia) {
                    f.fora = Some(v); // a carteira saiu do teste
                }
            }
            let mut total = caixa + soma(fatias.iter().map(|(e, f)| vale(e, f, dia)));
            let na_hora = proxima.is_none_or(|p| dia >= p);
            let alvo = if na_hora { r.escolher(lado, dia) } else { vec![] };
            if na_hora && (proxima.is_some() || !alvo.is_empty()) {
                let novas: IndexMap<&str, f64> = alvo.iter().map(|e| (*e, total / alvo.len() as f64)).collect();
                let vivas = fatias.iter().filter(|(_, f)| f.fora.is_none());
                let atuais: IndexMap<&str, f64> = vivas.map(|(e, f)| (*e, vale(e, f, dia))).collect();
                let custo = quanto_mexe(&novas, &atuais) * CUSTO_LADO;
                custos += custo;
                total -= custo;
                let nomes = |l: &IndexMap<&'_ str, f64>| l.keys().map(|e| e.to_string()).collect::<HashSet<_>>();
                if proxima.is_none() || nomes(&novas) != nomes(&atuais) {
                    ops += 1;
                }
                let v0 = total / alvo.len() as f64;
                let base = |e: &str| ou(Some(lado[e].series[r.jeito].em(dia)), CAPITAL);
                fatias = alvo.iter().map(|e| (*e, Fatia { v0, base: base(e), pico: v0, fora: None })).collect();
                caixa = if alvo.is_empty() { total } else { 0.0 };
                proxima = Some(dia + r.troca);
            }
            serie.push((dia, arred(total, 2)));
            pico = maior(pico, total);
            queda = maior(queda, if pico > 0.0 { 1.0 - total / pico } else { 0.0 });
        }
        let mut membros: Vec<String> = fatias.iter().filter(|(_, f)| f.fora.is_none()).map(|(e, _)| curto(e)).collect();
        membros.sort();
        let mut extras = json!({"membros": membros, "custos": arred(custos, 2), "largadas": largadas});
        if r.contrario {
            extras["contrario"] = json!(true);
        }
        ContaRefeita {
            retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 5),
            serie,
            pior_queda: arred(queda, 4),
            ops,
            montou: proxima.is_some(),
            extras: extras.as_object().cloned().unwrap_or_default(),
        }
    }
}

// ---------------------------------------------------------------------------------------------- a espécie
/// "3x1 · as 5 melhores · troca a cada 7 d · larga a −20%"
fn descrever(esp: &Especie, g: &Genes) -> String {
    let rotulo = |k: &str| {
        let v = g[k].as_str().map_or_else(|| g[k].to_string(), Into::into);
        esp.genes.iter().find(|x| x.k == k).and_then(|x| x.rotulos.get(&v).cloned()).unwrap_or(v)
    };
    let r = Regra::ler(g);
    let lado = if r.contrario { format!("ao contrário {}", rotulo("alavC")) } else { r.jeito.into() };
    let quem = match (r.quem, r.n) {
        (Quem::Melhores, 1) => "a melhor".into(),
        (Quem::Melhores, n) => format!("as {n} melhores"),
        _ => rotulo("quem").to_lowercase(),
    };
    let mut out = vec![lado, quem, format!("troca a cada {} d", r.troca)];
    if r.largar != 0.0 {
        out.push(format!("larga a −{}%", arred_int(r.largar * 100.0)));
    }
    out.join(" · ")
}

/// A série de TODOS os jeitos de copiar de cada carteira seguida (as que saem continuam no banco).
fn atualizar_banco(est: &mut Estado) {
    for (e, c) in &est.carteiras {
        let b: &mut PorJeito<Serie> = est.banco_ev.entry(e.clone()).or_default();
        for (k, r) in c.resumo.iter().flatten() {
            emendar(b.entry(k.clone()).or_default(), &r.serie, c.desde);
        }
    }
}

/// O banco, o laboratório (uma vez por dia) e a liga (a virada na segunda). Devolve o bloco `evolucao` do resumo.json.
pub fn rodar(est: &mut Estado, agora: i64, exemplo: bool, regua: Regua, log: &mut dyn FnMut(String)) -> Value {
    atualizar_banco(est);
    let antes = est.evolucao.take();
    let d = DasCopias::novas(est);
    let genes_json: Value = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let esp: Especie = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let df = Definicao {
        versao: VERSAO,
        especie: &esp,
        genes_json: &genes_json["genes"],
        nome_controle: "As 5 melhores",
        da_liga: "das carteiras de carteiras",
        rotulo: "copy",
        controle: esp.com(&[]),
        sementes: vec![
            ("robos", esp.com(&[("quem", json!("robos"))])),
            ("humanos", esp.com(&[("quem", json!("humanos"))])),
            ("todas", esp.com(&[("quem", json!("todas"))])),
            ("contrario", esp.com(&[("lado", json!("contrario")), ("quem", json!("todas"))])),
        ],
        descrever: &|g| descrever(&esp, g),
    };
    let p = if exemplo { Parametros::de_exemplo() } else { Parametros::reais() };
    let mut ev = Evolucao::nova(antes, &df, agora, p);
    ev.rodar(&d, log);
    let mut saida = ev.resumo(&d, ("copy", "Copy trading"), FRASE, &AVISOS, &|r| regua.por_metricas(r));
    saida["regras"]["custoLado"] = json!(CUSTO_LADO);
    est.evolucao = Some(ev.estado());
    saida
}

#[cfg(test)]
mod testes {
    use super::super::jeitos::todos;
    use super::*;
    use crate::tempo::{DIA, ordinal};

    #[test]
    fn o_gene_do_jeito_tem_todas_as_contas() {
        let genes: Value = serde_json::from_str(ESPECIE).unwrap();
        let jeito = genes["genes"].as_array().unwrap().iter().find(|g| g["k"] == "jeito").unwrap();
        assert_eq!(jeito["opcoes"], json!(todos()));
    }

    #[test]
    fn segue_a_melhor_e_larga_na_queda() {
        let esp: Especie = serde_json::from_str(ESPECIE).unwrap();
        let ini = ordinal("2026-12-01");
        let mut est = Estado::default();
        for (e, passo) in [("0xa", 10.0), ("0xb", -30.0)] {
            let serie = (0..20).map(|k| (crate::tempo::iso(ini + k), 1000.0 + passo * k as f64)).collect();
            est.banco.insert(e.into(), NoBanco { serie, ..NoBanco::novo(ini * DIA + DIA / 2) });
        }
        let d = DasCopias::novas(&est);
        let c = d.simular(&esp.com(&[("n", json!(1))]), ini, ini + 19);
        assert_eq!((c.extras["membros"].clone(), c.montou, c.ops), (json!(["0xa"]), true, 1));
        assert!(c.retorno > 0.1 && c.serie[5].1 == CAPITAL);
        let c = d.simular(&esp.com(&[("quem", json!("todas")), ("largar", json!(0.1))]), ini, ini + 6);
        assert_eq!((c.extras["largadas"].clone(), c.extras["membros"].clone()), (json!(1), json!(["0xa"])));
        assert_eq!(descrever(&esp, &esp.com(&[])), "3x1 · as 5 melhores · troca a cada 7 d");
    }
}
