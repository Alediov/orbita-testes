//! Venda de opções de bitcoin e ether, no papel (docs/regras/opcoes.md, onde a ideia, as suposições e o porquê dos
//! números estão explicados): vende o direito de comprar ou de vender a moeda a um preço combinado e fica com o prêmio.

pub mod chance;
mod conta;
mod estresse;
mod evolucao;
mod formula;
pub mod mercado;
mod sorriso;
mod textos;

use crate::aave::{self, Aave};
use crate::conta::{Cdi, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::evolucao_series;
use crate::fonte::{Erro, Fonte, Relogio, Resposta, estrutura, inteiro, numero};
use crate::janelas::{self, Contra, janelas};
use crate::num::arred;
use crate::partidas::{self, DasVersoes, Partidas};
use crate::tempo::{DIA, HORA, dia_de};
use conta::{CARO, Conta, DIAS_CURTA, DIAS_REALIZADA, NoEstado, Tipo, Versao};
use formula::Horas;
use indexmap::IndexMap;
use mercado::{Mercado, Passado, PorMoeda, Vivo, ddmm, ler_dvol, ler_entregas, sexta_08};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sorriso::{Curvas, Medida};
use textos::VERSOES;

/// Mudou o teste no passado (versões, regras): subir para refazer na próxima rodada.
const HIST_V: i64 = 3;
const HIST_DIAS: i64 = 180;
const HIST_REFAZER: i64 = 7 * DIA;
/// Segundos que precisam sobrar na rodada para o que baixa os 180 dias.
const HIST_TEMPO: f64 = 240.0;
/// O DVOL vem em pedaços: de hora em hora, 720 pontos por pedido.
const DVOL_PEDACO: i64 = 30 * DIA;
const CDI_PADRAO: f64 = 0.149;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Moeda {
    Btc,
    Eth,
}

impl Moeda {
    pub const TODAS: [Moeda; 2] = [Moeda::Btc, Moeda::Eth];

    pub fn nome(self) -> &'static str {
        if self == Moeda::Btc { "BTC" } else { "ETH" }
    }

    /// O nome do índice da Deribit.
    fn indice(self) -> &'static str {
        if self == Moeda::Btc { "btc_usd" } else { "eth_usd" }
    }

    fn passo_do_strike(self) -> f64 {
        if self == Moeda::Btc { 1000.0 } else { 50.0 }
    }
}

/// O direito de vender (put) ou de comprar (call).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lado {
    Put,
    Call,
}

/// Arredonda sem deixar "-0.0" no JSON.
fn r(v: f64, casas: usize) -> f64 {
    arred(v, casas) + 0.0
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que a rodada confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    formato_visto: bool,
    aave: Option<Aave>,
    sorriso: PorMoeda<Vec<Medida>>,
    vivo: IndexMap<String, NoEstado>,
    hist: Option<Historico>,
    banco_ev: Option<evolucao::Banco>,
    evolucao: Option<evolucao_series::Estado>,
    eventos: Vec<Evento>,
}

