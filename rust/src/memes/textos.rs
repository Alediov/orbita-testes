//! As versões do teste e os textos das memecoins que o app mostra.

/// Em que momento uma regra compra.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entra {
    /// no fim do 1º ou do 5º minuto
    Min1,
    Min5,
    /// quando o valor de mercado chega a 60 SOL
    Momento,
    Graduacao,
    UmaHoraDepois,
    /// quando uma das carteiras escolhidas comprou cedo
    Copia,
}

pub struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    pub entra: Entra,
    /// só os tokens sem risco alto no RugCheck
    pub filtro: bool,
    /// só vende 24 h depois (a referência)
    pub segura: bool,
    pub frase: &'static str,
}

const fn versao(
    id: &'static str,
    nome: &'static str,
    entra: Entra,
    (filtro, segura): (bool, bool),
    frase: &'static str,
) -> Versao {
    Versao { id, nome, entra, filtro, segura, frase }
}

pub const VERSOES: [Versao; 8] = [
    versao(
        "min1",
        "1º minuto",
        Entra::Min1,
        (false, false),
        "Compra US$ 10 de cada lançamento da amostra no fim do 1º minuto (depois dos robôs do bloco do lançamento); vende quando dobra, quando cai 50% ou depois de 30 min.",
    ),
    versao(
        "min5",
        "5º minuto",
        Entra::Min5,
        (false, false),
        "A mesma coisa, mas compra no 5º minuto (os que já morreram no começo ficam de fora).",
    ),
    versao(
        "momento",
        "Momento (60 SOL)",
        Entra::Momento,
        (false, false),
        "Só compra quando o valor de mercado chega a 60 SOL (mais ou menos o dobro do lançamento): aposta em quem já subiu.",
    ),
    versao(
        "graduacao",
        "Na graduação",
        Entra::Graduacao,
        (false, false),
        "Só compra os que se formam (a curva enche e o token vai para a PumpSwap), no momento da graduação.",
    ),
    versao(
        "grad1h",
        "1 h depois da graduação",
        Entra::UmaHoraDepois,
        (false, false),
        "Só compra os que se formam, 1 hora depois da graduação (quando a euforia da formatura já passou).",
    ),
    versao(
        "min1rc",
        "1º minuto + RugCheck",
        Entra::Min1,
        (true, false),
        "O 1º minuto, mas só nos tokens sem risco alto no RugCheck logo depois do lançamento.",
    ),
    versao(
        "copia",
        "Copiar quem chega cedo",
        Entra::Copia,
        (false, false),
        "Compra 2 minutos depois do lançamento quando uma das 10 carteiras que mais acertaram na semana anterior comprou no 1º minuto (escolhidas com a semana passada, medidas nesta: fora da amostra).",
    ),
    versao(
        "segura",
        "1º minuto e segura",
        Entra::Min1,
        (false, true),
        "Referência: compra no 1º minuto e só vende cerca de 24 h depois. Mostra o que acontece com a maioria.",
    ),
];

pub const FRASE: &str = "Observatório das moedas novas do pump.fun: de cada lote de lançamentos, quantas dobram, quantas morrem, quantas são golpe, e quanto cada regra simples teria dado.";

pub const COMO_FUNCIONA: [&str; 5] = [
    "Qualquer pessoa cria uma memecoin no pump.fun em segundos; são uns 10 mil lançamentos por dia na Solana. O preço segue uma curva: cada compra deixa o próximo mais caro. Se a curva enche, o token se forma e passa a ser negociado numa corretora (a graduação).",
    "Três vezes por dia o papel ouve os lançamentos por 6 minutos e fica com uns 40 (se vierem mais, sorteia), inclusive os que vão morrer. Logo depois, anota os sinais da hora: quanto o criador comprou, se houve compras no mesmo bloco (bundle), quanto os 10 maiores donos têm, se tem site ou redes e o que o criador já fez.",
    "24 horas depois olha o que aconteceu com cada um (o preço com 5 min, 1 h, 6 h e 24 h) e simula as regras com US$ 10 por token; 7 dias depois, olha de novo os que ainda estavam vivos.",
    "As regras compram no 1º ou no 5º minuto, quando o token já dobrou, na graduação ou 1 h depois dela, ou copiando as carteiras que mais acertaram na semana anterior; vendem quando dobra, quando cai 50% ou depois de 30 minutos. A taxa do pump.fun, a da rede, a gorjeta e o deslize da própria compra estão descontados.",
    "É um observatório, não uma estratégia: o papel não compra no mesmo segundo do lançamento como os robôs, então o real tende a ser pior do que estes números.",
];

pub const AVISOS: [&str; 7] = [
    "Robôs compram no mesmo bloco do lançamento e vendem em cima de quem chega depois: o papel entra pelo preço do fim do 1º minuto, depois deles, mas sem a disputa pela fila.",
    "Em minutos de euforia a fila de transações da Solana atrasa compras e vendas; o papel executa sempre no preço da vela e paga só a gorjeta mediana.",
    "Alguns tokens fora do pump.fun não deixam vender; aqui todos são da curva do pump.fun, mas golpes de outros tipos existem.",
    "Num token de US$ 2 mil de valor, uma compra de US$ 10 já mexe no preço: a conta da curva desconta isso, mas a dos outros compradores ao mesmo tempo não.",
    "O resultado é de 24 h atrás (a amostra de agora só é analisada amanhã), e o de 7 dias, de uma semana atrás.",
    "As amostras saem sempre nos mesmos 3 horários do dia: o que acontece de madrugada nos EUA pesa mais ou menos que a média.",
    "Os nomes dos tokens não aparecem: qualquer um escolhe o nome, inclusive ofensivo ou enganoso.",
];

pub const FONTES_DOS_CUSTOS: [(&str, &str); 6] = [
    ("taxaCurva", "pump.fun: 1% por compra ou venda na curva (a tabela muda com o valor de mercado: conferir)"),
    ("taxaAmm", "PumpSwap: 0,25% para o pool + 0,05% para o criador, por lado"),
    ("redeBase", "Solana: 5.000 lamports por assinatura"),
    ("prioridade", "a mediana de getRecentPrioritizationFees (RPC público) × 100 mil unidades de computação"),
    ("gorjeta", "Jito: a mediana das gorjetas que entraram nos últimos blocos (tip_floor); sem a medida, 0,001 SOL"),
    (
        "deslize",
        "a conta da própria curva (k = vSol × vTokens) com a aposta de US$ 10; no pool, x·y = k com o pool da graduação",
    ),
];

pub const FRASE_EVOLUCAO: &str = "Caçadas de memecoins que evoluem: toda semana as piores regras saem, as melhores se cruzam e, às vezes, um gene muda. Só no papel.";

pub const AVISOS_EVOLUCAO: [&str; 4] = [
    "Só no papel: nenhuma carteira, nenhuma compra.",
    "As apostas são refeitas pelas velas de minuto da 1ª hora de cada token da amostra; com o \"segura 24 h\", o alvo e o stop só valem na 1ª hora.",
    "O papel entra depois dos robôs do bloco do lançamento e sem a disputa pela fila: o real tende a ser pior.",
    "Cada aposta conta no dia do lançamento (o resultado só se sabe 24 h depois).",
];
