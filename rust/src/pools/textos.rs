//! As versões das pools e os textos que o app mostra.

use super::conta::{Largura, Regra};

/// Uma versão na lista; `{w}` na frase é a largura de agora.
pub struct Modelo {
    pub id: &'static str,
    pub nome: &'static str,
    pub largura: Largura,
    pub regra: Regra,
    pub risco: &'static str,
    pub frase: &'static str,
}

/// As do WETH/USDC do Uniswap, com a largura fixa.
pub const VERSOES: [Modelo; 16] = [
    Modelo {
        id: "r1",
        nome: "±1% · ao sair",
        largura: Largura::Fixa(0.01),
        regra: Regra::Sai,
        risco: "alto",
        frase: "Faixa de 1% para cada lado do preço; quando o preço sai, tira, troca e põe de novo em volta do preço novo.",
    },
    Modelo {
        id: "r1h",
        nome: "±1% · 1 h fora",
        largura: Largura::Fixa(0.01),
        regra: Regra::Hora,
        risco: "alto",
        frase: "A mesma faixa de 1%, mas só reposiciona depois de 1 hora fora (para não pagar à toa no vai e vem).",
    },
    Modelo {
        id: "r3",
        nome: "±3% · ao sair",
        largura: Largura::Fixa(0.03),
        regra: Regra::Sai,
        risco: "médio",
        frase: "Faixa de 3% para cada lado; reposiciona assim que o preço sai.",
    },
    Modelo {
        id: "r3h",
        nome: "±3% · 1 h fora",
        largura: Largura::Fixa(0.03),
        regra: Regra::Hora,
        risco: "médio",
        frase: "Faixa de 3% para cada lado; reposiciona depois de 1 hora fora.",
    },
    Modelo {
        id: "r10h",
        nome: "±10% · 1 h fora",
        largura: Largura::Fixa(0.1),
        regra: Regra::Hora,
        risco: "médio",
        frase: "Faixa larga, de 10% para cada lado: ganha menos por dólar e sai pouco; reposiciona depois de 1 hora fora.",
    },
    Modelo {
        id: "dia10",
        nome: "±10% · 1×/dia · reinveste",
        largura: Largura::Fixa(0.1),
        regra: Regra::Dia,
        risco: "médio",
        frase: "Como quem cuida da pool à mão: faixa de 10% para cada lado, olha uma vez por dia (meio-dia) e só reposiciona se estiver fora; toda semana põe as taxas ganhas de volta na posição.",
    },
    Modelo {
        id: "dia5",
        nome: "±5% · 1×/dia · reinveste",
        largura: Largura::Fixa(0.05),
        regra: Regra::Dia,
        risco: "médio",
        frase: "O mesmo cuidado à mão (uma olhada por dia, taxas de volta toda semana) com uma faixa de 5% para cada lado.",
    },
    Modelo {
        id: "esp3",
        nome: "±5% · espera 3 dias fora",
        largura: Largura::Fixa(0.05),
        regra: Regra::Espera3,
        risco: "médio",
        frase: "Como o Marinho ensina: faixa de 5%, olha uma vez por dia e, com o preço fora, espera 3 dias antes de mexer; se o preço está perto da faixa, nem mexe. Toda semana põe as taxas de volta.",
    },
    Modelo {
        id: "esp7",
        nome: "±5% · espera 7 dias fora",
        largura: Largura::Fixa(0.05),
        regra: Regra::Espera7,
        risco: "médio",
        frase: "O mesmo, esperando 7 dias com o preço fora antes de reposicionar.",
    },
    Modelo {
        id: "sobra",
        nome: "±5% · remonta com o que sobrou",
        largura: Largura::Fixa(0.05),
        regra: Regra::Sobra,
        risco: "médio",
        frase: "Com o preço fora há 3 dias, não vende na baixa: monta a faixa de novo logo do outro lado do preço, só com a moeda que sobrou (de propósito fora da faixa). Se o preço volta, vai trocando aos poucos e ganhando a taxa.",
    },
    Modelo {
        id: "taxas",
        nome: "±5% · remonta com as taxas",
        largura: Largura::Fixa(0.05),
        regra: Regra::Taxas,
        risco: "médio",
        frase: "Fora há 3 dias, usa as taxas ganhas como orçamento da perda: se a perda de remontar cabe nelas, remonta no centro; se não, vende no máximo 3% da moeda que sobrou e monta a faixa com o preço logo dentro. Põe as taxas de volta a cada 15 dias.",
    },
    Modelo {
        id: "krystal10",
        nome: "±10% · automático (Krystal)",
        largura: Largura::Fixa(0.1),
        regra: Regra::Krystal,
        risco: "médio",
        frase: "O auto rebalance da Krystal que o Marinho mostra: faixa de 10% para cada lado; com o preço fora há 1 hora, o robô da Krystal remonta a faixa em volta do preço, e uma vez por dia põe as taxas de volta (paga 0,01% da posição a cada remontagem e 2% das taxas reinvestidas).",
    },
    Modelo {
        id: "krystal5",
        nome: "±5% · automático (Krystal)",
        largura: Largura::Fixa(0.05),
        regra: Regra::Krystal,
        risco: "médio",
        frase: "O mesmo robô da Krystal com a faixa de 5% para cada lado: ganha mais por dólar e remonta mais vezes.",
    },
    Modelo {
        id: "cheia",
        nome: "Faixa cheia",
        largura: Largura::Cheia,
        regra: Regra::Nunca,
        risco: "médio",
        frase: "A faixa inteira, como nos pools antigos (v2): nunca sai, ganha bem menos por dólar e não precisa reposicionar.",
    },
    Modelo {
        id: "r3fixa",
        nome: "±3% sem reposicionar",
        largura: Largura::Fixa(0.03),
        regra: Regra::Nunca,
        risco: "médio",
        frase: "Faixa de 3% posta uma vez e deixada: quando o preço sai, para de ganhar e espera ele voltar.",
    },
    Modelo {
        id: "segurar",
        nome: "Segurar 50/50",
        largura: Largura::Cheia,
        regra: Regra::Segurar,
        risco: "médio",
        frase: "Referência sem pool: metade em ether e metade em dólar, parados. Mostra quanto do resultado é só o ether.",
    },
];