/// O teste no passado, refeito uma vez por semana.
#[derive(Serialize, Deserialize)]
struct Historico {
    v: i64,
    #[serde(default)]
    hv: i64,
    em: i64,
    de: i64,
    ate: i64,
    versoes: IndexMap<String, Option<Resumo>>,
    #[serde(default)]
    partidas: DasVersoes,
    /// de onde veio a volatilidade: "dvol" ou "realizada"
    iv: String,
    /// de onde veio o sorriso: "cadeia" ou "padrao"
    #[serde(default)]
    sorriso: Option<String>,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a Evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `opcoes.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

struct Leitor<'a> {
    fonte: &'a mut dyn Fonte,
    log: Vec<String>,
    erros: Vec<String>,
}

impl Leitor<'_> {
    fn errou(&mut self, o_que: &str, e: &Erro) {
        self.erros.push(format!("{o_que}: {e}"));
    }

    /// A cadeia de cada moeda, com o índice e os preços de entrega. A moeda sem cadeia fica de fora.
    fn cadeias(&mut self, ja_viu: bool) -> Vivo {
        let mut mk = Vivo::default();
        for m in Moeda::TODAS {
            let nome = m.nome();
            let r = self.fonte.deribit("get_book_summary_by_currency", json!({"currency": nome, "kind": "option"}));
            let cadeia = match r {
                Ok(Value::Array(l)) if !l.is_empty() => l,
                outra => {
                    let e = outra.err().unwrap_or_else(|| Erro(format!("cadeia de {nome} vazia")));
                    self.errou(&format!("cadeia de {nome}"), &e);
                    self.log.push(format!("  opções: cadeia de {nome}: {e}"));
                    continue;
                }
            };
            if !ja_viu {
                self.log.push(format!("  opções: formato da cadeia de {nome}: {}", estrutura(&cadeia[0], 2)));
            }
            let indice = match self.fonte.deribit("get_index_price", json!({"index_name": m.indice()})) {
                Ok(r) => {
                    let preco = |k: &str| numero(&r[k]).filter(|v| *v != 0.0);
                    preco("index_price").or_else(|| preco("estimated_delivery_price"))
                }
                Err(e) => {
                    self.errou(&format!("índice de {nome}"), &e);
                    None
                }
            };
            let pedido = json!({"count": 14, "index_name": m.indice()});
            let entregas = match self.fonte.deribit("get_delivery_prices", pedido) {
                Ok(r) => {
                    if !ja_viu {
                        self.log.push(format!("  opções: formato das entregas de {nome}: {}", estrutura(&r, 3)));
                    }
                    ler_entregas(&r)
                }
                Err(e) => {
                    self.errou(&format!("preços de entrega de {nome}"), &e);
                    Default::default()
                }
            };
            mk.por_cadeia(m, &cadeia, indice, entregas);
        }
        mk
    }

    /// O DVOL de hora em hora entre dois instantes; numa falha, o que já tinha vindo.
    fn dvol(&mut self, m: Moeda, ini: i64, fim: i64) -> Horas {
        let nome = m.nome();
        let (mut pontos, mut de) = (vec![], ini);
        while de < fim {
            let ate = fim.min(de + DVOL_PEDACO);
            let pedido = json!({"currency": nome, "end_timestamp": ate, "resolution": 3600, "start_timestamp": de});
            match self.fonte.deribit("get_volatility_index_data", pedido) {
                Ok(r) => pontos.extend(ler_dvol(&r)),
                Err(e) => {
                    self.errou(&format!("DVOL de {nome}"), &e);
                    self.log.push(format!(
                        "  opções: DVOL de {nome}: {e}; o teste no passado usa a volatilidade realizada"
                    ));
                    break;
                }
            }
            de = ate;
        }
        Horas::novas(&pontos)
    }

    /// Os fechamentos de hora em hora do perpétuo da Hyperliquid, muito perto do índice.
    fn velas(&mut self, m: Moeda, ini: i64, fim: i64) -> Horas {
        match self.fonte.velas(m.nome(), "1h", ini, fim) {
            Ok(l) => {
                let fecha = |c: &Value| Some((inteiro(&c["t"])? + HORA, numero(&c["c"]).filter(|v| *v != 0.0)?));
                Horas::novas(&l.iter().filter_map(fecha).collect::<Vec<_>>())
            }
            Err(e) => {
                self.errou(&format!("velas de {}", m.nome()), &e);
                Horas::default()
            }
        }
    }

    fn nas_duas(&mut self, um: impl Fn(&mut Self, Moeda) -> Horas) -> PorMoeda<Horas> {
        Moeda::TODAS.into_iter().map(|m| (m, um(self, m))).collect()
    }
}

/// Uma versão de hora em hora entre `ini` e `fim`. None sem nenhum preço.
fn andar(v: &Versao, mk: &Passado, ini: i64, fim: i64) -> Option<Conta> {
    let mut c = Conta::nova(*v, ini);
    let mut ultima = None;
    for h in ini.div_euclid(HORA) + 1..=fim.div_euclid(HORA) {
        let t = h * HORA;
        if mk.preco(v.moeda, t).is_some() {
            c.passo(mk, t);
            ultima = Some(t);
        }
    }
    c.resumir(mk, ultima?);
    Some(c)
}

/// Cada versão começada do zero em cada dia do teste no passado.
fn varias_partidas<'v>(mk: &Passado, (ini, fim): (i64, i64), versoes: impl Iterator<Item = &'v Versao>) -> DasVersoes {
    let conta = |v: &Versao, a, b| Some(andar(v, mk, a, b)?.e.curva.as_ref()?.resumo().retorno);
    versoes.map(|v| (v.id.to_string(), Partidas::jogar(ini, fim, |a, b| conta(v, a, b)))).collect()
}

/// O teste no passado, de hora em hora entre `ini` e `fim`.
fn no_passado<'v>(
    mk: &Passado,
    (ini, fim): (i64, i64),
    versoes: impl Iterator<Item = &'v Versao>,
    sem_juro: bool,
) -> IndexMap<String, Option<Resumo>> {
    const NOTA: &str = "Aproximado: preços pela fórmula de Black-Scholes com o índice de volatilidade da Deribit (DVOL) ajustado pelo sorriso e vendidos pela oferta de compra estimada, não os da cadeia da época; vende às sextas 08h UTC.";
    let uma = |v: &Versao| {
        let c = andar(v, mk, ini, fim)?;
        let curva = c.e.curva.as_ref()?;
        let falta = if v.na_aave && sem_juro { " Sem o juro da Aave nesta rodada: a garantia rendeu 0." } else { "" };
        let r = curva.resumo().no_periodo(curva.inicio, fim, true);
        Some(Resumo { nota: Some(format!("{NOTA}{falta}")), ..r })
    };
    versoes.map(|v| (v.id.to_string(), uma(v))).collect()
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, exemplo, cdi } = entrada;
    let mut l = Leitor { fonte, log: vec![], erros: vec![] };

    // ------------------------------------------------------------------ o mercado de agora
    let mut mk = l.cadeias(est.formato_visto);
    let com_cadeia = mk.moedas();
    if com_cadeia.is_empty() {
        let motivos = l.erros[..l.erros.len().min(2)].join("; ");
        return Err(Erro(format!("nenhuma cadeia de opções respondeu: {motivos}")));
    }
    est.formato_visto = true;
    est.aave = aave::ler(l.fonte, est.aave.take(), agora, &mut l.erros, &mut l.log);
    mk.aave = est.aave.clone().filter(|a| !a.serie.is_empty());
    for m in &com_cadeia {
        if let Some(v) = l.dvol(*m, agora - 6 * HORA, agora).ultimo() {
            mk.por_dvol(*m, v);
        }
    }
    for m in &com_cadeia {
        mk.horas.insert(*m, l.velas(*m, agora - (DIAS_REALIZADA + 1) * DIA, agora));
    }
    for m in &com_cadeia {
        if let Some(x) = sorriso::medir(&mk, *m, agora) {
            let medidas = est.sorriso.entry(*m).or_default();
            medidas.push(x);
            let sobra = medidas.len().saturating_sub(sorriso::RODADAS);
            medidas.drain(..sobra);
        }
    }
    let sorrisos: PorMoeda<sorriso::Resumo> =
        est.sorriso.iter().filter_map(|(m, x)| Some((*m, sorriso::resumir(x)?))).collect();
    let curvas: PorMoeda<Curvas> = sorrisos.iter().map(|(m, x)| (*m, Curvas::novas(x))).collect();

    // ------------------------------------------------------------------ ao vivo
    let sem_juro = mk.aave.is_none();
    let sem_dados = |v: &Versao| v.tipo == Tipo::SegurarDolar && sem_juro;
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    for v in VERSOES.iter().filter(|v| !sem_dados(v) && mk.tem(v.moeda)) {
        let guardada = est.vivo.shift_remove(v.id);
        let c = guardada.map_or_else(|| Conta::nova(*v, 0), |e| Conta::do_estado(*v, e));
        let mut c = c.contando();
        if c.e.criado == 0 {
            c.e.criado = agora;
            let para = if v.tipo.regua() { "começar" } else { "vender a primeira opção" };
            let texto = format!("Começou a esperar a 1ª sexta ({}) para {para}.", ddmm(sexta_08(agora) + 7 * DIA));
            ev.add(agora, "aviso", texto, Some(v.id));
        }
        c.passo(&mk, agora);
        c.resumir(&mk, agora);
        let (e, novos) = c.fechar();
        est.vivo.insert(v.id.into(), e);
        ev.0.extend(novos.0);
    }

    // ------------------------------------------------------------------ o teste no passado
    let velho = |h: &Historico| agora - h.em >= HIST_REFAZER || h.hv != HIST_V;
    let mut refazer = est.hist.as_ref().is_none_or(velho);
    if refazer && relogio.restante() < HIST_TEMPO {
        let falta = relogio.restante();
        l.log.push(format!("  opções: pouco tempo na rodada ({falta:.0} s); o teste no passado fica para a próxima"));
        refazer = false;
    }
    let mut baixados = None;
    if refazer {
        let fim = agora.div_euclid(HORA) * HORA;
        let ini = fim - HIST_DIAS * DIA;
        let antes = l.erros.len();
        let precos = l.nas_duas(|l, m| l.velas(m, ini - (DIAS_REALIZADA + 2) * DIA, agora));
        let dvol = l.nas_duas(|l, m| l.dvol(m, ini, agora));
        let com_dvol = dvol.values().all(|x| !x.vazia());
        let falhou = l.erros.len() > antes;
        if falhou && est.hist.as_ref().is_some_and(|h| h.hv == HIST_V) {
            l.log.push(
                "  opções: faltaram dados para o teste no passado; fica o de antes, e a próxima rodada tenta de novo"
                    .into(),
            );
        } else if let Some(primeira) = precos.values().filter_map(Horas::inicio).max() {
            let de = ini.max(if com_dvol { primeira } else { primeira + 25 * DIA });
            let passado = Passado::novo(precos.clone(), dvol.clone(), curvas.clone(), mk.aave.as_ref());
            let versoes = || VERSOES.iter().filter(|v| !sem_dados(v));
            let h = Historico {
                v: 1,
                hv: HIST_V,
                em: if falhou { 0 } else { agora },
                de,
                ate: fim,
                versoes: no_passado(&passado, (de, fim), versoes(), sem_juro),
                partidas: varias_partidas(&passado, (de, fim), versoes()),
                iv: if com_dvol { "dvol" } else { "realizada" }.into(),
                sorriso: Some(if sorrisos.is_empty() { "padrao" } else { "cadeia" }.into()),
            };
            l.log.push(format!(
                "  opções: teste no passado refeito ({} a {}, volatilidade: {}, sorriso: {})",
                dia_de(de),
                dia_de(fim),
                h.iv,
                h.sorriso.as_deref().unwrap_or("padrao")
            ));
            est.hist = Some(h);
        }
        baixados = Some((precos, dvol));
    }

    // ------------------------------------------------------------------ a Evolução
    // o banco de horas anda com as velas de 31 dias desta rodada e o DVOL desde a última hora guardada; sem banco,
    // com os 180 dias do teste no passado ou baixados agora
    let banco = est.banco_ev.as_ref();
    let (mais, dvol) = if let Some(x) = baixados {
        x
    } else if evolucao::precisa_semear(banco) && relogio.restante() >= HIST_TEMPO {
        let ini = agora - (HIST_DIAS + DIAS_REALIZADA + 2) * DIA;
        let (mut precos, mut dvol) = (PorMoeda::new(), PorMoeda::new());
        for m in Moeda::TODAS {
            precos.insert(m, l.velas(m, ini, agora));
            dvol.insert(m, l.dvol(m, ini, agora));
        }
        l.log.push("  opções: evolução: banco semeado com os 180 dias".into());
        (precos, dvol)
    } else {
        let desde = |m| evolucao::ultima_hora(banco, m).unwrap_or(agora - (DIAS_REALIZADA + 1) * DIA) - 2 * HORA;
        (PorMoeda::new(), com_cadeia.iter().map(|m| (*m, l.dvol(*m, desde(*m), agora))).collect())
    };
    let nada = Horas::default();
    let juntas = |m| mais.get(&m).unwrap_or(&nada).com(mk.horas.get(&m).unwrap_or(&nada));
    let precos: PorMoeda<Horas> = Moeda::TODAS.into_iter().map(|m| (m, juntas(m))).collect();
    let evolucao = evolucao::avancar(
        &mut est.banco_ev,
        &mut est.evolucao,
        (&precos, &dvol),
        (curvas, mk.aave.as_ref()),
        (agora, exemplo),
        cdi,
        &mut l.log,
    );

    // ------------------------------------------------------------------ a saída
    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let resumo = |r: Resumo| r.com_metricas(cdi, ano);
    let do_passado = |id: &str| est.hist.as_ref()?.versoes.get(id)?.as_ref();
    let partidas = |id: &str, contra: &str| -> Option<Value> {
        let todas = &est.hist.as_ref()?.partidas;
        let (contra, referencia) = match todas.get(contra) {
            Some(regua) => (contra, partidas::Contra::Regua(regua)),
            None => ("cdi", partidas::Contra::Cdi(cdi, ano)),
        };
        todas.get(id)?.contra(&referencia, contra, nome_da_regua(contra))
    };
    let versoes = VERSOES.iter().map(|v| {
        let contra = v.tipo.regua_certa(v.moeda);
        let e = est.vivo.get(v.id);
        let ao_vivo = e.and_then(|e| Some(e.curva.as_ref()?.resumo()));
        let passado = do_passado(v.id);
        let premio = [(passado, "passado"), (ao_vivo.as_ref(), "aoVivo")].into_iter().find_map(|(x, de)| {
            let medio = x?.extra.as_ref()?["piorSemana"]["premioMedio"].as_f64()?;
            (medio != 0.0).then_some((medio, de))
        });
        let conta = e.filter(|e| e.curva.is_some()).map(|e| Conta::do_estado(*v, e.clone()));
        let historico = passado.map(|h| {
            // sem a série da régua, contra o CDI
            let regua = do_passado(contra).map_or(&[][..], |x| &x.serie);
            let (contra, referencia) =
                if regua.is_empty() { ("cdi", Contra::Cdi(cdi, ano)) } else { (contra, Contra::Regua(regua)) };
            let mut x = json!(resumo(h.clone()));
            x["janelas"] = json!(janelas(&h.serie, &referencia).map(|j| j.contra(contra, nome_da_regua(contra))));
            x
        });
        let mut x = json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": v.risco, "alav": 1,
            "grupo": v.grupo, "moeda": v.moeda, "contra": contra, "aoVivo": ao_vivo.map(resumo),
            "historico": historico, "partidas": partidas(v.id, contra)});
        if sem_dados(v) {
            x["semDados"] = json!("Sem o juro do dólar na Aave: a fonte (GraphQL do Aave) não respondeu.");
        }
        if mk.tem(v.moeda)
            && let Some(es) = estresse::estresse(v, conta, &mk, agora, premio)
        {
            x["estresse"] = es;
        }
        x
    });
    let versoes: Vec<Value> = versoes.collect();
    est.eventos = ev.em_ordem();
    let saida = json!({"frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": "put15",
        "versoes": versoes, "evolucao": evolucao, "eventos": est.eventos, "itens": itens(&est.vivo),
        "avisos": textos::AVISOS, "config": config(&est, &mk, &sorrisos, agora), "erros": l.erros});
    Ok(Resultado { saida, estado: est, log: l.log })
}

fn nome_da_regua(id: &str) -> &'static str {
    VERSOES.iter().find(|v| v.id == id).map_or("CDI", |v| v.nome)
}

/// As opções em aberto, a que vence antes primeiro.
fn itens(vivo: &IndexMap<String, NoEstado>) -> Vec<Value> {
    let da_versao = |v: &'static Versao| vivo.get(v.id).into_iter().flat_map(|e| &e.pos).map(|o| (v.id, o));
    let mut abertas: Vec<_> = VERSOES.iter().flat_map(da_versao).collect();
    abertas.sort_by_key(|x| x.1.venc);
    let item = |(id, o): (&str, &conta::Vendida)| {
        json!({"versao": id, "instrumento": o.inst, "moeda": o.moeda, "tipo": o.tipo, "strike": o.k, "vence": o.venc,
               "delta": o.delta, "premio": arred(o.premio * o.q, 4), "marca": arred(o.ultima_marca() * o.q, 4),
               "vendidaEm": o.em})
    };
    abertas.into_iter().map(item).collect()
}

/// A volatilidade que o mercado cobra e a que a moeda teve: o prêmio está caro?
fn caro_agora(mk: &Vivo, m: Moeda, t: i64) -> Value {
    let (iv, rv) = (mk.implicita(m, t), mk.realizada(m, t, DIAS_REALIZADA));
    let curta = mk.realizada(m, t, DIAS_CURTA);
    let razao = iv.zip(rv).map(|(i, r)| i / r);
    let casas = |x: Option<f64>| x.map(|v| arred(v, 4));
    json!({"iv": casas(iv), "rv": casas(rv), "rv7": casas(curta), "razao": razao.map(|x| arred(x, 3)),
           "caro": razao.map(|x| x >= CARO), "fonteIv": if mk.dvol(m).is_some() { "dvol" } else { "atm" }})
}

/// Os números das regras, que o app mostra.
fn config(est: &Estado, mk: &Vivo, sorrisos: &PorMoeda<sorriso::Resumo>, agora: i64) -> Value {
    let por_moeda = |f: &dyn Fn(Moeda) -> Value| Moeda::TODAS.into_iter().map(|m| (m, f(m))).collect::<PorMoeda<_>>();
    let precos: PorMoeda<f64> = mk.precos.iter().map(|(m, p)| (*m, arred(*p, 2))).collect();
    let agora_caro: PorMoeda<Value> = mk.moedas().into_iter().map(|m| (m, caro_agora(mk, m, agora))).collect();
    let deltas: IndexMap<&str, f64> = VERSOES.iter().filter_map(|v| Some((v.id, v.alvo?))).collect();
    let hist = est.hist.as_ref();
    let mut out = json!({"frequencia": "a cada 6 h (vende às sextas, depois das 08h UTC)", "moedas": Moeda::TODAS,
        "fonte": "Deribit (pública)", "precos": precos,
        "taxas": {"opcao": conta::TAXA_OPCAO, "entrega": conta::TAXA_ENTREGA, "teto": conta::TETO_TAXA,
                  "spot": conta::TAXA_SPOT, "deslizeSpot": conta::DESLIZE_SPOT},
        "ivHistorico": hist.map(|h| &h.iv), "deltaAlvo": deltas,
        "sorriso": por_moeda(&|m| sorrisos.get(&m).map_or_else(sorriso::padrao, |x| json!(x))),
        "sorrisoHistorico": hist.and_then(|h| h.sorriso.as_ref()),
        "vrp": {"minimo": CARO, "dias": DIAS_REALIZADA, "diasCurto": DIAS_CURTA, "agora": agora_caro},
        "caixa": {"ida": aave::IDA, "volta": aave::VOLTA, "ponte": 0.0,
                  "juroAgora": mk.aave.as_ref().map(|a| arred(a.juro(agora), 5))},
        "estresse": {"choques": estresse::CHOQUES, "dias": estresse::DIAS,
                     "vol": {"queda": estresse::VOL_QUEDA, "alta": estresse::VOL_ALTA}},
        "janelas": {"dias": janelas::DIAS, "passo": janelas::PASSO}});
    // a próxima 1ª sexta, enquanto alguma versão ainda espera por ela
    let esperando = est.vivo.values().filter(|e| e.curva.is_none() && e.criado != 0);
    if let Some(p) = esperando.map(|e| sexta_08(e.criado) + 7 * DIA).min() {
        out["aoVivoComeca"] = json!(p);
    }
    out
}
