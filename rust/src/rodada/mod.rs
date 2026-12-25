//! Uma rodada inteira sobre a pasta de um ramo: o estado, as referências (o bitcoin e o CDI), os arquivos que o app lê, o
//! índice e o log em volta das formas.

pub mod fita;
pub mod intervalo;
pub mod mercado;
pub mod papel;
mod publicar;
pub mod real;

use crate::conta::Cdi;
use crate::fonte::{Resposta, inteiro, numero};
use crate::formas::{Pedido, Resultado};
use crate::num::{arred, pot};
use crate::tempo::{ano_mes_dia, dia_da_semana, dia_de, iso};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// O CDI ao ano enquanto a série não chega.
const CDI_PADRAO: f64 = 0.149;

/// De onde uma rodada tira o que não está na pasta: a internet ou a fita de uma rodada.
pub trait Mundo {
    /// As velas diárias do bitcoin.
    fn bitcoin(&mut self, ini: i64, fim: i64) -> Resposta<Vec<Value>>;
    /// A série 12 do Banco Central, de `de` até `ate` (dd/mm/aaaa).
    fn cdi(&mut self, de: &str, ate: &str) -> Resposta<Cdi>;
    /// Reais por dólar em cada dia útil, da série 1 do Banco Central. As rodadas gravadas antes de 25/12/2026 não têm.
    fn dolar(&mut self, _de: &str, _ate: &str) -> Resposta<BTreeMap<String, f64>> {
        Ok(BTreeMap::new())
    }
    /// A rodada de uma forma. O que ela lê da configuração e as chaves quem põe é o mundo.
    fn forma(&mut self, p: Pedido) -> Result<Resultado, Box<dyn Error>>;
    fn gastos(&self) -> Gastos;
}

/// Os pedidos feitos até agora, o peso deles no limite da corretora e os segundos desde o começo.
#[derive(Clone, Copy, Default)]
pub struct Gastos {
    pub pedidos: usize,
    pub peso: f64,
    pub segundos: f64,
}

impl Gastos {
    fn desde(self, antes: Gastos) -> Gastos {
        Gastos {
            pedidos: self.pedidos - antes.pedidos,
            peso: self.peso - antes.peso,
            segundos: self.segundos - antes.segundos,
        }
    }
}

/// O log da rodada.
#[derive(Default)]
pub struct Log {
    linhas: Vec<String>,
    /// escreve também na tela
    eco: bool,
}

impl Log {
    pub fn com_eco() -> Self {
        Log { eco: true, ..Default::default() }
    }

    fn nota(&mut self, texto: impl Into<String>) {
        let texto = texto.into();
        if self.eco {
            println!("{texto}");
        }
        self.linhas.push(texto);
    }

    /// Continua o arquivo, que guarda as últimas `guarda` linhas de antes.
    fn gravar(self, arquivo: &Path, guarda: usize) -> std::io::Result<()> {
        let antes = fs::read_to_string(arquivo).unwrap_or_default();
        let antes: Vec<&str> = antes.lines().collect();
        let ficam = antes[antes.len().saturating_sub(guarda)..].iter().copied();
        let linhas: Vec<&str> = ficam.chain(self.linhas.iter().map(String::as_str)).collect();
        fs::write(arquivo, linhas.join("\n") + "\n")
    }
}

/// O estado da rodada anterior (vazio se ainda não existe). Um arquivo que existe mas não abre, ou de outra `versao`, PARA
/// a rodada: seguir com o estado vazio recomeçaria todos os testes e apagaria o histórico, como em 18/12/2026.
pub fn ler_estado(arquivo: &Path, versao: Option<i64>) -> Result<Map<String, Value>, Box<dyn Error>> {
    let texto = match fs::read_to_string(arquivo) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Map::new()),
        lido => lido?,
    };
    let quem = arquivo.display();
    match serde_json::from_str(&texto) {
        Ok(Value::Object(d)) if !d.is_empty() => {
            if versao.is_some_and(|v| d.get("v").and_then(Value::as_i64) != Some(v)) {
                return Err(format!("{quem}: estado de outra versão").into());
            }
            Ok(d)
        }
        Ok(_) => Err(format!("{quem}: estado vazio ou inválido").into()),
        Err(e) => Err(format!("{quem}: {e}").into()),
    }
}

