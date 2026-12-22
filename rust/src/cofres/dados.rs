//! O que a corretora diz de cada cofre (a lista do site e o `vaultDetails`) e a cota: o retorno por cota do cofre, que
//! não muda com os depósitos e saques dos outros.

use super::{COMISSAO_PADRAO, HLP};
use crate::fonte::{inteiro, lista, numero, texto};
use crate::num::limitar;
use crate::tempo::DIA;
use serde_json::Value;
use std::collections::BTreeMap;

/// Um passo de +500% é erro de dado.
pub const R_MAX: f64 = 5.0;

/// Pontos (ms, valor) em ordem.
pub type Pontos = Vec<(i64, f64)>;

/// O valor do último ponto até `t` (None antes do 1º).
pub fn valor_em(pts: &[(i64, f64)], t: i64) -> Option<f64> {
    pts[..pts.partition_point(|p| p.0 <= t)].last().map(|p| p.1)
}

/// O valor em `t`, em linha reta entre os pontos vizinhos. None antes do 1º; o último depois do fim.
pub fn interp(pts: &[(i64, f64)], t: i64) -> Option<f64> {
    let k = pts.partition_point(|p| p.0 <= t).checked_sub(1)?;
    let (ta, a) = pts[k];
    Some(match pts.get(k + 1) {
        Some(&(tb, b)) if tb > ta => a + (b - a) * (t - ta) as f64 / (tb - ta) as f64,
        Some(&(_, b)) => b,
        None => a,
    })
}

/// Um ponto de uma janela do cofre.
#[derive(Clone, Copy, Debug)]
pub struct Ponto {
    pub t: i64,
    pub patrimonio: f64,
    /// lucro acumulado desde o começo da janela
    pub lucro: f64,
}

/// A janela `nome` ("day", "week", "month", "allTime") do portfolio: só os horários com os dois números.
pub fn janela(det: &Value, nome: &str) -> Vec<Ponto> {
    let achada = lista(&det["portfolio"]).iter().find(|p| p[0] == nome && p[1].is_object());
    let Some(j) = achada.map(|p| &p[1]) else { return vec![] };
    let ler = |chave: &str| -> BTreeMap<i64, f64> {
        lista(&j[chave]).iter().filter_map(|p| Some((inteiro(&p[0])?, numero(&p[1])?))).collect()
    };
    let (av, pnl) = (ler("accountValueHistory"), ler("pnlHistory"));
    let comuns = av.keys().filter(|t| pnl.contains_key(t)).count();
    // horários diferentes nas duas curvas: vale o lucro do último ponto antes de cada patrimônio
    let casar = !pnl.is_empty() && (comuns as f64) < av.len() as f64 / 2.0;
    av.iter()
        .filter_map(|(&t, &patrimonio)| {
            let lucro = if casar { pnl.range(..=t).next_back().map(|x| *x.1) } else { pnl.get(&t).copied() };
            Some(Ponto { t, patrimonio, lucro: lucro? })
        })
        .collect()
}

/// Anda a cota desde (t0, i0) pelos pontos: r = Δlucro ÷ patrimônio anterior; o trecho que começa antes de t0 conta só
/// a parte depois dele. Devolve os pontos depois de t0 e se há lacuna (a janela começa depois de t0).
pub fn encadear(pts: &[Ponto], t0: i64, i0: f64) -> (Pontos, bool) {
    if pts.is_empty() {
        return (vec![], false);
    }
    let antes = pts.partition_point(|p| p.t <= t0);
    let mut i = i0;
    let mut out = vec![];
    for par in pts[antes.saturating_sub(1)..].windows(2) {
        let (a, b) = (par[0], par[1]);
        if b.t <= t0 {
            continue;
        }
        let mut r = if a.patrimonio > 0.0 { (b.lucro - a.lucro) / a.patrimonio } else { 0.0 };
        if a.t < t0 {
            r *= (b.t - t0) as f64 / (b.t - a.t) as f64;
        }
        i *= 1.0 + limitar(r, -1.0, R_MAX);
        out.push((b.t, i));
    }
    (out, antes == 0)
}

