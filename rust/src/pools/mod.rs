//! Pools de liquidez concentrada na Base, no papel (tools/papel/pools.py, onde a ideia, as suposições e as fontes estão
//! explicadas): cada troca de cada pool, pelo nó público, refaz as contas de todas as versões.

mod arrojadas;
mod conta;
mod evolucao;
mod grupo;
mod leitura;
mod palavra;
mod par;
mod textos;

use crate::conta::{Cdi, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::fonte::{Erro, Fonte, Relogio, Resposta};
use crate::num::{arred, soma};
use crate::tempo::{DIA, HORA, dia_de};
use crate::texto::num_br;
use conta::{Conta, Gauge, Largura, Regra, Versao};
use evolucao::Gravador;
use grupo::{Amostras, Grupo, GrupoNoEstado};
use indexmap::IndexMap;
use leitura::{Leitor, Parada};
use par::{BLOCO_MS, BLOCOS_DIA, Bitcoin, Dex, Escolha, GAS_UNIDADES, Medida, Par, Referencia};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use textos::{Modelo, VERSOES, VERSOES_VOL};

/// Uniswap v3 WETH/USDC 0,05% na Base.
const POOL: &str = "0xd0b53D9277642d899DF5C87A3966A349A798F224";
/// O nó recusa mais de ~30 dias para trás.
const HIST_DIAS: i64 = 28;
/// O ao vivo começa ~10 min antes da 1ª rodada, para pôr no preço de agora.
const INICIO_BLOCOS: i64 = 3000;
const PEDACO_INI: i64 = 40_000;
const GAS_GUARDAR: usize = 60;
/// Wei por unidade de gás, se nenhuma rodada conseguiu medir.
const GAS_PADRAO: i64 = 10_000_000;
const VOL_HORAS: i64 = 48;
/// US$ por dia: com mais que isso, o pool só observado já dá para virar teste.
const OBSERVADOR_VIRA: f64 = 50_000.0;
const CDI_PADRAO: f64 = 0.149;

/// Um par de moedas em teste e onde procurar o pool dele.
struct Spec {
    id: &'static str,
    /// dos ids das versões
    prefixo: &'static str,
    nome: &'static str,
    dexes: &'static [Dex],
    /// (base, cotação)
    pares: &'static [(&'static str, &'static str)],
    conhecidos: &'static [(Dex, &'static str)],
    medida: Medida,
    /// a oscilação diária de partida
    vol_dia: f64,
    padrao: &'static str,
    /// prefere um pool com gauge
    gauge: bool,
    /// só o volume e a liquidez, sem contas
    observador: bool,
    /// o WETH/USDC de sempre: endereço fixo e as versões de largura fixa
    legado: bool,
}

const COMUM: Spec = Spec {
    id: "",
    prefixo: "",
    nome: "",
    dexes: &[Dex::Uni],
    pares: &[],
    conhecidos: &[],
    medida: Medida::Usd,
    vol_dia: 0.03,
    padrao: "",
    gauge: false,
    observador: false,
    legado: false,
};

const POOLS: [Spec; 6] = [
    Spec { id: "weth_usdc", nome: "WETH/USDC", pares: &[("WETH", "USDC")], padrao: "r3h", legado: true, ..COMUM },
    Spec {
        id: "cbbtc_usdc",
        prefixo: "cbu-",
        nome: "cbBTC/USDC",
        pares: &[("cbBTC", "USDC")],
        conhecidos: &[
            (Dex::Uni, "0xfBB6Eed8e7aa03B138556eeDaF5D271A5E1e43ef"),
            (Dex::Uni, "0xeC558e484cC9f2210714E345298fdc53B253c27D"),
        ],
        vol_dia: 0.025,
        padrao: "cbu-med",
        ..COMUM
    },
    Spec {
        id: "weth_cbbtc",
        prefixo: "ecb-",
        nome: "WETH/cbBTC",
        pares: &[("WETH", "cbBTC")],
        conhecidos: &[(Dex::Uni, "0x7AeA2E8A3843516afa07293a10Ac8E49906dabD1")],
        medida: Medida::Btc,
        vol_dia: 0.015,
        padrao: "ecb-med",
        ..COMUM
    },
    Spec {
        id: "aero_weth_usdc",
        prefixo: "aer-",
        nome: "WETH/USDC",
        dexes: &[Dex::Aero],
        pares: &[("WETH", "USDC")],
        conhecidos: &[
            (Dex::Aero, "0xb2cc224c1c9feE385f8ad6a55b4d94E92359DC59"),
            (Dex::Aero, "0xdbc6998296caA1652A810dc8D3BaF4A8294330f1"),
            (Dex::Aero, "0xaAD23a67f2aC693Abbe543489aeb3F24f561d517"),
        ],
        padrao: "aer-med",
        gauge: true,
        ..COMUM
    },
    Spec {
        id: "estavel",
        prefixo: "stb-",
        nome: "Dólares estáveis",
        dexes: &[Dex::Uni, Dex::Aero],
        pares: &[("USDT", "USDC"), ("EURC", "USDC")],
        conhecidos: &[
            (Dex::Aero, "0xa41Bc0AFfbA7Fd420d186b84899d7ab2aC57fcD1"),
            (Dex::Aero, "0xD448990883E3BF9cDD8EBCa368a3EcF9d629AaF7"),
            (Dex::Uni, "0xd56da2b74bA826f19015E6B7Dd9Dae1903E85DA1"),
            (Dex::Aero, "0xC5e51044eB7318950B1aFb044FccFb25782C48c1"),
            (Dex::Aero, "0xE846373C1a92B167b4E9cd5d8E4d6B1Db9E90EC7"),
            (Dex::Uni, "0x7279c08a36333e12c3fc81747963264c100D66Fb"),
        ],
        vol_dia: 0.0005,
        padrao: "stb-med",
        ..COMUM
    },
    Spec {
        id: "brz",
        prefixo: "brz-",
        nome: "BRZ/USDC",
        dexes: &[Dex::Uni, Dex::Aero],
        pares: &[("BRZ", "USDC")],
        conhecidos: &[
            (Dex::Aero, "0xd43DecD5Df4BdFfd5A4cF35ca1F9557E33B7246c"),
            (Dex::Aero, "0x8593512a08D80ce7F6ECb3Ab6c36C0bB040Ff143"),
        ],
        vol_dia: 0.005,
        observador: true,
        ..COMUM
    },
];

