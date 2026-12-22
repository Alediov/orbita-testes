//! A Evolução do Looping (tools/papel/looping_evolucao.py): duas espécies, o laço (wstETH × ether, medido em ether) e o
//! ether alavancado (em dólar), refeitas pela própria conta da forma com um passo por dia.

use super::conta::{Barra, Compensa, Conta, Regra, Tipo, Versao, media_movel};
use super::taxas::Taxas;
use super::textos::{AVISOS_EVOLUCAO, FRASE_EVOLUCAO};
use super::{HIST_DIAS, Params};
use crate::conta::{CAPITAL, Cdi, Resumo, cdi_ano_da_serie};
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Estado, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, maior};
use crate::tempo::{DIA, Dia, dia_num, ordinal};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const VERSAO: i64 = 1;
/// Menos dias que isto de velas: sem as espécies ainda (no mercado de mentira, bem menos).
const MIN_DIAS: usize = 60;
const MIN_DIAS_EXEMPLO: usize = 20;
const MAX_EVENTOS: usize = 80;
const ESPECIES: &str = include_str!("especies.json");

/// O estado do laboratório e da liga de uma das espécies.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DaEspecie {
    evolucao: Option<Estado>,
}

pub type Estados = IndexMap<String, DaEspecie>;

struct DaForma<'a> {
    laco: bool,
    diarias: &'a [Barra],
    tx: &'a Taxas,
    params: &'a Params,
    min_dias: usize,
}

fn regra_de(laco: bool, g: &Genes) -> Regra {
    let num = |k: &str| g.get(k).and_then(numero).unwrap_or(0.0);
    let dias = |k: &str| num(k) as i64;
    match g.get("regra").and_then(Value::as_str) {
        Some("compensa") if laco => Regra::Compensa(Compensa {
            entra: num("entra"),
            dias_entra: dias("diasEntra"),
            paga_dias: dias("pagaDias"),
            sai: num("sai"),
            dias_sai: dias("diasSai"),
            dispara: num("dispara"),
            fica: dias("fica"),
        }),
        Some("alta") if !laco => Regra::SoNaAlta(dias("media")),
        _ => Regra::Sempre,
    }
}

fn versao_de(laco: bool, g: &Genes) -> Versao {
    let num = |k: &str| g.get(k).and_then(numero).filter(|v| *v != 0.0);
    Versao {
        id: "ev",
        nome: "ev",
        tipo: if laco { Tipo::Wst } else { Tipo::Eth },
        alav: num("alav").unwrap_or(1.0),
        regra: regra_de(laco, g),
        defesa: num("defesa").filter(|_| !laco),
        grupo: "",
        risco: "",
        frase: "",
    }
}

/// O dia (de Brasília) de uma vela de 1 dia, que acaba à meia-noite UTC.
fn dia_da_vela(x: &Barra) -> Dia {
    dia_num(x.t - 1)
}

/// "1,5"
fn curto(v: f64) -> String {
    arred(v, 4).to_string().replace('.', ",")
}

impl Dados for DaForma<'_> {
    fn tem_dados(&self) -> bool {
        self.diarias.len() >= self.min_dias
    }

    fn primeiro(&self) -> Option<Dia> {
        let ini = self.diarias.last()?.t - (HIST_DIAS + 1) * DIA;
        self.diarias.iter().find(|x| x.t >= ini).map(dia_da_vela)
    }

    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let janela = || self.diarias.iter().filter(|x| (inicio..=hoje).contains(&dia_da_vela(x)));
        let extras = |membros: &[String], custos: f64, largadas: i64, liq: usize| {
            let x = json!({"membros": membros, "custos": custos, "largadas": largadas, "nLiq": liq});
            x.as_object().cloned().unwrap_or_default()
        };
        let Some(primeira) = janela().next() else {
            return ContaRefeita { extras: extras(&[], 0.0, 0, 0), ..Default::default() };
        };
        let mut c = Conta::nova(versao_de(self.laco, genes), self.params, primeira.t);
        for x in janela() {
            let tend = match c.v.regra {
                Regra::SoNaAlta(dias) => media_movel(self.diarias, x.t - 1, dias),
                _ => None,
            };
            c.passo(*x, DIA, self.tx, tend);
        }
        let mut serie: Vec<(Dia, f64)> = c.e.curva.serie.iter().map(|(d, v)| (ordinal(d), arred(*v, 2))).collect();
        serie.sort_by_key(|x| x.0);
        let (mut pico, mut queda) = (0.0, 0.0);
        for (_, v) in &serie {
            pico = maior(pico, *v);
            queda = maior(queda, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
        }
        let l = c.alavancada();
        let onde = match (self.laco, l) {
            (true, l) if l > 1.0 => format!("laço de {}×", curto(l)),
            (true, _) => "só wstETH (1×)".into(),
            (false, 0.0) => "em dólar no Aave (fora)".into(),
            (false, l) => format!("ether {}×", curto(l)),
        };
        let acc = &c.e.acc;
        let largadas = (acc.desmontagens + acc.defesas) as i64;
        ContaRefeita {
            retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 5),
            pior_queda: arred(queda, 4),
            ops: (1.0 + acc.montagens + acc.desmontagens) as i64,
            montou: true,
            extras: extras(&[onde], arred(acc.custos(), 2), largadas, c.e.curva.liq.len()),
            serie,
        }
    }
}

