//! As versões de um pool que andam juntas pelas mesmas trocas: o ao vivo ou o teste no passado.

use super::conta::{Conta, Gauge, Momento, NoEstado, Versao};
use super::par::{Par, Troca};
use crate::conta::Eventos;
use crate::num::pot;
use crate::tempo::HORA;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Em quantas horas uma medida da oscilação passa a valer a metade.
const MEIA_VIDA_H: f64 = 7.0 * 24.0;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OscilacaoNoEstado {
    var: Option<f64>,
    h: Option<i64>,
    sh: Option<f64>,
}

/// A oscilação diária do preço: a média exponencial dos quadrados das variações de hora em hora.
#[derive(Clone, Debug)]
pub struct Oscilacao {
    var: f64,
    hora: Option<(i64, f64)>,
}

impl Oscilacao {
    /// `partida`: a de um dia, enquanto não há medida.
    pub fn nova(partida: f64, e: &OscilacaoNoEstado) -> Self {
        Oscilacao { var: crate::num::ou(e.var, partida * partida / 24.0), hora: e.h.zip(e.sh) }
    }

    fn no_estado(&self) -> OscilacaoNoEstado {
        OscilacaoNoEstado { var: Some(self.var), h: self.hora.map(|x| x.0), sh: self.hora.map(|x| x.1) }
    }

    pub fn ver(&mut self, t: i64, s: f64) {
        let h = t.div_euclid(HORA);
        let Some((antes, sh)) = self.hora else {
            self.hora = Some((h, s));
            return;
        };
        if h == antes {
            return;
        }
        if sh != 0.0 && s > 0.0 {
            // `n` horas sem troca: a variação é a das n juntas
            let (r, n) = (2.0 * (s / sh).ln(), (h - antes) as f64);
            let fica = pot(pot(0.5, 1.0 / MEIA_VIDA_H), n);
            self.var = fica * self.var + (1.0 - fica) * r * r / n;
        }
        self.hora = Some((h, s));
    }

    pub fn do_dia(&self) -> f64 {
        (self.var.max(0.0) * 24.0).sqrt()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GrupoNoEstado {
    #[serde(default)]
    pub bloco: i64,
    #[serde(default)]
    s: Option<f64>,
    #[serde(default)]
    liq: Option<f64>,
    pub inicio: i64,
    #[serde(default)]
    trocas: i64,
    #[serde(default)]
    vol: OscilacaoNoEstado,
    #[serde(default)]
    pub contas: IndexMap<String, NoEstado>,
}

pub struct Grupo {
    /// o último bloco lido
    pub bloco: i64,
    /// √P e a liquidez ativa (crua) da última troca
    pub s: Option<f64>,
    liq: Option<f64>,
    pub inicio: i64,
    pub trocas: i64,
    pub oscilacao: Oscilacao,
    pub contas: Vec<Conta>,
}

/// O gauge em cada hora, pelas amostras das rodadas: a última antes dela, ou a primeira.
#[derive(Clone, Debug, Default)]
pub struct Amostras(pub Vec<(i64, Gauge)>);

impl Amostras {
    fn em(&self, t: i64) -> Option<Gauge> {
        let i = self.0.partition_point(|x| x.0 <= t);
        self.0.get(i.saturating_sub(1)).map(|x| x.1)
    }
}

impl Grupo {
    pub fn novo(inicio: i64, e: Option<GrupoNoEstado>, versoes: &[Versao], partida: f64) -> Self {
        let mut e = e.unwrap_or_else(|| GrupoNoEstado {
            bloco: 0,
            s: None,
            liq: None,
            inicio,
            trocas: 0,
            vol: OscilacaoNoEstado::default(),
            contas: IndexMap::new(),
        });
        let mut conta = |v: &Versao| {
            let guardada = e.contas.swap_remove(&v.id);
            Conta::nova(v.clone(), guardada.unwrap_or_else(|| NoEstado::novo(e.inicio)))
        };
        Grupo {
            contas: versoes.iter().map(&mut conta).collect(),
            bloco: e.bloco,
            s: e.s,
            liq: e.liq,
            inicio: e.inicio,
            trocas: e.trocas,
            oscilacao: Oscilacao::nova(partida, &e.vol),
        }
    }

    pub fn no_estado(&self) -> GrupoNoEstado {
        GrupoNoEstado {
            bloco: self.bloco,
            s: self.s,
            liq: self.liq,
            inicio: self.inicio,
            trocas: self.trocas,
            vol: self.oscilacao.no_estado(),
            contas: self.contas.iter().map(|c| (c.v.id.clone(), c.e.clone())).collect(),
        }
    }

    pub fn alimentar(
        &mut self,
        par: &Par,
        trocas: &[Troca],
        gas_wei: f64,
        gauge: &Amostras,
        mut ev: Option<&mut Eventos>,
    ) {
        for x in trocas {
            self.oscilacao.ver(x.t, x.s);
            let m =
                Momento { gas_wei, oscilacao: self.oscilacao.do_dia(), liq: self.liq, gauge: gauge.em(x.t), peso: 1.0 };
            for c in &mut self.contas {
                c.troca(par, x.t, self.s, x.s, &m, ev.as_deref_mut());
            }
            (self.s, self.liq) = (Some(x.s), Some(x.liq));
            self.trocas += 1;
        }
    }

    pub fn fechar(&mut self, par: &Par, t: i64) {
        for c in &mut self.contas {
            c.fechar(par, t);
        }
    }

    /// Blocos que não deu para ler: o caminho do preço se perde.
    pub fn pular(&mut self, bloco: i64) {
        (self.bloco, self.s, self.liq) = (bloco, None, None);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mede_a_oscilacao() {
        let medir = |passo: i64| {
            let mut o = Oscilacao::nova(0.03, &OscilacaoNoEstado::default());
            let mut s = 50.0;
            for h in 0..24 * 60 {
                s *= if h % 2 == 1 { 1.005f64.sqrt() } else { (1.0 / 1.005f64).sqrt() };
                o.ver(h * passo * HORA, s);
            }
            o.do_dia()
        };
        assert!((0.022..0.027).contains(&medir(1)), "{}", medir(1));
        // a mesma variação num pool com uma troca a cada 4 horas é metade da oscilação
        assert!((medir(4) - medir(1) / 2.0).abs() < 0.001);
    }
}