// ---------------------------------------------------------------------------------------------- o estado
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    /// a versão do formato, que o papel.py confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    /// o tempo de um bloco com que as contas foram feitas
    #[serde(rename = "blocoMs")]
    bloco_ms: i64,
    /// (instante, wei por unidade)
    gas: Vec<(i64, i64)>,
    pools: IndexMap<String, PoolNoEstado>,
    decimais: IndexMap<String, i64>,
    /// por qual pool os passados começam
    vez: usize,
    arrojadas: arrojadas::Estado,
    #[serde(skip_serializing_if = "evolucao::Estados::nenhum")]
    evolucoes: evolucao::Estados,
    eventos: Vec<Evento>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PoolNoEstado {
    #[serde(skip_serializing_if = "Option::is_none")]
    escolha: Option<Escolha>,
    /// quando os tokens da escolha foram conferidos de novo
    #[serde(skip_serializing_if = "Option::is_none")]
    conferido: Option<i64>,
    /// Sem ele o pool ainda não começou: no Python, o campo vazio seria um que já começou.
    #[serde(skip_serializing_if = "Option::is_none")]
    vivo: Option<GrupoNoEstado>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hist: Option<GrupoNoEstado>,
    banco_ev: Option<evolucao::Banco>,
    #[serde(skip_serializing_if = "Pedaco::nenhum")]
    pedaco: Pedaco,
    /// de cada hora (ms), na cotação
    volume: BTreeMap<i64, f64>,
    n_trocas: BTreeMap<i64, i64>,
    pool: Option<PoolConferido>,
    gecko: Option<Conferencia>,
    /// do token0 e do token1
    saldos: Option<(f64, f64)>,
    amostras: Vec<Amostra>,
    /// já foi para o log
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    gauge_visto: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    aero_visto: bool,
}

/// Quantos blocos pedir de uma vez.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Pedaco {
    #[serde(default)]
    n: i64,
    /// o que o nó já recusou nesta rodada
    #[serde(skip)]
    teto: Option<i64>,
}

impl Pedaco {
    fn nenhum(&self) -> bool {
        self.n == 0
    }
}

#[derive(Serialize, Deserialize)]
struct PoolConferido {
    em: i64,
    token0: String,
    fee: Option<i64>,
}

/// Os números do GeckoTerminal, para comparar com os nossos.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Conferencia {
    em: i64,
    volume24h: Option<f64>,
    tvl: Option<f64>,
    #[serde(default)]
    formato_visto: bool,
}

/// O gauge do Aerodrome numa rodada.
#[derive(Clone, Serialize, Deserialize)]
struct Amostra {
    em: i64,
    /// AERO por segundo
    rate: f64,
    /// a fração da liquidez ativa em stake
    frac: Option<f64>,
    /// quando a emissão acaba (s)
    #[serde(default)]
    fim: i64,
    /// do AERO, em US$
    preco: Option<f64>,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a Evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
    /// o fechamento de cada dia do bitcoin
    pub btc: &'a BTreeMap<String, f64>,
}

