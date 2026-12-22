//! O que define um robô: a moeda, o mercado, a alavancagem e o jeito de operar com os números dele.

/// Alavancagem máxima dos robôs (regra do Alediov).
pub const ALAV_MAX: f64 = 3.0;
/// Grade com saída: fecha tudo quando a conta cai isto do melhor momento desde que a grade foi montada.
pub const SAIDA_QUEDA: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mercado {
    Vista,
    Perpetuo,
}

#[derive(Clone, Copy, Debug)]
pub struct Regras {
    pub mercado: Mercado,
    pub moeda: &'static str,
    pub alav: f64,
    pub jeito: Jeito,
}

#[derive(Clone, Copy, Debug)]
pub enum Jeito {
    Grade(Grade),
    Dca(Dca),
    /// compra mais a cada queda e vende tudo com lucro (a "martingale" dos robôs prontos)
    Protecao(Protecao),
    /// comprado, vendido ou fora, pelas velas de 1 h
    Sinal(Sinal),
    /// compra tudo no 1º dia
    Segurar,
}

/// Uma distância em volta do preço.
#[derive(Clone, Copy, Debug)]
pub enum Largura {
    Fixa(f64),
    /// tantas vezes a oscilação de um dia normal da última semana
    Oscilacoes(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recentra {
    Nunca,
    AoSair,
    TodaSegunda,
}

#[derive(Clone, Copy, Debug)]
pub struct Grade {
    pub largura: Largura,
    pub degraus: usize,
    pub recentra: Recentra,
    /// fecha tudo ao sair da grade ou com esta queda da conta
    pub saida: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Dca {
    pub partes: i64,
    pub cada: i64,
    /// só compra com esta queda da máxima de 7 dias
    pub queda: Option<f64>,
    /// o dinheiro que espera a vez fica na Aave
    pub caixa: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Protecao {
    pub passo: f64,
    pub compras: i64,
    /// cada compra é tantas vezes a anterior
    pub mult: f64,
    pub alvo: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Sinal {
    pub regra: Regra,
    pub lados: Lados,
    pub stop: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lados {
    SoCompra,
    Dois,
    /// os dois lados, trocados
    AoContrario,
}

#[derive(Clone, Copy, Debug)]
pub enum Regra {
    /// a média rápida acima da lenta
    Cruz {
        rapida: usize,
        lenta: usize,
    },
    /// passou a máxima das últimas horas
    Rompe {
        entra: usize,
        sai: SaiDoRompimento,
    },
    /// longe da média por uma fração do preço
    Faixa {
        media: usize,
        distancia: Largura,
    },
    /// longe da média em desvios; `filtro`: só compra acima da média destas horas
    Bandas {
        media: usize,
        desvios: f64,
        filtro: Option<usize>,
    },
    Rsi {
        periodo: usize,
        baixo: f64,
        alto: f64,
    },
    Ichimoku {
        tenkan: usize,
        kijun: usize,
    },
    Dmi {
        periodo: usize,
        adx: f64,
    },
    Vwap {
        janela: usize,
    },
    Kst {
        prazos: f64,
    },
    Chande {
        velas: usize,
        oscilacoes: f64,
        suaviza: usize,
    },
    Pivo {
        alvo: Pivo,
    },
    /// entra no cruzamento e sai só no alvo ou no stop
    MediasComAlvo {
        rapida: usize,
        lenta: usize,
        alvo: f64,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum SaiDoRompimento {
    /// abaixo da mínima das últimas horas
    Minima(usize),
    /// tantas oscilações diárias abaixo do melhor preço
    Movel(f64),
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)] // P e R2 são genes da Evolução, que vem no próximo passo
pub enum Pivo {
    P,
    R1,
    R2,
}

impl Regra {
    pub fn nome(&self) -> &'static str {
        match self {
            Regra::Cruz { .. } => "cruz",
            Regra::Rompe { .. } => "rompe",
            Regra::Faixa { .. } => "faixa",
            Regra::Bandas { .. } => "bandas",
            Regra::Rsi { .. } => "rsi",
            Regra::Ichimoku { .. } => "ichimoku",
            Regra::Dmi { .. } => "dmi",
            Regra::Vwap { .. } => "vwap",
            Regra::Kst { .. } => "kst",
            Regra::Chande { .. } => "chande",
            Regra::Pivo { .. } => "pivo",
            Regra::MediasComAlvo { .. } => "mmalvo",
        }
    }
}

impl Pivo {
    pub fn nome(self) -> &'static str {
        match self {
            Pivo::P => "P",
            Pivo::R1 => "R1",
            Pivo::R2 => "R2",
        }
    }
}

impl Regras {
    /// O robô guarda as velas de 1 h dos últimos dias.
    pub fn usa_horas(&self) -> bool {
        match self.jeito {
            Jeito::Sinal(_) => true,
            Jeito::Grade(g) => g.saida.is_some() || matches!(g.largura, Largura::Oscilacoes(_)),
            _ => false,
        }
    }

    pub fn so_na_queda(&self) -> bool {
        matches!(self.jeito, Jeito::Dca(Dca { queda: Some(_), .. }))
    }

    /// Precisa das velas de antes do começo.
    pub fn aquece(&self) -> bool {
        self.usa_horas() || self.so_na_queda()
    }

    /// Quantos dias de velas de 1 h antes do começo.
    pub fn dias_de_aquecer(&self) -> i64 {
        if matches!(self.jeito, Jeito::Sinal(_)) { AQUECER_SINAL } else { 7 }
    }
}

/// Os dias de aquecer dos robôs de sinal, os que mais precisam.
pub const AQUECER_SINAL: i64 = 9;
