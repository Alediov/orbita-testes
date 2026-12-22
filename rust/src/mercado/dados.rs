//! Os pedidos de uma rodada e o que se tira das respostas: as execuções, os preços por moeda e o histórico de uma conta.

use super::rodada::Ctx;
use crate::fonte::{Erro, Resposta, inteiro, lista, numero};
use crate::num::crescente;
use crate::sim::{Execucao, Mercado, Velas, taxas_da_api};
use crate::tempo::DIA;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MIN: i64 = 60_000;
/// Só as velas mais recentes de cada intervalo existem.
const MAX_VELAS: i64 = 5000;
const INTERVALOS: [(&str, i64); 4] = [("1m", MIN), ("5m", 5 * MIN), ("15m", 15 * MIN), ("1h", 60 * MIN)];
/// Quantos pontos do patrimônio de uma carteira ficam guardados.
const MAX_EQ: usize = 80;

/// O intervalo mais fino que ainda tem velas desde `ini`.
fn intervalo_para(ini: i64, agora: i64) -> (&'static str, i64) {
    *INTERVALOS.iter().find(|x| agora - ini <= x.1 * (MAX_VELAS - 50)).unwrap_or(&INTERVALOS[3])
}

impl Ctx<'_> {
    pub fn execucoes(&mut self, conta: &str, ini: i64, fim: i64, maximo: usize) -> Resposta<Vec<Execucao>> {
        Execucao::ler_todas(&self.fonte.execucoes_entre(conta, ini, fim, maximo)?).map_err(Erro)
    }

    /// O patrimônio de uma conta agora.
    fn patrimonio(&mut self, conta: &str) -> Resposta<Option<f64>> {
        let v = numero(&self.fonte.estado(conta)?["marginSummary"]["accountValue"]);
        Ok(v.filter(|x| *x != 0.0))
    }

    /// Anota em `eq` o patrimônio de agora de uma carteira que operou. `quem`: o começo da linha do log.
    pub fn anotar_patrimonio(&mut self, conta: &str, eq: &mut Option<Vec<(i64, f64)>>, quem: &str) {
        match self.patrimonio(conta) {
            Ok(Some(v)) => {
                let l = eq.get_or_insert_default();
                super::estado::cortar(l, MAX_EQ);
                l.push((self.agora, v));
            }
            Ok(None) => {}
            Err(e) => self.nota(format!("{quem}: patrimônio: {e}")),
        }
    }
}

/// As velas e o financiamento por moeda, buscados uma vez.
pub struct Precos {
    agora: i64,
    pub merc: Mercado,
    pub erros: Vec<String>,
    /// as moedas que não deu para buscar
    pub sem: BTreeSet<String>,
}

impl Precos {
    pub fn novos(agora: i64, alav_max: &BTreeMap<String, i64>) -> Self {
        let merc = Mercado { alav_max: alav_max.clone(), ..Default::default() };
        Precos { agora, merc, erros: vec![], sem: BTreeSet::new() }
    }

    pub fn tem(&self, moeda: &str) -> bool {
        self.merc.velas.contains_key(moeda)
    }

    /// Busca uma moeda de `ini` a `fim`, no intervalo mais fino que der.
    pub fn buscar(&mut self, ctx: &mut Ctx, moeda: &str, ini: i64, fim: i64) {
        self.garantir(ctx, moeda, ini, fim, intervalo_para(ini, self.agora), true);
    }

    /// Idem, com as velas de um `intervalo` ("15m", "1h"); `financiamento`: também as taxas.
    pub fn buscar_em(&mut self, ctx: &mut Ctx, moeda: &str, ini: i64, fim: i64, intervalo: &str, financiamento: bool) {
        let iv = *INTERVALOS.iter().find(|x| x.0 == intervalo).unwrap_or(&INTERVALOS[3]);
        self.garantir(ctx, moeda, ini, fim, iv, financiamento);
    }

    fn garantir(
        &mut self,
        ctx: &mut Ctx,
        moeda: &str,
        ini: i64,
        fim: i64,
        (nome, passo): (&str, i64),
        financiamento: bool,
    ) {
        let ini = (ini - 2 * passo).max(self.agora - passo * (MAX_VELAS - 10));
        if let Err(e) = self.baixar(ctx, moeda, ini, fim, nome, financiamento) {
            self.erros.push(format!("{moeda}: {e}"));
            self.sem.insert(moeda.into());
            ctx.nota(format!("  sem preços de {moeda}: {e}"));
        }
    }

    fn baixar(
        &mut self,
        ctx: &mut Ctx,
        moeda: &str,
        ini: i64,
        fim: i64,
        intervalo: &str,
        financiamento: bool,
    ) -> Resposta<()> {
        let v = Velas::da_api(&ctx.fonte.velas(moeda, intervalo, ini, fim)?).map_err(Erro)?;
        self.merc.velas.entry(moeda.into()).or_default().juntar(v);
        if financiamento {
            let novas = taxas_da_api(&ctx.fonte.financiamento(moeda, ini, fim)?).map_err(Erro)?;
            let taxas = self.merc.financiamento.entry(moeda.into()).or_default();
            taxas.extend(novas);
            taxas.sort_by(|a, b| a.0.cmp(&b.0).then(crescente(a.1, b.1)));
            taxas.dedup();
        }
        Ok(())
    }
}

