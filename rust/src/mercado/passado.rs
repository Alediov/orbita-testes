//! O teste no passado FORA DA AMOSTRA (tools/mercado/passado.py, onde a pergunta e as limitações estão explicadas): a
//! regra escolhe só com o que se sabia em T0, 30 dias atrás, e a cópia anda nos 30 dias seguintes. Aos poucos, em várias
//! rodadas, e refeito a cada semana.

use super::dados::{Portfolio, Precos, dias_antes, entre};
use super::estado::{Estado, PorJeito, cortar};
use super::filtros::{Janela, Linha, nota_escolha};
use super::jeitos::{PADRAO, nova_conta, todos};
use super::medidas::Medidas;
use super::risco::{Risco, moedas_boas, so_os_nomes};
use super::rodada::{Ctx, Regua};
use super::vivo::teste_historico;
use super::{ALVO, JANELA_HIST};
use crate::conta::CAPITAL;
use crate::fonte::{EXECUCOES_MAX, Resposta};
use crate::num::{arred, crescente, decrescente, maior, menor, repr, soma};
use crate::sim::{Patrimonio, operacoes, simular};
use crate::sorte::Sorte;
use crate::tempo::{DIA, HORA, dia_de, dia_num, iso};
use crate::texto::curto;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const VERSAO: i64 = 1;
const AMOSTRA: usize = 3000;
const VOLUME_MIN: f64 = 10_000.0;
const REFAZER: i64 = 7 * DIA;
/// O histórico "desde o começo" é espaçado: o ponto mais perto vale até esta distância.
const TOLERANCIA: i64 = 5 * DIA;
const MAX_FILLS: usize = 3000;
const MAX_RODADAS: usize = 12;
const MAX_PONTOS: usize = 60;
const SEM_DADOS: &str = "sem dados";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Fase {
    /// o pré-filtro, pelo histórico de cada conta
    Pre,
    /// os filtros finos, pelas execuções
    Fino,
    /// a cópia das escolhidas
    Copia,
    Pronto,
}

