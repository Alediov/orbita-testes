//! As velas de um token e o que cada regra faz com elas: quando compra, quando vende e quanto sobra.

use super::curva::{Custos, Lugar, P_60, P_GRAD, entrar, sair};
use super::textos::{Entra, Versao};
use crate::num::maior;
use crate::tempo::{DIA, HORA};

pub const MIN: i64 = 60_000;
/// A análise de uma amostra, 24 h depois.
pub const ESPERA: i64 = DIA;
/// US$ por token.
pub const APOSTA: f64 = 10.0;
pub const ALVO: f64 = 2.0;
pub const STOP: f64 = 0.5;
pub const SAIDA_MIN: i64 = 30;
/// Minutos depois do lançamento: quem copia vê a compra e entra depois.
pub const COPIA_ATRASO: i64 = 2;
/// A saída de 24 h leva no máximo metade da liquidez do par.
const LIQUIDEZ_DA_SAIDA: f64 = 0.5;

/// Uma vela, em SOL por token, marcada pelo começo dela (ms).
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Vela {
    pub t: i64,
    pub abre: f64,
    pub maxima: f64,
    pub minima: f64,
    pub fecha: f64,
}

/// O que as regras precisam saber de um token.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lancado {
    pub t: i64,
    pub p0: f64,
    /// o preço depois das compras no bloco da criação
    pub depois_do_bundle: Option<f64>,
    pub graduacao: Option<i64>,
    pub p24: Option<f64>,
    /// a liquidez do par em 24 h (US$)
    pub liquidez: Option<f64>,
}

/// O fechamento da última vela até `t` (sem vela, `antes`). A vela que contém `t` fecha depois dele: o fim do minuto.
pub fn preco_em(velas: &[Vela], t: i64, antes: f64) -> f64 {
    velas.iter().take_while(|v| v.t <= t).last().map_or(antes, |v| v.fecha)
}

impl Lancado {
    /// A hora da graduação: a do pool ou a 1ª vela que passou do preço dela.
    fn quando_graduou(&self, velas: &[Vela]) -> Option<i64> {
        self.graduacao.or_else(|| velas.iter().find(|v| v.maxima >= P_GRAD && v.t >= self.t).map(|v| v.t))
    }

    /// (quando, a que preço) a regra compra.
    pub fn entrada(&self, entra: Entra, velas: &[Vela]) -> Option<(i64, f64)> {
        // sem vela até lá, vale o preço depois do bundle
        let no_minuto = |m: i64| {
            let t = self.t + m * MIN;
            (t, preco_em(velas, t, self.depois_do_bundle.unwrap_or(self.p0)))
        };
        let depois = |espera: i64| {
            let t = self.quando_graduou(velas)? + espera;
            Some((t, preco_em(velas, t, maior(self.p0, P_GRAD))))
        };
        match entra {
            Entra::Min1 => Some(no_minuto(1)),
            Entra::Min5 => Some(no_minuto(5)),
            Entra::Copia => Some(no_minuto(COPIA_ATRASO)),
            Entra::Graduacao => depois(0),
            // sem velas perto da hora, não se sabe o preço
            Entra::UmaHoraDepois => depois(HORA).filter(|x| velas.last().is_none_or(|v| x.0 <= v.t + 6 * HORA)),
            Entra::Momento => {
                velas.iter().find(|v| v.maxima >= P_60 && v.t >= self.t).map(|v| (v.t, maior(P_60, v.abre)))
            }
        }
    }

