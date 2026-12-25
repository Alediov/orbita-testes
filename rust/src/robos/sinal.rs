//! Os robôs de sinal (tendência, compra na baixa, ao contrário e indicadores): decidem na virada de cada hora, pelas
//! velas de 1 h, e entram e saem a mercado; o alvo e o stop são conferidos a cada vela.

use super::conta::{Conta, Ordem, Robo, bolsa_fechada};
use super::grade::{VOL_MAX, VOL_MIN, pela_oscilacao};
use super::horas::{Horas, OSCILACAO_PADRAO};
use super::indicadores as I;
use super::regras::{Lados, Largura, Mercado, Pivo, Regra, SaiDoRompimento, Sinal};
use crate::num::{arred, maior, menor, ou, pot, soma};
use crate::tempo::{DIA, HORA};
use crate::texto::{num_br, pct_br, preco_br};

/// Depois de um stop, espera um dia antes de entrar de novo.
const PAUSA: i64 = DIA;
/// A média com alvo e stop só fecha por eles: não tem pausa.
fn pausa_de(r: &Regra) -> i64 {
    if matches!(r, Regra::MediasComAlvo { .. }) { 0 } else { PAUSA }
}

/// O que a regra decidiu: o sinal (−1, 0 ou 1) e os números que o app mostra.
struct Decisao {
    sinal: i8,
    ind: Vec<(&'static str, f64)>,
}

fn decidiu(sinal: i8, ind: &[(&'static str, f64)]) -> Option<Decisao> {
    Some(Decisao { sinal, ind: ind.iter().map(|(k, v)| (*k, arred(*v, 2))).collect() })
}

fn se(x: bool) -> i8 {
    i8::from(x)
}

/// As horas guardadas, da mais velha para a mais nova.
struct Series {
    altas: Vec<f64>,
    baixas: Vec<f64>,
    fechos: Vec<f64>,
    volumes: Vec<f64>,
}

impl Series {
    fn de(h: &Horas) -> Self {
        let col = |f: &dyn Fn(&super::horas::Hora) -> f64| h.0.values().map(f).collect();
        Series {
            altas: col(&|x| x.alta),
            baixas: col(&|x| x.baixa),
            fechos: col(&|x| x.fecho),
            volumes: col(&|x| x.volume.unwrap_or(0.0)),
        }
    }
}

impl Robo<'_> {
    /// No fechamento de cada vela: o alvo, o stop e, na virada da hora, a regra.
    pub fn olhar_o_sinal(&self, s: &mut Conta, x: &Sinal, fim: i64, c: f64) {
        let lado = s.lado();
        if let Some(entrada) = s.px_entrada.filter(|e| lado != 0 && *e != 0.0) {
            if let Regra::MediasComAlvo { alvo, .. } = x.regra {
                let ganho = (c - entrada) / entrada * f64::from(lado);
                if ganho >= alvo {
                    let texto = format!(
                        "o preço andou {} a favor ({}); saiu no alvo de {} e espera o próximo cruzamento.",
                        pct_br(ganho, 1),
                        preco_br(c),
                        pct_br(alvo, 0)
                    );
                    self.ir_para(s, 0, fim, c, "alvo", texto);
                    s.sinal = Some(0);
                    return;
                }
            }
            let perda = (entrada - c) / entrada * f64::from(lado);
            if let Some(stop) = x.stop.filter(|p| perda >= *p) {
                let pausa = pausa_de(&x.regra);
                let casas = usize::from((stop * 100.0 - (stop * 100.0).round_ties_even()).abs() >= 1e-9);
                let texto = format!(
                    "o preço andou {} contra a posição ({}); saiu (stop de {}){}.",
                    pct_br(perda, 1),
                    preco_br(c),
                    pct_br(stop, casas),
                    if pausa > 0 { " e espera um dia" } else { "" }
                );
                self.ir_para(s, 0, fim, c, "stop", texto);
                (s.sinal, s.pausa) = (Some(0), Some(fim + pausa));
                return;
            }
        }
        if (fim + 1) % HORA != 0 || self.bolsa.is_some_and(|b| b.espera_abrir && bolsa_fechada(fim + 1)) {
            return;
        }
        let Some(novo) = self.decidir(s, x, fim) else { return };
        let velho = s.sinal.unwrap_or(0);
        if s.pausa.is_some_and(|p| fim < p) && novo != 0 && velho == 0 {
            return;
        }
        s.sinal = Some(novo);
        // o "ao contrário" troca o lado; o à vista não fica vendido
        let alvo = if x.lados == Lados::AoContrario { -novo } else { novo };
        let alvo = if self.r.mercado == Mercado::Vista { alvo.max(0) } else { alvo };
        if alvo != lado {
            let texto =
                if self.conta_eventos { texto_do_sinal(s, &x.regra, velho, novo, alvo, c) } else { String::new() };
            self.ir_para(s, alvo, fim, c, "sinal", texto);
        }
    }

    /// Leva a conta à posição `alvo` (−1, 0 ou 1), a mercado.
    fn ir_para(&self, s: &mut Conta, alvo: i8, t: i64, c: f64, motivo: &'static str, texto: String) {
        if alvo == s.lado() {
            return;
        }
        let antes = s.patrimonio(c);
        if s.tem_posicao() {
            self.negociar(s, -s.posicao(), c, Ordem::Mercado);
            s.fechou(s.patrimonio(c) - s.eq_entrada.unwrap_or(antes));
        }
        if alvo != 0 {
            let eq = s.patrimonio(c);
            (s.eq_entrada, s.c0, s.px_entrada) = (Some(eq), Some(s.custos_ate_aqui()), Some(c));
            if self.r.mercado == Mercado::Vista {
                self.comprar_dolares(s, s.caixa() * 0.998, c, Ordem::Mercado);
            } else {
                self.negociar(s, f64::from(alvo) * eq * self.r.alav * 0.998 / c, c, Ordem::Mercado);
            }
            s.compras += 1;
        }
        s.degraus += 1;
        let tipo = match alvo {
            1 => "comprou",
            -1 => "vendeu",
            _ => "saiu",
        };
        self.com_motivo(s, t, tipo, Some(motivo), || texto);
    }

    /// O sinal da regra (antes do "ao contrário"); None sem dados. As regras com saída diferente da entrada dependem do
    /// sinal de agora.
    fn decidir(&self, s: &mut Conta, x: &Sinal, t: i64) -> Option<i8> {
        let horas = s.hb.horas()?;
        let d = regra(horas, x, s.sinal.unwrap_or(0), &mut s.melhor, t)?;
        if !d.ind.is_empty() {
            s.ind = Some(d.ind.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
        }
        Some(d.sinal)
    }
}

fn regra(horas: &Horas, x: &Sinal, sinal: i8, melhor: &mut Option<f64>, t: i64) -> Option<Decisao> {
    let h = Series::de(horas);
    let (hs, ls, cs) = (&h.altas[..], &h.baixas[..], &h.fechos[..]);
    let c = *cs.last()?;
    let total = cs.len();
    // o que fazer quando a regra dos dois lados manda vender
    let vendido = if x.lados == Lados::SoCompra { 0 } else { -1 };
    let oscilacao = || ou(pela_oscilacao(Some(horas), t), OSCILACAO_PADRAO);
    match x.regra {
        Regra::Cruz { rapida, lenta } => {
            if total < lenta {
                return None;
            }
            let (a, b) = (I::ema(cs, rapida), I::ema(cs, lenta));
            decidiu(if a > b { 1 } else { vendido }, &[("rapida", a), ("lenta", b)])
        }
        Regra::Rompe { entra, sai } => {
            if total < entra + 1 {
                return None;
            }
            // as `n` horas de antes desta
            let antes = |xs: &'_ [f64], n: usize| xs[total.saturating_sub(n + 1)..total - 1].to_vec();
            let (topo, fundo) = (I::maxima(&antes(hs, entra)), I::minima(&antes(ls, entra)));
            let mut ind = vec![("topo", topo), ("fundo", fundo)];
            let sinal = match sai {
                _ if sinal <= 0 => {
                    if c > topo {
                        *melhor = Some(c);
                    }
                    se(c > topo)
                }
                SaiDoRompimento::Movel(k) => {
                    let m = maior(melhor.filter(|m| *m != 0.0).unwrap_or(c), c);
                    *melhor = Some(m);
                    let piso = m * (1.0 - k * oscilacao());
                    ind.push(("stopMovel", piso));
                    se(c >= piso)
                }
                SaiDoRompimento::Minima(n) => se(c >= I::minima(&antes(ls, n))),
            };
            decidiu(sinal, &ind)
        }
        Regra::Faixa { media, distancia } => {
            if total < media {
                return None;
            }
            let m = I::media(I::ultimas(cs, media));
            let f = match distancia {
                Largura::Fixa(f) => f,
                Largura::Oscilacoes(k) => menor(VOL_MAX, maior(VOL_MIN / 2.0, k * oscilacao())),
            };
            let (baixa, alta) = (m * (1.0 - f), m * (1.0 + f));
            let novo = match sinal {
                1 => se(c < alta),
                -1 => -se(c > baixa),
                _ if c <= baixa => 1,
                _ if c >= alta => vendido,
                _ => 0,
            };
            decidiu(novo, &[("media", m), ("baixa", baixa), ("alta", alta)])
        }
        Regra::Bandas { media, desvios, filtro } => {
            if total < media {
                return None;
            }
            let jan = I::ultimas(cs, media);
            let m = I::media(jan);
            let dp =
                if media > 1 { (soma(jan.iter().map(|x| pot(x - m, 2.0))) / (media - 1) as f64).sqrt() } else { 0.0 };
            if dp <= 0.0 {
                return decidiu(sinal, &[]);
            }
            let z = (c - m) / dp;
            let a_favor = || filtro.is_none_or(|k| total >= k && c >= I::media(I::ultimas(cs, k)));
            let novo = match sinal {
                1 => se(c < m),
                -1 => -se(c > m),
                _ if z <= -desvios => se(a_favor()),
                _ if z >= desvios => vendido,
                _ => 0,
            };
            let mut d = decidiu(novo, &[("media", m), ("baixa", m - desvios * dp), ("alta", m + desvios * dp)])?;
            d.ind.push(("z", arred(z, 3)));
            Some(d)
        }
        Regra::Rsi { periodo, baixo, alto } => {
            if total < periodo + 1 {
                return None;
            }
            let v = I::rsi(cs, periodo);
            let novo = match sinal {
                1 => se(v < alto),
                -1 => -se(v > baixo),
                _ if v <= baixo => 1,
                _ if v >= alto => vendido,
                _ => 0,
            };
            Some(Decisao { sinal: novo, ind: vec![("rsi", arred(v, 1))] })
        }
        Regra::Ichimoku { tenkan, kijun } => {
            let i = I::ichimoku(hs, ls, tenkan, kijun)?;
            let (topo, base) = (maior(i.nuvem.0, i.nuvem.1), menor(i.nuvem.0, i.nuvem.1));
            decidiu(
                se(c > topo && i.tenkan > i.kijun),
                &[("tenkan", i.tenkan), ("kijun", i.kijun), ("nuvemTopo", topo), ("nuvemBase", base)],
            )
        }
        Regra::Dmi { periodo, adx } => {
            let (mais, menos, forca) = I::dmi(hs, ls, cs, periodo)?;
            let novo = if sinal > 0 { mais >= menos } else { forca >= adx && mais > menos };
            let ind = [("diMais", mais), ("diMenos", menos), ("adx", forca)].map(|(k, v)| (k, arred(v, 1)));
            Some(Decisao { sinal: se(novo), ind: ind.into() })
        }
        Regra::Vwap { janela } => {
            if total < janela {
                return None;
            }
            let ult = total - janela..total;
            let volume = soma(h.volumes[ult.clone()].iter().copied());
            if volume <= 0.0 {
                return None;
            }
            let w = soma(ult.map(|i| (hs[i] + ls[i] + cs[i]) / 3.0 * h.volumes[i])) / volume;
            decidiu(se(c > w), &[("vwap", w)])
        }
        Regra::Kst { prazos } => {
            let (k, sinal) = I::kst(cs, prazos)?;
            decidiu(se(k > sinal), &[("kst", k), ("sinal", sinal)])
        }
        Regra::Chande { velas, oscilacoes, suaviza } => {
            let (a, b) = I::chande_kroll(hs, ls, cs, velas, oscilacoes, suaviza)?;
            let (cima, baixo) = (maior(a, b), menor(a, b));
            decidiu(se(if sinal > 0 { c >= baixo } else { c > cima }), &[("linhaCima", cima), ("linhaBaixo", baixo)])
        }
        Regra::Pivo { alvo } => {
            let p = I::pivos(horas, t)?;
            let vende = match alvo {
                Pivo::P => p.p,
                Pivo::R1 => p.r1,
                Pivo::R2 => p.r2,
            };
            let novo = if sinal > 0 { c < vende && c >= p.s2 } else { p.s2 <= c && c <= p.s1 };
            decidiu(se(novo), &[("P", p.p), ("R1", p.r1), ("S1", p.s1), ("R2", p.r2), ("S2", p.s2)])
        }
        Regra::MediasComAlvo { rapida, lenta, .. } => {
            if total < lenta + 1 {
                return None;
            }
            let antes = &cs[..total - 1];
            let (a, b) = (I::ema(cs, rapida), I::ema(cs, lenta));
            let cruzou = || a > b && I::ema(antes, rapida) <= I::ema(antes, lenta);
            decidiu(se(sinal > 0 || cruzou()), &[("rapida", a), ("lenta", b)])
        }
    }
}

/// Por que o sinal mudou e o que a conta fez.
fn texto_do_sinal(s: &Conta, r: &Regra, velho: i8, novo: i8, alvo: i8, c: f64) -> String {
    let ind = |k: &str| s.ind.as_ref().and_then(|x| x.get(k)).copied();
    let preco = |k: &str| preco_br(ind(k).unwrap_or(c));
    let numero = |k: &str, casas| num_br(ind(k).unwrap_or(0.0), casas);
    let subiu = novo > 0;
    let ou_entao = |sim: &str, nao: &str| if subiu { sim.to_string() } else { nao.to_string() };
    let por = match r {
        Regra::Cruz { .. } => {
            ou_entao("a média de 1 dia passou acima da de 5 dias", "a média de 1 dia caiu abaixo da de 5 dias")
        }
        Regra::Rompe { sai, .. } => ou_entao(
            "o preço passou a máxima de 7 dias",
            match sai {
                SaiDoRompimento::Movel(_) => "o preço caiu abaixo do stop móvel",
                SaiDoRompimento::Minima(_) => "o preço perdeu a mínima de 3 dias",
            },
        ),
        Regra::Faixa { .. } if (subiu && velho == 0) || (novo == 0 && velho < 0) => {
            format!("o preço chegou à baixa ({})", preco("baixa"))
        }
        Regra::Faixa { .. } => format!("o preço chegou à alta ({})", preco("alta")),
        Regra::Bandas { .. } if novo == 0 => "o preço voltou à média".into(),
        Regra::Bandas { .. } => {
            let z = num_br(ind("z").unwrap_or(0.0).abs(), 1);
            format!("o preço fechou {z} desvios {} da média", if subiu { "abaixo" } else { "acima" })
        }
        Regra::Rsi { .. } => format!("o RSI está em {}", numero("rsi", 0)),
        Regra::Ichimoku { .. } => ou_entao(
            "o preço está acima da nuvem e a tenkan acima da kijun",
            if c <= ind("nuvemTopo").unwrap_or(c) {
                "o preço perdeu o topo da nuvem"
            } else {
                "a tenkan caiu abaixo da kijun"
            },
        ),
        Regra::Dmi { .. } if subiu => format!("o ADX está em {} com o +DI acima do −DI", numero("adx", 0)),
        Regra::Dmi { .. } => "o −DI passou o +DI".into(),
        Regra::Vwap { .. } if subiu => format!("o preço passou o VWAP ({})", preco("vwap")),
        Regra::Vwap { .. } => format!("o preço caiu abaixo do VWAP ({})", preco("vwap")),
        Regra::Kst { .. } => ou_entao("o KST passou acima da linha de sinal", "o KST caiu abaixo da linha de sinal"),
        Regra::Chande { .. } => ou_entao(
            "o preço fechou acima das duas linhas do Chande Kroll",
            "o preço fechou abaixo das duas linhas do Chande Kroll",
        ),
        Regra::Pivo { .. } if subiu => format!("o preço chegou ao suporte S1 ({})", preco("S1")),
        Regra::Pivo { alvo } if c >= ind(alvo.nome()).unwrap_or(c) => {
            format!("o preço chegou ao {} ({})", alvo.nome(), preco(alvo.nome()))
        }
        Regra::Pivo { .. } => format!("o preço perdeu o S2 ({})", preco("S2")),
        Regra::MediasComAlvo { .. } => {
            ou_entao("a média rápida cruzou acima da lenta", "a média rápida caiu abaixo da lenta")
        }
    };
    let fez = match alvo {
        1 => "comprou a",
        -1 => "ficou vendido a",
        _ => "saiu a",
    };
    format!("{por}; {fez} {}.", preco_br(c))
}