pub struct Resultado {
    /// O `pools.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

/// O dia de um instante, "22/10".
fn dia_br(ms: i64) -> String {
    let d = dia_de(ms);
    format!("{}/{}", &d[8..10], &d[5..7])
}

fn versao(m: &Modelo, prefixo: &str) -> Versao {
    Versao {
        id: format!("{prefixo}{}", m.id),
        vid: m.id.into(),
        nome: m.nome.into(),
        largura: m.largura,
        regra: m.regra,
        risco: m.risco,
        frase: m.frase.into(),
        no_gauge: false,
    }
}

/// As de sempre no WETH/USDC; nos outros, as faixas pela oscilação (no Aerodrome com gauge, algumas também "no gauge").
fn versoes_do(spec: &Spec, com_gauge: bool) -> Vec<Versao> {
    if spec.observador {
        return vec![];
    }
    if spec.legado {
        return VERSOES.iter().map(|m| versao(m, "")).collect();
    }
    let mut out = vec![];
    for m in &VERSOES_VOL {
        let mut v = versao(m, spec.prefixo);
        let nas_duas = com_gauge && ["est", "med", "larga", "maoM", "cheia"].contains(&m.id);
        if nas_duas {
            v.nome += " · taxas";
        }
        out.push(v);
        if nas_duas {
            let v = versao(m, spec.prefixo);
            out.push(Versao {
                id: v.id + "g",
                vid: v.vid + "g",
                nome: v.nome + " · no gauge",
                frase: v.frase + " No gauge do Aerodrome: não ganha a taxa das trocas e sim AERO, vendido todo dia.",
                no_gauge: true,
                ..v
            });
        }
    }
    out
}

fn grupo_da_versao(v: &Versao) -> &'static str {
    match v.regra {
        Regra::Segurar => "Referência",
        _ if v.no_gauge => "No gauge (AERO)",
        Regra::Espera3 | Regra::Espera7 | Regra::Sobra | Regra::Taxas => "Espera fora (Marinho)",
        Regra::Krystal => "Automático (Krystal)",
        Regra::Sai | Regra::Hora => "Reposiciona",
        Regra::Dia => "À mão",
        Regra::Nunca => "Parada",
    }
}

// ---------------------------------------------------------------------------------------------- um pool numa rodada
struct Corrida {
    spec: &'static Spec,
    st: PoolNoEstado,
    par: Par,
    versoes: Vec<Versao>,
    vivo: Grupo,
    hist: Grupo,
    /// o caminho do preço de hora em hora, para a Evolução
    banco: Option<Gravador>,
    gauge: Amostras,
    /// a 1ª rodada deste pool
    novo: bool,
    /// as versões que entraram depois dele
    novas: Vec<String>,
}

/// Quem anda com um pedaço de blocos.
#[derive(Clone, Copy, Default)]
struct Quais {
    vivo: bool,
    hist: bool,
    banco: bool,
}

/// O que é o mesmo para todos os pools da rodada.
struct Rodada<'a, 'b> {
    l: &'a mut Leitor<'b>,
    r: Referencia,
    gas_wei: f64,
    ev: &'a mut Eventos,
}

impl Corrida {
    fn nova(spec: &'static Spec, mut st: PoolNoEstado, par: Par, agora: i64, topo: i64) -> Self {
        let com_gauge = par.dex == Dex::Aero && par.gauge.is_some() && !spec.observador;
        let versoes = versoes_do(spec, com_gauge);
        let ini_hist = topo - HIST_DIAS * BLOCOS_DIA;
        st.pedaco = Pedaco { n: if st.pedaco.n > 0 { st.pedaco.n } else { PEDACO_INI }, teto: None };
        let novo = st.vivo.is_none();
        let guardadas = st.hist.as_ref().map(|h| &h.contas);
        let tem_passado = |v: &&Versao| guardadas.is_some_and(|c| c.contains_key(&v.id));
        let novas: Vec<String> =
            if novo { vec![] } else { versoes.iter().filter(|v| !tem_passado(v)).map(|v| v.id.clone()).collect() };
        let mut vivo = Grupo::novo(agora, st.vivo.take(), &versoes, spec.vol_dia);
        // com uma versão nova, o teste no passado recomeça para todas
        let guardado = st.hist.take().filter(|_| novas.is_empty());
        let mut hist = Grupo::novo(agora - HIST_DIAS * DIA, guardado, &versoes, spec.vol_dia);
        if novo || !novas.is_empty() {
            hist.bloco = ini_hist;
        }
        if novo {
            // o que é só observado começa com as últimas 24 h
            vivo.bloco = topo - if spec.observador { BLOCOS_DIA } else { INICIO_BLOCOS };
        }
        let da_evolucao = evolucao::POOLS.iter().any(|(id, _)| *id == spec.id);
        let banco = da_evolucao.then(|| Gravador::novo(&st.banco_ev.take().unwrap_or_default(), ini_hist));
        let gauge = if com_gauge { st.gauge() } else { Amostras::default() };
        Corrida { spec, st, par, versoes, vivo, hist, banco, gauge, novo, novas }
    }

    /// O pool como fica no estado.
    fn guardar(mut self) -> PoolNoEstado {
        self.st.vivo = Some(self.vivo.no_estado());
        self.st.hist = (!self.spec.observador).then(|| self.hist.no_estado());
        self.st.banco_ev = self.banco.map(Gravador::no_estado);
        self.st
    }

    fn podar_o_volume(&mut self, agora: i64) {
        let corte = (agora - VOL_HORAS * HORA).div_euclid(HORA) * HORA;
        self.st.volume.retain(|h, _| *h >= corte);
        self.st.n_trocas.retain(|h, _| *h >= corte);
    }

    fn alcancou(&self) -> bool {
        self.hist.bloco >= self.vivo.bloco
    }

