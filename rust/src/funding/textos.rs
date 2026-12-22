//! As versões e os textos do Funding que o app mostra.

use super::Regra;
use super::dados::MOEDAS;

/// Uma versão do teste.
pub(super) struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    pub moedas: &'static [&'static str],
    pub alav: f64,
    pub regra: Regra,
    pub risco: &'static str,
    pub grupo: &'static str,
    /// fora de posição, o dinheiro vai para o empréstimo de dólar da Aave
    pub caixa: bool,
    pub frase: &'static str,
}

#[rustfmt::skip]
pub(super) const VERSOES: [Versao; 12] = [
    Versao { id: "btc1", nome: "BTC 1×", moedas: &["BTC"], alav: 1.0, regra: Regra::Fixa, risco: "baixo", grupo: "1×", caixa: false,
        frase: "Metade do dinheiro compra bitcoin no à vista; a outra metade é a margem do vendido no perpétuo." },
    Versao { id: "eth1", nome: "ETH 1×", moedas: &["ETH"], alav: 1.0, regra: Regra::Fixa, risco: "baixo", grupo: "1×", caixa: false,
        frase: "O mesmo com o ether: metade no à vista, metade de margem do vendido." },
    Versao { id: "hype1", nome: "HYPE 1×", moedas: &["HYPE"], alav: 1.0, regra: Regra::Fixa, risco: "médio", grupo: "1×", caixa: false,
        frase: "Com o HYPE, a moeda da própria Hyperliquid: o financiamento costuma ser mais alto e o preço balança mais." },
    Versao { id: "sol1", nome: "SOL 1×", moedas: &["SOL"], alav: 1.0, regra: Regra::Fixa, risco: "médio", grupo: "1×", caixa: false,
        frase: "Com o solana, metade e metade; o à vista é o USOL, uma versão embrulhada vinda por uma ponte." },
    Versao { id: "btc3", nome: "BTC 3×", moedas: &["BTC"], alav: 3.0, regra: Regra::Fixa, risco: "médio", grupo: "3×", caixa: false,
        frase: "75% no à vista e só 25% de margem: rende mais por dólar, mas uma alta forte obriga a reequilibrar e pode liquidar." },
    Versao { id: "seletiva", nome: "Seletiva", moedas: &["BTC"], alav: 1.0, regra: Regra::Seletiva, risco: "baixo", grupo: "1×", caixa: false,
        frase: "Só monta quando o financiamento médio de 3 dias passa de 10% ao ano e sai abaixo de 3%; fora, o dinheiro fica parado." },
    Versao { id: "seletiva3", nome: "Seletiva 3×", moedas: &["BTC"], alav: 3.0, regra: Regra::Seletiva, risco: "médio", grupo: "3×", caixa: false,
        frase: "A seletiva com 75% no à vista e 25% de margem." },
    Versao { id: "rodizio", nome: "Rodízio", moedas: &MOEDAS, alav: 1.0, regra: Regra::Rodizio, risco: "médio", grupo: "1×", caixa: false,
        frase: "Fica na moeda de financiamento médio de 3 dias mais alto entre as 4 e troca no máximo uma vez por semana, pagando a troca." },
    Versao { id: "seletivaC", nome: "Seletiva + caixa", moedas: &["BTC"], alav: 1.0, regra: Regra::Seletiva, risco: "baixo", grupo: "Caixa na Aave", caixa: true,
        frase: "A seletiva, mas o dinheiro parado vai para o empréstimo de dólar da Aave (na rede Base) e volta quando o financiamento sobe; ir e voltar custam o saque, a ponte e o gás." },
    Versao { id: "rodizioC", nome: "Rodízio + caixa", moedas: &MOEDAS, alav: 1.0, regra: Regra::RodizioCaixa, risco: "médio", grupo: "Caixa na Aave", caixa: true,
        frase: "O rodízio, mas quando nenhuma moeda paga mais que o juro do dólar na Aave, sai e deixa o dinheiro lá; volta quando o financiamento passa o juro com 3 pontos de folga." },
    Versao { id: "compensa", nome: "Só quando compensa", moedas: &MOEDAS, alav: 1.0, regra: Regra::Compensa, risco: "baixo", grupo: "Mais cuidadosas", caixa: false,
        frase: "Só monta quando o financiamento previsto paga as taxas de ida e volta em até 14 dias; fica pelo menos 3 dias e sai quando passa a pagar." },
    Versao { id: "rodizioCalmo", nome: "Rodízio calmo", moedas: &MOEDAS, alav: 1.0, regra: Regra::RodizioCalmo, risco: "médio", grupo: "Mais cuidadosas", caixa: false,
        frase: "O rodízio, mas só troca quando a outra moeda paga mais há 3 dias seguidos e a diferença paga a troca em até 14 dias." },
];

