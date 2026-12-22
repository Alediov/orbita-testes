//! Cópia no papel das operações de uma conta da Hyperliquid (tools/mercado/sim.py, onde as regras estão explicadas):
//! posições isoladas, atraso, deslize, taxa, financiamento de hora em hora e liquidação pelas velas. Só simulação.
//!
//! As variantes de uma conta (`Conta::variante`): "s" saídas de segurança, "l" ordem limite, "m" só as moedas boas,
//! "a2"/"a3" amplificada, "f" entrada fixa, "p20"/"p25"/"p30" parar de copiar quem afunda; vazia, a cópia proporcional.

use crate::fonte::{inteiro, numero, texto};
use crate::num::{arred, crescente, limitar, maior, menor, ou};
use crate::tempo::{DIA, FUSO, HORA, dia_de};
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const TAXA: f64 = 0.00045; // quem tira liquidez, nível base
const TAXA_LIVRO: f64 = 0.00015; // quem deixa ordem no livro
const TEMPO_MAX: i64 = 3 * DIA; // saídas de segurança: a posição aberta há mais tempo que isso
const STOP_CONTA: f64 = 0.05; // saídas de segurança: a perda da posição, em fração da conta na entrada
const MARGEM_FIXA: f64 = 50.0; // entrada fixa: US$ por operação nova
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

/// Um trecho de vela, para quem mede o tempo contra a entrada: abertura e fechamento (ms) e o último preço.
pub struct Trecho {
    pub ini: i64,
    pub fim: i64,
    pub fecha: f64,
}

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

    /// As duas juntas; na mesma abertura vale a de `outra`.
    pub fn juntar(&mut self, outra: Velas) {
        let mut por: BTreeMap<i64, Vela> = self.0.drain(..).map(|v| (v.ini, v)).collect();
        por.extend(outra.0.into_iter().map(|v| (v.ini, v)));
        self.0 = por.into_values().collect();
    }

    pub fn trechos(&self, a: i64, b: i64) -> impl Iterator<Item = Trecho> {
        self.entre(a, b).map(|v| Trecho { ini: v.ini, fim: v.fim, fecha: v.fecha })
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

/// Velas, financiamento e alavancagem máxima por moeda.
#[derive(Clone, Debug, Default)]
pub struct Mercado {
    pub velas: BTreeMap<String, Velas>,
    /// moeda → [(ms, taxa)], em ordem
    pub financiamento: BTreeMap<String, Vec<(i64, f64)>>,
    /// a que falta vale 20
    pub alav_max: BTreeMap<String, i64>,
}

impl Mercado {
    pub fn preco(&self, moeda: &str, t: i64) -> Option<f64> {
        self.velas.get(moeda)?.preco(t)
    }

    /// As taxas depois de `a` e até `b`.
    fn taxas(&self, moeda: &str, a: i64, b: i64) -> &[(i64, f64)] {
        let l = self.financiamento.get(moeda).map_or(&[][..], Vec::as_slice);
        let i = l.partition_point(|x| x.0 <= a);
        &l[i..l.partition_point(|x| x.0 <= b).max(i)]
    }

    fn lev_max(&self, moeda: &str) -> i64 {
        self.alav_max.get(moeda).copied().filter(|x| *x != 0).unwrap_or(LEV_PADRAO)
    }
}

/// Uma execução (`userFills`), já lida.
#[derive(Clone, Debug)]
pub struct Execucao {
    pub t: i64,
    pub moeda: String,
    pub tid: i64,
    /// a ordem de que ela faz parte; sem ela, a própria execução
    pub ordem: Option<i64>,
    pub hash: String,
    pub compra: bool,
    pub tam: f64,
    pub px: f64,
    /// a posição antes dela
    pub antes: f64,
    /// a ordem limite que ficou no livro
    pub passiva: bool,
    pub lucro: f64,
    pub taxa: f64,
}

impl Execucao {
    /// Uma execução de perpétuo ilegível é um erro: o formato mudou.
    pub fn ler(f: &Value) -> Result<Self, String> {
        let moeda = f["coin"].as_str().unwrap_or("");
        let essencial = |k: &str| match numero(&f[k]) {
            None if copiavel(moeda) => Err(format!("execução em formato desconhecido: {f}")),
            x => Ok(x.unwrap_or(0.0)),
        };
        Ok(Execucao {
            t: inteiro(&f["time"]).ok_or_else(|| format!("execução em formato desconhecido: {f}"))?,
            moeda: moeda.into(),
            tid: inteiro(&f["tid"]).unwrap_or(0),
            ordem: inteiro(&f["oid"]).filter(|x| *x != 0),
            hash: f["hash"].as_str().unwrap_or("").into(),
            compra: f["side"] == "B",
            tam: essencial("sz")?,
            px: essencial("px")?,
            antes: essencial("startPosition")?,
            passiva: f["crossed"] == false,
            lucro: numero(&f["closedPnl"]).unwrap_or(0.0),
            taxa: numero(&f["fee"]).unwrap_or(0.0),
        })
    }

    pub fn ler_todas(fills: &[Value]) -> Result<Vec<Self>, String> {
        fills.iter().map(Self::ler).collect()
    }

    /// Dá para copiar: um perpétuo da própria Hyperliquid.
    pub fn copiavel(&self) -> bool {
        copiavel(&self.moeda)
    }

    pub fn valor(&self) -> f64 {
        self.tam * self.px
    }

    /// A posição depois dela.
    pub fn depois(&self) -> f64 {
        self.antes + if self.compra { 1.0 } else { -1.0 } * self.tam
    }
}

/// Uma operação da conta copiada.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Operacao {
    pub t: i64,
    pub moeda: String,
    /// a posição depois dela e antes dela
    pub pos: f64,
    pub antes: f64,
    pub px: f64,
    /// a maior parte com ordem limite
    pub passiva: bool,
}