    /// Lê [`de`, `ate`] e alimenta os `quais`.
    fn avancar(&mut self, r: &mut Rodada, quais: Quais, de: i64, ate: i64) -> Result<(), Parada> {
        let Corrida { st, par, vivo, hist, banco, gauge, .. } = self;
        let PoolNoEstado { pedaco, volume, n_trocas, .. } = st;
        let Rodada { l, r: referencia, gas_wei, ev } = r;
        l.trocas(par, (de, ate), *referencia, pedaco, &mut |bloco, trocas| {
            let t = referencia.hora_de(bloco);
            let andar = |g: &mut Grupo, ev: Option<&mut Eventos>| {
                g.alimentar(par, trocas, *gas_wei, gauge, ev);
                g.bloco = bloco;
                g.fechar(par, t);
            };
            if quais.vivo {
                andar(vivo, Some(ev));
                for x in trocas {
                    let h = x.t.div_euclid(HORA) * HORA;
                    *volume.entry(h).or_default() += x.volume;
                    *n_trocas.entry(h).or_default() += 1;
                }
            }
            if quais.hist {
                andar(hist, None);
            }
            if let Some(b) = banco.as_mut().filter(|_| quais.banco) {
                trocas.iter().for_each(|x| b.ver(x.t, x.s));
                b.bloco = bloco;
            }
        })
    }

    fn ao_vivo(&mut self, r: &mut Rodada) -> Resposta<()> {
        let (topo, desde) = (r.r.bloco, self.vivo.bloco);
        if desde >= topo {
            return Ok(());
        }
        let quais = Quais {
            vivo: true,
            hist: self.hist.bloco == desde && !self.spec.observador,
            banco: self.banco.as_ref().is_some_and(|b| b.bloco == desde),
        };
        let id = self.spec.id;
        let pular = |c: &mut Corrida, pulo: i64| {
            c.vivo.pular(pulo);
            if quais.hist {
                c.hist.pular(pulo);
            }
            if let Some(b) = c.banco.as_mut().filter(|_| quais.banco) {
                b.pular(pulo);
            }
        };
        if desde < topo - (HIST_DIAS + 1) * BLOCOS_DIA {
            let pulo = topo - HIST_DIAS * BLOCOS_DIA;
            r.l.anotar(format!("{id}: o ao vivo ficou para trás demais; pulando para o bloco {pulo}"));
            r.l.erros.push(format!("{id}: ao vivo ficou mais de 28 dias para trás: blocos pulados"));
            pular(self, pulo);
        }
        while self.vivo.bloco < topo {
            match self.avancar(r, quais, self.vivo.bloco + 1, topo) {
                Ok(()) => break,
                Err(Parada::Falha(e)) => return Err(e),
                // o nó guarda menos do que os 28 dias: segue do dia seguinte
                Err(Parada::Antigos(e)) => {
                    let porque: String = e.chars().take(100).collect();
                    r.l.anotar(format!("{id}: o RPC recusou os blocos do ao vivo ({porque}); pulando 1 dia"));
                    r.l.erros.push(format!("{id}: ao vivo: um dia de blocos pulado ({e})"));
                    pular(self, topo.min(self.vivo.bloco + BLOCOS_DIA));
                }
            }
        }
        Ok(())
    }

    /// Até onde o teste no passado (ou o banco da Evolução) já leu.
    fn lido(&self, do_banco: bool) -> i64 {
        match &self.banco {
            Some(b) if do_banco => b.bloco,
            _ => self.hist.bloco,
        }
    }

    /// Lê o passado até alcançar o ao vivo, enquanto houver tempo.
    fn passado(&mut self, r: &mut Rodada, do_banco: bool) {
        let (id, fim) = (self.spec.id, self.vivo.bloco);
        if self.lido(do_banco) >= fim {
            return;
        }
        let nome = if do_banco { "o banco da Evolução" } else { "o teste no passado" };
        let quais = Quais { hist: !do_banco, banco: do_banco, vivo: false };
        let cortar = |e: String| e.chars().take(100).collect::<String>();
        while self.lido(do_banco) < fim && r.l.tempo() {
            match self.avancar(r, quais, self.lido(do_banco) + 1, fim) {
                Ok(()) => break,
                Err(Parada::Antigos(e)) => {
                    let pulo = self.lido(do_banco) + BLOCOS_DIA;
                    r.l.anotar(format!(
                        "{id}: o RPC recusou blocos antigos ({}); {nome} começa 1 dia depois",
                        cortar(e)
                    ));
                    match &mut self.banco {
                        Some(b) if do_banco => b.pular(pulo),
                        _ => self.hist.pular(pulo),
                    }
                }
                Err(Parada::Falha(e)) => {
                    r.l.anotar(format!("{id}: {nome} parou nesta rodada ({})", cortar(e.0)));
                    break;
                }
            }
        }
        let falta = fim - self.lido(do_banco);
        r.l.anotar(if falta > 0 {
            let dias = falta as f64 / BLOCOS_DIA as f64;
            format!("{id}: {nome} continua na próxima rodada (faltam {falta} blocos, ~{dias:.1} dias)")
        } else {
            format!("{id}: {nome} alcançou o ao vivo")
        });
    }
}

