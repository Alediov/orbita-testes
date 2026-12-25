//! As pools de risco escolhidas pelo filtro do Canal do Marinho (docs/regras/arrojadas.md, onde as regras estão
//! explicadas): uma vez por dia fechado do GeckoTerminal, posições de faixa inteira pela vela diária. Aproximado.

use super::leitura::{Leitor, endereco_do_id};
use super::textos::COMO_FUNCIONAM_AS_ARROJADAS;
use crate::conta::{CAPITAL, Curva, Eventos, Resumo};
use crate::fonte::{Resposta, estrutura, inteiro, lista, numero};
use crate::num::{arred, arred_int, decrescente, maior, menor, ou, soma};
use crate::sorte::Sorte;
use crate::tempo::{DIA, Dia, de_iso, dia_da_semana, iso, ordinal};
use crate::texto::{moeda_br, moeda_casas, num_br};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

const ID: &str = "arrojada";
const GRUPO: &str = "Arrojada (Marinho)";
const GRANDES: [&str; 22] = [
    "WETH", "ETH", "USDC", "USDT", "USDBC", "DAI", "CBBTC", "WBTC", "TBTC", "EURC", "WSTETH", "CBETH", "RETH", "WEETH",
    "EZETH", "USDS", "USDE", "SUSDE", "GHO", "LUSD", "FRAX", "PYUSD",
];
const ESTAVEIS: [&str; 10] = ["USDC", "USDT", "USDBC", "DAI", "USDS", "USDE", "GHO", "LUSD", "FRAX", "PYUSD"];
const VOL_MIN: f64 = 100_000.0;
const VOL_DIA_MIN: f64 = 50_000.0;
const DIAS_CONSTANTE: usize = 24;
/// Menos velas que isto: não dá para dizer que o volume é constante.
const MIN_VELAS: usize = 20;
const LIQ_MIN: f64 = 50_000.0;
const IDADE_DIAS: f64 = 60.0;
const APR_MIN: f64 = 1.0;
/// 40% até 25/12/2026, e nenhum pool passou em 37 dias: entre os 10 maiores estão os próprios pools, as corretoras e
/// quem emite o token (as ações digitais do dia tinham ~61%), que não são quem o filtro quer evitar.
const TOP10_MAX: f64 = 70.0;
const PAGINAS: usize = 2;
/// Quantos por dia têm as velas e os donos conferidos.
const MAX_FUNDO: usize = 8;
const SEGURA_DIAS: i64 = 7;
const PARTES: f64 = 7.0;
const DESLIZE_FIXO: f64 = 0.002;
const GAS_US: f64 = 0.05;
/// Uma queda destas conta como o fim do pool.
const QUEDA_SUMIU: f64 = 0.95;
const MAX_ESCOLHAS: usize = 30;
const MIN_ENTRADA: f64 = 5.0;

struct Versao {
    id: &'static str,
    nome: &'static str,
    /// tudo num pool por semana; senão, a escada de 7 partes
    por_semana: bool,
    com_filtro: bool,
    frase: &'static str,
}