impl Operacao {
    /// A conta saiu do zero ou virou de lado.
    fn abriu(&self) -> bool {
        self.pos != 0.0 && (self.antes == 0.0 || (self.antes > 0.0) != (self.pos > 0.0))
    }
}

/// Perpétuo da própria Hyperliquid: fora spot (`@107`, `PURR/USDC`), outros dex (`xyz:…`) e `#…` (sem velas).
fn copiavel(moeda: &str) -> bool {
    !moeda.is_empty() && !moeda.starts_with(['@', '#']) && !moeda.contains(['/', ':'])
}

/// Execuções → operações, em ordem; as da mesma moeda em até 60 s viram uma (preço médio, posição final).
pub fn operacoes(fills: &[Execucao]) -> Vec<Operacao> {
    struct Grupo {
        op: Operacao,
        t0: i64,
        valor: f64,
        passivo: f64,
        tam: f64,
    }
    let mut fs: Vec<&Execucao> = fills.iter().filter(|f| f.copiavel()).collect();
    fs.sort_by_key(|f| (f.t, f.tid));
    let mut grupos: Vec<Grupo> = vec![];
    let mut abertos: BTreeMap<&str, usize> = BTreeMap::new();
    for f in fs {
        let passivo = if f.passiva { f.valor() } else { 0.0 };
        if let Some(g) = abertos.get(f.moeda.as_str()).map(|k| &mut grupos[*k])
            && f.t - g.t0 <= AGRUPAR
        {
            g.valor += f.valor();
            g.passivo += passivo;
            g.tam += f.tam;
            (g.op.t, g.op.pos, g.op.px) = (f.t, f.depois(), g.valor / g.tam);
            continue;
        }
        abertos.insert(&f.moeda, grupos.len());
        let op = Operacao { t: f.t, moeda: f.moeda.clone(), pos: f.depois(), antes: f.antes, px: f.px, passiva: false };
        grupos.push(Grupo { op, t0: f.t, valor: f.valor(), passivo, tam: f.tam });
    }
    let mut ops: Vec<Operacao> =
        grupos.into_iter().map(|g| Operacao { passiva: g.passivo >= 0.5 * g.valor, ..g.op }).collect();
    ops.sort_by_key(|o| o.t);
    ops
}