impl Estado {
    /// As contas feitas com outro tempo de bloco recomeçam: as horas delas estão erradas. Ficam as escolhas dos pools,
    /// as leituras do gauge e as arrojadas, que não usam os blocos.
    fn acertar_o_relogio(&mut self, l: &mut Leitor) {
        if std::mem::replace(&mut self.bloco_ms, BLOCO_MS) == BLOCO_MS {
            return;
        }
        if self.pools.values().any(|p| p.vivo.is_some()) {
            l.anotar("as contas recomeçam com o tempo de bloco certo (0,2 s; estavam com 2 s)".into());
        }
        for p in self.pools.values_mut() {
            let antes = std::mem::take(p);
            *p = PoolNoEstado {
                vivo: None,
                hist: None,
                banco_ev: None,
                volume: BTreeMap::new(),
                n_trocas: BTreeMap::new(),
                pedaco: Pedaco::default(),
                ..antes
            };
        }
        self.evolucoes = Default::default();
        self.eventos.retain(|e| e.versao.as_ref().is_some_and(|v| v.starts_with("arr")));
    }
}

impl PoolNoEstado {
    fn amostras_boas(&self) -> impl DoubleEndedIterator<Item = (&Amostra, f64)> {
        self.amostras.iter().filter_map(|a| Some((a, a.frac?)))
    }

    fn gauge(&self) -> Amostras {
        let amostra = |(a, em_stake): (&Amostra, f64)| (a.em, Gauge { por_segundo: a.rate, em_stake, preco: a.preco });
        Amostras(self.amostras_boas().map(amostra).collect())
    }
}

/// O pool de um par novo, já escolhido, com os preços que a conta dele usa.
fn par_do(spec: &Spec, e: &Escolha, btc: &Bitcoin, eth_usd: Option<f64>) -> Resposta<Par> {
    let mut par = Par::novo(e);
    if spec.medida == Medida::Btc || par.em_btc() {
        if btc.vazio() {
            return Err(Erro("sem o preço do bitcoin (ref.btc) para medir a conta".into()));
        }
        par.btc = btc.clone();
    }
    par.eth_usd = eth_usd;
    Ok(par)
}

/// O pool de `spec` nesta rodada: escolhido na primeira, conferido depois. None = sem tempo de escolher.
fn preparar(
    spec: &Spec,
    st: &mut PoolNoEstado,
    decimais: &mut IndexMap<String, i64>,
    rodada: &mut Rodada,
    (btc, eth_usd): (&Bitcoin, Option<f64>),
    agora: i64,
) -> Resposta<Option<Par>> {
    if spec.legado {
        return Ok(Some(Par::de_sempre()));
    }
    match &mut st.escolha {
        Some(e) => rodada.l.reconferir(&mut st.conferido, e, agora)?,
        None if !rodada.l.tempo() => return Ok(None),
        None => st.escolha = Some(rodada.l.escolher(spec, decimais, rodada.r, agora)?),
    }
    let par = |st: &PoolNoEstado| st.escolha.as_ref().map(|e| par_do(spec, e, btc, eth_usd)).transpose();
    let antes = par(st)?;
    if spec.observador || antes.as_ref().is_none_or(|p| p.dex != Dex::Aero || p.gauge.is_none()) {
        return Ok(antes);
    }
    rodada.l.ler_gauge(st, agora);
    par(st) // a taxa e a parte do gauge podem ter mudado
}