impl Fase {
    fn nome(self) -> &'static str {
        match self {
            Fase::Pre => "pre",
            Fase::Fino => "fino",
            Fase::Copia => "copia",
            Fase::Pronto => "pronto",
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Passado {
    v: i64,
    fase: Fase,
    t0: i64,
    fim: i64,
    criado: i64,
    universo: usize,
    amostra: usize,
    fila: Vec<String>,
    /// quantas da fila já foram olhadas
    i: usize,
    nomes: IndexMap<String, String>,
    pre: IndexMap<String, EmT0>,
    pre_recusas: IndexMap<String, usize>,
    fino: IndexMap<String, Fino>,
    fino_recusas: IndexMap<String, usize>,
    escolhidas: Option<Vec<String>>,
    copia: IndexMap<String, PorJeito<Copiada>>,
    resultado: Option<Feito>,
    rodadas: Vec<Anterior>,
    #[serde(default)]
    estrutura: bool,
}

/// Uma carteira como estava em T0.
#[derive(Clone, Serialize, Deserialize)]
struct EmT0 {
    conta: f64,
    /// o lucro do mês, da semana e o total até T0
    mes: f64,
    sem: f64,
    total: f64,
    eq: Vec<(i64, f64)>,
    pnl: Vec<(i64, f64)>,
}

/// A análise fina: a nota do ranking e, das aprovadas, a da escolha (das outras, o motivo).
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Fino {
    nr: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    motivo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nota: Option<f64>,
    /// o que o teste no período da escolha dizia
    #[serde(skip_serializing_if = "Option::is_none")]
    hist3: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    boas: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Copiada {
    serie: Vec<(String, f64)>,
    retorno: f64,
    pior_queda: f64,
    ops: i64,
    n_liq: usize,
    /// 1 se largou a carteira
    #[serde(skip_serializing_if = "Option::is_none")]
    parou: Option<u8>,
}

/// O resultado pronto.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Feito {
    de: i64,
    ate: i64,
    feito_em: i64,
    n: usize,
    universo: usize,
    amostra: usize,
    aproximado: bool,
    resolucao: Value,
    funil: Value,
    previsto: Option<f64>,
    contas: PorJeito<Media>,
    carteiras: Vec<Value>,
}

/// As escolhidas em partes iguais, num jeito de copiar.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Media {
    serie: Vec<(String, f64)>,
    retorno: f64,
    pior_queda: f64,
    ops: i64,
    n_liq: usize,
    inicio: i64,
    /// o retorno da pior e quantas deram lucro
    piores: f64,
    positivas: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pararam: Option<usize>,
}

#[derive(Serialize, Deserialize)]
struct Anterior {
    de: i64,
    ate: i64,
    n: usize,
    retorno: Option<f64>,
    previsto: Option<f64>,
}

// ---------------------------------------------------------------------------------------------- como era em T0
/// O ponto mais perto de `t`, até a tolerância.
fn perto(pts: &[(i64, f64)], t: i64) -> Option<f64> {
    let longe = |p: &&(i64, f64)| (p.0 - t).abs();
    pts.iter().filter(|p| longe(p) <= TOLERANCIA).min_by_key(longe).map(|p| p.1)
}

/// O lucro acumulado em `t`: 0 antes de a conta existir; longe de qualquer ponto, o último antes.
fn lucro_em(pnl: &[(i64, f64)], t: i64) -> f64 {
    if pnl.first().is_none_or(|p| t < p.0) {
        return 0.0;
    }
    perto(pnl, t).or_else(|| pnl.iter().rfind(|p| p.0 <= t).map(|p| p.1)).unwrap_or(0.0)
}

/// A linha do ranking como seria em T0; o volume do mês entra depois, pelas execuções.
fn linha_em(e: &str, nome: Option<&String>, conta: f64, lucros: [f64; 3], volume: f64) -> Linha {
    let j = |pnl, vlm| Janela { pnl, roi: 0.0, vlm };
    let [mes, sem, total] = lucros;
    Linha {
        endereco: e.into(),
        conta,
        nome: nome.cloned(),
        dia: Janela::default(),
        semana: j(sem, 0.0),
        mes: j(mes, volume),
        total: j(total, 0.0),
    }
}

/// Os últimos pontos do mês antes de T0.
fn guardar(pts: &[(i64, f64)], t0: i64) -> Vec<(i64, f64)> {
    let mut l: Vec<(i64, f64)> =
        entre(pts, dias_antes(t0, JANELA_HIST + 1), t0).map(|(t, v)| (t, arred(v, 2))).collect();
    cortar(&mut l, MAX_PONTOS);
    l
}

// ---------------------------------------------------------------------------------------------- as fases
/// Um teste novo: o universo é o ranking de hoje com volume total de US$ 10 mil ou mais, e a amostra é sorteada pelo dia.
fn novo(ctx: &mut Ctx, antes: &mut Option<Passado>) -> Resposta<Passado> {
    let (agora, linhas) = (ctx.agora, ctx.fonte.ranking()?);
    let (mut fila, mut nomes) = (vec![], IndexMap::new());
    for l in linhas.iter().map(Linha::ler) {
        if !l.endereco_ok() || l.nome_de_cofre() || l.total.vlm < VOLUME_MIN {
            continue;
        }
        if let Some(n) = l.nome.filter(|n| !n.is_empty()) {
            nomes.insert(l.endereco.clone(), n);
        }
        fila.push(l.endereco);
    }
    let fim = agora - 8 * 60_000;
    let t0 = dias_antes(fim, JANELA_HIST);
    let universo = fila.len();
    fila.sort();
    Sorte::de_texto(&dia_de(t0)).embaralhar(&mut fila);
    fila.truncate(AMOSTRA);
    let amostra = fila.len();
    ctx.nota(format!(
        "  passado: novo teste fora da amostra, T0 {}; universo {universo}, amostra {amostra}",
        dia_de(t0)
    ));
    let (resultado, rodadas) = antes.take().map_or((None, vec![]), |p| (p.resultado, p.rodadas));
    Ok(Passado {
        v: VERSAO,
        fase: Fase::Pre,
        t0,
        fim,
        criado: agora,
        universo,
        amostra,
        nomes: fila.iter().filter_map(|e| Some((e.clone(), nomes.get(e)?.clone()))).collect(),
        fila,
        i: 0,
        pre: IndexMap::new(),
        pre_recusas: IndexMap::new(),
        fino: IndexMap::new(),
        fino_recusas: IndexMap::new(),
        escolhidas: None,
        copia: IndexMap::new(),
        resultado,
        rodadas,
        estrutura: false,
    })
}

impl Passado {
    fn aprovadas(&self) -> usize {
        self.fino.values().filter(|f| f.nota.is_some()).count()
    }