/// As dos outros pools: a largura é um múltiplo da oscilação diária do par.
pub const VERSOES_VOL: [Modelo; 11] = [
    Modelo {
        id: "est",
        nome: "Estreita · 1 h fora",
        largura: Largura::Oscilacao(1.0),
        regra: Regra::Hora,
        risco: "alto",
        frase: "Faixa do tamanho de um dia normal de oscilação do par (hoje ±{w}); reposiciona depois de 1 hora fora.",
    },
    Modelo {
        id: "med",
        nome: "Média · 1 h fora",
        largura: Largura::Oscilacao(3.0),
        regra: Regra::Hora,
        risco: "médio",
        frase: "Faixa de 3 dias normais de oscilação (hoje ±{w}); reposiciona depois de 1 hora fora.",
    },
    Modelo {
        id: "larga",
        nome: "Larga · 1 h fora",
        largura: Largura::Oscilacao(8.0),
        regra: Regra::Hora,
        risco: "médio",
        frase: "Faixa larga, de 8 dias de oscilação (hoje ±{w}): ganha menos por dólar e sai pouco.",
    },
    Modelo {
        id: "maoM",
        nome: "Média · 1×/dia · reinveste",
        largura: Largura::Oscilacao(3.0),
        regra: Regra::Dia,
        risco: "médio",
        frase: "Como quem cuida da pool à mão: faixa média (hoje ±{w}), olha uma vez por dia e só reposiciona se estiver fora; toda semana põe as taxas de volta.",
    },
    Modelo {
        id: "maoL",
        nome: "Larga · 1×/dia · reinveste",
        largura: Largura::Oscilacao(8.0),
        regra: Regra::Dia,
        risco: "médio",
        frase: "O mesmo cuidado à mão com a faixa larga (hoje ±{w}).",
    },
    Modelo {
        id: "esp3",
        nome: "Média · espera 3 dias fora",
        largura: Largura::Oscilacao(3.0),
        regra: Regra::Espera3,
        risco: "médio",
        frase: "Como o Marinho ensina: faixa média (hoje ±{w}), olha uma vez por dia e, com o preço fora, espera 3 dias antes de mexer; perto da faixa, nem mexe. Toda semana põe as taxas de volta.",
    },
    Modelo {
        id: "esp7",
        nome: "Média · espera 7 dias fora",
        largura: Largura::Oscilacao(3.0),
        regra: Regra::Espera7,
        risco: "médio",
        frase: "O mesmo, esperando 7 dias com o preço fora (faixa de hoje ±{w}).",
    },
    Modelo {
        id: "sobra",
        nome: "Média · remonta com o que sobrou",
        largura: Largura::Oscilacao(3.0),
        regra: Regra::Sobra,
        risco: "médio",
        frase: "Fora há 3 dias, não vende na baixa: monta a faixa (hoje ±{w}) logo do outro lado do preço, só com a moeda que sobrou.",
    },
    Modelo {
        id: "taxas",
        nome: "Média · remonta com as taxas",
        largura: Largura::Oscilacao(3.0),
        regra: Regra::Taxas,
        risco: "médio",
        frase: "Fora há 3 dias, usa as taxas ganhas como orçamento da perda: se cabe, remonta no centro (hoje ±{w}); se não, vende no máximo 3% da moeda que sobrou e monta a faixa com o preço logo dentro.",
    },
    Modelo {
        id: "cheia",
        nome: "Faixa cheia",
        largura: Largura::Cheia,
        regra: Regra::Nunca,
        risco: "médio",
        frase: "A faixa inteira: nunca sai, ganha bem menos por dólar e não precisa reposicionar.",
    },
    Modelo {
        id: "segurar",
        nome: "Segurar 50/50",
        largura: Largura::Cheia,
        regra: Regra::Segurar,
        risco: "médio",
        frase: "Referência sem pool: metade em cada moeda do par, paradas.",
    },
];

