//! O observatório: o preço de cada mercado encerrado nos dias antes do fim contra o que aconteceu. "A multidão acerta?"

use super::conta::por_tamanho;
use super::fontes::{Pontos, Rodada, itens, mercados};
use super::leitura::{Mercado, curta};
use crate::fonte::Casa;
use crate::num::{arred, arred_int, media};
use crate::tempo::{DIA, HORA, iso_utc};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Até quantos dias atrás, e quantos mercados guardados.
pub const DIAS: i64 = 180;
const MAX: usize = 3000;
const PULADOS_MAX: usize = 4000;
/// Históricos de preço pedidos por rodada.
const POR_RODADA: usize = 160;
const VOLUME_MIN: f64 = 5000.0;
const DURACAO_MIN: i64 = 2 * DIA;
/// Dias por pedido dos encerrados (janelas longas: HTTP 500 da Gamma), e pedidos por rodada em cada sentido.
const JANELA: i64 = 2;
const JANELAS: usize = 40;
const PAGINA: usize = 100;
/// Um ponto a cada 12 h.
const MINUTOS: i64 = 720;
/// Com menos mercados decididos, não dá para conferir o lado.
const CONFERE_MIN: usize = 8;
/// (id, nome, dias antes do fim)
const HORIZONTES: [(&str, &str, usize); 3] =
    [("24h", "1 dia antes", 1), ("7d", "7 dias antes", 7), ("30d", "30 dias antes", 30)];

/// Um mercado encerrado.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Encerrado {
    pub fim: i64,
    /// 1 = o lado 0 venceu
    pub o: i64,
    pub cat: String,
    q: String,
    #[serde(default)]
    pub vol: i64,
    /// o preço do lado 0 de 0 a 30 dias antes do fim, em milésimos (-1 = ainda não tinha)
    pub pts: Vec<i64>,
    /// o evento
    ev: String,
    /// o último preço, em milésimos
    ult: i64,
}

impl Encerrado {
    /// O preço do lado 0 `dias` antes do fim.
    pub fn preco(&self, dias: i64) -> Option<f64> {
        let p = *self.pts.get(usize::try_from(dias).ok()?)?;
        (p >= 0).then(|| p as f64 / 1000.0)
    }
}

pub type Encerrados = IndexMap<String, Encerrado>;

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Observatorio {
    pub mercados: Encerrados,
    pulados: Vec<String>,
    /// até onde os novos já foram lidos, e até onde os velhos
    novo: Option<i64>,
    velho: Option<i64>,
    /// mercados que acabam no mesmo instante, a pular na próxima página
    novo_pular: Option<usize>,
    velho_pular: Option<usize>,
    /// mercado → vezes sem o histórico
    falhas: IndexMap<String, i64>,
}

/// O intervalo de 95% de `k` em `n`.
fn wilson(k: i64, n: i64) -> Option<[f64; 2]> {
    const Z: f64 = 1.96;
    let (p, m) = (k as f64 / n as f64, n as f64);
    let den = 1.0 + Z * Z / m;
    let c = (p + Z * Z / (2.0 * m)) / den;
    let vao = Z * (p * (1.0 - p) / m + Z * Z / (4.0 * m * m)).sqrt() / den;
    (n > 0).then(|| [arred((c - vao).max(0.0), 4), arred((c + vao).min(1.0), 4)])
}

/// O preço de 0 a 30 dias antes do fim.
fn pontos_diarios(pts: &Pontos, fim: i64) -> Vec<i64> {
    let em = |t| pts.iter().rfind(|x| x.0 <= t).map_or(-1, |x| arred_int(x.1 * 1000.0));
    (0..=30).map(|k| em(fim - k * DIA)).collect()
}

/// Um mercado por evento (o de maior volume): as linhas de um mesmo jogo e os candidatos de uma mesma eleição andam
/// juntos.
pub fn um_por_evento(todos: &Encerrados) -> IndexMap<&str, &Encerrado> {
    let mut por: IndexMap<&str, (&str, &Encerrado)> = IndexMap::new();
    for (k, m) in todos {
        let dele = por.entry(if m.ev.is_empty() { k } else { &m.ev }).or_insert((k, m));
        if m.vol > dele.1.vol {
            *dele = (k, m);
        }
    }
    por.into_values().collect()
}

/// O que a leitura de um mercado deu.
enum Lido {
    Sim,
    /// a rodada acabou, ou o histórico não veio: continua daqui na próxima
    Pare,
}

/// Para que lado a busca anda no tempo.
#[derive(Clone, Copy, PartialEq)]
enum Sentido {
    Novos,
    Velhos,
}