/// Num arquivo ao lado e depois no lugar: uma rodada interrompida não deixa o arquivo pela metade.
pub fn gravar(arquivo: &Path, dados: &impl serde::Serialize) -> Result<(), Box<dyn Error>> {
    let rascunho = arquivo.with_extension("tmp");
    fs::write(&rascunho, serde_json::to_vec(dados)?)?;
    Ok(fs::rename(rascunho, arquivo)?)
}

/// O fechamento de cada dia, das velas diárias.
fn fechamentos(velas: &[Value]) -> impl Iterator<Item = (String, f64)> {
    velas.iter().filter_map(|c| Some((dia_de(inteiro(&c["T"])?), numero(&c["c"])?)))
}

/// "21/12/2026"
fn data_br(d: i64) -> String {
    let (a, m, d) = ano_mes_dia(d);
    format!("{d:02}/{m:02}/{a:04}")
}

/// Índice diário do CDI (1 no 1º dia): a série do BC quando há; nos dias úteis depois dela, a taxa de agora.
pub fn indice_cdi(cdi: &Cdi, de: i64, ate: i64, ano: f64) -> Vec<(String, f64)> {
    let diaria = pot(1.0 + ano, 1.0 / 252.0) - 1.0;
    let ultimo = cdi.keys().next_back().map_or("", String::as_str);
    let mut v = 1.0;
    let ponto = |d: i64| {
        let (k, x) = (iso(d), arred(v, 6));
        match cdi.get(&k) {
            Some(taxa) => v *= 1.0 + taxa,
            None if dia_da_semana(d) < 5 && k.as_str() > ultimo => v *= 1.0 + diaria,
            None => {}
        }
        (k, x)
    };
    (de..=ate).map(ponto).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::ordinal;

    #[test]
    fn o_cdi_do_banco_central_e_depois_a_taxa() {
        let cdi = Cdi::from([("2026-12-17".to_string(), 0.01)]);
        let (de, ate) = (ordinal("2026-12-17"), ordinal("2026-12-21"));
        let x: Vec<f64> = indice_cdi(&cdi, de, ate, 0.149).into_iter().map(|p| p.1).collect();
        // quinta com a série, sexta com a taxa, sábado e domingo parados
        assert_eq!((x[0], x[1], x[3], x[4]), (1.0, 1.01, x[2], x[3]));
        assert!(x[2] > 1.01);
    }

    #[test]
    fn estado_que_nao_abre_para_a_rodada() {
        let pasta = std::env::temp_dir().join(format!("orbita-estado-{}", std::process::id()));
        fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("estado.json");
        assert!(ler_estado(&arquivo, Some(1)).unwrap().is_empty());
        for ruim in ["", "{}", "[]", "{\"v\":1", "{\"v\":2}"] {
            fs::write(&arquivo, ruim).unwrap();
            assert!(ler_estado(&arquivo, Some(1)).is_err(), "{ruim}");
        }
        gravar(&arquivo, &serde_json::json!({"v": 1})).unwrap();
        assert_eq!(ler_estado(&arquivo, Some(1)).unwrap().len(), 1);
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn o_log_guarda_so_as_ultimas() {
        let arquivo = std::env::temp_dir().join(format!("orbita-log-{}.txt", std::process::id()));
        for k in 0..5 {
            let mut log = Log::default();
            log.nota(format!("linha {k}"));
            log.gravar(&arquivo, 2).unwrap();
        }
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), "linha 2\nlinha 3\nlinha 4\n");
        fs::remove_file(arquivo).unwrap();
    }
}