    /// Uma carteira no pré-filtro; devolve o motivo da recusa.
    fn olhar(&mut self, ctx: &mut Ctx, e: &str) -> Resposta<Option<&'static str>> {
        let pf = Portfolio::ler(ctx, e)?;
        let (valor, pnl) = (pf.desde_o_comeco("accountValueHistory"), pf.desde_o_comeco("pnlHistory"));
        let t0 = self.t0;
        if !std::mem::replace(&mut self.estrutura, true) {
            // a 1ª resposta de verdade vai ao log (sem endereço): quantos pontos e o espaço perto de T0
            let distancia = valor.iter().map(|p| (p.0 - t0).abs()).min();
            let horas = distancia.map_or("—".into(), |d| repr(arred(d as f64 / HORA as f64, 1)));
            let janelas: Vec<String> = pf.janelas().iter().map(|k| format!("'{k}'")).collect();
            ctx.nota(format!(
                "  passado: portfolio desde o começo: {} pontos de valor, {} de lucro; ponto mais perto de T0 a {horas} h; janelas [{}]",
                valor.len(),
                pnl.len(),
                janelas.join(", ")
            ));
        }
        let Some(conta) = perto(&valor, t0) else { return Ok(Some("sem histórico perto do começo")) };
        let total = lucro_em(&pnl, t0);
        let de = |dias: i64| total - lucro_em(&pnl, dias_antes(t0, dias));
        let (mes, sem) = (de(JANELA_HIST), de(7));
        let l = linha_em(e, self.nomes.get(e), conta, [mes, sem, total], conta * 10.0);
        if let Some(m) = l.recusa() {
            return Ok(Some(m));
        }
        let x = EmT0 {
            conta: arred(conta, 2),
            mes: arred(mes, 2),
            sem: arred(sem, 2),
            total: arred(total, 2),
            eq: guardar(&valor, t0),
            pnl: guardar(&pnl, t0),
        };
        self.pre.insert(e.into(), x);
        Ok(None)
    }

    /// Os filtros finos, o risco e a nota da escolha de uma carteira, com o que se sabia em T0.
    fn analisar(&self, ctx: &mut Ctx, e: &str, precos: &mut Precos, prazo: f64) -> Resposta<Fino> {
        let (x, t0) = (&self.pre[e], self.t0);
        let fills = ctx.execucoes(e, dias_antes(t0, JANELA_HIST), t0, MAX_FILLS)?;
        let md = Medidas::novas(&fills, t0);
        let l = linha_em(e, self.nomes.get(e), x.conta, [x.mes, x.sem, x.total], md.volume30d);
        let nr = arred(l.nota(), 4);
        let recusada = |m: &str| Ok(Fino { nr, motivo: Some(m.into()), ..Default::default() });
        let mut motivo = l.recusa_do_giro().or_else(|| md.recusa(None));
        if motivo.is_none() {
            motivo = md.recusa(ctx.fonte.papel(e)?.as_deref());
        }
        if let Some(m) = motivo {
            return recusada(m);
        }
        let eq = if x.eq.is_empty() { vec![(t0, x.conta)] } else { x.eq.clone() };
        let hist = teste_historico(ctx, &fills, eq, t0, t0, precos, prazo, "1h");
        let rk = Risco::medir(&fills, x.conta, &x.pnl, &precos.merc.velas, t0);
        if rk.recusa.is_some() {
            return recusada("quase nunca perde");
        }
        let hist3 = super::estado::retorno_padrao(hist.as_ref());
        Ok(Fino {
            nr,
            motivo: None,
            nota: Some(nota_escolha(hist3, md.passivo_pct, rk.alertas.len())),
            hist3,
            boas: Some(so_os_nomes(&moedas_boas(&fills, t0))),
        })
    }