impl Observatorio {
    /// Os encerrados novos e, para trás, até 180 dias. Devolve o andamento.
    pub fn coletar(&mut self, r: &mut Rodada) -> Value {
        let limite = r.agora - DIAS * DIA;
        let novo = *self.novo.get_or_insert(r.agora - 2 * DIA);
        self.velho.get_or_insert(novo);
        let (mut feitos, mut listados) = (0, 0);
        for sentido in [Sentido::Novos, Sentido::Velhos] {
            for _ in 0..JANELAS {
                match self.janela(r, sentido, limite, &mut feitos) {
                    Some((quantos, continua)) => {
                        listados += quantos;
                        if !continua {
                            break;
                        }
                    }
                    None => break,
                }
            }
        }
        self.limitar(limite);
        let velho = self.velho.unwrap_or(r.agora);
        json!({"lidosAgora": feitos, "listados": listados,
               "alcancouDias": arred((r.agora - velho) as f64 / DIA as f64, 1), "meta": DIAS})
    }

    /// Uma janela de dias: quantos mercados vieram e se é para continuar. None se não há o que ou como ler.
    fn janela(&mut self, r: &mut Rodada, sentido: Sentido, limite: i64, feitos: &mut usize) -> Option<(usize, bool)> {
        let novos = sentido == Sentido::Novos;
        let (daqui, pular) = if novos { (self.novo?, self.novo_pular) } else { (self.velho?, self.velho_pular) };
        let pular = pular.unwrap_or(0);
        // cheio: um mais velho entraria e sairia logo depois, no limite de tamanho
        if !novos && (self.mercados.len() >= MAX || daqui <= limite) {
            return None;
        }
        if !r.da_tempo(60.0) || *feitos >= POR_RODADA || (novos && daqui >= r.agora) {
            return None;
        }
        let ponta = if novos { r.agora.min(daqui + JANELA * DIA) } else { limite.max(daqui - JANELA * DIA) };
        let (quantos, mut lista) = pedir(r, daqui.min(ponta), daqui.max(ponta), novos, pular)?;
        lista.sort_by_key(|x| if novos { x.0 } else { -x.0 });
        let (mut chegou, mut inteira) = (daqui, true);
        for (fim, m) in &lista {
            if let Lido::Pare = self.processar(r, m, *fim, feitos) {
                inteira = false;
                break;
            }
            chegou = if novos { chegou.max(*fim) } else { chegou.min(*fim) };
        }
        // mais de uma página acabando no mesmo instante: a próxima pula os já vistos
        let parou = inteira && quantos >= PAGINA && chegou == daqui;
        let pular = if parou { pular + quantos } else { 0 };
        let chegou = if inteira && quantos < PAGINA { ponta } else { chegou };
        if novos {
            (self.novo, self.novo_pular) = (Some(chegou), Some(pular));
        } else {
            (self.velho, self.velho_pular) = (Some(chegou), Some(pular));
        }
        Some((quantos, inteira))
    }

    fn processar(&mut self, r: &mut Rodada, m: &Mercado, fim: i64, feitos: &mut usize) -> Lido {
        if self.mercados.contains_key(&m.id) || self.pulados.contains(&m.id) {
            return Lido::Sim;
        }
        let durou = m.inicio.filter(|t| *t != 0).map_or(0, |ini| fim - ini);
        let Some(venceu) = m.resultado.filter(|x| *x != 0.5 && durou >= DURACAO_MIN && m.volume >= VOLUME_MIN) else {
            self.pulados.push(m.id.clone());
            return Lido::Sim;
        };
        if *feitos >= POR_RODADA || !r.da_tempo(45.0) {
            return Lido::Pare;
        }
        *feitos += 1;
        let ate = fim.max(m.fechou.unwrap_or(0)) + 2 * HORA;
        let Some(pts) = r.historico(&m.tokens[0], fim - 31 * DIA, ate, MINUTOS) else {
            // o mesmo mercado falhando duas vezes, com a fonte respondendo aos outros, é pulado
            if r.desistiu_do_historico() {
                return Lido::Pare;
            }
            let vezes = self.falhas.entry(m.id.clone()).or_default();
            *vezes += 1;
            if *vezes < 2 {
                return Lido::Pare;
            }
            self.falhas.shift_remove(&m.id);
            self.pulados.push(m.id.clone());
            r.anotar(format!("sem o histórico de preços do mercado {} duas vezes: pulado", m.id));
            return Lido::Sim;
        };
        let Some(ultimo) = pts.last() else {
            self.pulados.push(m.id.clone());
            return Lido::Sim;
        };
        let novo = Encerrado {
            fim,
            o: venceu as i64,
            cat: m.categoria.into(),
            q: curta(&m.pergunta, 80),
            vol: arred_int(m.volume),
            ult: arred_int(ultimo.1 * 1000.0),
            pts: pontos_diarios(&pts, fim),
            ev: if m.evento.is_empty() { &m.id } else { &m.evento }.clone(),
        };
        self.mercados.insert(m.id.clone(), novo);
        Lido::Sim
    }