/// A cota desde o início (pontos grossos) com o último mês mais fino, e o patrimônio nos mesmos horários.
pub fn serie_cota(det: &Value) -> (Pontos, Pontos) {
    let (tudo, mes) = (janela(det, "allTime"), janela(det, "month"));
    let (mut s, mut av): (Pontos, Pontos) = (vec![], vec![]);
    if let Some(p) = tudo.first() {
        s.push((p.t, 1.0));
        s.extend(encadear(&tudo, p.t, 1.0).0);
        av.extend(tudo.iter().map(|p| (p.t, p.patrimonio)));
    }
    if let Some(m0) = mes.first().map(|p| p.t) {
        s.retain(|p| p.0 <= m0);
        let ultimo = s.last().map_or(1.0, |p| p.1);
        if s.last().is_none_or(|p| p.0 < m0) {
            s.push((m0, ultimo));
        }
        s.extend(encadear(&mes, m0, ultimo).0);
        av.retain(|p| p.0 < m0);
        av.extend(mes.iter().map(|p| (p.t, p.patrimonio)));
    }
    (s, av)
}

/// Quanto o patrimônio do cofre caiu nos 7 dias até `t` (fração; negativo = subiu).
pub fn tvl_queda7(av: &[(i64, f64)], t: i64) -> Option<f64> {
    // a janela da semana começa um pouco depois de 7 dias atrás
    let a = valor_em(av, t - 7 * DIA).or_else(|| av.first().filter(|p| p.0 <= t - 6 * DIA).map(|p| p.1))?;
    let b = valor_em(av, t)?;
    (a > 0.0).then(|| 1.0 - b / a)
}

/// Um cofre na lista do site.
#[derive(Clone, Debug, Default)]
pub struct Linha {
    pub endereco: String,
    pub nome: String,
    pub tvl: f64,
    pub fechado: bool,
    pub filho: bool,
    pub pai: Option<String>,
    pub criado: Option<i64>,
    pub apr: f64,
    pub lucro_mes: f64,
    pub lucro_total: f64,
}

impl Linha {
    pub fn ler(x: &Value) -> Option<Linha> {
        let s = &x["summary"];
        let e = s["vaultAddress"].as_str()?;
        let rel = &s["relationship"];
        let lucro = |nome: &str| {
            let par = lista(&x["pnls"]).iter().rev().find(|p| p[0] == nome && !lista(&p[1]).is_empty());
            par.and_then(|p| numero(lista(&p[1]).last()?)).unwrap_or(0.0)
        };
        Some(Linha {
            endereco: e.to_lowercase(),
            nome: texto(&s["name"]).map_or_else(|| crate::texto::curto(e), Into::into),
            tvl: numero(&s["tvl"]).unwrap_or(0.0),
            fechado: s["isClosed"].as_bool().unwrap_or(false),
            filho: rel["type"] == "child",
            pai: texto(&rel["data"]["parent"]).map(str::to_lowercase),
            criado: inteiro(&s["createTimeMillis"]).filter(|t| *t != 0),
            apr: numero(&x["apr"]).unwrap_or(0.0),
            lucro_mes: lucro("month"),
            lucro_total: lucro("allTime"),
        })
    }

    /// Filho do HLP (ou de um pai que a lista não diz): entra pelo HLP.
    pub fn filho_do_hlp(&self) -> bool {
        self.filho && self.pai.as_deref().is_none_or(|p| p == HLP)
    }
}

/// Os números do cofre que a simulação e a escolha usam (do `vaultDetails`, completados pela lista).
#[derive(Clone, Debug)]
pub struct Detalhe {
    pub nome: String,
    pub com: f64,
    /// a parte do líder no cofre
    pub lf: f64,
    pub aceita: bool,
    pub fechado: bool,
    pub tvl: f64,
    pub apr: f64,
    pub max_saque: Option<f64>,
    pub seguidores: Option<i64>,
    pub filho_hlp: bool,
    pub criado: Option<i64>,
}