fn descrever(laco: bool, g: &Genes) -> String {
    let v = versao_de(laco, g);
    let x = curto(v.alav);
    if laco {
        let Regra::Compensa(c) = v.regra else { return format!("Laço de {x}×, sempre montado") };
        let pc = |v: f64| format!("{}%", curto(v * 100.0));
        return format!(
            "Laço de {x}× quando a diferença passa de {} ({} dias) e paga em {} dias; sai abaixo de {} ({} dias) ou com o juro {} acima; fica {} dias",
            pc(c.entra),
            c.dias_entra,
            c.paga_dias,
            pc(c.sai),
            c.dias_sai,
            pc(c.dispara),
            c.fica
        );
    }
    let quando = match v.regra {
        Regra::SoNaAlta(dias) => format!(", só acima da média de {dias} dias"),
        _ => ", sempre".into(),
    };
    let defesa = v.defesa.map_or(String::new(), |d| format!(", defesa em {}", curto(d)));
    format!("Ether {x}×{quando}{defesa}")
}

fn das_especies<T: serde::de::DeserializeOwned>() -> T {
    serde_json::from_str(ESPECIES).unwrap_or_else(|e| unreachable!("especies.json: {e}"))
}

/// O laboratório e a liga das duas espécies. Null sem dados.
pub fn avancar(
    estados: &mut Estados,
    (diarias, tx, params): (&[Barra], &Taxas, &Params),
    (agora, exemplo): (i64, bool),
    cdi: &Cdi,
    log: &mut Vec<String>,
) -> Value {
    let genes_json: Vec<Value> = das_especies();
    let especies: Vec<Especie> = das_especies();
    let ano = cdi_ano_da_serie(cdi, super::CDI_PADRAO);
    let metricas = |r: Resumo| r.com_metricas(cdi, ano);
    let mut out = Value::Null;
    for (esp, dela) in especies.iter().zip(&genes_json) {
        let laco = esp.id == "laco";
        let min_dias = if exemplo { MIN_DIAS_EXEMPLO } else { MIN_DIAS };
        let d = DaForma { laco, diarias, tx, params, min_dias };
        if !d.tem_dados() {
            continue;
        }
        let com = |mudancas: &[(&str, Value)]| esp.com(mudancas);
        let sementes = if laco {
            let compensa = ("regra", json!("compensa"));
            vec![
                ("wst6", com(&[("alav", json!(6))])),
                ("wstAuto3", com(std::slice::from_ref(&compensa))),
                ("wstAuto6", com(&[("alav", json!(6)), compensa])),
                ("wst15", com(&[("alav", json!(1.5))])),
            ]
        } else {
            let alta = ("regra", json!("alta"));
            vec![
                ("eth15", com(&[("alav", json!(1.5))])),
                ("eth2def", com(&[("defesa", json!(1.3))])),
                ("eth2tend", com(std::slice::from_ref(&alta))),
                ("eth3tend", com(&[("alav", json!(3)), alta])),
            ]
        };
        let df = Definicao {
            versao: VERSAO,
            especie: esp,
            genes_json: &dela["genes"],
            nome_controle: if laco { "wstETH 3×" } else { "ETH 2×" },
            da_liga: if laco { "do laço" } else { "do ether alavancado" },
            rotulo: if laco { "looping, laço" } else { "looping, ether alavancado" },
            controle: com(&[]),
            sementes,
            descrever: &|g| descrever(laco, g),
        };
        let p = if exemplo { Parametros::de_exemplo() } else { Parametros::reais() };
        let guardado = estados.entry(esp.id.clone()).or_default();
        let mut ev = Evolucao::nova(guardado.evolucao.take(), &df, agora, p);
        ev.rodar(&d, &mut |x| log.push(x));
        let bloco = ev.resumo(&d, ("looping", "Looping"), FRASE_EVOLUCAO, &AVISOS_EVOLUCAO, &metricas);
        guardado.evolucao = Some(ev.estado());
        out = if out.is_null() { bloco } else { juntar(out, bloco) };
    }
    if !out.is_null() {
        out["regras"]["dias"] = json!(diarias.len());
    }
    out
}

/// As duas espécies num bloco só.
fn juntar(mut a: Value, mut b: Value) -> Value {
    let tirar = |x: &mut Value| x.as_array_mut().map(std::mem::take).unwrap_or_default();
    let mut especies = tirar(&mut a["formas"][0]["especies"]);
    especies.append(&mut tirar(&mut b["formas"][0]["especies"]));
    let mut eventos = tirar(&mut a["eventos"]);
    eventos.append(&mut tirar(&mut b["eventos"]));
    eventos.sort_by_key(|e| -e["em"].as_i64().unwrap_or(0));
    eventos.truncate(MAX_EVENTOS);
    a["formas"][0]["especies"] = json!(especies);
    a["eventos"] = json!(eventos);
    a
}