    /// Como a escolha ao vivo: na ordem da nota do ranking, o dobro das vagas; dessas, as de maior nota.
    fn escolher(&self) -> Vec<String> {
        let mut ok: Vec<(f64, f64, &String)> = self.fino.iter().filter_map(|(e, f)| Some((f.nr, f.nota?, e))).collect();
        ok.sort_by(|a, b| decrescente(a.0, b.0).then(b.2.cmp(a.2)));
        ok.truncate(2 * ALVO);
        ok.sort_by(|a, b| decrescente(a.1, b.1));
        ok.into_iter().take(ALVO).map(|x| x.2.clone()).collect()
    }

    /// A cópia de uma escolhida, de T0 ao fim.
    fn copiar(&self, ctx: &mut Ctx, e: &str, precos: &mut Precos) -> Resposta<PorJeito<Copiada>> {
        let (t0, fim) = (self.t0, self.fim);
        let ops = operacoes(&ctx.execucoes(e, t0, fim, EXECUCOES_MAX)?);
        let pf = Portfolio::ler(ctx, e)?;
        let mut eq = pf.patrimonio();
        eq.extend(pf.desde_o_comeco("accountValueHistory"));
        eq.retain(|p| (t0 - 2 * DIA..=fim).contains(&p.0));
        if eq.is_empty() {
            let x = &self.pre[e];
            eq = if x.eq.is_empty() { vec![(t0, x.conta)] } else { x.eq.clone() };
        }
        for m in ops.iter().map(|o| o.moeda.as_str()).collect::<BTreeSet<_>>() {
            if !precos.tem(m) {
                precos.buscar_em(ctx, m, t0 - DIA, fim, "15m", true);
            }
        }
        let (pat, boas) = (Patrimonio::novo(eq), self.fino[e].boas.as_deref().unwrap_or(&[]));
        let copiar = |k: String| {
            let mut c = nova_conta(&k, t0, boas);
            simular(&ops, &pat, &precos.merc, &mut c, fim);
            let r = c.resumo(Some(&precos.merc), fim);
            let parou = r.parou.flatten().map(|_| 1);
            let x = Copiada {
                serie: r.serie,
                retorno: r.retorno,
                pior_queda: r.pior_queda,
                ops: r.ops,
                n_liq: r.n_liq,
                parou,
            };
            (k, x)
        };
        Ok(todos().into_iter().map(copiar).collect())
    }

    /// Junta as cópias no resultado e esvazia o andamento.
    fn fechar(&mut self, agora: i64) {
        let escolhidas = self.escolhidas.as_deref().unwrap_or(&[]);
        let copias: Vec<(&String, &PorJeito<Copiada>)> =
            escolhidas.iter().filter_map(|e| Some((e, self.copia.get(e)?))).collect();
        let jeitos: BTreeSet<&String> = copias.iter().flat_map(|c| c.1.keys()).collect();
        let contas: PorJeito<Media> = jeitos
            .into_iter()
            .map(|k| (k.clone(), self.media(&copias.iter().filter_map(|c| c.1.get(k)).collect::<Vec<_>>())))
            .collect();
        let previstos: Vec<f64> = copias.iter().filter_map(|(e, _)| self.fino[*e].hist3).collect();
        let previsto =
            (!previstos.is_empty()).then(|| arred(soma(previstos.iter().copied()) / previstos.len() as f64, 4));
        let mut carteiras: Vec<(Option<f64>, Value)> = copias
            .iter()
            .map(|(e, copia)| {
                let (f, retorno) = (&self.fino[*e], copia.get(PADRAO).map(|c| c.retorno));
                (retorno, json!({"curto": curto(e), "nota": f.nota, "previsto": f.hist3, "retorno": retorno}))
            })
            .collect();
        let ordem = |r: Option<f64>| r.map_or(9.0, |r| -r);
        carteiras.sort_by(|a, b| crescente(ordem(a.0), ordem(b.0)));
        let n = copias.len();
        let em_ordem = |l: &IndexMap<String, usize>| {
            let mut l = l.clone();
            l.sort_by(|_, a, _, b| b.cmp(a));
            l
        };
        let funil = json!({"amostra": self.amostra, "olhadas": self.i, "passaram": self.pre.len(),
                           "recusasPre": em_ordem(&self.pre_recusas), "analisadas": self.fino.len(),
                           "aprovadas": self.aprovadas(), "recusasFino": em_ordem(&self.fino_recusas), "escolhidas": n});
        let retorno = contas.get(PADRAO).map(|c| c.retorno);
        self.rodadas.push(Anterior { de: self.t0, ate: self.fim, n, retorno, previsto });
        cortar(&mut self.rodadas, MAX_RODADAS);
        self.resultado = Some(Feito {
            de: self.t0,
            ate: self.fim,
            feito_em: agora,
            n,
            universo: self.universo,
            amostra: self.amostra,
            aproximado: true,
            resolucao: json!({"escolha": "1h", "copia": "15m"}),
            funil,
            previsto,
            contas,
            carteiras: carteiras.into_iter().map(|x| x.1).collect(),
        });
        self.fase = Fase::Pronto;
        self.fila.clear();
        self.pre.clear();
        self.fino.clear();
        self.copia.clear();
        self.nomes.clear();
    }