/// moeda → a alavancagem máxima, pelo `meta`.
pub fn alavancagem_maxima(meta: &Value) -> BTreeMap<String, i64> {
    let ativa = |u: &&Value| u["isDelisted"] != true;
    let par = |u: &Value| {
        let nome = u["name"].as_str().filter(|n| !n.is_empty())?;
        Some((nome.to_string(), inteiro(&u["maxLeverage"]).filter(|x| *x != 0).unwrap_or(20)))
    };
    lista(&meta["universe"]).iter().filter(ativa).filter_map(par).collect()
}

/// As moedas que dá para copiar, sem repetir.
pub fn moedas_de(fills: &[Execucao]) -> BTreeSet<String> {
    fills.iter().filter(|f| f.copiavel()).map(|f| f.moeda.clone()).collect()
}

// ---------------------------------------------------------------------------------------------- o histórico da conta
/// O `portfolio` de uma conta: [[janela, {accountValueHistory, pnlHistory}]…].
pub struct Portfolio(Value);

pub type Pontos = Vec<(i64, f64)>;

fn pontos(x: &Value) -> impl Iterator<Item = (i64, f64)> {
    lista(x).iter().filter_map(|p| Some((inteiro(&p[0])?, numero(&p[1])?)))
}

impl Portfolio {
    pub fn ler(ctx: &mut Ctx, conta: &str) -> Resposta<Self> {
        Ok(Portfolio(ctx.fonte.portfolio(conta)?))
    }

    pub fn janelas(&self) -> Vec<&str> {
        lista(&self.0).iter().filter_map(|p| p[0].as_str()).collect()
    }

    fn janela(&self, nome: &str) -> &Value {
        lista(&self.0).iter().rfind(|p| p[0] == nome).map_or(&Value::Null, |p| &p[1])
    }

    /// A 1ª das janelas que tem alguma coisa.
    fn primeira(&self, nomes: [&str; 2]) -> &Value {
        let cheia = |x: &&Value| x.as_object().is_some_and(|o| !o.is_empty());
        nomes.iter().map(|n| self.janela(n)).find(cheia).unwrap_or(&Value::Null)
    }

    /// O valor da conta no mês, com a semana por cima, que tem mais pontos (só os perpétuos, se houver).
    pub fn patrimonio(&self) -> Pontos {
        let perp = lista(&self.0).iter().any(|p| p[0] == "perpMonth");
        let nomes = if perp { ["perpMonth", "perpWeek"] } else { ["month", "week"] };
        let mut pts = BTreeMap::new();
        for n in nomes {
            pts.extend(pontos(&self.janela(n)["accountValueHistory"]));
        }
        pts.into_iter().collect()
    }

    /// Os `MAX_EQ` últimos pontos do patrimônio.
    pub fn patrimonio_recente(&self) -> Pontos {
        let mut eq = self.patrimonio();
        super::estado::cortar(&mut eq, MAX_EQ);
        eq
    }

    /// O lucro acumulado no mês.
    pub fn lucro_do_mes(&self) -> Pontos {
        pontos(&self.primeira(["perpMonth", "month"])["pnlHistory"]).collect()
    }

    /// `accountValueHistory` ou `pnlHistory` desde o começo da conta.
    pub fn desde_o_comeco(&self, campo: &str) -> Pontos {
        let mut l: Pontos = pontos(&self.primeira(["perpAllTime", "allTime"])[campo]).collect();
        l.sort_by(|a, b| a.0.cmp(&b.0).then(crescente(a.1, b.1)));
        l
    }
}

/// Os pontos de um trecho de tempo.
pub fn entre(pts: &[(i64, f64)], ini: i64, fim: i64) -> impl Iterator<Item = (i64, f64)> {
    pts.iter().copied().filter(move |p| (ini..=fim).contains(&p.0))
}

/// `n` dias antes de `t`.
pub fn dias_antes(t: i64, n: i64) -> i64 {
    t - n * DIA
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn o_intervalo_mais_fino() {
        assert_eq!(intervalo_para(0, 3 * DIA).0, "1m");
        assert_eq!(intervalo_para(0, 10 * DIA).0, "5m");
        assert_eq!(intervalo_para(0, 900 * DIA).0, "1h");
    }

    #[test]
    fn o_portfolio() {
        let p = Portfolio(json!([
            ["month", {"accountValueHistory": [[1, "10"], [5, "12"]], "pnlHistory": [[1, "0"], [5, "2"]]}],
            ["week", {"accountValueHistory": [[5, "13"], [6, "14"]]}],
            ["perpAllTime", {}], ["allTime", {"pnlHistory": [[9, "3"], [2, "1"]]}]]));
        assert_eq!(p.patrimonio(), [(1, 10.0), (5, 13.0), (6, 14.0)]);
        assert_eq!(p.lucro_do_mes(), [(1, 0.0), (5, 2.0)]);
        assert_eq!(p.desde_o_comeco("pnlHistory"), [(2, 1.0), (9, 3.0)]);
    }
}
