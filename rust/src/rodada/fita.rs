//! A fita de uma rodada inteira do Python (`fita.DaRodada`): os arquivos de antes, o bitcoin, o CDI e, ao lado, a fita de
//! cada forma. Repetir a rodada numa pasta à parte tem de deixar os mesmos arquivos.

use super::{Cdi, Gastos, Log, Mundo, mercado, papel};
use crate::comparar::{Diferencas, comparar};
use crate::fita::{Fita, descomprimir};
use crate::fonte::{Erro, Resposta};
use crate::formas::{self, Pedido, Resultado};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// O fim do nome da fita de uma rodada inteira.
pub const FIM_DO_NOME: &str = "-rodada.json.gz";

#[derive(Deserialize)]
struct DaRodada {
    tipo: String,
    agora: i64,
    exemplo: bool,
    buscar_cdi: bool,
    #[serde(default)]
    formas_pedidas: Vec<String>,
    #[serde(default)]
    escolher: bool,
    btc: Option<Gravada<Vec<Value>>>,
    cdi: Option<Gravada<Cdi>>,
    formas: BTreeMap<String, DaForma>,
    /// nome → texto; os de depois, só os que mudaram
    antes: BTreeMap<String, String>,
    depois: BTreeMap<String, String>,
}

#[derive(Clone, Deserialize)]
struct Gravada<T> {
    args: Value,
    ok: Option<T>,
    erro: Option<String>,
}

impl<T> Gravada<T> {
    fn tirar(x: &mut Option<Self>, args: Value) -> Resposta<T> {
        let x = x.take().filter(|x| x.args == args).ok_or_else(|| Erro(format!("fora da fita: {args}")))?;
        x.ok.ok_or_else(|| Erro(x.erro.unwrap_or_default()))
    }
}

#[derive(Clone, Deserialize)]
struct DaForma {
    pedidos: usize,
    erro: Option<String>,
}

/// O mundo de uma rodada gravada.
struct Tocada<'a> {
    fita: &'a mut DaRodada,
    pasta: &'a Path,
    pedidos: usize,
    /// o que uma forma pediu a mais ou a menos
    sobras: Vec<String>,
}

impl Mundo for Tocada<'_> {
    fn bitcoin(&mut self, ini: i64, fim: i64) -> Resposta<Vec<Value>> {
        Gravada::tirar(&mut self.fita.btc, json!(["BTC", "1d", ini, fim]))
    }

    fn cdi(&mut self, de: &str, ate: &str) -> Resposta<Cdi> {
        Gravada::tirar(&mut self.fita.cdi, json!([de, ate]))
    }

    fn forma(&mut self, p: Pedido) -> Result<Resultado, Box<dyn Error>> {
        let feita = self.fita.formas.get(&p.forma).ok_or("fora da fita")?;
        if let Some(erro) = &feita.erro {
            return Err(erro.clone().into());
        }
        self.pedidos += feita.pedidos;
        let caminho = self.pasta.join(format!("{}.json.gz", p.forma));
        let mut fita = Fita::abrir(&caminho.to_string_lossy())?;
        let (mut toca, mut ponteiro) = fita.tocar();
        // o que vem da configuração está na fita; o resto é o que a rodada montou
        let dela = fita.pedido();
        let p = Pedido { fixos: dela.fixos, bdm: dela.bdm, chaves: dela.chaves, ..p };
        let r = formas::rodar(p, &mut toca, &mut ponteiro)?;
        self.sobras.extend(ponteiro.sobras());
        self.sobras.extend(toca.sobras());
        Ok(r)
    }

    fn gastos(&self) -> Gastos {
        Gastos { pedidos: self.pedidos, ..Default::default() }
    }
}

/// Uma pasta de rascunho, que some no fim.
struct Rascunho(PathBuf);

impl Rascunho {
    fn novo() -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let nome = format!("orbita-rodada-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let pasta = std::env::temp_dir().join(nome);
        fs::create_dir_all(&pasta)?;
        Ok(Rascunho(pasta))
    }
}

