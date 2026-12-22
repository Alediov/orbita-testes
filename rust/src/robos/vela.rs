//! Uma vela na conta de um robô: as ordens executadas pelo caminho do preço, o pior dos dois possíveis (abre → mínima →
//! máxima → fecha ou abre → máxima → mínima → fecha).

use super::conta::{Conta, Robo};
use super::dca::DoCiclo;
use super::horas::hora_de;
use super::mercado::{Taxas, Vela};
use super::regras::{Dca, Jeito};
use crate::num::{maior, menor, primeiro_maior};
use crate::tempo::{DIA, HORA};
use crate::texto::pct_br;

/// A ordem limite só executa se o preço passar isto além dela (a fila do livro).
pub const TIQUE: f64 = 0.0001;
/// A máxima que o DCA na queda olha.
const TOPO: i64 = 7 * DIA;

/// Uma ordem limite aberta.
#[derive(Clone, Copy)]
struct Aberta {
    px: f64,
    compra: bool,
    qual: Qual,
}

#[derive(Clone, Copy, PartialEq)]
enum Qual {
    Degrau(usize),
    DoCiclo(DoCiclo),
}

impl Robo<'_> {
    pub fn aquecer(&self, s: &mut Conta, velas: &[Vela]) {
        let na_queda = self.r.so_na_queda();
        for v in velas {
            if self.r.usa_horas() {
                s.hb.horas_mut().guardar(v.t, v.alta, v.baixa, v.fecho, v.volume);
            } else if na_queda {
                guardar_maxima(s, v);
            }
        }
    }

    pub fn vela(&self, s: &mut Conta, v: &Vela, taxas: &Taxas) {
        self.virar_dia(s, v.t);
        if s.morta {
            return;
        }
        if self.r.usa_horas() {
            s.hb.horas_mut().guardar(v.t, v.alta, v.baixa, v.fecho, v.volume);
        }
        if !s.ini {
            self.iniciar(s, v.t, v.abre);
        }
        self.render(s, v.t, v.fim);
        if s.parada.is_some() {
            if let Jeito::Grade(g) = self.r.jeito {
                self.remontar(s, &g, v.fim, v.fecho); // sem ordens: só espera o preço acalmar
            }
            return;
        }
        if self.financiar(s, v.t, v.abre, taxas.entre(v.t, v.fim)) {
            return;
        }
        // as ordens a mercado na abertura
        match self.r.jeito {
            Jeito::Dca(d @ Dca { queda: None, .. }) => {
                let prox = s.prox.unwrap_or(v.t);
                if s.compras < d.partes && v.t >= prox {
                    let onde = format!("compra {} de {}", s.compras + 1, d.partes);
                    self.comprar_parte(s, &d, v.t, v.abre, &onde);
                    s.prox = Some(prox + d.cada);
                }
            }
            Jeito::Protecao(p) if s.fase.as_deref() == Some("esperando") => self.comecar_ciclo(s, &p, v.abre),
            _ => {}
        }
        self.pior_caminho(s, v);
        if s.morta {
            return;
        }
        match self.r.jeito {
            Jeito::Sinal(x) => self.olhar_o_sinal(s, &x, v.fim, v.fecho),
            Jeito::Grade(g) => self.fechar_na_grade(s, &g, v.t, v.fim, v.fecho),
            Jeito::Dca(d @ Dca { queda: Some(queda), .. }) => self.ver_a_queda(s, &d, queda, v),
            _ => {}
        }
    }

    fn iniciar(&self, s: &mut Conta, t: i64, px: f64) {
        s.ini = true;
        match self.r.jeito {
            Jeito::Grade(g) => self.montar_grade(s, &g, px, t),
            Jeito::Dca(Dca { queda: None, .. }) => s.prox = Some(t),
            Jeito::Dca(_) => s.prox = s.prox.or(Some(0)),
            Jeito::Protecao(_) => s.fase = Some("esperando".into()),
            Jeito::Sinal(_) => s.sinal = s.sinal.or(Some(0)),
            Jeito::Segurar => self.comprar_tudo(s, t, px),
        }
    }

    fn ver_a_queda(&self, s: &mut Conta, d: &Dca, queda: f64, v: &Vela) {
        guardar_maxima(s, v);
        let corte = v.t - TOPO;
        s.max.retain(|k, _| k + HORA > corte);
        let topo = s.max.values().copied().fold(f64::NEG_INFINITY, maior);
        let tem = s.caixa() + s.na_aave() > 1.0;
        if s.compras < d.partes && v.t >= s.prox.unwrap_or(0) && tem && v.fecho <= topo * (1.0 - queda) {
            let abaixo = pct_br(1.0 - v.fecho / topo, 1);
            let onde = format!("{abaixo} abaixo da máxima de 7 dias; compra {} de {}", s.compras + 1, d.partes);
            self.comprar_parte(s, d, v.fim, v.fecho, &onde);
            s.prox = Some(v.t + d.cada);
        }
    }

    // ------------------------------------------------------------------ o caminho do preço
    fn abertas(&self, s: &Conta) -> Vec<Aberta> {
        match (&self.r.jeito, &s.grade) {
            _ if s.morta || s.parada.is_some() => vec![],
            (Jeito::Grade(_), Some(g)) => {
                let ordem = |(k, cheio): (usize, &bool)| Aberta {
                    px: g.linhas[if *cheio { k + 1 } else { k }],
                    compra: !cheio,
                    qual: Qual::Degrau(k),
                };
                g.cheio.iter().enumerate().map(ordem).collect()
            }
            (Jeito::Protecao(p), _) => {
                let ordem = |(px, compra, x)| Aberta { px, compra, qual: Qual::DoCiclo(x) };
                self.ordens_do_ciclo(s, p).into_iter().map(ordem).collect()
            }
            _ => vec![],
        }
    }

    fn executar(&self, s: &mut Conta, o: &Aberta, t: i64) -> bool {
        match (o.qual, &self.r.jeito) {
            (Qual::Degrau(k), _) => self.executar_degrau(s, k),
            (Qual::DoCiclo(x), Jeito::Protecao(p)) => self.executar_do_ciclo(s, p, x, o.px, t),
            _ => false,
        }
    }

    /// Uma vela com a mínima acima e a máxima abaixo disto não executa nada nem liquida.
    fn folga(&self, s: &Conta) -> (f64, f64) {
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        for o in self.abertas(s) {
            if o.compra {
                lo = maior(lo, o.px * (1.0 - TIQUE));
            } else {
                hi = menor(hi, o.px * (1.0 + TIQUE));
            }
        }
        match self.preco_de_liquidacao(s) {
            Some(l) if s.posicao() > 0.0 => lo = maior(lo, l),
            Some(l) => hi = menor(hi, l),
            None => {}
        }
        (lo, hi)
    }

    fn pior_caminho(&self, s: &mut Conta, v: &Vela) {
        let (lo, hi) = self.folga(s);
        if v.baixa > lo && v.alta < hi {
            return;
        }
        let mut outra = s.clone();
        for (conta, meio) in [(&mut *s, [v.baixa, v.alta]), (&mut outra, [v.alta, v.baixa])] {
            for (a, b) in [(v.abre, meio[0]), (meio[0], meio[1]), (meio[1], v.fecho)] {
                self.trecho(conta, v.t, a, b);
            }
        }
        if s.patrimonio(v.fecho) > outra.patrimonio(v.fecho) {
            *s = outra;
        }
    }

    /// O preço vai de `a` a `b`: executa as ordens que encontra, na ordem em que encontra, e liquida se chegar lá.
    fn trecho(&self, s: &mut Conta, t: i64, a: f64, b: f64) {
        if a == b {
            return;
        }
        let desce = b < a;
        let mut falhou: Vec<Qual> = vec![];
        for _ in 0..1000 {
            if s.morta {
                return;
            }
            let chega = |o: &Aberta| {
                o.compra == desce && if desce { o.px * (1.0 - TIQUE) >= b } else { o.px * (1.0 + TIQUE) <= b }
            };
            let alcancadas = self.abertas(s).into_iter().filter(|o| chega(o) && !falhou.contains(&o.qual));
            let prox = primeiro_maior(alcancadas, |o| if desce { o.px } else { -o.px });
            if let Some(l) = self.preco_de_liquidacao(s).filter(|_| desce == (s.posicao() > 0.0)) {
                let antes = |x: f64, y: f64| if desce { x >= y } else { x <= y };
                if antes(l, b) && prox.is_none_or(|o| antes(l, o.px)) {
                    self.liquidar(s, t, l);
                    return;
                }
            }
            let Some(o) = prox else { return };
            if !self.executar(s, &o, t) {
                falhou.push(o.qual);
            }
        }
    }
}

fn guardar_maxima(s: &mut Conta, v: &Vela) {
    let m = s.max.entry(hora_de(v.t)).or_insert(0.0);
    *m = maior(*m, v.alta);
}