// ---------------------------------------------------------------------------------------------- a rodada
fn gas_mediano(gas: &[(i64, i64)]) -> i64 {
    let mut xs: Vec<i64> = gas.iter().map(|x| x.1).filter(|v| *v != 0).collect();
    xs.sort_unstable();
    xs.get(xs.len() / 2).copied().unwrap_or(GAS_PADRAO)
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, exemplo, cdi, btc } = entrada;
    let btc = Bitcoin::novo(btc);
    let l = &mut Leitor { fonte, relogio, log: vec![], erros: vec![] };
    est.acertar_o_relogio(l);
    let referencia = l.referencia()?;
    let topo = referencia.bloco;
    l.conferir_pool(est.pools.entry(POOLS[0].id.into()).or_default(), agora)?;
    match l.preco_do_gas() {
        Ok(g) => {
            let sobra = (est.gas.len() + 1).saturating_sub(GAS_GUARDAR);
            est.gas.drain(..sobra);
            est.gas.push((agora, g));
        }
        Err(e) => l.erros.push(format!("preço do gás: {e}")),
    }
    let gas = gas_mediano(&est.gas);
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    let r = &mut Rodada { l, r: referencia, gas_wei: gas as f64, ev: &mut ev };

    // ------------------------------------------------------------------ os pools: a escolha e o ao vivo
    let mut corridas: Vec<Corrida> = vec![];
    let mut eth_usd = None;
    for spec in &POOLS {
        let mut st = est.pools.shift_remove(spec.id).unwrap_or_default();
        let falhou = |r: &mut Rodada, e: Erro| {
            r.l.erros.push(format!("{}: {e}", spec.id));
            r.l.anotar(format!("{} não andou nesta rodada: {e}", spec.id));
        };
        let par = match preparar(spec, &mut st, &mut est.decimais, r, (&btc, eth_usd), agora) {
            Ok(Some(par)) => par,
            Ok(None) => {
                est.pools.insert(spec.id.into(), st);
                continue;
            }
            Err(e) => {
                falhou(r, e);
                // o que já existe continua na saída, parado na rodada anterior
                let escolha = st.escolha.as_ref().filter(|_| st.vivo.is_some());
                match escolha.and_then(|e| par_do(spec, e, &btc, eth_usd).ok()) {
                    Some(par) => corridas.push(Corrida::nova(spec, st, par, agora, topo)),
                    None => drop(est.pools.insert(spec.id.into(), st)),
                }
                continue;
            }
        };
        let mut c = Corrida::nova(spec, st, par, agora, topo);
        if !c.novas.is_empty() {
            r.l.anotar(format!(
                "{}: versões novas ({}); o teste no passado recomeça 28 dias antes de agora",
                spec.id,
                c.novas.join(", ")
            ));
        }
        if c.novo {
            let que = if spec.observador {
                "só observado (o volume e a liquidez das últimas 24 h)".to_string()
            } else {
                format!("o teste no passado lê {HIST_DIAS} dias de trocas (blocos {} a {topo})", c.hist.bloco)
            };
            r.l.anotar(format!("{}: começando; {que}", spec.id));
        }
        match c.ao_vivo(r) {
            Ok(()) => {
                r.l.saldos(&c.par, &mut c.st);
                if spec.legado {
                    eth_usd = c.vivo.s.map(|s| s * s);
                }
            }
            Err(e) if spec.legado => return Err(e),
            Err(e) => falhou(r, e),
        }
        corridas.push(c);
    }
    if eth_usd.is_some() {
        corridas.iter_mut().for_each(|c| c.par.eth_usd = eth_usd);
    }

    // ------------------------------------------------------------------ os passados, revezando qual começa
    let com_passado: Vec<usize> = (0..corridas.len()).filter(|i| !corridas[*i].spec.observador).collect();
    if !com_passado.is_empty() {
        let vez = est.vez % com_passado.len();
        est.vez = vez + 1;
        for i in com_passado[vez..].iter().chain(&com_passado[..vez]) {
            corridas[*i].passado(r, false);
        }
        for i in com_passado {
            if corridas[i].banco.is_some() {
                corridas[i].passado(r, true);
            }
        }
    }
    if let Some(c) = corridas.first_mut() {
        r.l.conferencia(&mut c.st, agora);
    }
    arrojadas::rodar(&mut est.arrojadas, r.l, agora, r.ev);

    // ------------------------------------------------------------------ a saída
    corridas.iter_mut().for_each(|c| c.podar_o_volume(agora));
    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let resumo = |r: Resumo| r.com_metricas(cdi, ano);
    let mut pools: Vec<Value> = corridas.iter().map(|c| c.resumo(agora)).collect();
    let mut versoes: Vec<Value> = corridas.iter().flat_map(|c| c.versoes_json(&resumo)).collect();
    let config = config(&corridas, &pools, gas, agora);
    let (pool, das_arrojadas) = arrojadas::saida(&est.arrojadas, &resumo);
    pools.push(pool);
    versoes.extend(das_arrojadas);
    let mut pars = IndexMap::new();
    for c in corridas {
        pars.insert(c.spec.id, c.par.clone());
        est.pools.insert(c.spec.id.into(), c.guardar());
    }
    let banco = |id: &str| Some((pars.get(id)?, est.pools.get(id)?.banco_ev.as_ref()?));
    let l = &mut *r.l;
    let evolucao = evolucao::avancar(&mut est.evolucoes, &banco, gas as f64, (agora, exemplo), &resumo, &mut l.log);
    let (log, erros) = (std::mem::take(&mut l.log), std::mem::take(&mut l.erros));
    est.eventos = ev.em_ordem();
    let saida = json!({"frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": POOLS[0].padrao,
        "versoes": versoes, "pools": pools, "eventos": est.eventos, "itens": [], "avisos": textos::AVISOS,
        "config": config, "evolucao": evolucao, "erros": erros});
    Ok(Resultado { saida, estado: est, log })
}

// ---------------------------------------------------------------------------------------------- a saída
/// A soma das últimas 24 h; da hora em que elas começam, só a parte que entra.
fn ultimas_24h(por_hora: impl Iterator<Item = (i64, f64)>, agora: i64) -> f64 {
    let ini = agora - DIA;
    soma(por_hora.filter(|(h, _)| ini < h + HORA && *h < agora).map(|(h, x)| {
        let parte = (h + HORA - ini) as f64 / HORA as f64;
        x * parte.min(1.0)
    }))
}

impl Corrida {
    /// A largura de cada lado agora, nas faixas pela oscilação.
    fn largura_de_hoje(&self, v: &Versao) -> Option<f64> {
        let pela_oscilacao = matches!(v.largura, Largura::Oscilacao(_));
        v.largura.agora(&self.par, self.vivo.oscilacao.do_dia()).filter(|_| pela_oscilacao)
    }

