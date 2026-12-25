//! As versões e os textos das apostas diárias que o app mostra.

pub struct Versao {
    pub id: &'static str,
    pub nome: &'static str,
    pub grupo: &'static str,
    pub risco: &'static str,
    /// a diferença mínima entre a chance das opções e o preço, já com o deslize e a taxa
    pub minimo: f64,
    /// compra o outro lado
    pub contra: bool,
    pub frase: &'static str,
}

const OPCOES: &str = "Mais barato que as opções";

pub const VERSOES: [Versao; 4] = [
    Versao {
        id: "dif3",
        nome: "3 pontos mais barato que as opções",
        grupo: OPCOES,
        risco: "alto",
        minimo: 0.03,
        contra: false,
        frase: "Compra US$ 20 do lado que custa pelo menos 3 centavos a menos do que a chance que as opções dão para ele.",
    },
    Versao {
        id: "dif5",
        nome: "5 pontos mais barato que as opções",
        grupo: OPCOES,
        risco: "alto",
        minimo: 0.05,
        contra: false,
        frase: "O mesmo, só com 5 centavos ou mais de diferença: aposta menos vezes, com mais folga.",
    },
    Versao {
        id: "contra3",
        nome: "O outro lado dos 3 pontos",
        grupo: "Ao contrário",
        risco: "alto",
        minimo: 0.03,
        contra: true,
        frase: "Compra o lado que a versão de 3 pontos recusou. Se esta ganhar, quem acerta é o mercado das apostas, e não as opções.",
    },
    Versao {
        id: "semfiltro",
        nome: "O lado mais barato, sem mínimo",
        grupo: "Referência",
        risco: "alto",
        minimo: -1.0,
        contra: false,
        frase: "Régua: compra todo dia o lado mais vantajoso pelas opções, mesmo quando a diferença não paga os custos.",
    },
];

pub const FRASE: &str = "Todo dia a Hyperliquid abre uma aposta: o bitcoin vai estar acima deste preço amanhã? Aqui comparamos o preço dela com a chance que o mercado de opções dá.";
pub const COMO_FUNCIONA: [&str; 6] = [
    "A aposta é de sim ou não e acaba todo dia às 3h da manhã de Brasília. Cada cota paga US$ 1 se o lado escolhido acontecer e nada se não acontecer: uma cota de 55 centavos diz que o mercado vê 55% de chance.",
    "O mercado de opções da Deribit, muito maior, também diz quanto acha provável o bitcoin passar de cada preço. Se as duas contas discordam bastante, uma delas está errada: as versões apostam que é a menor.",
    "Primeira semana só olhando: nenhuma conta aposta nos 7 primeiros dias. O placar de acerto começa a contar desde o primeiro dia.",
    "O placar compara as duas chances com o que aconteceu, pela nota de Brier: a média do erro ao quadrado. Quanto menor, melhor; dizer sempre 50% dá 0,25.",
    "Cada aposta é de US$ 20, comprada de quem está vendendo no livro na hora da rodada (o que dá o deslize), no máximo uma por mercado e por conta. Quem ganha paga 0,07% ao receber.",
    "O ether entra também, quando a corretora abre a aposta dele, para juntar mais casos.",
];
pub const AVISOS: [&str; 5] = [
    "É aposta: numa conta honesta, o ganho médio é zero menos os custos. Só há vantagem se um dos dois mercados errar com frequência.",
    "As opções vencem às 5h de Brasília e a aposta às 3h: a conta usa a volatilidade das opções e o tempo da aposta, mas as duas horas de diferença são uma aproximação.",
    "O livro dessas apostas é pequeno: o preço vale para US$ 20, e não para valores maiores.",
    "Uma aposta por dia é pouco: menos de 100 casos não diz se a diferença é vantagem ou sorte.",
    "Só no papel e só observando: apostas assim estão bloqueadas no Brasil em outras casas desde abril de 2026.",
];
