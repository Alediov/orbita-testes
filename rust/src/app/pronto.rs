//! "Pronto para o real?": as condições que uma versão tem de cumprir e o selo que sai delas.

use super::medidas::{Estimativa, Extra, Trecho};
use crate::num::wilson;
use serde::{Deserialize, Serialize};

const DIAS: i64 = 60;
/// Antes disso, "só falta tempo" ainda não diz nada (pedido do Alediov, 25/12/2026).
const QUASE_DIAS: i64 = 30;
/// Com menos que isso, o resultado é de poucos lances (pedido do Alediov, 25/12/2026).
const OPERACOES: i64 = 10;
/// O dinheiro rende parado: nelas a prova é o tempo, e não o número de operações.
const DEPOSITOS: [&str; 4] = ["cofres", "funding", "looping", "pools"];
const QUEDA: f64 = 0.15;
const JANELAS: i64 = 7;
/// O exame da sorte.
const EXAME_T: f64 = 2.0;
const EXAME_DIAS: i64 = 30;
const EXAME_APOSTAS: i64 = 100;

#[derive(Serialize)]
pub struct Condicao {
    id: &'static str,
    /// None: não vale para esta versão.
    ok: Option<bool>,
    txt: String,
}

pub struct Exame {
    ok: Option<bool>,
    /// Só falta tempo (ou apostas).
    falta: bool,
    txt: String,
}

/// O teste no passado cortado em janelas, contra a régua da forma.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Janelas {
    n: i64,
    vence_cdi: Option<i64>,
    vence: Option<i64>,
}