    /// Fica com os mais novos (e a busca para trás recomeça de onde o limite cortou).
    fn limitar(&mut self, limite: i64) {
        if self.mercados.len() > MAX {
            let mut por_fim: Vec<(i64, String)> = self.mercados.iter().map(|(k, m)| (m.fim, k.clone())).collect();
            por_fim.sort_by_key(|x| x.0);
            for (_, k) in &por_fim[..por_fim.len() - MAX] {
                self.mercados.shift_remove(k);
            }
            self.velho = self.velho.max(por_fim.get(por_fim.len() - MAX).map(|x| x.0));
            self.velho_pular = Some(0);
        }
        self.mercados.retain(|_, m| m.fim >= limite);
        self.pulados.drain(..self.pulados.len().saturating_sub(PULADOS_MAX));
    }

    /// O bloco `calibracao` da saída.
    pub fn json(&self, unicos: &IndexMap<&str, &Encerrado>, andamento: Value, r: &mut Rodada) -> Value {
        let lado = conferir_lado(unicos.values().copied());
        if let Some((n, ok, _)) = lado.filter(|x| x.2 < 0.6) {
            r.anotar(format!("AVISO: só {ok} de {n} últimos preços concordam com o resultado (lado trocado?)"));
        }
        let mut categorias: IndexMap<&str, i64> = IndexMap::new();
        self.mercados.values().for_each(|m| *categorias.entry(&m.cat).or_default() += 1);
        let fins = || self.mercados.values().map(|m| m.fim);
        let horizontes: Vec<Value> = HORIZONTES.iter().map(|h| horizonte(h, unicos.values().copied())).collect();
        let faixas = horizontes[0]["faixas"].clone();
        let mut out = json!({
            "mercados": self.mercados.len(), "eventos": unicos.len(),
            "conferenciaLado": lado.map(|(n, ok, fracao)| {
                json!({"n": n, "concordam": ok, "fracao": fracao, "corte": [0.1, 0.9]})
            }),
            "horizontes": horizontes, "desde": fins().min(), "ate": fins().max(),
            "porCategoria": por_tamanho(categorias), "andamento": andamento,
            "criterio": {"volumeMin": VOLUME_MIN, "duracaoMinDias": DURACAO_MIN / DIA, "dias": DIAS},
            "nota": "O preço do 1º lado (o “Sim”, ou o 1º nome nos mercados de times e pessoas; histórico de 12 em 12 h) antes do fim × o que aconteceu, nos mercados de dois lados encerrados com resultado (os anulados ficam de fora), um por evento (o de maior volume): as linhas de um mesmo jogo andam juntas.",
        });
        if faixas.as_array().is_some_and(|l| l.iter().any(|f| f["n"] != 0)) {
            let az = &faixas[0];
            out["azarao"] = json!({"previsto": az["previsto"], "real": az["real"], "n": az["n"], "ic": az["ic"]});
        }
        out
    }
}

/// Uma página dos encerrados entre dois instantes: quantos vieram e os que dá para ler, com o fim de cada um.
fn pedir(r: &mut Rodada, de: i64, ate: i64, novos: bool, pular: usize) -> Option<(usize, Vec<(i64, Mercado)>)> {
    let pagina = if pular > 0 { format!("&offset={pular}") } else { String::new() };
    let q = format!(
        "/markets?closed=true&end_date_min={}&end_date_max={}&volume_num_min={VOLUME_MIN}&order=endDate&ascending={novos}&limit={PAGINA}{pagina}",
        iso_utc(de),
        iso_utc(ate)
    );
    let Some(resposta) = r.pedir(Casa::Gamma, &q, "gamma /markets (encerrados)", true) else {
        r.anotar(format!("o pedido dos encerrados que falhou: {q}"));
        return None;
    };
    let quantos = itens(&resposta, &["data", "markets"]).len();
    Some((quantos, mercados(&resposta).filter_map(|m| Some((m.fim?, m))).collect()))
}

/// O lado lido é o mesmo do resultado? Dos mercados com o último preço decidido (≤ 10% ou ≥ 90%), quantos concordam com
/// o resultado: (quantos, concordam, fração). Com o lado trocado, quase nenhum.
fn conferir_lado<'a>(unicos: impl Iterator<Item = &'a Encerrado>) -> Option<(usize, usize, f64)> {
    let decididos: Vec<&Encerrado> = unicos.filter(|m| (0..=100).contains(&m.ult) || m.ult >= 900).collect();
    let ok = decididos.iter().filter(|m| (m.ult > 500) == (m.o == 1)).count();
    let n = decididos.len();
    (n >= CONFERE_MIN).then(|| (n, ok, arred(ok as f64 / n as f64, 4)))
}

