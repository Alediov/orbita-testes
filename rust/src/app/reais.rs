//! O que sobraria em reais (docs/regras/reais.md): o câmbio do Banco Central no mesmo período e os 15% de imposto sobre
//! as aplicações no exterior, contra o CDI também depois do imposto.

use super::medidas::{Referencias, Trecho};
use super::seis;
use crate::num::maior;
use crate::tempo::ordinal;
use serde::Serialize;

/// Lei 14.754/2023: 15% sobre o ganho em reais, com a variação do câmbio dentro.
const IMPOSTO: f64 = 0.15;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmReais {
    /// O ganho da conta em reais, antes do imposto.
    bruto: f64,
    /// Quanto o dólar andou no período: o que ganharia quem só ficasse parado nele.
    dolar: f64,
    liquido: f64,
    cdi_liquido: f64,
    vence: bool,
}

/// O imposto de renda da renda fixa pelo tempo da aplicação.
fn imposto_do_cdi(dias: i64) -> f64 {
    match dias {
        ..=180 => 0.225,
        181..=360 => 0.20,
        361..=720 => 0.175,
        _ => 0.15,
    }
}

/// None sem o câmbio, ou com menos de um dia de conta.
pub fn em_reais(t: &Trecho, r: &Referencias) -> Option<EmReais> {
    let (de, ate) = (&t.pts.first()?.0, &t.pts.last()?.0);
    let (dolar, cdi) = (r.dolar_entre(de, ate)?, r.cdi_entre(de, ate)?);
    let bruto = (1.0 + t.retorno) * (1.0 + dolar) - 1.0;
    let liquido = bruto - IMPOSTO * maior(bruto, 0.0);
    let cdi_liquido = cdi * (1.0 - imposto_do_cdi(ordinal(ate) - ordinal(de)));
    Some(EmReais {
        bruto: seis(bruto),
        dolar: seis(dolar),
        liquido: seis(liquido),
        cdi_liquido: seis(cdi_liquido),
        vence: liquido > cdi_liquido,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn trecho(retorno: f64) -> Trecho {
        let pts = [("2026-11-01", 1000.0), ("2026-12-01", 1000.0 * (1.0 + retorno))];
        Trecho { pts: pts.map(|(d, v)| (d.into(), v)).to_vec(), retorno, queda: 0.0, ops: 1, n_liq: 0 }
    }

    fn referencias() -> Referencias {
        // 01/11 é domingo: vale o dólar de sexta
        let dolar = json!([["2026-10-30", 5.0], ["2026-11-03", 5.9], ["2026-12-01", 5.5]]);
        serde_json::from_value(json!({"cdi": [["2026-11-01", 1.0], ["2026-12-01", 1.01]], "dolar": dolar})).unwrap()
    }

    #[test]
    fn o_cambio_e_o_imposto() {
        let x = em_reais(&trecho(0.1), &referencias()).unwrap();
        let certo = EmReais { bruto: 0.21, dolar: 0.1, liquido: 0.1785, cdi_liquido: 0.00775, vence: true };
        assert_eq!(x, certo);
    }

    #[test]
    fn na_perda_nao_ha_imposto_e_sem_cambio_nao_ha_conta() {
        let x = em_reais(&trecho(-0.2), &referencias()).unwrap();
        assert_eq!((x.bruto, x.liquido, x.vence), (-0.12, -0.12, false));
        assert_eq!(em_reais(&trecho(0.1), &Referencias::default()), None);
    }
}