/// O patrimônio da conta copiada ao longo do tempo.
pub struct Patrimonio(pub Vec<(i64, f64)>);

impl Patrimonio {
    /// Os pontos em qualquer ordem.
    pub fn novo(mut pontos: Vec<(i64, f64)>) -> Self {
        pontos.sort_by(|a, b| a.0.cmp(&b.0).then(crescente(a.1, b.1)));
        Patrimonio(pontos)
    }

    /// O ponto mais perto de `t` (antes ou depois).
    pub fn em(&self, t: i64) -> Option<f64> {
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
    #[serde(default)]
    pub variante: String,
    /// "m": as moedas que copia
    #[serde(default)]
    pub moedas: Option<Vec<String>>,
    /// "s": as moedas de onde saiu, até a carteira abrir de novo
    #[serde(default)]
    pub bloqueadas: Vec<String>,
    #[serde(default)]
    pub saidas: Saidas,
    /// "f": as operações que não abriram por falta de caixa
    #[serde(default)]
    pub sem_caixa: i64,
    /// "pNN": quando largou a carteira
    #[serde(default)]
    pub parada: Option<Parada>,
}

/// Quantas vezes as saídas de segurança fecharam uma posição.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Saidas {
    pub tempo: i64,
    pub stop: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Parada {
    pub em: i64,
    pub queda: f64,
    pub patrimonio: f64,
}

/// O resumo da cópia no fim de uma rodada, como o app lê.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ResumoCopia {
    pub patrimonio: f64,
    pub retorno: f64,
    pub pior_queda: f64,
    pub ops: i64,
    pub acerto: Option<f64>,
    /// o ganho e a perda médios das operações fechadas
    pub gm: Option<f64>,
    pub pm: Option<f64>,
    pub taxas: f64,
    pub funding: f64,
    pub deslize: f64,
    pub liquidacoes: Vec<Liquidacao>,
    pub n_liq: usize,
    pub quebrada: bool,
    pub posicoes: Vec<Aberta>,
    pub serie: Vec<(String, f64)>,
    pub ultimas: Vec<Ultima>,
    pub inicio: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variante: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saidas: Option<Saidas>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fora: Option<Vec<String>>,
    /// null: a conta "m" sem lista copia todas
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "presente")]
    pub moedas: Option<Option<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sem_caixa: Option<i64>,
    /// null: a conta "pNN" ainda copia
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "presente")]
    pub parou: Option<Option<Parada>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limite: Option<f64>,
}

/// Um campo que existe, mesmo null.
fn presente<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(d).map(Some)
}

/// Uma posição aberta, como o app lê.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Aberta {
    pub moeda: String,
    pub lado: String,
    pub tam: Option<f64>,
    pub entrada: f64,
    pub margem: f64,
    pub lev: i64,
    pub liq: f64,
}

/// Como executar uma ordem.
#[derive(Clone, Copy)]
struct Ordem {
    /// o preço de mercado e o instante
    px: f64,
    t: i64,
    /// ordem limite: sem deslize e com a taxa menor
    livro: bool,
}

/// "p25" → 0,25: a queda do topo que faz largar a carteira.
fn limite_parada(variante: &str) -> Option<f64> {
    variante.strip_prefix('p')?.parse::<u32>().ok().map(|n| f64::from(n) / 100.0)
}

