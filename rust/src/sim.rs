//! Cópia no papel das operações de uma conta da Hyperliquid (tools/mercado/sim.py, onde as regras estão explicadas):
//! posições isoladas, atraso, deslize, taxa, financiamento de hora em hora e liquidação pelas velas. Só simulação.
//!
//! Aqui está a cópia proporcional, a que os Cofres usam. As variantes do copy trading (saídas de segurança, ordem
//! limite, entrada fixa, parar de copiar…) entram no bloco dele.

use crate::fonte::{inteiro, numero, texto};
use crate::num::{arred, limitar, maior, menor};
use crate::tempo::{DIA, FUSO, dia_de};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const TAXA: f64 = 0.00045; // quem tira liquidez, nível base
const ORDEM_MINIMA: f64 = 10.0; // US$
const FRACAO_MAX: f64 = 50.0; // patrimônio quase zero dá frações absurdas
const AGRUPAR: i64 = 60_000; // execuções da mesma moeda em até 60 s viram uma operação
const LEV_PADRAO: i64 = 20;
const MAX_ULTIMAS: usize = 15;

/// Diferença de preço conservadora contra a cópia.
fn deslize(moeda: &str) -> f64 {
    if matches!(moeda, "BTC" | "ETH") { 0.0005 } else { 0.001 }
}

/// O primeiro instante do dia seguinte (Brasília).
fn fim_do_dia(ms: i64) -> i64 {
    ((ms + FUSO).div_euclid(DIA) + 1) * DIA - FUSO
}

#[derive(Clone, Copy, Debug)]
struct Vela {
    ini: i64,
    fim: i64,
    abre: f64,
    max: f64,
    min: f64,
    fecha: f64,
}

/// As velas de uma moeda, em ordem.
#[derive(Clone, Debug, Default)]
pub struct Velas(Vec<Vela>);

impl Velas {
    /// Do formato do `candleSnapshot` (preços em texto). Uma vela ilegível é um erro: o formato mudou.
    pub fn da_api(lista: &[Value]) -> Result<Self, String> {
        let mut por = BTreeMap::new();
        for c in lista {
            let v = (|| {
                Some(Vela {
                    ini: inteiro(&c["t"])?,
                    fim: inteiro(&c["T"])?,
                    abre: numero(&c["o"])?,
                    max: numero(&c["h"])?,
                    min: numero(&c["l"])?,
                    fecha: numero(&c["c"])?,
                })
            })()
            .ok_or_else(|| format!("vela em formato desconhecido: {c}"))?;
            por.insert(v.ini, v);
        }
        Ok(Velas(por.into_values().collect()))
    }

    /// O preço em `t`: a vela que o contém, interpolada; depois da última, o último fechamento.
    fn preco(&self, t: i64) -> Option<f64> {
        let v = self.0[..self.0.partition_point(|v| v.ini <= t)].last()?;
        if t > v.fim {
            return Some(v.fecha);
        }
        let f = (t - v.ini) as f64 / (v.fim - v.ini).max(1) as f64;
        Some(v.abre + (v.fecha - v.abre) * f)
    }

    /// As velas que terminam depois de `a` e começam até `b`.
    fn entre(&self, a: i64, b: i64) -> impl Iterator<Item = &Vela> {
        let i = self.0.partition_point(|v| v.ini <= a).saturating_sub(1);
        self.0[i..].iter().take_while(move |v| v.ini <= b).filter(move |v| v.fim > a)
    }
}

/// Velas e financiamento por moeda.
#[derive(Clone, Debug, Default)]
pub struct Mercado {
    pub velas: BTreeMap<String, Velas>,
    /// moeda → [(ms, taxa)], em ordem
    pub financiamento: BTreeMap<String, Vec<(i64, f64)>>,
}

impl Mercado {
    fn preco(&self, moeda: &str, t: i64) -> Option<f64> {
        self.velas.get(moeda)?.preco(t)
    }

    /// As taxas depois de `a` e até `b`.
    fn taxas(&self, moeda: &str, a: i64, b: i64) -> &[(i64, f64)] {
        let l = self.financiamento.get(moeda).map_or(&[][..], Vec::as_slice);
        let i = l.partition_point(|x| x.0 <= a);
        &l[i..l.partition_point(|x| x.0 <= b).max(i)]
    }
}

