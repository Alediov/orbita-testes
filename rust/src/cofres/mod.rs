//! Cofres da Hyperliquid no papel (tools/papel/cofres.py, onde as regras e as suposições estão explicadas): um depósito
//! fictício segue o retorno por cota do cofre, e cada versão escolhe os cofres por uma regra.

mod carteira;
mod dados;
mod escolha;
mod estado;
mod evolucao;
mod lider;
mod passado;
mod regra;
mod rodada;
mod saida;
mod simulacao;

pub use estado::Estado;
pub use rodada::{Entrada, Resultado, rodar};

use crate::conta::{Cdi, cdi_ano_da_serie};
use crate::tempo::DIA;

pub const HLP: &str = "0xdfc24b077bc1425ad1dea75bcb6f8158e10df303";

// a regra da escolha
const TVL_MIN: f64 = 100_000.0;
const IDADE_MIN_DIAS: i64 = 30;
const PARTE_LIDER_MIN: f64 = 0.05;
const QUEDA_MAX: f64 = 0.30;
const COMISSAO_PADRAO: f64 = 0.10;
const TRAVA_HLP: i64 = 4 * DIA;
const TRAVA: i64 = DIA;
/// Sai do cofre que caiu 15% do nosso topo nele.
const STOP: f64 = 0.15;
/// Quantos cofres a regra segue.
const SEGUIR: usize = 10;
/// Quantos cofres nas listas próprias (grandes, constância).
const N_LISTA: usize = 5;
const TVL_GRANDE: f64 = 1_000_000.0;
const HIST_DIAS: i64 = 180;
const HIST_A_CADA: i64 = 7 * DIA;
/// O CDI ao ano enquanto a série não chega.
const CDI_PADRAO: f64 = 0.149;

/// As listas próprias: (id, nome).
const LISTAS: [(&str, &str); 2] = [("grandes", "Só cofres grandes"), ("constancia", "Constância")];

/// Uma versão do teste.
struct Versao {
    id: &'static str,
    nome: &'static str,
    frase: &'static str,
    /// quantos cofres (0 = os que ele fixou)
    n: usize,
    grupo: &'static str,
    risco: &'static str,
    /// a parte no HLP, nas misturas
    no_hlp: Option<f64>,
}

const REGRA: &str = "Pela regra";
const OUTRAS: &str = "Outras escolhas";
const COM_HLP: &str = "Com o HLP";

#[rustfmt::skip]
const VERSOES: [Versao; 11] = [
    Versao { id: "top5", nome: "5 melhores", n: 5, grupo: REGRA, risco: "médio", no_hlp: None,
        frase: "Os 5 melhores cofres pela regra, com partes iguais; troca só quando um sai da lista." },
    Versao { id: "top10", nome: "10 melhores", n: 10, grupo: REGRA, risco: "médio", no_hlp: None,
        frase: "Os 10 melhores cofres pela regra, com partes iguais: mais espalhado." },
    Versao { id: "top5s", nome: "5 melhores com saída", n: 5, grupo: REGRA, risco: "médio", no_hlp: None,
        frase: "Os 5 melhores, mas sai de um cofre que cair 15% do topo (depois da trava) e põe o dinheiro no próximo." },
    Versao { id: "sinais", nome: "5 melhores com sinais", n: 5, grupo: REGRA, risco: "médio", no_hlp: None,
        frase: "Os 5 melhores, saindo na queda de 15% do topo e também quando o líder fica com menos de 5% do cofre, o TVL cai 30% em 7 dias ou o cofre fecha para depósitos." },
    Versao { id: "constancia", nome: "Constância", n: N_LISTA, grupo: OUTRAS, risco: "médio", no_hlp: None,
        frase: "Os 5 que mais renderam em 90 dias para o quanto oscilaram, sem os que fizeram mais da metade do lucro num dia só." },
    Versao { id: "grandes", nome: "Só cofres grandes", n: N_LISTA, grupo: OUTRAS, risco: "médio", no_hlp: None,
        frase: "Os 5 melhores pela regra entre os cofres com US$ 1 milhão ou mais." },
    Versao { id: "semana", nome: "Melhor da semana", n: 1, grupo: OUTRAS, risco: "alto", no_hlp: None,
        frase: "Toda segunda, troca para o cofre que mais rendeu na semana passada: mostra o custo de correr atrás." },
    Versao { id: "hlp", nome: "HLP", n: 1, grupo: COM_HLP, risco: "médio", no_hlp: None,
        frase: "Só o HLP, o cofre da própria corretora (faz mercado e liquidações; sem comissão; trava de 4 dias)." },
    Versao { id: "mix50", nome: "Metade HLP", n: 6, grupo: COM_HLP, risco: "médio", no_hlp: Some(0.5),
        frase: "50% no HLP e 50% nos 5 melhores; volta às partes certas toda segunda." },
    Versao { id: "mix25", nome: "Um quarto HLP", n: 6, grupo: COM_HLP, risco: "médio", no_hlp: Some(0.25),
        frase: "25% no HLP e 75% nos 5 melhores; volta às partes certas toda segunda." },
    Versao { id: "fixos", nome: "Os que você fixou", n: 0, grupo: "Seus", risco: "médio", no_hlp: None,
        frase: "Os cofres que você fixou no app, com partes iguais; não saem pela regra." },
];

/// A taxa do CDI ao ano, pela série.
fn cdi_ano(cdi: &Cdi) -> f64 {
    cdi_ano_da_serie(cdi, CDI_PADRAO)
}