impl Conta {
    pub fn nova(alav: i64, atraso: i64, capital: f64, inicio: i64) -> Self {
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
            variante: String::new(),
            moedas: None,
            bloqueadas: vec![],
            saidas: Saidas::default(),
            sem_caixa: 0,
            parada: None,
        }
    }

    pub fn com_variante(self, variante: &str, moedas: Option<Vec<String>>) -> Self {
        Conta { variante: variante.into(), moedas, ..self }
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
        let limite = limite_parada(&self.variante);
        while self.t < t {
            let virada = fim_do_dia(self.t);
            let mut b = t.min(virada);
            let conferir = limite.filter(|_| self.parada.is_none());
            if conferir.is_some() {
                b = b.min((self.t.div_euclid(HORA) + 1) * HORA); // de hora em hora
            }
            for m in self.pos.keys().cloned().collect::<Vec<_>>() {
                self.andar_posicao(merc, &m, b);
            }
            self.t = b;
            if let Some(l) = conferir {
                self.conferir_parada(merc, b, l);
            }
            if b == virada {
                let v = self.anotar(merc, b - 1);
                self.serie.insert(dia_de(b - 1), arred(v, 2));
            }
        }
    }

    /// "pNN": o patrimônio ficou `limite` abaixo do melhor momento, então fecha tudo e larga a carteira.
    fn conferir_parada(&mut self, merc: &Mercado, t: i64, limite: f64) {
        let v = self.patrimonio(merc, t);
        self.pico = maior(self.pico, v);
        if self.pico <= 0.0 || v >= self.pico * (1.0 - limite) {
            return;
        }
        for m in self.pos.keys().cloned().collect::<Vec<_>>() {
            let px = ou(merc.preco(&m, t), self.pos[&m].entrada);
            self.fechar(&m, Ordem { px, t, livro: false }, "parou");
        }
        let depois = self.patrimonio(merc, t);
        self.pior_queda = maior(self.pior_queda, 1.0 - menor(v, depois) / self.pico);
        self.parada = Some(Parada { em: t, queda: arred(1.0 - depois / self.pico, 4), patrimonio: arred(depois, 2) });
        if self.ultimas.last().is_none_or(|u| u.tipo != "parou") {
            let vazio = String::new;
            let u = Ultima { em: t, moeda: vazio(), tipo: "parou".into(), lado: vazio(), tam: 0.0, px: 0.0, res: 0.0 };
            self.guardar_ultima(u);
        }
    }

    /// Fecha a posição inteira por conta própria, a mercado; `tipo`: o motivo que fica na operação.
    fn fechar(&mut self, m: &str, o: Ordem, tipo: &str) {
        let tudo = -self.pos[m].szi;
        self.reduzir(m, tudo, o, true);
        if let Some(u) = self.ultimas.last_mut() {
            u.tipo = tipo.into();
        }
    }

    fn bloquear(&mut self, m: &str) {
        if !self.bloqueadas.iter().any(|x| x == m) {
            self.bloqueadas.push(m.into());
        }
    }

    /// Saídas de segurança: o preço em que a posição perde `STOP_CONTA` do patrimônio da entrada.
    fn preco_stop(&self, p: &Posicao) -> Option<f64> {
        if self.variante != "s" || p.eq0 == 0.0 {
            return None;
        }
        let d = STOP_CONTA * p.eq0 / p.szi.abs();
        Some(if p.szi > 0.0 { p.entrada - d } else { p.entrada + d })
    }

    fn andar_posicao(&mut self, merc: &Mercado, m: &str, t: i64) {
        let mut a = self.pos[m].checado;
        for &(tf, taxa) in merc.taxas(m, a, t) {
            if self.sair_se_bateu(merc, m, a, tf) {
                return;
            }
            let p = &mut self.pos[m];
            let px = ou(merc.preco(m, tf), p.entrada);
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
        if !self.sair_se_bateu(merc, m, a, t) {
            self.pos[m].checado = t;
        }
    }

    /// Liquida a posição (ou a fecha, nas saídas de segurança) se entre `a` e `b` o preço ou o tempo passou do limite.
    fn sair_se_bateu(&mut self, merc: &Mercado, m: &str, a: i64, b: i64) -> bool {
        if b <= a {
            return false;
        }
        let p = &self.pos[m];
        let prazo = Some(p.desde + TEMPO_MAX).filter(|x| self.variante == "s" && a < *x && *x <= b);
        let (comprada, stop) = (p.szi > 0.0, self.preco_stop(p));
        if let (Some(velas), Some(liq)) = (merc.velas.get(m), p.preco_liq()) {
            // andando contra, o stop vem antes da liquidação se estiver mais perto da entrada
            let stop = stop.filter(|s| if comprada { *s >= liq } else { *s <= liq });
            let limite = stop.unwrap_or(liq);
            let bateu = velas.entre(a, prazo.unwrap_or(b)).find(|v| {
                // na vela da entrada só o fechamento conta: a máxima ou a mínima podem ter vindo antes
                let da_entrada = v.ini <= p.desde && p.desde < v.fim;
                let (max, min) = if da_entrada { (v.fecha, v.fecha) } else { (v.max, v.min) };
                if comprada { min <= limite } else { max >= limite }
            });
            if let Some(t) = bateu.map(|v| v.ini.max(a)) {
                if stop.is_some() {
                    self.fechar(m, Ordem { px: limite, t, livro: false }, "stop");
                    self.saidas.stop += 1;
                    self.bloquear(m);
                } else {
                    self.liquidar(m, t, liq);
                }
                return true;
            }
        }
        let Some(t) = prazo else { return false };
        let px = ou(merc.preco(m, t), p.entrada);
        self.fechar(m, Ordem { px, t, livro: false }, "tempo");
        self.saidas.tempo += 1;
        self.bloquear(m);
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
        if self.variante == "s" {
            self.bloquear(m);
        }
    }

    /// Copia uma operação: põe a posição naquela moeda na mesma fração do patrimônio que a conta copiada tem (ou como a
    /// variante manda).
    pub fn copiar(&mut self, merc: &Mercado, op: &Operacao, patrimonio_dela: Option<f64>) {
        if self.quebrada || self.parada.is_some() {
            return;
        }
        let t = op.t + self.atraso;
        self.avancar(merc, t);
        let m = op.moeda.as_str();
        let fora_da_lista = self.variante == "m" && self.moedas.as_ref().is_some_and(|l| !l.iter().any(|x| x == m));
        if self.parada.is_some() || fora_da_lista {
            return;
        }
        if let Some(k) = self.bloqueadas.iter().position(|x| x == m) {
            if !op.abriu() {
                return;
            }
            self.bloqueadas.remove(k);
        }
        let Some(px) = merc.preco(m, t).filter(|x| *x > 0.0) else {
            self.sem_preco += 1;
            return;
        };
        if self.variante == "f" {
            return self.copiar_fixo(merc, op, px, t);
        }
        let Some(eq) = patrimonio_dela.filter(|x| *x > 0.0) else {
            self.sem_preco += 1;
            return;
        };
        let fator = self.variante.strip_prefix('a').and_then(|x| x.parse().ok()).unwrap_or(1.0);
        let fracao = limitar(fator * op.pos * op.px / eq, -FRACAO_MAX, FRACAO_MAX);
        let meu = self.patrimonio(merc, t);
        if meu <= 0.0 {
            self.quebrada = true;
            return;
        }
        let ordem = Ordem { px, t, livro: self.variante == "l" && op.passiva };
        let alvo = fracao * meu / px;
        let mut atual = self.tamanho(m);
        if atual != 0.0 && (alvo == 0.0 || (alvo > 0.0) != (atual > 0.0)) {
            self.negociar(merc, m, -atual, ordem, meu);
            atual = 0.0;
        }
        let delta = alvo - atual;
        if delta.abs() * px < ORDEM_MINIMA {
            return;
        }
        self.negociar(merc, m, delta, ordem, meu);
        self.anotar(merc, t);
    }

    /// Entrada fixa: US$ 50 de margem por operação nova; reduz e fecha na proporção da conta copiada.
    fn copiar_fixo(&mut self, merc: &Mercado, op: &Operacao, px: f64, t: i64) {
        let (m, ordem) = (op.moeda.as_str(), Ordem { px, t, livro: false });
        let mut atual = self.tamanho(m);
        let patrimonio = self.patrimonio(merc, t);
        if op.pos == 0.0 || op.abriu() {
            if atual != 0.0 {
                self.negociar(merc, m, -atual, ordem, patrimonio);
                atual = 0.0;
            }
            if op.pos == 0.0 {
                self.anotar(merc, t);
                return;
            }
        } else if op.pos.abs() < op.antes.abs() {
            if atual != 0.0 {
                let q = atual * (1.0 - op.pos.abs() / op.antes.abs());
                if q.abs() * px < ORDEM_MINIMA {
                    return;
                }
                self.negociar(merc, m, -q, ordem, patrimonio);
            }
            self.anotar(merc, t);
            return;
        }
        let compra = op.pos > 0.0;
        let lev = self.lev(merc, m) as f64;
        let exe = if compra { px * (1.0 + deslize(m)) } else { px * (1.0 - deslize(m)) };
        if self.caixa < MARGEM_FIXA * (1.0 + lev * TAXA) {
            self.sem_caixa += 1;
            return;
        }
        if atual != 0.0 && (atual > 0.0) != compra {
            return;
        }
        let q = MARGEM_FIXA * lev / exe;
        let patrimonio = self.patrimonio(merc, t);
        self.negociar(merc, m, if compra { q } else { -q }, ordem, patrimonio);
        self.anotar(merc, t);
    }

    /// O tamanho da posição, com sinal.
    fn tamanho(&self, m: &str) -> f64 {
        self.pos.get(m).map_or(0.0, |p| p.szi)
    }

    /// A alavancagem que a conta usa numa moeda.
    fn lev(&self, merc: &Mercado, m: &str) -> i64 {
        self.alav.min(merc.lev_max(m)).max(1)
    }

    fn negociar(&mut self, merc: &Mercado, m: &str, delta: f64, o: Ordem, patrimonio: f64) {
        let atual = self.tamanho(m);
        if atual != 0.0 && (delta > 0.0) != (atual > 0.0) {
            self.reduzir(m, delta, o, false);
            return;
        }
        let Ordem { px, t, .. } = o;
        let (s, tx) = o.custos(m);
        let exe = if delta > 0.0 { px * (1.0 + s) } else { px * (1.0 - s) };
        let lev = self.lev(merc, m);
        let mut q = delta.abs();
        if q * exe / lev as f64 + q * exe * tx > self.caixa {
            // o limite da alavancagem: o que dá com o caixa livre
            q = maior(0.0, self.caixa / (exe / lev as f64 + exe * tx)) * 0.999;
            if q * exe < ORDEM_MINIMA {
                return;
            }
        }
        let (margem, taxa) = (q * exe / lev as f64, q * exe * tx);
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
            let mmr = 1.0 / (2 * merc.lev_max(m)) as f64;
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

    /// Diminui a posição; `tudo`: some com ela mesmo que sobre um resto.
    fn reduzir(&mut self, m: &str, delta: f64, o: Ordem, tudo: bool) {
        let Ordem { px, t, .. } = o;
        let (s, tx) = o.custos(m);
        let exe = if delta > 0.0 { px * (1.0 + s) } else { px * (1.0 - s) };
        let p = &mut self.pos[m];
        let atual = p.szi;
        let q = menor(delta.abs(), atual.abs());
        let sinal = if atual > 0.0 { 1.0 } else { -1.0 };
        let libera = p.margem * q / atual.abs();
        let res = maior(-libera, q * (exe - p.entrada) * sinal);
        let taxa = q * exe * tx;
        self.caixa += libera + res - taxa;
        self.taxas += taxa;
        self.deslizes += q * px * s;
        p.margem -= libera;
        p.szi = atual - sinal * q;
        let fechou = tudo || p.szi.abs() * exe < 0.01;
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

    /// `merc`: os preços de `t`; sem eles, só o caixa conta.
    pub fn resumo(&self, merc: Option<&Mercado>, t: i64) -> ResumoCopia {
        let v = merc.map_or(self.caixa, |x| self.patrimonio(x, t));
        let hoje = dia_de(t);
        let mut serie: Vec<(String, f64)> =
            self.serie.iter().filter(|(d, _)| **d != hoje).map(|(d, x)| (d.clone(), *x)).collect();
        serie.sort_by(|a, b| a.0.cmp(&b.0));
        serie.push((hoje, arred(v, 2)));
        let pico = maior(self.pico, v);
        let queda = maior(self.pior_queda, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
        let n = self.liquidacoes.len();
        // nas variantes, menos detalhe, para o resumo caber no app
        let e_variante = !self.variante.is_empty();
        let (n_liq, n_ultimas) = if e_variante { (5, 6) } else { (20, 12) };
        let erros = self.fechamentos - self.acertos;
        let medio = |total: f64, n: i64| (n > 0 && total != 0.0).then(|| arred(total / n as f64, 2));
        let aberta = |(m, p): (&String, &Posicao)| Aberta {
            moeda: m.clone(),
            lado: p.lado().into(),
            tam: merc.map(|x| arred(p.szi.abs() * ou(x.preco(m, t), p.entrada), 2)),
            entrada: arred(p.entrada, 6),
            margem: arred(p.margem, 2),
            lev: p.lev,
            liq: arred(p.preco_liq().unwrap_or(0.0), 6),
        };
        let so = |v: &str| self.variante == v;
        let limite = limite_parada(&self.variante);
        ResumoCopia {
            patrimonio: arred(v, 2),
            retorno: arred(v / self.capital - 1.0, 4),
            pior_queda: arred(queda, 4),
            ops: self.ops,
            acerto: (self.fechamentos > 0).then(|| arred(self.acertos as f64 / self.fechamentos as f64, 3)),
            gm: medio(self.ganhos, self.acertos),
            pm: medio(self.perdas, erros),
            taxas: arred(self.taxas, 2),
            funding: arred(self.funding, 2),
            deslize: arred(self.deslizes, 2),
            liquidacoes: self.liquidacoes[n.saturating_sub(n_liq)..].to_vec(),
            n_liq: n,
            quebrada: self.quebrada,
            posicoes: self.pos.iter().map(aberta).collect(),
            serie,
            ultimas: self.ultimas.iter().rev().take(n_ultimas).cloned().collect(),
            inicio: self.inicio,
            variante: e_variante.then(|| self.variante.clone()),
            saidas: so("s").then_some(self.saidas),
            fora: so("s").then(|| self.bloqueadas.clone()),
            moedas: so("m").then(|| self.moedas.clone()),
            sem_caixa: so("f").then_some(self.sem_caixa),
            parou: limite.map(|_| self.parada.clone()),
            limite,
        }
    }
}

impl Ordem {
    /// (a diferença de preço, a taxa)
    fn custos(self, moeda: &str) -> (f64, f64) {
        if self.livro { (0.0, TAXA_LIVRO) } else { (deslize(moeda), TAXA) }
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

/// O nome de quem manda na conta, em minúsculas.
pub fn dono(x: &Value) -> Option<String> {
    texto(x).map(str::to_lowercase)
}

#[cfg(test)]
mod testes {
    use super::*;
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
        Operacao { t, moeda: "BTC".into(), pos, px, ..Default::default() }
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
        let r = c.resumo(Some(&m), 4 * HORA);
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
        let fs = Execucao::ler_todas(&[f(0, "BTC"), f(30_000, "BTC"), f(90_000, "BTC"), f(0, "@107")]).unwrap();
        assert_eq!(operacoes(&fs).len(), 2);
        assert!(Execucao::ler(&json!({"coin": "BTC", "when": 1})).is_err());
        assert!(Velas::da_api(&[json!({"abre": 1})]).is_err());
    }
}