/// Uma operação da conta copiada: a posição DEPOIS dela.
#[derive(Clone, Debug, PartialEq)]
pub struct Operacao {
    pub t: i64,
    pub moeda: String,
    pub pos: f64,
    pub px: f64,
}

/// Perpétuo da própria Hyperliquid: fora spot (`@107`, `PURR/USDC`), outros dex (`xyz:…`) e `#…` (sem velas).
fn copiavel(moeda: &str) -> bool {
    !moeda.is_empty() && !moeda.starts_with(['@', '#']) && !moeda.contains(['/', ':'])
}

/// Execuções (`userFills`) → operações, em ordem; as da mesma moeda em até 60 s viram uma (preço médio, posição final).
pub fn operacoes(fills: &[Value]) -> Result<Vec<Operacao>, String> {
    struct Grupo {
        op: Operacao,
        t0: i64,
        valor: f64,
        tam: f64,
    }
    let mut fs = vec![];
    for f in fills {
        let moeda = f["coin"].as_str().unwrap_or("");
        if !copiavel(moeda) {
            continue;
        }
        let lida = (|| {
            let (tam, px, antes) = (numero(&f["sz"])?, numero(&f["px"])?, numero(&f["startPosition"])?);
            let sinal = if f["side"] == "B" { 1.0 } else { -1.0 };
            Some((inteiro(&f["time"])?, inteiro(&f["tid"]).unwrap_or(0), moeda, tam, px, antes + sinal * tam))
        })();
        fs.push(lida.ok_or_else(|| format!("execução em formato desconhecido: {f}"))?);
    }
    fs.sort_by_key(|f| (f.0, f.1));
    let mut grupos: Vec<Grupo> = vec![];
    let mut abertos: BTreeMap<&str, usize> = BTreeMap::new();
    for (t, _, moeda, tam, px, pos) in fs {
        if let Some(g) = abertos.get(moeda).map(|k| &mut grupos[*k])
            && t - g.t0 <= AGRUPAR
        {
            g.valor += tam * px;
            g.tam += tam;
            (g.op.t, g.op.pos, g.op.px) = (t, pos, g.valor / g.tam);
            continue;
        }
        abertos.insert(moeda, grupos.len());
        grupos.push(Grupo { op: Operacao { t, moeda: moeda.into(), pos, px }, t0: t, valor: tam * px, tam });
    }
    let mut ops: Vec<Operacao> = grupos.into_iter().map(|g| g.op).collect();
    ops.sort_by_key(|o| o.t);
    Ok(ops)
}

/// O patrimônio da conta copiada ao longo do tempo.
pub struct Patrimonio(pub Vec<(i64, f64)>);