const VERSOES: [Versao; 3] = [
    Versao {
        id: "arrEscada",
        nome: "Escada de 7 (padrão)",
        por_semana: false,
        com_filtro: true,
        frase: "Divide o saldo em 7 partes: todo dia uma parte entra no pool do dia que passou no filtro do Marinho e fica 7 dias.",
    },
    Versao {
        id: "arrSemana",
        nome: "Uma por semana",
        por_semana: true,
        com_filtro: true,
        frase: "Toda segunda põe o saldo inteiro no pool sorteado entre os que passaram no filtro, por 7 dias.",
    },
    Versao {
        id: "arrControle",
        nome: "Sem o filtro (controle)",
        por_semana: false,
        com_filtro: false,
        frase: "A mesma escada, mas sorteando entre os pools de muito volume e taxa alta, sem olhar idade, constância nem donos: mostra se o filtro ajuda.",
    },
];

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    /// as respostas cujo formato já foi para o log
    formatos: IndexMap<String, bool>,
    contas: IndexMap<String, Conta>,
    escolhas: Vec<Escolha>,
    dia: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Conta {
    caixa: f64,
    pos: Vec<Posicao>,
    curva: Option<Curva>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Posicao {
    nome: String,
    endereco: String,
    cot: String,
    taxa: f64,
    liquidez: f64,
    desde: String,
    /// a última vela aplicada
    ultimo: String,
    dias: i64,
    pb0: f64,
    pq0: f64,
    v0: f64,
    /// sem as taxas
    valor: f64,
    segurar: f64,
    taxas: f64,
    custo_entrada: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    sumiu: bool,
}

/// Um pool da lista, com os números que o filtro olhou.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidato {
    nome: String,
    base: String,
    cot: String,
    volume24h: i64,
    liquidez: i64,
    taxa: f64,
    apr: f64,
    idade_dias: Option<f64>,
    endereco: String,
    #[serde(flatten)]
    volume: Volume,
    /// null = o site não informou
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::fonte::presente")]
    top10: Option<Option<f64>>,
}

/// O volume dos últimos 30 dias.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Volume {
    /// só quando são poucos
    #[serde(skip_serializing_if = "Option::is_none")]
    dias: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mediana: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dias_bons: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ultima_semana: Option<i64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Escolha {
    dia: String,
    em: i64,
    vistos: usize,
    pre_filtro: usize,
    filtro: usize,
    motivos: IndexMap<String, i64>,
    escolhido: Option<Candidato>,
    controle: Option<Candidato>,
    passaram: Vec<Value>,
}

// ---------------------------------------------------------------------------------------------- contas puras
/// O valor de uma posição de faixa inteira contra o de segurar, com a razão de preços `k`.
fn fator_lp(k: f64) -> f64 {
    if k <= 0.0 { 0.0 } else { 2.0 * k.sqrt() / (1.0 + k) }
}

impl Posicao {
    /// (o valor da posição, o de segurar) com os preços em US$ da base e da cotação.
    fn valores(&self, pb: f64, pq: f64) -> (f64, f64) {
        let segurar = self.v0 / 2.0 * pb / self.pb0 + self.v0 / 2.0 * pq / self.pq0;
        if self.pb0 == 0.0 || self.pq0 == 0.0 {
            return (0.0, segurar);
        }
        let (rb, rq) = (pb / self.pb0, pq / self.pq0);
        let valor = self.v0 / 2.0 * rb + self.v0 / 2.0 * rq;
        (valor * fator_lp(if rq > 0.0 { rb / rq } else { 0.0 }), segurar)
    }

    fn total(&self) -> f64 {
        self.valor + self.taxas
    }
}

/// Trocar metade de `v`: a taxa do pool, o deslize pelo tamanho, 0,2% fixo e o gás.
fn custo_troca(v: f64, taxa: f64, liquidez: f64) -> f64 {
    let meia = v / 2.0;
    let deslize = if liquidez != 0.0 { meia / liquidez } else { 0.01 };
    meia * (taxa + DESLIZE_FIXO + menor(0.05, deslize)) + GAS_US
}

/// "AAA / WETH 1%" → 0,01; sem a taxa no nome, 0,3% (os pools v2 da Base).
fn taxa_do_nome(nome: &str) -> f64 {
    let ler = || {
        let s = nome.trim_end().strip_suffix('%')?.trim_end();
        let inicio_dos_digitos = |s: &str| s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let dec = inicio_dos_digitos(s);
        let antes = s[..dec].strip_suffix(['.', ',']).filter(|_| dec < s.len());
        let com_virgula = antes.map(|a| (inicio_dos_digitos(a), a.len())).filter(|(i, fim)| i < fim);
        let numero = &s[com_virgula.map_or(dec, |x| x.0)..];
        numero.replace(',', ".").parse::<f64>().ok()
    };
    ler().map_or(0.003, |v| v / 100.0)
}