/// As partidas começadas em cada dia do passado, contra a régua da forma.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Partidas {
    pub n: i64,
    pub vence: i64,
    pub mediana: f64,
    pub pior: UmaPartida,
    pub melhor: UmaPartida,
    contra: Regua,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Regua {
    nome: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct UmaPartida {
    pub retorno: f64,
}

/// O teste fora da amostra: a forma não tem, ainda não deu resultado, ou o retorno.
pub enum Fora {
    NaoTem,
    SemResultado,
    Retorno(f64),
}

pub struct Checklist {
    pub itens: Vec<Condicao>,
    pub passam: usize,
    pub total: usize,
    pub selo: &'static str,
}

/// Uma fração como porcentagem, com a vírgula.
fn pct(v: f64) -> String {
    let s = format!("{:.1}%", v * 100.0).replace('.', ",");
    if s == "-0,0%" { "0,0%".into() } else { s }
}

/// `Math.round`: a metade sempre para cima.
fn redondo(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// O acerto das apostas não pode ser sorte: o pior provável tem de passar do acerto que empata.
pub fn exame_apostas(x: &Extra) -> Exame {
    let n = x.apostas.unwrap_or(0);
    if n < EXAME_APOSTAS {
        let txt = format!("{n} apostas (faltam {})", EXAME_APOSTAS - n);
        return Exame { ok: Some(false), falta: true, txt };
    }
    let (Some(acerto), Some(empate)) = (x.acerto, x.acerto_empate) else {
        return Exame { ok: None, falta: false, txt: "Sem o acerto que empata".into() };
    };
    let pior = wilson(redondo(acerto * n as f64) as usize, n as usize).map_or(0.0, |w| w.0);
    let ok = pior > empate;
    let lado = if ok { "acima" } else { "abaixo" };
    let txt = format!("No pior provável acerta {:.0}%, {lado} dos {:.0}% que empatam", pior * 100.0, empate * 100.0);
    Exame { ok: Some(ok), falta: false, txt }
}

/// A vantagem sobre o CDI não pode caber no vaivém da conta.
pub fn exame(dias: i64, sharpe: Option<f64>) -> Exame {
    if dias < EXAME_DIAS {
        let txt = format!("{dias} dias (faltam {})", EXAME_DIAS - dias);
        return Exame { ok: Some(false), falta: true, txt };
    }
    let Some(sharpe) = sharpe else {
        return Exame { ok: Some(false), falta: false, txt: "O vaivém ainda não foi medido".into() };
    };
    let t = sharpe * (dias as f64 / 365.0).sqrt();
    let txt = format!("A vantagem sobre o CDI é {:.1} vez o vaivém (precisa de {EXAME_T})", crate::num::maior(0.0, t));
    Exame { ok: Some(t >= EXAME_T), falta: false, txt: txt.replace('.', ",") }
}

pub fn checklist(
    forma: &str,
    e: Option<&Estimativa>,
    t: &Trecho,
    semaforo: &str,
    (janelas, partidas): (Option<&Janelas>, Option<&Partidas>),
    fora: &Fora,
    sorte: Option<Exame>,
) -> Checklist {
    let dias = e.map_or(0, |e| e.dias);
    let de_10 =
        janelas.filter(|j| j.n > 0).map(|j| redondo(j.vence_cdi.or(j.vence).unwrap_or(0) as f64 / j.n as f64 * 10.0));
    let falta_na_sorte = sorte.as_ref().is_some_and(|s| s.falta);
    let sorte = sorte.unwrap_or(Exame { ok: None, falta: false, txt: "Sem dados para o exame".into() });
    let (fora_ok, fora_txt) = match fora {
        Fora::NaoTem => (None, "Esta forma não tem esse teste".into()),
        Fora::SemResultado => (Some(false), "Ainda sem resultado".into()),
        Fora::Retorno(r) => {
            let txt = format!("{:+.1}% escolhendo sem saber o futuro", r * 100.0);
            (Some(*r > 0.0), txt.replace('.', ","))
        }
    };
    let faixa = match semaforo {
        "ganhando" => "Até o pior da faixa passa o CDI",
        "perdendo" => "A faixa toda está abaixo do CDI",
        _ => "A faixa ainda cruza o CDI (ou é cedo)",
    };
    let deposito = DEPOSITOS.contains(&forma);
    let operacoes = match t.ops {
        _ if deposito => "É depósito: contam os dias".into(),
        n if n < OPERACOES => format!("{n} de {OPERACOES} operações"),
        n => format!("{n} operações"),
    };
    let itens = vec![
        Condicao { id: "dias", ok: Some(dias >= DIAS), txt: format!("{dias} de {DIAS} dias") },
        Condicao { id: "cdi", ok: Some(semaforo == "ganhando"), txt: faixa.into() },
        Condicao { id: "fora", ok: fora_ok, txt: fora_txt },
        Condicao { id: "queda", ok: Some(t.queda < QUEDA), txt: format!("A pior foi de {}", pct(-t.queda)) },
        Condicao {
            id: "janelas",
            ok: de_10.map(|d| d >= JANELAS),
            txt: de_10.map_or("Sem janelas do teste no passado".into(), |d| format!("{d} de 10 janelas")),
        },
        Condicao {
            id: "partidas",
            ok: partidas.map(|p| p.mediana > 0.0 && p.vence * 10 >= p.n * JANELAS),
            txt: partidas.map_or("Sem partidas começadas em outros dias".into(), |p| {
                let quantas = redondo(p.vence as f64 / p.n as f64 * 100.0);
                format!("De {} começos, {quantas}% vencem ({}); o do meio rende {}", p.n, p.contra.nome, pct(p.mediana))
            }),
        },
        Condicao { id: "operacoes", ok: (!deposito).then_some(t.ops >= OPERACOES), txt: operacoes },
        Condicao { id: "sorte", ok: sorte.ok, txt: sorte.txt },
    ];
    let total = itens.iter().filter(|i| i.ok.is_some()).count();
    let passam = itens.iter().filter(|i| i.ok == Some(true)).count();
    // quase: o que falta é só tempo, e já passou um mês ao vivo
    let so_tempo = itens.iter().filter(|i| i.ok == Some(false)).all(|i| match i.id {
        "dias" => true,
        "sorte" => falta_na_sorte,
        "cdi" => semaforo != "perdendo" && dias < DIAS,
        _ => false,
    });
    let tolera = 2 + usize::from(falta_na_sorte);
    let selo = match () {
        _ if total >= 3 && passam == total => "pronto",
        _ if total >= 3 && dias >= QUASE_DIAS && so_tempo && passam + tolera >= total => "quase",
        _ => "ainda",
    };
    Checklist { itens, passam, total, selo }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn quase_la_so_com_um_mes_ao_vivo_e_dez_operacoes() {
        let selo = |forma, dias, ops| {
            let e = Estimativa { dias, periodo: 0.01, projecao: None };
            let t = Trecho { pts: vec![], retorno: 0.01, queda: 0.02, ops, n_liq: 0 };
            let sorte = Exame { ok: Some(false), falta: true, txt: String::new() };
            checklist(forma, Some(&e), &t, "cedo", (None, None), &Fora::NaoTem, Some(sorte)).selo
        };
        assert_eq!([4, 29, 30, 59].map(|d| selo("robos", d, 10)), ["ainda", "ainda", "quase", "quase"]);
        assert_eq!((selo("apostas", 53, 3), selo("robos", 53, 9)), ("ainda", "ainda"));
        // o depósito quase não opera
        assert_eq!(selo("cofres", 53, 1), "quase");
    }
}