impl Patrimonio {
    /// O ponto mais perto de `t` (antes ou depois).
    fn em(&self, t: i64) -> Option<f64> {
        let p = &self.0;
        let i = p.partition_point(|x| x.0 < t);
        match (i.checked_sub(1).and_then(|k| p.get(k)), p.get(i)) {
            (Some(a), Some(b)) => Some(if b.0 - t < t - a.0 { b.1 } else { a.1 }),
            (a, b) => a.or(b).map(|x| x.1),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Posicao {
    /// tamanho com sinal (negativo = vendida)
    pub szi: f64,
    pub entrada: f64,
    pub margem: f64,
    pub lev: i64,
    pub mmr: f64,
    pub desde: i64,
    pub checado: i64,
    pub eq0: f64,
}

impl Posicao {
    /// O preço em que margem + resultado = manutenção.
    fn preco_liq(&self) -> Option<f64> {
        let (sz, e, m) = (self.szi.abs(), self.entrada, self.margem);
        (sz > 0.0).then(|| {
            if self.szi > 0.0 { (sz * e - m) / (sz * (1.0 - self.mmr)) } else { (m + sz * e) / (sz * (1.0 + self.mmr)) }
        })
    }

    fn lado(&self) -> &'static str {
        if self.szi > 0.0 { "compra" } else { "venda" }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Liquidacao {
    pub em: i64,
    pub moeda: String,
    pub lado: String,
    pub px: f64,
    pub perda: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ultima {
    pub em: i64,
    pub moeda: String,
    pub tipo: String,
    pub lado: String,
    pub tam: f64,
    pub px: f64,
    pub res: f64,
}

/// A conta fictícia que copia (o que fica no estado).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conta {
    pub alav: i64,
    pub atraso: i64,
    pub capital: f64,
    pub caixa: f64,
    pub pos: IndexMap<String, Posicao>,
    pub t: i64,
    pub taxas: f64,
    pub funding: f64,
    pub ops: i64,
    pub fechamentos: i64,
    pub acertos: i64,
    pub liquidacoes: Vec<Liquidacao>,
    pub ultimas: Vec<Ultima>,
    pub serie: IndexMap<String, f64>,
    pub pico: f64,
    pub pior_queda: f64,
    pub quebrada: bool,
    pub sem_preco: i64,
    pub inicio: i64,
    pub ganhos: f64,
    pub perdas: f64,
    #[serde(default)]
    pub deslizes: f64,
    /// Os campos das variantes do copy trading, guardados como vieram.
    #[serde(flatten)]
    pub variantes: serde_json::Map<String, Value>,
}

/// O resumo da cópia no fim de uma rodada.
pub struct ResumoCopia {
    pub retorno: f64,
    pub pior_queda: f64,
    pub ops: i64,
    pub acerto: Option<f64>,
    pub taxas: f64,
    pub financiamento: f64,
    pub liquidacoes: Vec<Liquidacao>,
    pub n_liq: usize,
    pub posicoes: usize,
    pub serie: Vec<(String, f64)>,
}

impl Conta {
    pub fn nova(alav: i64, atraso: i64, capital: f64, inicio: i64) -> Self {
        let variantes = serde_json::json!({"variante": "", "moedas": null, "bloqueadas": [],
                                           "saidas": {"tempo": 0, "stop": 0}, "sem_caixa": 0, "parada": null});
        Conta {
            alav,
            atraso,
            capital,
            caixa: capital,
            pos: IndexMap::new(),
            t: inicio,
            taxas: 0.0,
            funding: 0.0,
            ops: 0,
            fechamentos: 0,
            acertos: 0,
            liquidacoes: vec![],
            ultimas: vec![],
            serie: IndexMap::new(),
            pico: capital,
            pior_queda: 0.0,
            quebrada: false,
            sem_preco: 0,
            inicio,
            ganhos: 0.0,
            perdas: 0.0,
            deslizes: 0.0,
            variantes: variantes.as_object().cloned().unwrap_or_default(),
        }
    }

    pub fn patrimonio(&self, merc: &Mercado, t: i64) -> f64 {
        let mut tot = self.caixa;
        for (m, p) in &self.pos {
            let px = merc.preco(m, t).unwrap_or(p.entrada);
            tot += p.margem + maior(-p.margem, p.szi * (px - p.entrada));
        }
        tot
    }

    fn anotar(&mut self, merc: &Mercado, t: i64) -> f64 {
        let v = self.patrimonio(merc, t);
        self.pico = maior(self.pico, v);
        if self.pico > 0.0 {
            self.pior_queda = maior(self.pior_queda, 1.0 - v / self.pico);
        }
        if v < 1.0 && self.pos.is_empty() {
            self.quebrada = true;
        }
        v
    }

    fn guardar_ultima(&mut self, u: Ultima) {
        self.ultimas.push(u);
        let sobra = self.ultimas.len().saturating_sub(MAX_ULTIMAS);
        self.ultimas.drain(..sobra);
    }

    /// Leva a conta até `t`: financiamento, liquidações e o patrimônio do fim de cada dia.
    pub fn avancar(&mut self, merc: &Mercado, t: i64) {
        while self.t < t {
            let virada = fim_do_dia(self.t);
            let b = t.min(virada);
            for m in self.pos.keys().cloned().collect::<Vec<_>>() {
                self.andar_posicao(merc, &m, b);
            }
            self.t = b;
            if b == virada {
                let v = self.anotar(merc, b - 1);
                self.serie.insert(dia_de(b - 1), arred(v, 2));
            }
        }
    }

    fn andar_posicao(&mut self, merc: &Mercado, m: &str, t: i64) {
        let mut a = self.pos[m].checado;
        for &(tf, taxa) in merc.taxas(m, a, t) {
            if self.liquidar_se_bateu(merc, m, a, tf) {
                return;
            }
            let p = &mut self.pos[m];
            let px = crate::num::ou(merc.preco(m, tf), p.entrada);
            let pago = p.szi * px * taxa; // positivo: a posição comprada paga
            p.margem -= pago;
            p.checado = tf;
            self.funding += pago;
            a = tf;
            if p.margem <= 0.0 {
                self.liquidar(m, tf, px);
                return;
            }
        }
        if !self.liquidar_se_bateu(merc, m, a, t) {
            self.pos[m].checado = t;
        }
    }

    /// Liquida a posição se o preço bateu no limite entre `a` e `b`.
    fn liquidar_se_bateu(&mut self, merc: &Mercado, m: &str, a: i64, b: i64) -> bool {
        let p = &self.pos[m];
        let (Some(velas), Some(liq)) = (merc.velas.get(m), p.preco_liq()) else { return false };
        if b <= a {
            return false;
        }
        let comprada = p.szi > 0.0;
        let bateu = velas.entre(a, b).find(|v| {
            // na vela da entrada só o fechamento conta: a máxima ou a mínima podem ter vindo antes
            let da_entrada = v.ini <= p.desde && p.desde < v.fim;
            let (max, min) = if da_entrada { (v.fecha, v.fecha) } else { (v.max, v.min) };
            if comprada { min <= liq } else { max >= liq }
        });
        let Some(quando) = bateu.map(|v| v.ini.max(a)) else { return false };
        self.liquidar(m, quando, liq);
        true
    }

    fn liquidar(&mut self, m: &str, t: i64, px: f64) {
        let Some(p) = self.pos.shift_remove(m) else { return };
        let (moeda, lado) = (m.to_string(), p.lado().to_string());
        self.liquidacoes.push(Liquidacao {
            em: t,
            moeda: moeda.clone(),
            lado: lado.clone(),
            px: arred(px, 6),
            perda: arred(p.margem, 2),
        });
        self.guardar_ultima(Ultima {
            em: t,
            moeda,
            tipo: "liquidada".into(),
            lado,
            tam: arred(p.szi.abs() * px, 2),
            px: arred(px, 6),
            res: arred(-p.margem, 2),
        });
        self.fechamentos += 1;
        self.perdas += p.margem;
    }

    /// Põe a posição na moeda da operação na mesma fração do patrimônio que a conta copiada tem.
    pub fn copiar(&mut self, merc: &Mercado, op: &Operacao, patrimonio_dela: Option<f64>) {
        if self.quebrada {
            return;
        }
        let t = op.t + self.atraso;
        self.avancar(merc, t);
        let m = op.moeda.as_str();
        let (Some(px), Some(eq)) = (merc.preco(m, t).filter(|x| *x > 0.0), patrimonio_dela.filter(|x| *x > 0.0)) else {
            self.sem_preco += 1;
            return;
        };
        let fracao = limitar(op.pos * op.px / eq, -FRACAO_MAX, FRACAO_MAX);
        let meu = self.patrimonio(merc, t);
        if meu <= 0.0 {
            self.quebrada = true;
            return;
        }
        let alvo = fracao * meu / px;
        let mut atual = self.pos.get(m).map_or(0.0, |p| p.szi);
        if atual != 0.0 && (alvo == 0.0 || (alvo > 0.0) != (atual > 0.0)) {
            self.negociar(m, -atual, px, t, meu);
            atual = 0.0;
        }
        let delta = alvo - atual;
        if delta.abs() * px < ORDEM_MINIMA {
            return;
        }
        self.negociar(m, delta, px, t, meu);
        self.anotar(merc, t);
    }

    fn negociar(&mut self, m: &str, delta: f64, px: f64, t: i64, patrimonio: f64) {
        let s = deslize(m);
        let exe = if delta > 0.0 { px * (1.0 + s) } else { px * (1.0 - s) };
        let atual = self.pos.get(m).map_or(0.0, |p| p.szi);
        if atual != 0.0 && (delta > 0.0) != (atual > 0.0) {
            self.reduzir(m, delta, px, exe, s, t);
            return;
        }
        let lev = self.alav.clamp(1, LEV_PADRAO);
        let mut q = delta.abs();
        if q * exe / lev as f64 + q * exe * TAXA > self.caixa {
            // o limite da alavancagem: o que dá com o caixa livre
            q = maior(0.0, self.caixa / (exe / lev as f64 + exe * TAXA)) * 0.999;
            if q * exe < ORDEM_MINIMA {
                return;
            }
        }
        let (margem, taxa) = (q * exe / lev as f64, q * exe * TAXA);
        self.caixa -= margem + taxa;
        self.taxas += taxa;
        self.deslizes += q * px * s;
        let sinal = if delta > 0.0 { 1.0 } else { -1.0 };
        let tinha = self.pos.contains_key(m);
        if let Some(p) = self.pos.get_mut(m) {
            let novo = atual.abs() + q;
            p.entrada = (atual.abs() * p.entrada + q * exe) / novo;
            p.szi = sinal * novo;
            p.margem += margem;
            p.eq0 = patrimonio;
        } else {
            let mmr = 1.0 / (2 * LEV_PADRAO) as f64;
            let p = Posicao { szi: sinal * q, entrada: exe, margem, lev, mmr, desde: t, checado: t, eq0: patrimonio };
            self.pos.insert(m.into(), p);
        }
        self.ops += 1;
        self.guardar_ultima(Ultima {
            em: t,
            moeda: m.into(),
            tipo: if tinha { "aumentou" } else { "abriu" }.into(),
            lado: if sinal > 0.0 { "compra" } else { "venda" }.into(),
            tam: arred(q * exe, 2),
            px: arred(exe, 6),
            res: arred(-taxa, 2),
        });
    }

    fn reduzir(&mut self, m: &str, delta: f64, px: f64, exe: f64, s: f64, t: i64) {
        let p = &mut self.pos[m];
        let atual = p.szi;
        let q = menor(delta.abs(), atual.abs());
        let sinal = if atual > 0.0 { 1.0 } else { -1.0 };
        let libera = p.margem * q / atual.abs();
        let res = maior(-libera, q * (exe - p.entrada) * sinal);
        let taxa = q * exe * TAXA;
        self.caixa += libera + res - taxa;
        self.taxas += taxa;
        self.deslizes += q * px * s;
        p.margem -= libera;
        p.szi = atual - sinal * q;
        let fechou = p.szi.abs() * exe < 0.01;
        self.fechamentos += 1;
        if res - taxa > 0.0 {
            self.acertos += 1;
            self.ganhos += res - taxa;
        } else {
            self.perdas += taxa - res;
        }
        self.ops += 1;
        self.guardar_ultima(Ultima {
            em: t,
            moeda: m.into(),
            tipo: if fechou { "fechou" } else { "reduziu" }.into(),
            lado: if sinal > 0.0 { "venda" } else { "compra" }.into(),
            tam: arred(q * exe, 2),
            px: arred(exe, 6),
            res: arred(res - taxa, 2),
        });
        if fechou {
            self.pos.shift_remove(m);
        }
    }

    pub fn resumo(&self, merc: &Mercado, t: i64) -> ResumoCopia {
        let v = self.patrimonio(merc, t);
        let hoje = dia_de(t);
        let mut serie: Vec<(String, f64)> =
            self.serie.iter().filter(|(d, _)| **d != hoje).map(|(d, x)| (d.clone(), *x)).collect();
        serie.sort_by(|a, b| a.0.cmp(&b.0));
        serie.push((hoje, arred(v, 2)));
        let pico = maior(self.pico, v);
        let queda = maior(self.pior_queda, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
        let n = self.liquidacoes.len();
        ResumoCopia {
            retorno: arred(v / self.capital - 1.0, 4),
            pior_queda: arred(queda, 4),
            ops: self.ops,
            acerto: (self.fechamentos > 0).then(|| arred(self.acertos as f64 / self.fechamentos as f64, 3)),
            taxas: arred(self.taxas, 2),
            financiamento: arred(self.funding, 2),
            liquidacoes: self.liquidacoes[n.saturating_sub(20)..].to_vec(),
            n_liq: n,
            posicoes: self.pos.len(),
            serie,
        }
    }
}

/// Passa as operações (já em ordem) pela conta e a leva até `ate`.
pub fn simular(ops: &[Operacao], patrimonio: &Patrimonio, merc: &Mercado, conta: &mut Conta, ate: i64) {
    for op in ops {
        if op.t + conta.atraso > ate {
            break;
        }
        conta.copiar(merc, op, patrimonio.em(op.t));
    }
    conta.avancar(merc, ate);
}

/// [(ms, taxa)] do `fundingHistory`.
pub fn taxas_da_api(lista: &[Value]) -> Result<Vec<(i64, f64)>, String> {
    let mut l = vec![];
    for x in lista {
        let par = inteiro(&x["time"]).zip(numero(&x["fundingRate"]));
        l.push(par.ok_or_else(|| format!("financiamento em formato desconhecido: {x}"))?);
    }
    l.sort_by_key(|x| x.0);
    Ok(l)
}

/// O maior horário de uma lista de execuções.
pub fn ultima_execucao(fills: &[Value]) -> Option<i64> {
    fills.iter().filter_map(|f| inteiro(&f["time"])).max()
}

/// O nome de quem manda na conta, em minúsculas.
pub fn dono(x: &Value) -> Option<String> {
    texto(x).map(str::to_lowercase)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::HORA;
    use serde_json::json;

    fn mercado(precos: &[f64]) -> Mercado {
        let velas: Vec<Value> = precos
            .windows(2)
            .enumerate()
            .map(|(k, p)| {
                let t = k as i64 * HORA;
                json!({"t": t, "T": t + HORA - 1, "o": p[0].to_string(), "h": p[0].max(p[1]).to_string(),
                       "l": p[0].min(p[1]).to_string(), "c": p[1].to_string()})
            })
            .collect();
        Mercado { velas: [("BTC".to_string(), Velas::da_api(&velas).unwrap())].into(), ..Default::default() }
    }

    fn op(t: i64, pos: f64, px: f64) -> Operacao {
        Operacao { t, moeda: "BTC".into(), pos, px }
    }

    #[test]
    fn copia_na_mesma_fracao() {
        // ela põe 50% do patrimônio dela; o preço sobe 10% e ela fecha
        let m = mercado(&[100.0, 100.0, 110.0, 110.0, 110.0]);
        let mut c = Conta::nova(1, 0, 1000.0, 0);
        simular(
            &[op(0, 50.0, 100.0), op(3 * HORA, 0.0, 110.0)],
            &Patrimonio(vec![(0, 10_000.0)]),
            &m,
            &mut c,
            4 * HORA,
        );
        assert!(c.pos.is_empty() && c.ops == 2 && c.acertos == 1);
        let r = c.resumo(&m, 4 * HORA);
        assert!((r.retorno - 0.05).abs() < 0.002, "{}", r.retorno); // 5% menos taxas e deslize
    }

    #[test]
    fn liquida_e_perde_so_a_margem() {
        let m = mercado(&[100.0, 100.0, 100.0, 60.0, 60.0]);
        let mut c = Conta::nova(3, 0, 1000.0, 0);
        simular(&[op(0, 150.0, 100.0)], &Patrimonio(vec![(0, 10_000.0)]), &m, &mut c, 4 * HORA);
        assert_eq!(c.liquidacoes.len(), 1);
        assert!(c.pos.is_empty() && (c.caixa - 499.0).abs() < 2.0, "{}", c.caixa);
    }

    #[test]
    fn junta_execucoes_e_recusa_formato_novo() {
        let f = |t: i64, coin: &str| json!({"coin": coin, "time": t, "sz": "1", "px": "10", "side": "B", "startPosition": "0"});
        assert_eq!(operacoes(&[f(0, "BTC"), f(30_000, "BTC"), f(90_000, "BTC"), f(0, "@107")]).unwrap().len(), 2);
        assert!(operacoes(&[json!({"coin": "BTC", "when": 1})]).is_err());
        assert!(Velas::da_api(&[json!({"abre": 1})]).is_err());
    }
}