/// "MEME / WETH 1%" → (MEME, WETH)
fn simbolos(nome: &str) -> (String, String) {
    let partes: Vec<&str> = nome.split('/').collect();
    let palavra = |i: usize| partes[i].split_whitespace().next().unwrap_or("").to_string();
    if partes.len() < 2 { Default::default() } else { (palavra(0), palavra(1)) }
}

fn grande(simbolo: &str) -> bool {
    GRANDES.contains(&simbolo.to_uppercase().as_str())
}

/// "2026-11-01T12:34:56Z" (ou com frações e "+00:00") → segundos desde 1970.
fn segundos_de(data: &str) -> Option<f64> {
    let (dia, resto) = (de_iso(data.get(..10)?)?, data.get(11..)?);
    let corte = resto.find(['Z', '+', '-']).unwrap_or(resto.len());
    let (hora, fuso) = resto.split_at(corte);
    let relogio = |x: &str| -> Option<f64> {
        let mut p = x.split(':').map(|v| v.parse::<f64>().ok());
        let (h, m, s) = (p.next()??, p.next()??, p.next().unwrap_or(Some(0.0))?);
        Some(h * 3600.0 + m * 60.0 + s)
    };
    let adiantado = match fuso.get(1..).filter(|f| !f.is_empty()) {
        Some(f) => relogio(f)? * if fuso.starts_with('-') { -1.0 } else { 1.0 },
        None => 0.0,
    };
    Some((dia * 86_400) as f64 + relogio(hora)? - adiantado)
}

/// Os números de um pool da lista, se passa no pré-filtro e por que não passa no filtro.
fn pre_filtro(at: &Value, endereco: String, agora: i64) -> (Candidato, bool, Vec<&'static str>) {
    let nome = at["name"].as_str().unwrap_or("").to_string();
    let (base, cot) = simbolos(&nome);
    let vol = numero(&at["volume_usd"]["h24"]).unwrap_or(0.0);
    let liq = numero(&at["reserve_in_usd"]).unwrap_or(0.0);
    let taxa = taxa_do_nome(&nome);
    let apr = if liq > 0.0 { vol * taxa * 365.0 / liq } else { 0.0 };
    let criado = at["pool_created_at"].as_str().and_then(segundos_de);
    let idade = criado.map(|t| (agora as f64 / 1000.0 - t) / 86_400.0);
    let passa = !grande(&base) && grande(&cot) && vol >= VOL_MIN && liq >= LIQ_MIN && apr >= APR_MIN;
    let novo = idade.is_none_or(|i| i < IDADE_DIAS);
    let motivos = [(!passa, "pré-filtro"), (novo, "novo demais")];
    let c = Candidato {
        nome,
        base,
        cot,
        volume24h: arred_int(vol),
        liquidez: arred_int(liq),
        taxa,
        apr: arred(apr, 3),
        idade_dias: idade.map(|i| arred(i, 1)),
        endereco,
        volume: Volume::default(),
        top10: None,
    };
    (c, passa, motivos.into_iter().filter(|m| m.0).map(|m| m.1).collect())
}