/// As faixas de 10 pontos (a frequência real × o preço) e o Brier por categoria, `dias` antes do fim.
fn horizonte<'a>((id, nome, dias): &(&str, &str, usize), unicos: impl Iterator<Item = &'a Encerrado>) -> Value {
    let mut faixas = [(0_i64, 0.0, 0_i64); 10]; // quantos, a soma dos preços, quantos aconteceram
    let (mut erros, mut categorias) = (vec![], IndexMap::<&str, (i64, f64)>::new());
    for m in unicos {
        let Some(p) = m.preco(*dias as i64) else { continue };
        let f = &mut faixas[((p * 10.0) as usize).min(9)];
        f.0 += 1;
        f.1 += p;
        f.2 += m.o;
        let e = crate::num::pot(p - m.o as f64, 2.0);
        erros.push(e);
        let c = categorias.entry(&m.cat).or_default();
        c.0 += 1;
        c.1 += e;
    }
    let mut categorias: Vec<_> = categorias.into_iter().collect();
    categorias.sort_by_key(|x| -x.1.0);
    let faixa = |(i, (n, soma, sim)): (usize, (i64, f64, i64))| {
        let por = |x: f64| (n > 0).then(|| arred(x / n as f64, 4));
        json!({"de": i as f64 / 10.0, "ate": (i + 1) as f64 / 10.0, "n": n, "previsto": por(soma),
               "real": por(sim as f64), "sim": sim, "ic": wilson(sim, n)})
    };
    let categoria = |(c, (n, e)): (&str, (i64, f64))| json!({"cat": c, "n": n, "brier": arred(e / n as f64, 4)});
    json!({"id": id, "nome": nome, "dias": dias, "n": erros.len(),
           "brier": (!erros.is_empty()).then(|| arred(media(&erros), 4)),
           "faixas": faixas.into_iter().enumerate().map(faixa).collect::<Vec<_>>(),
           "porCategoria": categorias.into_iter().map(categoria).collect::<Vec<_>>()})
}

#[cfg(test)]
pub mod testes {
    use super::*;

    pub fn encerrado(fim: i64, preco: i64, o: i64, cat: &str, vol: i64, ev: &str) -> Encerrado {
        let (cat, ev, q) = (cat.into(), ev.into(), String::new());
        Encerrado { fim, o, cat, q, vol, pts: vec![preco; 31], ev, ult: preco }
    }

    #[test]
    fn faixas_e_brier() {
        let ms: Vec<Encerrado> = (0..100)
            .map(|i| encerrado(0, 850, i64::from(i < 80), if i % 2 == 0 { "Cripto" } else { "Política" }, 1, "x"))
            .collect();
        let h = horizonte(&HORIZONTES[0], ms.iter());
        let f = &h["faixas"][8];
        assert_eq!((&f["n"], &f["sim"], &f["real"]), (&json!(100), &json!(80), &json!(0.8)));
        assert!(f["ic"][0].as_f64() < Some(0.8) && f["ic"][1].as_f64() > Some(0.8));
        assert_eq!(h["brier"], json!(arred(0.8 * 0.0225 + 0.2 * 0.7225, 4)));
        assert_eq!(h["porCategoria"].as_array().unwrap().len(), 2);
        assert_eq!(wilson(0, 0), None);
    }

    #[test]
    fn um_mercado_por_evento_e_o_lado() {
        let ev = |i: i64| if i < 5 { "j1".into() } else { i.to_string() };
        let ms: Encerrados = (0..12).map(|i| (format!("m{i}"), encerrado(0, 990, 1, "Esportes", i, &ev(i)))).collect();
        let u = um_por_evento(&ms);
        assert!(u.len() == 8 && u.contains_key("m4") && !u.contains_key("m0"));
        assert_eq!(conferir_lado(u.values().copied()), Some((8, 8, 1.0)));
        assert_eq!(conferir_lado(u.values().copied().take(7)), None);
    }

    #[test]
    fn cheio_corta_os_mais_velhos() {
        let todos = (0..MAX as i64 + 5).map(|i| (i.to_string(), encerrado(1000 + i, 500, 1, "Outros", 1, "")));
        let mut x =
            Observatorio { mercados: todos.collect(), velho: Some(10), velho_pular: Some(3), ..Default::default() };
        x.limitar(0);
        assert_eq!((x.mercados.len(), x.velho, x.velho_pular), (MAX, Some(1005), Some(0)));
        assert!(!x.mercados.contains_key("4") && x.mercados.contains_key("5"));
    }
}