pub const FRASE: &str = "Empresta as duas moedas de um par para quem troca uma pela outra e ganha uma taxa de cada troca; numa faixa estreita ganha mais, mas quando o preço sai dela para de ganhar e fica na moeda que caiu.";

/// Como funciona, um parágrafo por item.
pub const COMO_FUNCIONA: [&str; 6] = [
    "Num pool da rede Base, quem troca uma moeda pela outra paga uma pequena taxa (0,01% a 0,3%) para quem pôs as duas moedas lá. A posição escolhe uma faixa de preço: só ganha enquanto o preço está dentro dela, e quanto mais estreita, mais taxa por dólar.",
    "Quando o preço sobe, a posição vai vendendo a moeda que sobe; quando cai, vai comprando. Saindo da faixa, fica toda na moeda que perdeu valor: a diferença para quem só segurou as duas moedas é a perda impermanente.",
    "Reposicionar é tirar a posição, trocar para a proporção certa e pôr de novo em volta do preço novo: custa a taxa da troca e o gás das transações, e torna a perda definitiva.",
    "São cinco pools: ether × dólar (Uniswap e Aerodrome), bitcoin × dólar, ether × bitcoin (que andam juntos) e um par de dólares estáveis. Nos pools novos, a largura da faixa segue a oscilação de cada par: o que é estreito para o ether seria largo demais para dois dólares.",
    "No Aerodrome dá para escolher: deixar a posição solta e ganhar as taxas das trocas, ou pô-la no gauge e ganhar AERO (a moeda do Aerodrome) no lugar das taxas. O papel faz os dois e vende o AERO uma vez por dia.",
    "O papel usa cada troca de verdade dos pools (lidas na rede Base): a taxa e o valor da posição saem exatos pela matemática do pool, e o gás é medido a cada rodada.",
];

/// O que o papel não vê.
pub const AVISOS: [&str; 7] = [
    "Robôs de liquidez relâmpago entram só no bloco de uma troca grande e levam boa parte da taxa dela; o papel conta a taxa como se só existissem as posições paradas.",
    "Boa parte das trocas vem de arbitradores, que trocam quando o preço do pool está atrasado em relação às corretoras: a posição ganha a taxa, mas troca no preço velho (o papel mostra isso no resultado, não em separado).",
    "O papel reposiciona exatamente na troca em que a regra manda; um robô de verdade chega alguns blocos depois.",
    "No gauge do Aerodrome, o AERO é dividido com quem mais estiver em stake; o papel só vê quanto há em stake a cada rodada e supõe o mesmo entre elas. O preço do AERO pode cair muito: o papel vende todo dia pelo preço lido na rodada.",
    "Erro no contrato, um problema na ponte da Base ou um dólar digital (USDC, USDT) descolar podem levar o dinheiro; nada disso aparece no papel.",
    "O teste no passado só vai até uns 28 dias antes do começo de cada pool: o RPC gratuito não guarda mais que isso.",
    "Pôr dinheiro na Base exige carteira própria, ponte e um pouco de ether para o gás; o papel começa com o dinheiro já lá.",
];

pub const FRASE_EVOLUCAO: &str = "Faixas de pool que evoluem: toda semana as piores regras saem, as melhores se cruzam e, às vezes, um gene muda. Só no papel.";

/// Os da Evolução.
pub const AVISOS_EVOLUCAO: [&str; 4] = [
    "Só no papel: nenhuma carteira, nenhum depósito.",
    "Aproximado: as contas são refeitas pelo caminho do preço de cada hora (abertura, mínima, máxima, fechamento e o vai e vem em pedaços de 0,1%), não troca a troca.",
    "O laboratório só tem os dias que o RPC grátis guarda (28) mais os que vão passando.",
    "O controle é a versão ±3% · 1 h fora do WETH/USDC refeita por este simulador (não bate centavo a centavo com a da forma).",
];

/// O filtro e as contas das arrojadas.
pub const COMO_FUNCIONAM_AS_ARROJADAS: [&str; 4] = [
    "Pools arrojadas: pares com uma moeda pequena, que pagam muito de taxa (100% ao ano ou mais) porque a moeda oscila e é muito trocada. O risco é a moeda despencar (perda impermanente) ou ser golpe.",
    "O filtro do Marinho (Canal do Marinho, 04/11/2026): volume de US$ 100 mil por dia e constante, meses de história e nenhuma carteira dona de boa parte da moeda. Aqui: 24 dos últimos 30 dias com US$ 50 mil ou mais, mediana de US$ 100 mil, a última semana sem cair pela metade, 60 dias de idade e os 10 maiores donos com até 70% (o site só dá os 10 juntos, e entre eles estão os próprios pools e as corretoras; eram 40% até 25/12/2026, e nenhum pool passou em 37 dias). 'Site e redes vivos' não dá para conferir daqui.",
    "A conta é aproximada: faixa inteira, pelo volume diário do GeckoTerminal e os preços de fechamento; sem teste no passado (os pools que morreram não aparecem mais nas listas, e o passado sairia otimista).",
    "Ele recomenda arriscar só uma parte pequena do dinheiro (3 a 10%); aqui cada versão usa os US$ 1.000 inteiros para medir o jeito, não para dizer quanto pôr.",
];