    /// US$ 1.000 em partes iguais, cada uma andando como a cópia (US$ 1.000 antes do 1º ponto).
    fn media(&self, copias: &[&Copiada]) -> Media {
        let mut series: Vec<_> = copias.iter().map(|c| c.serie.iter().peekable()).collect();
        let mut ultimos = vec![CAPITAL; copias.len()];
        let (mut serie, mut pico, mut queda) = (vec![], CAPITAL, 0.0);
        for d in dia_num(self.t0)..=dia_num(self.fim) {
            let k = iso(d);
            for (s, u) in series.iter_mut().zip(&mut ultimos) {
                while let Some((dia, v)) = s.next_if(|p| p.0 <= k) {
                    *u = if *dia == k { *v } else { *u };
                }
            }
            let v = arred(soma(ultimos.iter().copied()) / ultimos.len() as f64, 2);
            pico = maior(pico, v);
            queda = maior(queda, 1.0 - v / pico);
            serie.push((k, v));
        }
        let pararam = copias.iter().filter(|c| c.parou.is_some()).count();
        Media {
            retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 4),
            serie,
            pior_queda: arred(queda, 4),
            ops: copias.iter().map(|c| c.ops).sum(),
            n_liq: copias.iter().map(|c| c.n_liq).sum(),
            inicio: self.t0,
            piores: arred(copias.iter().map(|c| c.retorno).reduce(menor).unwrap_or(0.0), 4),
            positivas: copias.iter().filter(|c| c.retorno > 0.0).count(),
            pararam: (pararam > 0).then_some(pararam),
        }
    }

    // ------------------------------------------------------------------ andar
    fn fase_pre(&mut self, ctx: &mut Ctx, prazo: f64) {
        while self.i < self.fila.len() && ctx.da_tempo(prazo) {
            let e = self.fila[self.i].clone();
            let motivo = self.olhar(ctx, &e).unwrap_or_else(|er| {
                ctx.nota(format!("  passado: {}: {er}", curto(&e)));
                Some(SEM_DADOS)
            });
            self.i += 1;
            if let Some(m) = motivo {
                *self.pre_recusas.entry(m.into()).or_default() += 1;
            }
        }
        if self.i >= self.fila.len() {
            self.fase = Fase::Fino;
        }
    }

    fn fase_fina(&mut self, ctx: &mut Ctx, precos: &mut Precos, prazo: f64) {
        let mut fila: Vec<(f64, String)> = self
            .pre
            .iter()
            .filter(|(e, _)| !self.fino.contains_key(*e))
            .map(|(e, x)| (x.mes / maior(1.0, x.conta), e.clone()))
            .collect();
        fila.sort_by(|a, b| decrescente(a.0, b.0));
        for (_, e) in fila {
            if ctx.passou(prazo) {
                break;
            }
            let f = self.analisar(ctx, &e, precos, prazo).unwrap_or_else(|er| {
                ctx.nota(format!("  passado: {}: {er}", curto(&e)));
                Fino { motivo: Some(SEM_DADOS.into()), ..Default::default() }
            });
            if let Some(m) = &f.motivo {
                *self.fino_recusas.entry(m.clone()).or_default() += 1;
            }
            self.fino.insert(e, f);
        }
        if self.pre.keys().all(|e| self.fino.contains_key(e)) {
            let escolhidas = self.escolher();
            ctx.nota(format!("  passado: {} escolhidas pela regra em T0", escolhidas.len()));
            self.escolhidas = Some(escolhidas);
            self.fase = Fase::Copia;
        }
    }

    fn fase_copia(&mut self, ctx: &mut Ctx, mut precos: Precos, prazo: f64) {
        let escolhidas = self.escolhidas.clone().unwrap_or_default();
        for e in &escolhidas {
            if self.copia.contains_key(e) {
                continue;
            }
            if ctx.passou(prazo) {
                break;
            }
            let c = self.copiar(ctx, e, &mut precos).unwrap_or_else(|er| {
                ctx.nota(format!("  passado: cópia de {}: {er}", curto(e)));
                PorJeito::new()
            });
            self.copia.insert(e.clone(), c);
        }
        if escolhidas.iter().all(|e| self.copia.contains_key(e)) {
            self.fechar(ctx.agora);
            let Some(r) = &self.resultado else { return };
            let texto = |x: Option<f64>| x.map_or("None".into(), repr);
            ctx.nota(format!(
                "  passado: pronto: {} carteiras, 3× · 1 min {}% (o teste no período da escolha dizia {})",
                r.n,
                texto(r.contas.get(PADRAO).map(|c| arred(c.retorno * 100.0, 1))),
                texto(r.previsto)
            ));
        }
    }
}

