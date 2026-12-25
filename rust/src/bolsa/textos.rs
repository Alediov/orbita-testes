//! As versões e os textos da Bolsa que o app mostra.

use crate::robos::regras::{Jeito, Lados, Mercado, Regra, Regras, SaiDoRompimento, Sinal};
use crate::robos::textos::Versao;

pub const OURO: &str = "xyz:GOLD";
pub const SP500: &str = "xyz:SP500";
pub const NASDAQ: &str = "xyz:XYZ100";
pub const NVIDIA: &str = "xyz:NVDA";
pub const TESLA: &str = "xyz:TSLA";

const fn perpetuo(moeda: &'static str, jeito: Jeito) -> Regras {
    Regras { mercado: Mercado::Perpetuo, moeda, alav: 1.0, jeito }
}

/// O rompimento de 7 dias dos Robôs (`trompe`).
const fn rompimento(moeda: &'static str) -> Regras {
    let regra = Regra::Rompe { entra: 168, sai: SaiDoRompimento::Minima(72) };
    perpetuo(moeda, Jeito::Sinal(Sinal { regra, lados: Lados::SoCompra, stop: None }))
}

/// As médias de 1 e 5 dias dos Robôs (`tcruz`).
const fn medias(moeda: &'static str) -> Regras {
    let regra = Regra::Cruz { rapida: 24, lenta: 120 };
    perpetuo(moeda, Jeito::Sinal(Sinal { regra, lados: Lados::SoCompra, stop: None }))
}

const fn segurar(moeda: &'static str) -> Regras {
    perpetuo(moeda, Jeito::Segurar)
}

const ROMPE: &str = "Rompimento de 7 dias";
const MEDIAS: &str = "Médias de 1 e 5 dias";
const FECHADA: &str = "Sem decidir no fim de semana";
const REGUA: &str = "Referência";

/// As que só decidem com a bolsa de verdade aberta.
pub const ESPERAM_ABRIR: [&str; 2] = ["orompeS", "nrompeS"];

#[rustfmt::skip]
pub const VERSOES: [Versao; 19] = [
    Versao { id: "orompe", nome: "Ouro: rompimento de 7 dias", risco: "médio", grupo: ROMPE, regras: rompimento(OURO),
        frase: "Compra ouro quando o preço passa a máxima dos últimos 7 dias e vende quando perde a mínima dos últimos 3: a mesma regra que faz com o bitcoin nos Robôs." },
    Versao { id: "srompe", nome: "S&P 500: rompimento de 7 dias", risco: "médio", grupo: ROMPE, regras: rompimento(SP500),
        frase: "A mesma regra no S&P 500, o índice das 500 maiores empresas dos Estados Unidos." },
    Versao { id: "nrompe", nome: "Nasdaq: rompimento de 7 dias", risco: "médio", grupo: ROMPE, regras: rompimento(NASDAQ),
        frase: "A mesma regra num índice de 100 grandes empresas americanas, quase todas de tecnologia (parecido com o Nasdaq 100)." },
    Versao { id: "nvrompe", nome: "Nvidia: rompimento de 7 dias", risco: "alto", grupo: ROMPE, regras: rompimento(NVIDIA),
        frase: "A mesma regra numa ação só, a da Nvidia: sobe e desce bem mais que um índice." },
    Versao { id: "tsrompe", nome: "Tesla: rompimento de 7 dias", risco: "alto", grupo: ROMPE, regras: rompimento(TESLA),
        frase: "A mesma regra na ação da Tesla, uma das que mais balançam entre as grandes." },
    Versao { id: "ocruz", nome: "Ouro: médias de 1 e 5 dias", risco: "médio", grupo: MEDIAS, regras: medias(OURO),
        frase: "Fica comprado em ouro enquanto a média de 1 dia está acima da de 5 dias e sai quando ela cruza para baixo." },
    Versao { id: "scruz", nome: "S&P 500: médias de 1 e 5 dias", risco: "médio", grupo: MEDIAS, regras: medias(SP500),
        frase: "As médias de 1 e 5 dias no S&P 500." },
    Versao { id: "ncruz", nome: "Nasdaq: médias de 1 e 5 dias", risco: "médio", grupo: MEDIAS, regras: medias(NASDAQ),
        frase: "As médias de 1 e 5 dias no índice das 100 grandes de tecnologia." },
    Versao { id: "nvcruz", nome: "Nvidia: médias de 1 e 5 dias", risco: "alto", grupo: MEDIAS, regras: medias(NVIDIA),
        frase: "As médias de 1 e 5 dias na ação da Nvidia." },
    Versao { id: "tscruz", nome: "Tesla: médias de 1 e 5 dias", risco: "alto", grupo: MEDIAS, regras: medias(TESLA),
        frase: "As médias de 1 e 5 dias na ação da Tesla." },
    Versao { id: "orompeS", nome: "Ouro: rompimento, sem decidir no fim de semana", risco: "médio", grupo: FECHADA, regras: rompimento(OURO),
        frase: "O rompimento de 7 dias no ouro, mas não compra nem vende de sexta à noite a domingo à noite, quando a bolsa de verdade está fechada e há poucas ordens." },
    Versao { id: "nrompeS", nome: "Nasdaq: rompimento, sem decidir no fim de semana", risco: "médio", grupo: FECHADA, regras: rompimento(NASDAQ),
        frase: "O rompimento de 7 dias no Nasdaq, sem comprar nem vender com a bolsa fechada: mostra se os preços do fim de semana atrapalham." },
    Versao { id: "ouro", nome: "Só segurar ouro", risco: "médio", grupo: REGUA, regras: segurar(OURO),
        frase: "Régua: compra US$ 1.000 de ouro no primeiro dia e só segura, pagando o financiamento de hora em hora." },
    Versao { id: "sp500", nome: "Só segurar S&P 500", risco: "médio", grupo: REGUA, regras: segurar(SP500),
        frase: "Régua: compra US$ 1.000 do S&P 500 no primeiro dia e só segura." },
    Versao { id: "nasdaq", nome: "Só segurar Nasdaq", risco: "médio", grupo: REGUA, regras: segurar(NASDAQ),
        frase: "Régua: compra US$ 1.000 do índice das 100 grandes de tecnologia no primeiro dia e só segura." },
    Versao { id: "nvidia", nome: "Só segurar Nvidia", risco: "alto", grupo: REGUA, regras: segurar(NVIDIA),
        frase: "Régua: compra US$ 1.000 da Nvidia no primeiro dia e só segura." },
    Versao { id: "tesla", nome: "Só segurar Tesla", risco: "alto", grupo: REGUA, regras: segurar(TESLA),
        frase: "Régua: compra US$ 1.000 da Tesla no primeiro dia e só segura." },
    Versao { id: "btcseg", nome: "Só segurar BTC no perpétuo", risco: "alto", grupo: REGUA, regras: segurar("BTC"),
        frase: "Régua: o bitcoin do mesmo jeito que o ouro e os índices, para as misturas e a comparação." },
    Versao { id: "btcrompe", nome: "BTC no perpétuo: rompimento de 7 dias", risco: "alto", grupo: REGUA, regras: rompimento("BTC"),
        frase: "Régua: o rompimento de 7 dias no bitcoin, pago do mesmo jeito que o do ouro e o dos índices." },
];