impl Detalhe {
    pub fn ler(det: &Value, linha: Option<&Linha>) -> Detalhe {
        let vazia = Linha::default();
        let l = linha.unwrap_or(&vazia);
        let e = texto(&det["vaultAddress"]).unwrap_or(&l.endereco).to_lowercase();
        let rel = &det["relationship"];
        let pai = texto(&rel["data"]["parent"]).map(str::to_lowercase).or_else(|| l.pai.clone());
        let filho = texto(&rel["type"]).map_or(l.filho, |t| t == "child");
        let ultima = ["week", "day", "month", "allTime"].iter().find_map(|j| janela(det, j).last().copied());
        let com = if e == HLP { 0.0 } else { numero(&det["leaderCommission"]).unwrap_or(COMISSAO_PADRAO) };
        let nome = texto(&det["name"]).map(String::from).or_else(|| Some(l.nome.clone()).filter(|n| !n.is_empty()));
        Detalhe {
            nome: nome.unwrap_or_else(|| crate::texto::curto(&e)),
            com: limitar(com, 0.0, 0.5),
            lf: numero(&det["leaderFraction"]).unwrap_or(0.0),
            aceita: det["allowDeposits"].as_bool().unwrap_or(true),
            fechado: det["isClosed"].as_bool().unwrap_or(l.fechado),
            tvl: ultima.map_or(l.tvl, |p| p.patrimonio),
            apr: numero(&det["apr"]).unwrap_or(l.apr),
            max_saque: numero(&det["maxWithdrawable"]),
            seguidores: det["followers"].as_array().map(|s| s.len() as i64),
            filho_hlp: filho && pai.as_deref().is_none_or(|p| p == HLP),
            criado: l.criado.or_else(|| janela(det, "allTime").first().map(|p| p.t)),
        }
    }
}

/// O `vaultDetails` de um cofre que existe.
pub fn existe(det: &Value) -> bool {
    !lista(&det["portfolio"]).is_empty()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn p(t: i64, patrimonio: f64, lucro: f64) -> Ponto {
        Ponto { t, patrimonio, lucro }
    }

    #[test]
    fn a_cota_nao_segue_os_saques_dos_outros() {
        let pts = [p(0, 100.0, 0.0), p(10, 110.0, 10.0), p(20, 50.0, 15.0)];
        let (s, lacuna) = encadear(&pts, 0, 1.0);
        assert!(!lacuna && (s[1].1 - 1.1 * (1.0 + 5.0 / 110.0)).abs() < 1e-12);
        assert!((encadear(&pts, 5, 1.0).0[0].1 - 1.05).abs() < 1e-12); // começa no meio: só metade do trecho
        assert!(encadear(&pts, -50, 1.0).1); // a janela começa depois
        assert!(encadear(&pts, 20, 1.0).0.is_empty());
    }

    #[test]
    fn interpola_e_mede_a_queda_do_tvl() {
        let s = [(0, 1.0), (10, 2.0)];
        assert_eq!((interp(&s, -1), interp(&s, 5), interp(&s, 99)), (None, Some(1.5), Some(2.0)));
        assert_eq!((valor_em(&s, 9), valor_em(&s, 10)), (Some(1.0), Some(2.0)));
        assert!((tvl_queda7(&[(0, 100.0), (7 * DIA, 60.0)], 7 * DIA).unwrap() - 0.4).abs() < 1e-9);
    }

    #[test]
    fn le_o_cofre_e_tolera_campos_que_faltam() {
        let j = json!({"accountValueHistory": [[1, "100"], [2, "110"]], "pnlHistory": [[1, "0"], [2, "10"]]});
        let d =
            Detalhe::ler(&json!({"vaultAddress": "0xAB", "portfolio": [["week", j]], "leaderFraction": "0.2"}), None);
        assert_eq!((d.nome.as_str(), d.tvl, d.lf, d.com, d.aceita), ("0xab", 110.0, 0.2, 0.1, true));
        assert!(!existe(&json!(null)) && !existe(&json!({"portfolio": []})));
        assert!(Linha::ler(&json!({"summary": {}})).is_none());
    }
}