impl Drop for Rascunho {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn conferir(caminho: &str) -> Result<Diferencas, Box<dyn Error>> {
    let mut fita: DaRodada = serde_json::from_str(&descomprimir(caminho)?)?;
    let rascunho = Rascunho::novo()?;
    let pasta = rascunho.0.as_path();
    fita.antes.iter().try_for_each(|(nome, texto)| fs::write(pasta.join(nome), texto))?;
    let (agora, exemplo, buscar_cdi) = (fita.agora, fita.exemplo, fita.buscar_cdi);
    let (tipo, formas) = (std::mem::take(&mut fita.tipo), std::mem::take(&mut fita.formas_pedidas));
    let escolher = fita.escolher;
    let ao_lado = Path::new(caminho).parent().ok_or("a fita não está numa pasta")?;
    let mut mundo = Tocada { fita: &mut fita, pasta: ao_lado, pedidos: 0, sobras: vec![] };
    match tipo.as_str() {
        "papel" => {
            papel::rodar(papel::Entrada { pasta, agora, formas, exemplo, buscar_cdi }, &mut mundo, Log::default())?;
        }
        "mercado" => {
            let e = mercado::Entrada { pasta, agora, escolher, exemplo, buscar_cdi };
            mercado::rodar(e, &mut mundo, Log::default())?;
        }
        _ => return Err(format!("rodada desconhecida: {tipo:?}").into()),
    }
    let mut d = comparar("pedidos", &json!([]), &json!(mundo.sobras), false);
    let mut nomes: Vec<String> =
        fs::read_dir(pasta)?.map(|x| Ok(x?.file_name().to_string_lossy().into())).collect::<std::io::Result<_>>()?;
    nomes.extend(fita.depois.keys().filter(|n| !pasta.join(n).exists()).cloned());
    nomes.sort();
    for nome in nomes {
        let do_rust = fs::read_to_string(pasta.join(&nome)).unwrap_or_default();
        let do_python = fita.depois.get(&nome).or(fita.antes.get(&nome)).map_or("", String::as_str);
        if do_rust == do_python {
            d.iguais += 1;
        } else {
            d.somar(comparar(&nome, &legivel(&nome, do_python), &legivel(&nome, &do_rust), nome == "estado.json"));
        }
    }
    Ok(d)
}

/// Um arquivo sem o que muda de uma execução para outra: o tempo e os pedidos.
fn legivel(nome: &str, texto: &str) -> Value {
    if !nome.ends_with(".json") {
        let gastos = Regex::new(r"[\d.]+ s\b|\d+ pedidos|peso \d+").expect("expressão válida");
        // o Python escreve também a pilha de um erro
        let linhas = texto.lines().filter(|l| !l.starts_with("    "));
        return linhas.map(|l| gastos.replace_all(l, "#")).collect();
    }
    let mut x: Value = serde_json::from_str(texto).unwrap_or_default();
    let ultima = x.get_mut("rodadas").and_then(Value::as_array_mut).and_then(|l| l.last_mut());
    let sem_gastos = |r: &mut Value| {
        r.as_object_mut()
            .into_iter()
            .for_each(|r| r.retain(|k, _| !["pedidos", "peso", "segundos"].contains(&k.as_str())));
    };
    ultima.into_iter().for_each(sem_gastos);
    x.get_mut("rodada").into_iter().for_each(sem_gastos);
    x
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_o_tempo_e_os_pedidos_ficam_de_fora() {
        let x = legivel("x.json", r#"{"rodada":{"pedidos":3,"segundos":1.5,"erros":["a"]},"pedidos":7}"#);
        assert_eq!(x, json!({"rodada": {"erros": ["a"]}, "pedidos": 7}));
        let log = legivel("log.txt", "  cofres: ok (9 versões, 12 pedidos, 3.4 s)\n    File x\nfim: 3 pedidos, 8 s\n");
        assert_eq!(log, json!(["  cofres: ok (9 versões, #, #)", "fim: #, #"]));
    }
}