    /// O pool na tabela de comparação do app.
    fn resumo(&self, agora: i64) -> Value {
        let Corrida { spec, st, par, .. } = self;
        let usd_cot = par.usd_cot(agora);
        let volume = ultimas_24h(st.volume.iter().map(|(h, v)| (*h, *v)), agora) * usd_cot;
        let trocas = ultimas_24h(st.n_trocas.iter().map(|(h, n)| (*h, *n as f64)), agora);
        let usd_base = self.vivo.s.map(|s| par.preco_base(s) * usd_cot);
        let tvl = st.saldos.zip(usd_base).map(|((b0, b1), base)| {
            let (na_base, na_cotacao) = if par.cot0 { (b1, b0) } else { (b0, b1) };
            na_base * base + na_cotacao * usd_cot
        });
        let tvl = tvl.filter(|v| *v != 0.0);
        let giro = tvl.map(|t| volume / t);
        let rende = giro.map(|g| g * par.taxa() * (1.0 - par.parte_gauge()));
        let (dex, protocolo) = match par.dex {
            Dex::Aero => ("Aerodrome", "Aerodrome Slipstream"),
            Dex::Uni => ("Uniswap", "Uniswap v3"),
        };
        let escolha = |e: &Escolha| json!({"em": e.em, "origem": e.origem, "candidatos": e.candidatos});
        let ids: Vec<&String> = self.versoes.iter().map(|v| &v.id).collect();
        let mut out = json!({"id": spec.id, "nome": spec.nome, "par": format!("{}/{}", par.base, par.cot), "dex": dex,
            "protocolo": protocolo, "endereco": par.endereco, "taxa": par.taxa(), "espacoTick": par.espaco,
            "medida": spec.medida, "padrao": (!spec.observador).then_some(spec.padrao), "versoes": ids,
            "observador": spec.observador, "preco": self.vivo.s.map(|s| arred(par.preco_base(s), 8)),
            "volume24h": arred(volume, 0), "trocas24h": arred(trocas, 0), "tvl": tvl.map(|v| arred(v, 0)),
            "giro": giro.map(|v| arred(v, 4)), "rendTaxaDia": rende.map(|v| arred(v, 6)),
            "aprTaxas": rende.map(|v| arred(v * 365.0, 4)), "volDia": arred(self.vivo.oscilacao.do_dia(), 6),
            "escolha": st.escolha.as_ref().map(escolha)});
        if !spec.observador {
            let falta = (self.vivo.bloco - self.hist.bloco).max(0) as f64 / BLOCOS_DIA as f64;
            out["passado"] = json!({"alcancou": self.alcancou(), "faltamDias": arred(falta, 1)});
            out["trocasLidas"] = json!({"vivo": self.vivo.trocas, "hist": self.hist.trocas});
            let largura = |v: &Versao| Some((v.vid.clone(), arred(self.largura_de_hoje(v)?, 6)));
            out["larguras"] = json!(self.versoes.iter().filter_map(largura).collect::<IndexMap<_, _>>());
        }
        if par.dex == Dex::Aero {
            out["parteGauge"] = json!(par.parte_gauge());
        }
        if let Some(gauge) = par.gauge.as_ref().filter(|_| par.dex == Dex::Aero && !spec.observador) {
            let ultima = st.amostras_boas().next_back();
            if let Some(x) = ultima {
                out["gauge"] = self.gauge_json(gauge, x, tvl);
            }
            if let Some(nota) = nota_do_gauge(ultima.map(|x| x.0), agora) {
                out["nota"] = json!(nota);
            }
        }
        if spec.observador {
            out["nota"] = json!(if volume >= OBSERVADOR_VIRA {
                "Já tem volume para virar teste."
            } else {
                "Pouco volume e pouca liquidez: só observado (o papel não simula uma posição num pool deste tamanho)."
            });
        }
        if spec.medida == Medida::Btc {
            out["nota"] = json!(
                "Medido em bitcoin: a conta é convertida em dólar pelo preço do bitcoin no dia em que começou, para mostrar só o pool contra segurar bitcoin."
            );
        }
        out
    }

    fn gauge_json(&self, endereco: &str, (a, em_stake): (&Amostra, f64), tvl: Option<f64>) -> Value {
        let aero_dia = a.rate * 86_400.0;
        let mut g = json!({"endereco": endereco, "aeroDia": arred(aero_dia, 2), "precoAero": a.preco,
            "fracStake": arred(em_stake, 4), "amostras": self.st.amostras_boas().count(), "aproximado": true});
        if let (Some(preco), Some(tvl)) = (a.preco.filter(|p| *p != 0.0), tvl) {
            let no_stake = tvl * em_stake;
            g["aprEmissoes"] = json!((no_stake > 0.0).then(|| arred(aero_dia * preco * 365.0 / no_stake, 4)));
        }
        g
    }

