//! A escolha das carteiras pelo ranking público (tools/mercado/carteiras.py, onde os critérios estão explicados): a
//! linha do ranking, o pré-filtro, a nota e os textos.

use super::medidas::Medidas;
use crate::fonte::{lista, numero};
use crate::num::{arred, limitar, maior, menor};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const CONTA_MIN: f64 = 10_000.0;
pub const GIRO_MIN: f64 = 1.0;
pub const GIRO_MAX: f64 = 300.0;
const GIRO_REGULAR: (f64, f64) = (3.0, 100.0);
const GANHO_MAX: f64 = 1.5;
pub const OPS_MIN: usize = 10;
pub const OPS_DIA_MAX: f64 = 48.0;
pub const POSICAO_MIN_H: f64 = 1.0;
pub const FECHADAS_MIN: usize = 3;
pub const COPIAVEL_MIN: f64 = 0.8;

pub const PARADA: &str = "quase parada no mês";
pub const FORMADOR: &str = "giro de formador de mercado";

pub fn criterios_json() -> Value {
    json!({"conta_min": CONTA_MIN, "giro_mes_min": GIRO_MIN, "giro_mes_max": GIRO_MAX, "giro_regular_min": GIRO_REGULAR.0,
           "giro_regular_max": GIRO_REGULAR.1, "ganho_mes_max": GANHO_MAX, "ops_min": OPS_MIN, "ops_dia_max": OPS_DIA_MAX,
           "posicao_min_h": POSICAO_MIN_H, "fechadas_min": FECHADAS_MIN, "copiavel_min": COPIAVEL_MIN})
}

/// Lucro, retorno e volume de uma janela.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Janela {
    pub pnl: f64,
    pub roi: f64,
    pub vlm: f64,
}

/// Uma linha do ranking.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Linha {
    pub endereco: String,
    pub conta: f64,
    pub nome: Option<String>,
    pub dia: Janela,
    pub semana: Janela,
    pub mes: Janela,
    pub total: Janela,
}

impl Linha {
    pub fn ler(r: &Value) -> Self {
        let num = |x: &Value| numero(x).unwrap_or(0.0);
        let janela = |nome: &str| {
            let par = lista(&r["windowPerformances"]).iter().rfind(|p| p[0] == nome);
            par.map_or_else(Janela::default, |p| Janela {
                pnl: num(&p[1]["pnl"]),
                roi: num(&p[1]["roi"]),
                vlm: num(&p[1]["vlm"]),
            })
        };
        Linha {
            endereco: r["ethAddress"].as_str().unwrap_or("").to_lowercase(),
            conta: num(&r["accountValue"]),
            nome: r["displayName"].as_str().map(Into::into),
            dia: janela("day"),
            semana: janela("week"),
            mes: janela("month"),
            total: janela("allTime"),
        }
    }

    /// Lucro da janela ÷ valor da conta (o `roi` do ranking usa outra base e dá números estranhos).
    pub fn ganho(&self, j: Janela) -> f64 {
        if self.conta > 0.0 { j.pnl / self.conta } else { 0.0 }
    }

    pub fn ganho_mes(&self) -> f64 {
        self.ganho(self.mes)
    }

    pub fn giro(&self) -> f64 {
        if self.conta > 0.0 { self.mes.vlm / self.conta } else { 0.0 }
    }

    pub fn endereco_ok(&self) -> bool {
        self.endereco.starts_with("0x") && self.endereco.len() == 42
    }

    pub fn nome_de_cofre(&self) -> bool {
        let nome = self.nome.as_deref().unwrap_or("").to_lowercase();
        nome.contains("vault") || nome.contains("hlp")
    }

    /// O que recusa uma carteira antes de olhar o lucro.
    pub fn recusa_basica(&self) -> Option<&'static str> {
        if !self.endereco_ok() {
            Some("endereço estranho")
        } else if self.nome_de_cofre() {
            Some("cofre (pelo nome)")
        } else if self.conta < CONTA_MIN {
            Some("conta pequena")
        } else {
            None
        }
    }

    pub fn recusa_do_giro(&self) -> Option<&'static str> {
        let giro = self.giro();
        if giro < GIRO_MIN {
            Some(PARADA)
        } else if giro > GIRO_MAX {
            Some(FORMADOR)
        } else {
            None
        }
    }

    /// O pré-filtro, só pelo ranking: o motivo da recusa.
    pub fn recusa(&self) -> Option<&'static str> {
        self.recusa_basica()
            .or((self.mes.pnl <= 0.0).then_some("prejuízo em 30 dias"))
            .or((self.total.pnl <= 0.0).then_some("prejuízo no total"))
            .or((self.ganho_mes() > GANHO_MAX).then_some("lucro alto demais para a conta (aposta)"))
            .or_else(|| self.recusa_do_giro())
    }

    /// O tamanho da conta em casas decimais: US$ 10 mil = 1.
    pub fn peso_da_conta(&self) -> f64 {
        maior(self.conta, 10.0).log10() - 3.0
    }

    /// Para ordenar as que passaram: o ganho do mês pesado pelo tamanho da conta, um pouco da semana e a preferência por
    /// quem negocia com regularidade.
    pub fn nota(&self) -> f64 {
        let base =
            menor(1.0, self.ganho_mes()) * self.peso_da_conta() + 0.3 * limitar(self.ganho(self.semana), -0.3, 0.3);
        if (GIRO_REGULAR.0..=GIRO_REGULAR.1).contains(&self.giro()) { base * 1.0 + 0.1 } else { base * 0.5 + 0.0 }
    }
}

