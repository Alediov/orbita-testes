//! As versões do teste e os textos dos mercados de previsão que o app mostra.

pub struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    pub grupo: &'static str,
    pub risco: &'static str,
    pub frase: &'static str,
}

const fn versao(
    id: &'static str,
    nome: &'static str,
    grupo: &'static str,
    risco: &'static str,
    frase: &'static str,
) -> Versao {
    Versao { id, nome, grupo, risco, frase }
}

pub const VERSOES: [Versao; 8] = [
    versao(
        "fav90",
        "Favorito ≥ 90%",
        "Favorito perto do fim",
        "médio",
        "Compra o lado a 90% ou mais quando faltam até 7 dias para o fim: ganha pouco quase sempre e perde US$ 20 de vez em quando.",
    ),
    versao(
        "fav95",
        "Favorito ≥ 95%",
        "Favorito perto do fim",
        "médio",
        "Igual, só com o lado a 95% ou mais: ganha ainda menos por vez; a cauda é a mesma.",
    ),
    versao(
        "azarao",
        "Azarão ≤ 10%",
        "Azarão",
        "alto",
        "Compra o lado entre 2% e 10% quando faltam até 30 dias. Mede o viés do azarão: espera-se perder.",
    ),
    versao(
        "difK",
        "Mais barato que a Kalshi",
        "Diferença entre casas",
        "médio",
        "Quando o mesmo evento está na Kalshi e a Polymarket está 5 pontos ou mais mais barata num lado, compra esse lado.",
    ),
    versao(
        "difM",
        "Mais barato que a Manifold",
        "Diferença entre casas",
        "médio",
        "O mesmo contra a Manifold, que é de dinheiro de mentira: a referência é mais fraca.",
    ),
    versao(
        "seguir",
        "Seguir os 10 da semana",
        "Seguir os melhores",
        "alto",
        "Copia, 5 min depois, as compras das 10 carteiras que mais lucraram na semana anterior (escolhidas toda segunda).",
    ),
    versao("cdi", "CDI", "Referência", "baixo", "Os US$ 1.000 rendendo o CDI do Banco Central: a régua de sempre."),
    versao(
        "usdc",
        "Dólar digital parado",
        "Referência",
        "baixo",
        "Os US$ 1.000 em USDC sem fazer nada (é a moeda da Polymarket).",
    ),
];

pub const FRASE: &str = "Mercados de previsão: apostas em sim ou não sobre eventos (eleições, jogos, economia), em que o preço é a chance que a multidão dá. Aqui só observando e no papel: a Polymarket e a Kalshi estão bloqueadas no Brasil desde abril de 2026.";

pub const COMO_FUNCIONA: [&str; 6] = [
    "Cada mercado paga US$ 1 por cota se o lado escolhido acontecer e nada se não acontecer. Uma cota a 90 centavos diz que a multidão vê 90% de chance; quem compra ganha 10 centavos por cota se der certo e perde os 90 se der errado.",
    "Só no papel e só observando: desde abril de 2026 o Brasil bloqueou a Polymarket e a Kalshi. Aqui não há conta, carteira, ordem nem chave; são lidos só os dados públicos e gratuitos (preços, livros, resoluções, o ranking).",
    "O observatório de calibração confere se a multidão acerta: dos mercados que já acabaram, os que estavam a 80% um dia antes aconteceram mesmo 80% das vezes? A tabela mostra cada faixa com o intervalo de 95%, e o Brier score (0 = perfeito, 0,25 = chute de 50%) por categoria.",
    "As contas começam com US$ 1.000 e põem US$ 20 em cada posição, ao preço de quem vende no livro (andando pelo livro com os US$ 20, o que dá o deslize) e pagando a taxa da Polymarket nos mercados que cobram. Valem pelo preço de quem compra (o que se receberia vendendo agora) e terminam na resolução oficial.",
    "Favorito perto do fim compra o lado a 90% ou 95% quando faltam até 7 dias; Azarão, o lado a 10% ou menos. Diferença entre casas compra na Polymarket quando ela está 5 pontos mais barata que a Kalshi ou a Manifold no MESMO evento (só os casamentos seguros: mesmos números, mesmo fim). Seguir os melhores copia as 10 carteiras de maior lucro da semana anterior, escolhidas toda segunda e medidas na semana seguinte.",
    "O teste no passado (só Favorito e Azarão) usa os mercados que o observatório já leu, com o preço de cada dia antes do fim: é aproximado, porque o livro daquela hora não existe mais (1 centavo de deslize no lugar).",
];

pub const AVISOS: [&str; 7] = [
    "A Polymarket e a Kalshi estão bloqueadas no Brasil desde abril de 2026: isto é só observação, sem conta nem ordem.",
    "O preço de entrada é o do livro na hora da rodada (a cada 6 h); quem acompanha o mercado o dia todo pega preços melhores ou piores.",
    "Mercados podem ser resolvidos com atraso ou contestados (o oráculo da UMA); a conta espera a resolução oficial e mercados anulados devolvem 50 centavos por cota.",
    "Favorito perto do fim parece ganhar sempre até o dia em que o improvável acontece: olhe a cauda, não o acerto.",
    "Seguir os melhores copia pelo preço do histórico 5 min depois, com 1 centavo estimado de deslize: é aproximado.",
    "Os casamentos entre casas podem errar o evento (regras de resolução diferentes): a regra é conservadora e casa pouco.",
    "Taxas: a fórmula da Polymarket (cotas × taxa × preço × (1 − preço)), com a taxa de cada mercado; até 22/12/2026 esta conta cobrava várias vezes mais do que a casa cobra.",
];

pub const FRASE_EVOLUCAO: &str = "Versões da colheita que evoluem: toda semana as piores regras saem, as melhores se cruzam e, às vezes, um gene muda. Só observação: o Brasil bloqueou as casas de previsão.";

pub const AVISOS_EVOLUCAO: [&str; 4] = [
    "Só observação, com saldo fictício: nenhuma conta, nenhuma ordem (a Polymarket e a Kalshi estão bloqueadas no Brasil desde abril de 2026).",
    "As contas saem dos mercados que o observatório já viu acabar: uma posição só aparece quando o mercado dela acaba; até lá o dinheiro dela fica como parado.",
    "Entrada pelo preço do dia + 1 centavo, sem taxa; o controle é o Favorito ≥ 90% refeito por este simulador.",
    "Um mercado por evento: as linhas do mesmo jogo não contam como apostas diferentes.",
];