/// O volume de cada dia, em ordem: é constante, ou só picos?
fn constancia(volumes: &[f64]) -> (bool, Volume) {
    let vs = &volumes[volumes.len().saturating_sub(30)..];
    if vs.len() < MIN_VELAS {
        return (false, Volume { dias: Some(vs.len()), ..Default::default() });
    }
    let do_meio = |xs: &[f64]| {
        let mut v = xs.to_vec();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (mediana, ultima) = (do_meio(vs), do_meio(&vs[vs.len() - 7..]));
    let bons = vs.iter().filter(|v| **v >= VOL_DIA_MIN).count();
    let numeros = Volume {
        dias: None,
        mediana: Some(arred_int(mediana)),
        dias_bons: Some(bons),
        ultima_semana: Some(arred_int(ultima)),
    };
    (mediana >= VOL_MIN && bons >= DIAS_CONSTANTE && ultima >= mediana / 2.0, numeros)
}

fn sortear(mut xs: Vec<Candidato>, semente: &str) -> Option<Candidato> {
    xs.sort_by(|a, b| a.endereco.cmp(&b.endereco));
    (!xs.is_empty()).then(|| Sorte::de_texto(semente).escolher(&xs).clone())
}

// ---------------------------------------------------------------------------------------------- a rodada
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Lado {
    Base,
    Quote,
}

/// Uma vela diária: o fechamento em US$ e o volume, pelo dia (UTC).
type Velas = BTreeMap<String, (f64, f64)>;

struct Rodada<'a, 'b> {
    l: &'a mut Leitor<'b>,
    formatos: &'a mut IndexMap<String, bool>,
    /// as que já vieram nesta rodada
    velas: HashMap<(String, Lado), Velas>,
    agora: i64,
}

impl Rodada<'_, '_> {
    fn anotar(&mut self, texto: String) {
        self.l.log.push(format!("  pools arrojadas: {texto}"));
    }

    fn pedir(&mut self, caminho: &str, rotulo: &str) -> Resposta<Value> {
        let r = self.l.fonte.gecko(caminho)?;
        if !self.formatos.contains_key(rotulo) {
            self.formatos.insert(rotulo.into(), true);
            self.anotar(format!("formato do GeckoTerminal ({rotulo}): {}", estrutura(&r, 4)));
        }
        Ok(r)
    }

    fn velas(&mut self, endereco: &str, lado: Lado) -> Resposta<&Velas> {
        let chave = (endereco.to_string(), lado);
        if !self.velas.contains_key(&chave) {
            let token = if lado == Lado::Base { "base" } else { "quote" };
            let r = self.pedir(
                &format!("/networks/base/pools/{endereco}/ohlcv/day?aggregate=1&limit=40&currency=usd&token={token}"),
                "ohlcv",
            )?;
            let vela = |v: &Value| {
                let dia = iso(inteiro(&v[0])?.div_euclid(DIA / 1000));
                Some((dia, (numero(&v[4])?, numero(&v[5])?)))
            };
            let velas = lista(&r["data"]["attributes"]["ohlcv_list"]).iter().filter_map(vela).collect();
            self.velas.insert(chave.clone(), velas);
        }
        Ok(&self.velas[&chave])
    }

    /// O preço da cotação em US$ no dia: 1 nos dólares estáveis; senão, a vela dela no próprio pool.
    fn preco_da_cotacao(&mut self, cot: &str, endereco: &str, dia: &str) -> Resposta<Option<f64>> {
        if ESTAVEIS.contains(&cot.to_uppercase().as_str()) {
            return Ok(Some(1.0));
        }
        Ok(self.velas(endereco, Lado::Quote)?.get(dia).map(|v| v.0))
    }

    /// Aplica as velas depois da última aplicada, até `dia`.
    fn andar(&mut self, p: &mut Posicao, dia: &str) -> Resposta<()> {
        if p.sumiu {
            return Ok(());
        }
        // os dias do calendário: um pool parado não tem vela nos dias sem trocas
        p.dias = ordinal(dia) - ordinal(&p.desde);
        let velas = match self.velas(&p.endereco, Lado::Base) {
            Ok(v) => v.clone(),
            Err(e) if e.0.starts_with("HTTP 404") => {
                (p.sumiu, p.valor) = (true, 0.0);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        for (d, (pb, vol)) in velas {
            if d <= p.ultimo || d.as_str() > dia {
                continue;
            }
            let Some(pq) = self.preco_da_cotacao(&p.cot, &p.endereco, &d)? else { continue };
            let (valor, segurar) = p.valores(pb, pq);
            if p.liquidez > 0.0 {
                p.taxas += menor(1.0, valor / p.liquidez) * vol * p.taxa;
            }
            (p.valor, p.segurar, p.ultimo) = (valor, segurar, d);
            if pb <= p.pb0 * (1.0 - QUEDA_SUMIU) {
                p.sumiu = true;
                break;
            }
        }
        Ok(())
    }

    /// Anda as posições até `dia` e sai das que completaram os 7 dias ou perderam o pool.
    fn atualizar(&mut self, contas: &mut IndexMap<String, Conta>, dia: &str, ev: &mut Eventos) -> Resposta<()> {
        for v in &VERSOES {
            let c = contas.entry(v.id.into()).or_insert_with(|| Conta { caixa: CAPITAL, pos: vec![], curva: None });
            for p in &mut c.pos {
                self.andar(p, dia)?;
            }
            let curva = c.curva.get_or_insert_with(|| Curva::nova(self.agora));
            let (saem, ficam) = std::mem::take(&mut c.pos).into_iter().partition(|p| p.dias >= SEGURA_DIAS || p.sumiu);
            c.pos = ficam;
            let saem: Vec<Posicao> = saem;
            for p in saem {
                let custo = if p.sumiu { 0.0 } else { custo_troca(p.valor, p.taxa, p.liquidez) };
                let sai = maior(0.0, p.total() - custo);
                c.caixa += sai;
                let antes = curva.extra.get("taxasHist").and_then(numero).unwrap_or(0.0);
                curva.extra.insert("taxasHist".into(), json!(arred(antes + p.taxas, 4)));
                curva.operou(custo);
                curva.fechou(sai - p.v0 - p.custo_entrada);
                let r = if p.v0 != 0.0 { sai / (p.v0 + p.custo_entrada) - 1.0 } else { 0.0 };
                let texto = format!(
                    "Saiu de {} depois de {} dias: {}{}% ({}{}).",
                    p.nome,
                    p.dias,
                    if r >= 0.0 { "+" } else { "" },
                    num_br(r * 100.0, 1),
                    moeda_br(sai),
                    if p.sumiu { ", o pool sumiu ou despencou" } else { "" }
                );
                ev.add(self.agora, "saiu", texto, Some(v.id));
            }
        }
        Ok(())
    }

    fn escolher(&mut self, dia: &str) -> Resposta<Escolha> {
        let mut da_lista = vec![];
        for pagina in 1..=PAGINAS {
            let r = self.pedir(&format!("/networks/base/pools?page={pagina}&sort=h24_volume_usd_desc"), "lista")?;
            da_lista.extend(lista(&r["data"]).iter().cloned());
        }
        let mut motivos: IndexMap<String, i64> = IndexMap::new();
        let mut contar = |m: &str| *motivos.entry(m.into()).or_insert(0) += 1;
        // (o pool, passa no controle, pode passar no filtro)
        let mut pools: Vec<(Candidato, bool, bool)> = vec![];
        for x in &da_lista {
            let at = &x["attributes"];
            let endereco = at["address"].as_str().filter(|a| !a.is_empty()).or_else(|| endereco_do_id(&x["id"]));
            let Some(endereco) = endereco.map(str::to_lowercase).filter(|e| e.starts_with("0x")) else { continue };
            let (c, controle, porque) = pre_filtro(at, endereco, self.agora);
            porque.iter().for_each(|m| contar(m));
            pools.push((c, controle, porque.is_empty()));
        }
        let mut ordem: Vec<usize> = (0..pools.len()).filter(|i| pools[*i].2).collect();
        ordem.sort_by(|a, b| decrescente(pools[*a].0.apr, pools[*b].0.apr));
        let (mut passaram, mut concentrados) = (vec![], vec![]);
        for i in ordem.into_iter().take(MAX_FUNDO) {
            if !self.l.tempo() {
                break;
            }
            let c = &mut pools[i].0;
            // sem o dia de hoje, que está pela metade
            let velas = self.velas(&c.endereco, Lado::Base)?;
            let volumes: Vec<f64> = velas.iter().filter(|(d, _)| d.as_str() <= dia).map(|(_, v)| v.1).collect();
            let (constante, numeros) = constancia(&volumes);
            c.volume = numeros;
            if !constante {
                contar("volume não constante");
                continue;
            }
            let donos = self.dez_maiores(c);
            c.top10 = Some(donos);
            if donos.is_some_and(|v| v > TOP10_MAX) {
                contar("donos concentrados");
                concentrados.push(format!("{} {}%", c.nome, num_br(donos.unwrap_or(0.0), 0)));
                continue;
            }
            passaram.push(c.clone());
        }
        let controle: Vec<Candidato> = pools.iter().filter(|x| x.1).map(|x| x.0.clone()).collect();
        let (pre, filtro) = (controle.len(), passaram.len());
        let resumo = |p: &Candidato| {
            json!({"nome": p.nome, "endereco": p.endereco, "apr": p.apr, "volume24h": p.volume24h,
                "liquidez": p.liquidez, "idadeDias": p.idade_dias, "mediana": p.volume.mediana,
                "diasBons": p.volume.dias_bons, "top10": p.top10.flatten()})
        };
        let resumos = passaram.iter().take(8).map(resumo).collect();
        let escolhido = sortear(passaram, &format!("arrojada|{dia}"));
        let controle = sortear(controle, &format!("controle|{dia}"));
        let nome = |c: &Option<Candidato>| c.as_ref().map_or("nenhum".to_string(), |c| c.nome.clone());
        self.anotar(format!(
            "{} na lista, {pre} no pré-filtro, {filtro} no filtro; do dia: {} (controle: {})",
            da_lista.len(),
            nome(&escolhido),
            nome(&controle)
        ));
        if !concentrados.is_empty() {
            self.anotar(format!("os 10 maiores donos têm demais em {}", concentrados.join(", ")));
        }
        let (em, vistos) = (self.agora, da_lista.len());
        Ok(Escolha {
            dia: dia.into(),
            em,
            vistos,
            pre_filtro: pre,
            filtro,
            motivos,
            escolhido,
            controle,
            passaram: resumos,
        })
    }

    /// Quanto (%) os 10 maiores donos têm do token pequeno, quando o site informa.
    fn dez_maiores(&mut self, c: &Candidato) -> Option<f64> {
        let caminho = format!("/networks/base/pools/{}?include=base_token,quote_token", c.endereco);
        let r = self.pedir(&caminho, "pool").ok()?;
        let qual = if grande(&c.base) { "quote_token" } else { "base_token" };
        let token = endereco_do_id(&r["data"]["relationships"][qual]["data"]["id"])?;
        let r = self.pedir(&format!("/networks/base/tokens/{token}/info"), "info").ok()?;
        let donos = &r["data"]["attributes"]["holders"]["distribution_percentage"];
        numero(&donos["top_10"]).map(|v| arred(v, 2))
    }

    /// Entra no pool do dia, no preço de fechamento dele.
    fn entrar(&mut self, contas: &mut IndexMap<String, Conta>, dia: Dia, escolha: &Escolha, ev: &mut Eventos) {
        for v in &VERSOES {
            let alvo = if v.com_filtro { &escolha.escolhido } else { &escolha.controle };
            let (Some(alvo), Some(c)) = (alvo, contas.get_mut(v.id)) else { continue };
            let parte = if v.por_semana {
                if dia_da_semana(dia) != 0 || !c.pos.is_empty() {
                    continue;
                }
                c.caixa
            } else {
                menor(c.caixa, (c.caixa + soma(c.pos.iter().map(Posicao::total))) / PARTES)
            };
            if parte < MIN_ENTRADA {
                continue;
            }
            let mut precos = || -> Resposta<(Option<f64>, Option<f64>)> {
                let base = self.velas(&alvo.endereco, Lado::Base)?.get(&escolha.dia).map(|x| x.0);
                Ok((base, self.preco_da_cotacao(&alvo.cot, &alvo.endereco, &escolha.dia)?))
            };
            let (pb, pq) = match precos() {
                Ok(p) => p,
                Err(e) => {
                    self.l.erros.push(format!("pools arrojadas: preço de {}: {e}", alvo.nome));
                    continue;
                }
            };
            let (pb0, pq0) = (ou(pb, 0.0), ou(pq, 0.0));
            if pb0 == 0.0 || pq0 == 0.0 {
                continue;
            }
            let liquidez = alvo.liquidez as f64;
            let custo = custo_troca(parte, alvo.taxa, liquidez);
            let posto = parte - custo;
            c.caixa -= parte;
            c.pos.push(Posicao {
                nome: alvo.nome.clone(),
                endereco: alvo.endereco.clone(),
                cot: alvo.cot.clone(),
                taxa: alvo.taxa,
                liquidez,
                desde: escolha.dia.clone(),
                ultimo: escolha.dia.clone(),
                dias: 0,
                pb0,
                pq0,
                v0: posto,
                valor: posto,
                segurar: posto,
                taxas: 0.0,
                custo_entrada: custo,
                sumiu: false,
            });
            let mut curva = c.curva.take().unwrap_or_else(|| Curva::nova(self.agora));
            if curva.ops == 0 {
                curva = Curva::nova(self.agora); // o tempo parado antes da 1ª entrada não conta no teste
            }
            curva.operou(custo);
            c.curva = Some(curva);
            let texto = format!(
                "Entrou em {} com {} (taxas estimadas {}% ao ano, liquidez {}).",
                alvo.nome,
                moeda_br(parte),
                num_br(alvo.apr * 100.0, 0),
                moeda_casas(liquidez, 0)
            );
            ev.add(self.agora, "entrou", texto, Some(v.id));
        }
    }
}

impl Conta {
    /// O patrimônio no fim do dia, depois das saídas e da entrada.
    fn marcar(&mut self, agora: i64) {
        let soma_de = |f: fn(&Posicao) -> f64| soma(self.pos.iter().map(f));
        let (total, taxas) = (self.caixa + soma_de(Posicao::total), soma_de(|p| p.taxas));
        let perda = soma_de(|p| p.valor - p.segurar);
        let posicao = |p: &Posicao| {
            json!({"nome": p.nome, "endereco": p.endereco, "desde": p.desde, "dias": p.dias, "valor": arred(p.total(), 2),
                "taxas": arred(p.taxas, 2), "v0": arred(p.v0, 2)})
        };
        let posicoes: Vec<Value> = self.pos.iter().map(posicao).collect();
        let curva = self.curva.get_or_insert_with(|| Curva::nova(agora));
        curva.marcar(agora, total);
        let das_fechadas = curva.extra.get("taxasHist").and_then(numero).unwrap_or(0.0);
        let numeros = [
            ("emPools", json!(posicoes.len())),
            ("caixa", json!(arred(self.caixa, 2))),
            ("taxasGanhas", json!(arred(das_fechadas + taxas, 2))),
            ("perdaImp", json!(arred(perda, 2))),
            ("arrPosicoes", json!(posicoes)),
        ];
        curva.extra.extend(numeros.map(|(k, v)| (k.to_string(), v)));
    }
}

/// O dia (UTC) que já fechou.
fn dia_fechado(agora: i64) -> Dia {
    (agora - DIA).div_euclid(DIA)
}

/// Uma vez por dia fechado; o que falhar continua na próxima rodada.
pub fn rodar(est: &mut Estado, l: &mut Leitor, agora: i64, ev: &mut Eventos) {
    let dia = dia_fechado(agora);
    let texto = iso(dia);
    if est.dia.as_ref() == Some(&texto) || !l.tempo() {
        return;
    }
    let mut r = Rodada { l, formatos: &mut est.formatos, velas: HashMap::new(), agora };
    let feita = r.atualizar(&mut est.contas, &texto, ev).and_then(|()| r.escolher(&texto));
    match feita {
        Ok(escolha) => {
            r.entrar(&mut est.contas, dia, &escolha, ev);
            est.escolhas.retain(|e| e.dia != texto);
            est.escolhas.insert(0, escolha);
            est.escolhas.truncate(MAX_ESCOLHAS);
            est.contas.values_mut().for_each(|c| c.marcar(agora));
            est.dia = Some(texto);
        }
        Err(e) => {
            r.anotar(format!("parou nesta rodada ({e}); continua na próxima"));
            l.erros.push(format!("pools arrojadas: {e}"));
        }
    }
}

/// O item de `pools[]` e as versões.
pub fn saida(est: &Estado, resumo: &dyn Fn(Resumo) -> Resumo) -> (Value, Vec<Value>) {
    let nome = |c: &Option<Candidato>| c.as_ref().map(|c| c.nome.clone());
    let escolhas: Vec<Value> = est
        .escolhas
        .iter()
        .take(14)
        .map(|e| {
            json!({"dia": e.dia, "vistos": e.vistos, "preFiltro": e.pre_filtro, "filtro": e.filtro,
                "nome": nome(&e.escolhido), "controle": nome(&e.controle)})
        })
        .collect();
    let pool = json!({"id": ID, "nome": "Arrojadas (Marinho)", "par": "varia", "dex": "vários", "protocolo": "vários",
        "endereco": null, "taxa": null, "medida": "usd", "padrao": VERSOES[0].id, "versoes": VERSOES.map(|v| v.id),
        "observador": false, "variavel": true, "aproximado": true, "preco": null, "volume24h": null, "tvl": null,
        "giro": null, "escolhaDoDia": est.escolhas.first(), "escolhas": escolhas,
        "regras": {"volumeMin": VOL_MIN, "volumeDiaMin": VOL_DIA_MIN, "diasConstante": DIAS_CONSTANTE,
            "liquidezMin": LIQ_MIN, "idadeDias": IDADE_DIAS, "aprMin": APR_MIN, "top10Max": TOP10_MAX,
            "seguraDias": SEGURA_DIAS, "partes": PARTES},
        "comoFunciona": COMO_FUNCIONAM_AS_ARROJADAS,
        "nota": "Aproximado: posição de faixa inteira pelo volume diário do GeckoTerminal. Sem teste no passado (o passado só mostraria os pools que sobreviveram)."});
    let versoes = VERSOES.iter().map(|v| {
        let curva = est.contas.get(v.id).and_then(|c| c.curva.as_ref());
        let ao_vivo = curva.map(|c| resumo(Resumo { aproximado: Some(true), ..c.resumo() }));
        json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": "alto", "alav": 1, "pool": ID, "grupo": GRUPO,
            "aproximado": true, "aoVivo": ao_vivo, "historico": null,
            "semHistorico": "Sem teste no passado: os pools que morreram somem das listas, e o passado sairia otimista."})
    });
    (pool, versoes.collect())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_o_nome() {
        assert_eq!(taxa_do_nome("MEME / WETH 1%"), 0.01);
        assert_eq!(taxa_do_nome("A / B 0.05%"), 0.0005);
        assert_eq!(taxa_do_nome("A / B 0,3 % "), 0.003);
        assert_eq!((taxa_do_nome("X / Y"), taxa_do_nome("X%")), (0.003, 0.003));
        assert_eq!(simbolos("MEME / WETH 1%"), ("MEME".into(), "WETH".into()));
        assert_eq!(simbolos("MEME"), Default::default());
    }

    #[test]
    fn le_a_data() {
        let t = 1_793_707_200.0; // 03/11/2026, 12h UTC
        assert_eq!(segundos_de("2026-11-03T12:00:00Z"), Some(t));
        assert_eq!(segundos_de("2026-11-03T12:00:00.500000+00:00"), Some(t + 0.5));
        assert_eq!(segundos_de("2026-11-03T09:00:00-03:00"), Some(t));
        assert_eq!(segundos_de("ontem"), None);
    }

    #[test]
    fn volume_constante_ou_de_picos() {
        assert!(constancia(&[200_000.0; 30]).0);
        let picos: Vec<f64> = (0..30).map(|i| if i % 9 == 0 { 2e6 } else { 1e4 }).collect();
        assert!(!constancia(&picos).0);
        assert_eq!(constancia(&[1.0; 5]).1.dias, Some(5));
    }

    #[test]
    fn faixa_inteira() {
        assert_eq!(fator_lp(1.0), 1.0);
        assert!((fator_lp(4.0) - 0.8).abs() < 1e-12 && fator_lp(0.0) == 0.0);
        assert!((custo_troca(100.0, 0.01, 1e6) - (50.0 * (0.012 + 50.0 / 1e6) + 0.05)).abs() < 1e-12);
    }
}