/// Contas que dividem o dinheiro entre três das de cima.
pub struct Mistura {
    pub id: &'static str,
    pub nome: &'static str,
    pub frase: &'static str,
    pub partes: [&'static str; 3],
}

pub const MISTURAS: [Mistura; 2] = [
    Mistura {
        id: "mixseg",
        nome: "Ouro, Nasdaq e bitcoin, segurando",
        frase: "Um terço em cada um. Toda segunda volta a um terço: vende um pouco do que subiu e compra do que ficou para trás.",
        partes: ["ouro", "nasdaq", "btcseg"],
    },
    Mistura {
        id: "mixrompe",
        nome: "Ouro, Nasdaq e bitcoin, no rompimento",
        frase: "Um terço em cada um, e cada parte só fica comprada depois de passar a máxima de 7 dias: o que não está subindo espera em dólar.",
        partes: ["orompe", "nrompe", "btcrompe"],
    },
];
pub const GRUPO_MISTURA: &str = "Mistura";

pub const FRASE: &str =
    "Ouro, índices e ações que rodam 24 horas por dia na Hyperliquid, com as regras que já testamos no bitcoin.";
pub const COMO_FUNCIONA: [&str; 7] = [
    "São contratos que acompanham o preço do ouro, do S&P 500, de um índice parecido com o Nasdaq 100, da Nvidia e da Tesla. Você não vira dono da ação nem do ouro: ganha ou perde a variação do preço, e não recebe dividendo.",
    "Quem fica comprado paga (ou recebe) um financiamento de hora em hora, que mantém o preço do contrato perto do preço de verdade. A lista de mercados mostra quanto isso dá por ano.",
    "Rompimento e médias são as mesmas regras de tendência dos Robôs. Se elas funcionam só no bitcoin, talvez tenha sido sorte; se funcionam também no ouro e nos índices, a ideia é mais forte.",
    "De sexta à noite a domingo à noite a bolsa de verdade está fechada. O contrato continua sendo negociado, mas com poucas ordens e um preço que é só o palpite de quem está ali. Por isso toda ordem dessas horas paga 3 vezes o deslize normal, e duas versões simplesmente não decidem nada nesse período.",
    "Mistura: um terço em ouro, um terço em Nasdaq e um terço em bitcoin, que costumam cair em momentos diferentes. Toda segunda volta a um terço de cada, pagando a troca.",
    "Taxas: estes mercados cobram o dobro da taxa normal da Hyperliquid (0,09% por ordem a mercado); os que estão no modo de crescimento cobram um décimo disso. O papel lê a cada rodada qual vale para cada um.",
    "Tudo com US$ 1.000 fictícios por versão e sem alavancagem. O teste no passado usa velas de 1 hora dos últimos 180 dias.",
];
pub const AVISOS: [&str; 5] = [
    "Quem criou estes mercados foi uma empresa (a trade.xyz) em cima da Hyperliquid: ela escolhe a fonte do preço e as regras, e um erro dela vale para todo mundo que está no contrato.",
    "Na volta da bolsa, no domingo à noite, o preço pode pular de uma vez para o de verdade.",
    "O teste no passado cobra a taxa de hoje em todos os dias; ela pode ter sido outra antes.",
    "São poucos meses de história, quase todos com ouro e bolsa numa mesma direção: um bom resultado aqui ainda não diz como a regra vai numa queda longa.",
    NOTA,
];
pub const NOTA: &str = "Teste no passado com velas de 1 hora, a taxa de hoje e 3 vezes o deslize com a bolsa fechada.";