pub(super) const FRASE: &str = "Compra a moeda e vende a mesma quantidade no perpétuo: o preço deixa de importar e você recebe a taxa de financiamento a cada hora.";
pub(super) const FRASE_ENTRE: &str = "Comprado no perpétuo de uma corretora e vendido no de outra onde o financiamento é maior (Hyperliquid, Binance ou Bybit): ganha a diferença das taxas. Aproximada: as taxas são lidas a cada rodada.";
pub(super) const COMO_FUNCIONA: [&str; 9] = [
    "Na Hyperliquid, quem aposta na alta com o perpétuo paga, a cada hora, uma taxa a quem aposta na queda (o financiamento). Quando muita gente está comprada, a taxa fica positiva e quem está vendido recebe.",
    "Aqui a conta compra a moeda no à vista e vende a mesma quantidade no perpétuo. Se o preço sobe, o à vista ganha o que o vendido perde (e vice-versa): o que sobra é o financiamento, menos as taxas.",
    "Com 1×, metade do dinheiro fica no à vista e metade de margem do vendido. Com 3×, 75% e 25%: rende mais, mas uma alta forte come a margem; quando ela cai a 60% do necessário, a conta vende um pouco do à vista para repor.",
    "A taxa pode ficar negativa por dias: aí o vendido paga. A seletiva só monta quando a média de 3 dias passa de 10% ao ano, e o rodízio fica na moeda que paga mais.",
    "Taxas das duas pernas na entrada, na saída e em cada reequilíbrio (à vista 0,07%, perpétuo 0,045%, mais um deslize de 0,03% a 0,08%) já estão descontadas.",
    "Entre corretoras: em vez do à vista, a outra perna é o perpétuo de OUTRA corretora (comprado onde a taxa é baixa, vendido onde é alta). Sobra só a diferença das taxas. Só existe ao vivo, e é aproximada: as taxas previstas da Binance e da Bybit são lidas a cada rodada.",
    "Caixa na Aave: quando está fora, o dinheiro vai para o empréstimo de dólar da Aave (rede Base) e rende o juro do dia; ir custa uns US$ 1,45 e voltar uns US$ 0,50 em US$ 1.000 (saque, ponte e gás).",
    "Só quando compensa: só entra se o financiamento previsto (a média das últimas 8 horas) paga a entrada e a saída em até 14 dias. O rodízio calmo só troca de moeda quando a vantagem dura 3 dias e paga a troca em até 14 dias.",
    "A conta por dentro mostra de onde veio cada centavo e o empate: quantos dias, no ritmo da última semana, faltam para o que entrou cobrir o que saiu em taxas.",
];
pub(super) const AVISOS: [&str; 8] = [
    "UBTC, UETH e USOL são versões “embrulhadas” que chegam por uma ponte de outra rede: em dias ruins o preço delas pode descolar do bitcoin, do ether e do solana de verdade, e a proteção deixa de ser perfeita.",
    "Nos dias de pânico a corretora pode fechar o vendido sozinha (desalavancagem automática, a ADL) para cobrir outras contas; a moeda fica sem proteção até montar de novo, e o papel não mostra isso.",
    "O papel compra e vende pelo preço da vela com um deslize fixo; no à vista a fila de ordens é curta, e uma conta grande pagaria bem mais para entrar e sair.",
    "Risco de corretora: as duas pernas ficam dentro da Hyperliquid; se ela parar, for atacada ou travar os saques, o dinheiro inteiro fica preso, e isso nenhum teste no papel mede.",
    "O financiamento entra pelo preço de fechamento de cada hora; na corretora ele usa o preço do oráculo, que difere um pouco.",
    "Entre corretoras: as taxas da Binance e da Bybit são as previstas que a Hyperliquid publica, lidas só a cada rodada; os preços dos dois perpétuos podem descolar por minutos e o dinheiro fica em duas corretoras (dois riscos de corretora, e a Binance e a Bybit pedem cadastro com documento).",
    "Caixa na Aave: o juro é a média do dia; o custo de ir e voltar é aproximado (o gás muda) e a ponte demora alguns minutos. A Aave e a ponte são mais dois lugares que podem falhar.",
    "O teste fora da amostra escolhe os limites com os dados de antes de cada semana; mesmo assim é aproximado (180 dias, uma grade pequena) e não é previsão.",
];
