//! O copy trading no resumo: cada jeito de copiar é uma versão ("todas as carteiras, no mesmo jeito").

use super::evolucao::Evolucao;
use super::medidas::{Conta, Estimativa, Ponto, Referencias, Trecho, nivel_risco, pior_queda, semaforo, sharpe};
use super::pronto::{Fora, checklist, exame};
use super::reais::em_reais;
use super::{Linha, Passado, Quem, Vivo};
use crate::num::{mediana, menor};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Mercado {
    pub agora: Value,
    config: Config,
    referencias: Referencias,
    pub carteiras: Vec<Carteira>,
    passado: Option<Passado>,
    pub evolucao: Option<Evolucao>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Config {
    combos: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Carteira {
    /// jeito de copiar → conta
    ao_vivo: HashMap<String, Conta>,
    perfil: Option<Perfil>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Perfil {
    parametros: Option<Parametros>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Parametros {
    alav_efetiva: Option<f64>,
}

/// Um jeito de copiar: "3x1p20" = 3×, 1 min de atraso, largando na queda de 20%.
struct Jeito<'a> {
    alav: f64,
    atraso: &'a str,
    versao: &'a str,
}

impl<'a> Jeito<'a> {
    fn ler(k: &'a str) -> Option<Self> {
        let (alav, resto) = k.split_once('x')?;
        let fim = resto.find(|c: char| !c.is_ascii_digit()).unwrap_or(resto.len());
        let (atraso, versao) = resto.split_at(fim);
        Some(Jeito { alav: alav.parse().ok()?, atraso, versao }).filter(|j| !j.atraso.is_empty())
    }

    fn nome(&self) -> String {
        let nome = match self.versao {
            "" => "Proporcional",
            "s" => "Proporcional com saídas",
            "l" => "Proporcional com ordem limite",
            "m" => "Só moedas boas",
            "a2" => "Dobro",
            "a3" => "Triplo",
            "f" => "Fixa US$ 50",
            "p20" => "Para ao cair 20%",
            "p25" => "Para ao cair 25%",
            "p30" => "Para ao cair 30%",
            outra => outra,
        };
        format!("{nome} {}× · {} min", self.alav, self.atraso)
    }

    /// A alavancagem que a cópia usa de fato, pela da carteira.
    fn alavancagem(&self, carteira: &Carteira) -> f64 {
        let dela = carteira.perfil.as_ref().and_then(|p| p.parametros.as_ref()?.alav_efetiva);
        let dela = crate::num::ou(dela, 1.0);
        let usa = match self.versao {
            "f" => self.alav * 0.05 * 4.0,
            "a2" => dela * 2.0,
            "a3" => dela * 3.0,
            _ => dela,
        };
        menor(self.alav, usa)
    }
}

/// O dinheiro dividido por igual entre as contas (quem ainda não começou fica em 1.000).
fn juntar(contas: &[Trecho]) -> Trecho {
    let cota = 1000.0 / contas.len() as f64;
    let dias: BTreeSet<&String> = contas.iter().flat_map(|t| t.pts.iter().map(|p| &p.0)).collect();
    let valor = |t: &Trecho, dia: &String| t.pts[..t.pts.partition_point(|p| p.0 <= *dia)].last().map(|p| p.1);
    let no_dia = |dia: &String| contas.iter().fold(0.0, |s, t| s + cota * valor(t, dia).map_or(1.0, |v| v / 1000.0));
    let pts: Vec<Ponto> = dias.into_iter().map(|d| (d.clone(), no_dia(d))).collect();
    Trecho {
        retorno: pts[pts.len() - 1].1 / 1000.0 - 1.0,
        queda: pior_queda(&pts),
        pts,
        ops: contas.iter().map(|t| t.ops).sum(),
        n_liq: contas.iter().map(|t| t.n_liq).sum(),
    }
}

impl Mercado {
    /// `do_papel`: as referências do ramo `papel`, onde está o câmbio.
    pub fn linhas(&self, do_papel: &Referencias) -> Vec<Linha> {
        self.config.combos.iter().filter_map(|k| self.linha(k, do_papel)).collect()
    }

    fn linha(&self, k: &str, do_papel: &Referencias) -> Option<Linha> {
        let contas: Vec<Trecho> = self
            .carteiras
            .iter()
            .filter_map(|c| c.ao_vivo.get(k))
            .map(Conta::trecho)
            .filter(|t| !t.pts.is_empty())
            .collect();
        if contas.is_empty() {
            return None;
        }
        let jeito = Jeito::ler(k)?;
        let t = juntar(&contas);
        let cdi = self.referencias.cdi();
        let e = Estimativa::nova(&t.pts, t.retorno);
        let (de, ate) = (&t.pts[0].0, &t.pts[t.pts.len() - 1].0);
        let alavs: Vec<f64> = self.carteiras.iter().map(|c| jeito.alavancagem(c)).collect();
        let vivo = Vivo {
            sharpe: sharpe(&t.pts, cdi.ano),
            semaforo: semaforo(e.as_ref(), cdi.mes, t.ops >= 10),
            risco: nivel_risco(t.queda, t.n_liq, mediana(&alavs).unwrap_or(1.0)).into(),
            frente: self.referencias.cdi_entre(de, ate).is_some_and(|c| t.retorno > c),
            aproximado: false,
            e,
            t,
        };
        let fora = match &self.passado {
            Some(p) => Conta::fora(p.resultado.as_ref().and_then(|r| r.contas.get(k))),
            None => Fora::NaoTem,
        };
        let sorte = vivo.e.as_ref().map(|e| exame(e.dias, vivo.sharpe));
        let ck = checklist("copia", vivo.e.as_ref(), &vivo.t, vivo.semaforo, (None, None), &fora, sorte);
        let quem = Quem {
            forma: "copia".into(),
            nome_forma: "Copy trading".into(),
            id: k.into(),
            nome: jeito.nome(),
            grupo: None,
            placar: true,
        };
        let reais = em_reais(&vivo.t, do_papel);
        Some(Linha { carteiras: Some(contas.len()), reais, ..Linha::nova(quem, vivo, ck, cdi.ano) })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn jeitos() {
        let c = Carteira {
            perfil: Some(Perfil { parametros: Some(Parametros { alav_efetiva: Some(1.4) }) }),
            ..Default::default()
        };
        let nome = |k| Jeito::ler(k).map(|j| (j.nome(), j.alavancagem(&c)));
        assert_eq!(nome("3x1p20"), Some(("Para ao cair 20% 3× · 1 min".into(), 1.4)));
        assert_eq!(nome("2x5a2"), Some(("Dobro 2× · 5 min".into(), 2.0)));
        assert_eq!((nome("lixo"), nome("3x")), (None, None));
    }

    #[test]
    fn quem_comeca_depois_fica_parado() {
        let t = |pts: &[(&str, f64)]| Trecho {
            pts: pts.iter().map(|(d, v)| ((*d).into(), *v)).collect(),
            retorno: 0.0,
            queda: 0.0,
            ops: 1,
            n_liq: 0,
        };
        let j = juntar(&[
            t(&[("2026-11-01", 1000.0), ("2026-11-02", 1100.0), ("2026-11-03", 900.0)]),
            t(&[("2026-11-03", 1000.0)]),
        ]);
        let valores: Vec<f64> = j.pts.iter().map(|p| p.1).collect();
        assert_eq!((valores, j.ops), (vec![1000.0, 1050.0, 950.0], 2));
    }
}