/// Anda o que der até `prazo`.
pub fn avancar(ctx: &mut Ctx, est: &mut Estado, prazo: f64) -> Resposta<()> {
    let agora = ctx.agora;
    let venceu = |p: &Passado| p.v != VERSAO || (p.fase == Fase::Pronto && agora - p.criado >= REFAZER);
    if est.passado.as_ref().is_none_or(venceu) {
        if ctx.passou(prazo - 30.0) {
            return Ok(());
        }
        est.passado = Some(novo(ctx, &mut est.passado)?);
    }
    let Some(p) = est.passado.as_mut().filter(|p| p.fase != Fase::Pronto) else { return Ok(()) };
    let antes = (p.i, p.fino.len(), p.copia.len());
    if p.fase == Fase::Pre {
        p.fase_pre(ctx, prazo);
    }
    if p.fase == Fase::Fino {
        p.fase_fina(ctx, &mut Precos::novos(agora, &est.max_lev), prazo);
    }
    if p.fase == Fase::Copia {
        // velas de 15 min até o fim (as da escolha são de 1 h e param em T0)
        p.fase_copia(ctx, Precos::novos(agora, &est.max_lev), prazo);
    }
    ctx.nota(format!(
        "  passado ({}): {} olhadas, {} analisadas, {} copiadas nesta rodada",
        p.fase.nome(),
        p.i - antes.0,
        p.fino.len() as i64 - antes.1 as i64,
        p.copia.len() as i64 - antes.2 as i64
    ));
    Ok(())
}

/// O bloco `passado` do resumo.json.
pub fn resumo(est: &Estado, regua: Regua) -> Value {
    let Some(p) = &est.passado else { return Value::Null };
    let pronto = p.fase == Fase::Pronto;
    let andamento = json!({"fase": p.fase, "de": p.t0, "amostra": p.amostra, "olhadas": p.i, "passaram": p.pre.len(),
                           "analisadas": p.fino.len(), "aprovadas": p.aprovadas(),
                           "escolhidas": p.escolhidas.as_ref().map_or(0, Vec::len), "copiadas": p.copia.len(),
                           "criado": p.criado});
    let resultado = p.resultado.as_ref().map(|r| {
        let mut x = json!(r);
        for (k, c) in &r.contas {
            x["contas"][k]["metricas"] = regua.metricas(&c.serie, c.inicio, c.pior_queda);
        }
        x
    });
    json!({"aproximado": true, "andamento": (!pronto).then_some(andamento), "resultado": resultado,
           "rodadas": p.rodadas, "proximo": pronto.then_some(p.criado + REFAZER)})
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_lucro_em_t0() {
        let pnl = [(10 * DIA, 5.0), (12 * DIA, 8.0), (40 * DIA, 20.0)];
        assert_eq!(lucro_em(&pnl, 9 * DIA), 0.0); // a conta não existia
        assert_eq!(lucro_em(&pnl, 11 * DIA), 5.0); // o empate fica com o primeiro
        assert_eq!(lucro_em(&pnl, 25 * DIA), 8.0); // longe de tudo: o último antes
        assert_eq!(perto(&pnl, 25 * DIA), None);
    }
}