    /// O SOL recebido 24 h depois da entrada: ninguém tira de um pool mais que uma parte do que há nele.
    pub fn sair_em_24h(&self, q: f64, p: f64, (t, sol): (i64, f64), rede: f64, custos: &mut Custos) -> f64 {
        let recebido = if p > 0.0 { sair(q, p, Lugar::em(t, self.graduacao), rede, custos) } else { -rede };
        match self.liquidez.map(|l| LIQUIDEZ_DA_SAIDA * l / sol) {
            Some(teto) if recebido > teto => teto,
            _ => recebido,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motivo {
    Dobrou,
    Caiu,
    Tempo,
}

pub struct Aposta {
    pub ganho: f64,
    pub motivo: Motivo,
    /// a hora da entrada
    pub em: i64,
    pub custos: Custos,
}

/// Uma aposta de US$ 10 num token; None se a regra não entrou. `sol`: o SOL em US$; `rede`: o custo por operação.
pub fn simular(tok: &Lancado, velas: &[Vela], versao: &Versao, sol: f64, rede: f64) -> Option<Aposta> {
    let (em, pe) = tok.entrada(versao.entra, velas)?;
    let da_graduacao = matches!(versao.entra, Entra::Graduacao | Entra::UmaHoraDepois);
    let tg = if da_graduacao { tok.quando_graduou(velas) } else { tok.graduacao };
    let mut custos = Custos::default();
    let gasto = APOSTA / sol;
    let q = entrar(gasto, pe, Lugar::em(em, tg), rede, &mut custos);
    let (recebido, motivo) = if versao.segura {
        let ts = em + ESPERA;
        let p = tok.p24.unwrap_or_else(|| preco_em(velas, ts, pe));
        (tok.sair_em_24h(q, p, (ts, sol), rede, &mut custos), Motivo::Tempo)
    } else {
        let ts = em + SAIDA_MIN * MIN;
        // dentro de uma vela, a pior hipótese: a queda antes do dobro
        let saiu = velas.iter().filter(|v| v.t > em && v.t <= ts).find_map(|v| {
            if v.minima <= pe * STOP {
                Some((v.t, pe * STOP, Motivo::Caiu))
            } else {
                (v.maxima >= pe * ALVO).then_some((v.t, pe * ALVO, Motivo::Dobrou))
            }
        });
        let (t, p, motivo) = saiu.unwrap_or_else(|| (ts, preco_em(velas, ts, pe), Motivo::Tempo));
        (sair(q, p, Lugar::em(t, tg), rede, &mut custos), motivo)
    };
    Some(Aposta { ganho: (recebido - gasto) * sol, motivo, em, custos })
}

#[cfg(test)]
pub mod testes {
    use super::super::curva::{GORJETA_PADRAO, K_CURVA, REDE_BASE};
    use super::super::textos::VERSOES;
    use super::*;

    pub const T0: i64 = 1_797_552_000_000;
    pub const P0: f64 = 900.0 / K_CURVA;

    /// Uma vela por minuto a partir do 1º, cada uma num múltiplo do preço do lançamento.
    pub fn velas(multiplos: impl IntoIterator<Item = f64>) -> Vec<Vela> {
        let vela = |(i, x)| {
            let p = P0 * x;
            Vela { t: T0 + (i as i64 + 1) * MIN, abre: p, maxima: p, minima: p, fecha: p }
        };
        multiplos.into_iter().enumerate().map(vela).collect()
    }

    fn apostar(id: &str, tok: Lancado, velas: &[Vela]) -> Option<(Motivo, f64, i64)> {
        let v = VERSOES.iter().find(|v| v.id == id).unwrap();
        simular(&tok, velas, v, 100.0, REDE_BASE + GORJETA_PADRAO).map(|a| (a.motivo, a.ganho, (a.em - T0) / MIN))
    }

    #[test]
    fn as_regras() {
        let tok = Lancado { t: T0, p0: P0, ..Default::default() };
        let (motivo, ganho, em) = apostar("min1", tok, &velas((0..30).map(|i| 1.0 + 0.12 * f64::from(i)))).unwrap();
        assert!(motivo == Motivo::Dobrou && ganho > 5.0 && ganho < 10.0 && em == 1);
        let mut vs = velas([1.0; 40]);
        (vs[1].maxima, vs[1].minima) = (P0 * 2.5, P0 * 0.4);
        assert_eq!(apostar("min1", tok, &vs).unwrap().0, Motivo::Caiu); // na mesma vela, a pior hipótese
        let (motivo, ganho, _) = apostar("min1", tok, &[]).unwrap();
        assert!(motivo == Motivo::Tempo && ganho > -0.6 && ganho < -0.2);
        assert!(apostar("momento", tok, &velas([1.5; 40])).is_none());
        assert_eq!(apostar("momento", tok, &velas((0..40).map(|i| if i < 2 { 1.5 } else { 2.3 }))).unwrap().2, 3);
        assert!(apostar("grad1h", tok, &velas([1.0; 40])).is_none());
        let formado = Lancado { graduacao: Some(T0 + 120 * MIN), ..tok };
        assert_eq!(apostar("grad1h", formado, &velas([15.0; 200])).unwrap().2, 180);
        // um ×10.000 não vira mais que metade do pool; valendo zero, perde tudo
        let rico = Lancado { p24: Some(P0 * 1e4), liquidez: Some(2000.0), ..tok };
        assert!(apostar("segura", rico, &[]).unwrap().1 <= 1000.0);
        assert!(apostar("segura", Lancado { p24: Some(0.0), ..tok }, &velas([1.0; 9])).unwrap().1 < -9.9);
    }
}