    fn versoes_json(&self, resumo: &dyn Fn(Resumo) -> Resumo) -> Vec<Value> {
        let contas = self.versoes.iter().zip(self.vivo.contas.iter().zip(&self.hist.contas));
        contas.map(|(v, (vivo, hist))| self.versao_json(v, vivo, hist, resumo)).collect()
    }

    fn versao_json(&self, v: &Versao, vivo: &Conta, hist: &Conta, resumo: &dyn Fn(Resumo) -> Resumo) -> Value {
        let historico = hist.e.curva.serie.keys().min().filter(|_| hist.e.montada).map(|de| {
            let nota = format!(
                "Desde {HIST_DIAS} dias antes do começo, troca a troca como o ao vivo{}{}.",
                if v.no_gauge { "; o AERO e a parte em stake do passado são estimados" } else { "" },
                if self.alcancou() { "" } else { "; ainda lendo o passado (continua nas próximas rodadas)" }
            );
            resumo(Resumo {
                de: Some(de.clone()),
                ate: Some(dia_de(hist.e.t)),
                aproximado: Some(v.no_gauge),
                nota: Some(nota),
                ..hist.e.curva.resumo()
            })
        });
        let ao_vivo =
            vivo.e.montada.then(|| resumo(Resumo { aproximado: v.no_gauge.then_some(true), ..vivo.e.curva.resumo() }));
        let frase = match self.largura_de_hoje(v) {
            Some(w) => v.frase.replace("{w}", &(num_br(w * 100.0, if w < 0.01 { 2 } else { 1 }) + "%")),
            None => v.frase.clone(),
        };
        json!({"id": v.id, "nome": v.nome, "frase": frase, "risco": v.risco, "alav": 1, "pool": self.spec.id,
            "grupo": grupo_da_versao(v), "aoVivo": ao_vivo, "historico": historico})
    }
}

/// O aviso de um gauge que não rende nada.
fn nota_do_gauge(ultima: Option<&Amostra>, agora: i64) -> Option<String> {
    let Some(a) = ultima else {
        return Some("O gauge deste pool não respondeu: sem saber quanto AERO ele paga, as versões \"no gauge\" ficam sem ganho nenhum.".into());
    };
    if a.rate != 0.0 {
        return None;
    }
    let acabou = a.fim != 0 && a.fim * 1000 < agora;
    let desde = if acabou { format!(" desde {}", dia_br(a.fim * 1000)) } else { String::new() };
    Some(format!("O gauge deste pool não paga AERO{desde}: as versões \"no gauge\" ficam sem ganho nenhum."))
}

/// Os números do WETH/USDC de sempre e da rodada.
fn config(corridas: &[Corrida], pools: &[Value], gas: i64, agora: i64) -> Value {
    let Some((c, nosso)) = corridas.first().zip(pools.first()) else { return Value::Null };
    let custo = c.vivo.s.map_or(0.0, |s| c.par.gas_usd(gas as f64, s, agora, GAS_UNIDADES));
    let conferencia =
        c.st.gecko.as_ref().map(|g| json!({"fonte": "GeckoTerminal", "volume24h": g.volume24h, "tvl": g.tvl}));
    json!({"frequencia": "a cada 6 h (troca a troca)", "rede": "Base", "protocolo": "Uniswap v3", "pool": POOL,
        "par": "WETH/USDC", "taxaPool": c.par.taxa(), "precoEth": c.vivo.s.map(|s| arred(s * s, 2)), "gasWei": gas,
        "custoReposicionar": arred(custo, 4), "trocasLidas": nosso["trocasLidas"], "passado": nosso["passado"],
        "volume24h": nosso["volume24h"], "conferencia": conferencia,
        "pools": corridas.iter().filter(|c| !c.spec.observador).count()})
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_a_parte_da_primeira_hora() {
        let agora = 100 * HORA + HORA / 4;
        let v = ultimas_24h((0..=100).map(|h| (h * HORA, 1.0)), agora);
        // 45 min da hora 76, as 23 seguintes e a de agora
        assert_eq!(v, 0.75 + 23.0 + 1.0);
    }

    #[test]
    fn as_versoes_de_cada_pool() {
        let nomes = |i: usize, g| versoes_do(&POOLS[i], g).into_iter().map(|v| v.id).collect::<Vec<_>>();
        assert_eq!(nomes(0, false).len(), 16);
        assert_eq!(nomes(1, false)[1], "cbu-med");
        let aero = nomes(3, true);
        assert_eq!((aero.len(), aero[1].as_str()), (16, "aer-estg"));
        assert!(nomes(5, false).is_empty());
    }

    #[test]
    fn a_nota_do_gauge_parado() {
        let a = Amostra { em: 0, rate: 0.0, frac: Some(0.5), fim: 1_792_670_400, preco: None };
        let agora = 1_797_900_000_000;
        assert!(nota_do_gauge(Some(&a), agora).unwrap().contains("não paga AERO desde 22/10"));
        assert!(nota_do_gauge(Some(&Amostra { rate: 1.0, ..a }), agora).is_none());
        assert!(nota_do_gauge(None, agora).unwrap().contains("não respondeu"));
    }
}