/// Para escolher entre as aprovadas: o teste no período da escolha (−100% a +300%), um pouco pela fração com ordem
/// limite e menos 0,3 por alerta.
pub fn nota_escolha(retorno: Option<f64>, passivo: Option<f64>, alertas: usize) -> f64 {
    let h = retorno.map_or(-1.0, |x| limitar(x, -1.0, 3.0));
    arred(h + 0.2 * passivo.unwrap_or(0.0) - 0.3 * alertas as f64, 4)
}

// ---------------------------------------------------------------------------------------------- textos
fn us(v: f64) -> String {
    let v = v.abs();
    if v >= 1e6 {
        format!("US$ {:.1} mi", v / 1e6).replace('.', ",")
    } else if v >= 1e3 {
        format!("US$ {:.0} mil", v / 1e3)
    } else {
        format!("US$ {v:.0}")
    }
}

/// "+12%" ou "−3%"
pub fn pct(v: f64) -> String {
    format!("{:+.0}%", v * 100.0).replace('-', "−")
}

pub fn horas(h: f64) -> String {
    if h >= 48.0 {
        format!("{:.0} dias", h / 24.0)
    } else if h >= 2.0 {
        format!("{h:.0} h")
    } else {
        format!("{:.0} min", h * 60.0)
    }
}

/// Por que a carteira entrou, em frases curtas.
pub fn motivos(l: &Linha, md: &Medidas, retorno: Option<f64>) -> Vec<String> {
    let posicao = md.posicao_media_h.map_or("?".into(), horas);
    let mut m = vec![
        format!("Conta de {}", us(l.conta)),
        format!("Lucro de {} em 30 dias ({} da conta)", us(l.mes.pnl), pct(l.ganho_mes())),
        format!("Lucro total de {}", us(l.total.pnl)),
        format!("~{:.1} operações por dia; posição média de {posicao}", md.ops_dia).replace('.', ","),
    ];
    if !md.moedas.is_empty() {
        m.push(format!("Opera {}", md.moedas[..md.moedas.len().min(4)].join(", ")));
    }
    if let Some(p) = md.passivo_pct.filter(|p| *p != 0.0) {
        m.push(format!("Ordens limite em {:.0}% do volume", p * 100.0));
    }
    if let Some(r) = retorno {
        m.push(format!("Teste no período da escolha (3× e 1 min): {}", pct(r)));
    }
    m
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linha(conta: f64, mes: f64, vlm: f64) -> Linha {
        let j = |pnl| Janela { pnl, roi: 0.0, vlm };
        Linha { endereco: format!("0x{:040}", 1), conta, mes: j(mes), total: j(1.0), ..Default::default() }
    }

    #[test]
    fn o_pre_filtro() {
        assert_eq!(linha(20_000.0, 2_000.0, 1e6).recusa(), None);
        assert_eq!(linha(5_000.0, 2_000.0, 1e6).recusa(), Some("conta pequena"));
        assert_eq!(linha(20_000.0, 40_000.0, 1e6).recusa(), Some("lucro alto demais para a conta (aposta)"));
        assert_eq!(linha(20_000.0, 2_000.0, 1e3).recusa(), Some(PARADA));
        let cofre = Linha { nome: Some("My Vault".into()), ..linha(20_000.0, 2_000.0, 1e6) };
        assert_eq!(cofre.recusa(), Some("cofre (pelo nome)"));
    }

    #[test]
    fn os_textos() {
        assert_eq!(
            (us(1_250_000.0), us(-25_300.0), us(12.4)),
            ("US$ 1,2 mi".into(), "US$ 25 mil".into(), "US$ 12".into())
        );
        assert_eq!((pct(0.123), pct(-0.05)), ("+12%".into(), "−5%".into()));
        assert_eq!((horas(1.5), horas(5.0), horas(72.0)), ("90 min".into(), "5 h".into(), "3 dias".into()));
        assert_eq!(nota_escolha(Some(5.0), Some(0.5), 2), 2.5);
    }
}
