//! As versões das apostas e os textos que o app mostra.

use super::conta::{Modo, Regra, Versao};

const VALOR: Regra = Regra::Valor { limiar: 0.03, faixa: (1.5, 4.0), kelly: false, melhor: false };
const THEO: Regra = Regra::Theo { modo: Modo::NaHora, confianca: false };

pub const VERSOES: [Versao; 17] = [
    Versao {
        id: "valor3",
        nome: "Valor 3%",
        grupo: "Valor",
        risco: "médio",
        regra: VALOR,
        frase: "Aposta 1% da banca (R$ 10) quando a odd da casa paga pelo menos 3% a mais do que a chance justa vale.",
    },
    Versao {
        id: "valor5",
        nome: "Valor 5%",
        grupo: "Valor",
        risco: "médio",
        regra: Regra::Valor { limiar: 0.05, faixa: (1.5, 4.0), kelly: false, melhor: false },
        frase: "O mesmo, só com vantagem de 5% ou mais: menos apostas, cada uma melhor.",
    },
    Versao {
        id: "valor8",
        nome: "Valor 8%",
        grupo: "Valor",
        risco: "médio",
        regra: Regra::Valor { limiar: 0.08, faixa: (1.5, 4.0), kelly: false, melhor: false },
        frase: "Só as diferenças grandes, de 8% ou mais: são raras e às vezes a casa sabe de algo (um titular fora).",
    },
    Versao {
        id: "kelly",
        nome: "Kelly ¼",
        grupo: "Valor",
        risco: "alto",
        regra: Regra::Valor { limiar: 0.03, faixa: (1.5, 4.0), kelly: true, melhor: false },
        frase: "Vantagem de 3% ou mais, mas o valor apostado cresce com a vantagem: ¼ do critério de Kelly, no máximo 2% da banca.",
    },
    Versao {
        id: "favoritos",
        nome: "Favoritos",
        grupo: "Valor",
        risco: "médio",
        regra: Regra::Valor { limiar: 0.03, faixa: (1.5, 2.2), kelly: false, melhor: false },
        frase: "Valor de 3% ou mais, só nas odds de 1,50 a 2,20: acerta mais vezes e a banca balança menos.",
    },
    Versao {
        id: "azaroes",
        nome: "Azarões",
        grupo: "Valor",
        risco: "alto",
        regra: Regra::Valor { limiar: 0.03, faixa: (3.0, 6.0), kelly: false, melhor: false },
        frase: "Valor de 3% ou mais, só nas odds de 3,00 a 6,00: acerta pouco e passa por sequências longas de derrotas.",
    },
    Versao {
        id: "valor3m",
        nome: "Valor 3% · melhor casa",
        grupo: "Valor",
        risco: "médio",
        regra: Regra::Valor { limiar: 0.03, faixa: (1.5, 4.0), kelly: false, melhor: true },
        frase: "Valor de 3% ou mais, mas na melhor odd entre as casas comuns que o teste lê (Betano e Bet365), como quem tem conta nas duas e aposta onde paga mais. Só ao vivo.",
    },
    Versao {
        id: "valor5m",
        nome: "Valor 5% · melhor casa",
        grupo: "Valor",
        risco: "médio",
        regra: Regra::Valor { limiar: 0.05, faixa: (1.5, 4.0), kelly: false, melhor: true },
        frase: "O mesmo com vantagem de 5% ou mais. Só ao vivo.",
    },
    Versao {
        id: "gratis",
        nome: "Aposta grátis",
        grupo: "Aposta grátis",
        risco: "baixo",
        regra: Regra::Gratis,
        frase: "Uma aposta grátis de R$ 5 por semana, como a da Betano, na odd de 2,00 a 6,00 que mais vale a pena; o valor não volta, só o lucro (a conta mostra 1.000 + o que ganhou).",
    },
    Versao {
        id: "semfiltro",
        nome: "Sem filtro",
        grupo: "Referência",
        risco: "médio",
        regra: Regra::SempreACasa,
        frase: "Referência: aposta R$ 10 no time da casa em todo jogo, sem olhar valor; mostra a margem da casa comendo a banca.",
    },
    Versao {
        id: "bdm",
        nome: "Seguir o Theo",
        grupo: "Seguir palpites",
        risco: "médio",
        regra: THEO,
        frase: "Aposta R$ 20 (2% da banca inicial) em cada palpite do Theo Borges (a Análise de Futebol diária, antes o Bom Dia Mercado) que o teste sabe precificar (1X2, dupla chance, empate anula, mais/menos de 2,5 gols e ambas marcam), na odd da hora em que o palpite apareceu. Só ao vivo.",
    },
    Versao {
        id: "bdmG15",
        nome: "Theo + gatilho 15%",
        grupo: "Seguir palpites",
        risco: "médio",
        regra: Regra::Theo { modo: Modo::Gatilho(0.15), confianca: false },
        frase: "Os mesmos palpites, mas só entra se a odd da casa chegar a 15% acima da odd justa (a da Pinnacle sem a margem) antes do jogo: a Odd Mínima de gatilho do seu prompt. Com a Pinnacle como justa, é raro.",
    },
    Versao {
        id: "bdmG5",
        nome: "Theo + gatilho 5%",
        grupo: "Seguir palpites",
        risco: "médio",
        regra: Regra::Theo { modo: Modo::Gatilho(0.05), confianca: false },
        frase: "O mesmo com um gatilho mais curto, 5% acima da justa: entra mais vezes e mostra se a espera pela odd ajuda.",
    },
    Versao {
        id: "bdmFav",
        nome: "Favorito nos jogos do Theo",
        grupo: "Seguir palpites",
        risco: "médio",
        regra: Regra::Theo { modo: Modo::Favorito, confianca: false },
        frase: "Controle: nos mesmos jogos em que o Theo palpitou, R$ 20 no favorito do 1X2 (a maior chance pela Pinnacle), na hora em que o palpite apareceu. Se Seguir o Theo não ganhar desta conta, as escolhas dele não acrescentam nada.",
    },
    Versao {
        id: "bdmH15",
        nome: "Theo + histórico 15%",
        grupo: "Seguir palpites",
        risco: "médio",
        regra: Regra::Theo { modo: Modo::Historico(0.15), confianca: false },
        frase: "O método do seu prompt: a chance do palpite sai dos últimos jogos (o mandante em casa, o visitante fora e os confrontos diretos, com desconto quando a amostra é pequena) e só entra se a odd da casa chegar à justa desse histórico + 15% antes do jogo.",
    },
    Versao {
        id: "bdmConv",
        nome: "Theo + convergência",
        grupo: "Seguir palpites",
        risco: "médio",
        regra: Regra::Theo { modo: Modo::Convergencia, confianca: false },
        frase: "Só quando o histórico concorda com o Theo: o mandante em casa, o visitante fora e os confrontos diretos acima da média da liga para a seleção, e a chance do histórico dizendo que a odd paga. Na odd da hora do palpite.",
    },
    Versao {
        id: "bdmConf",
        nome: "Theo pela confiança",
        grupo: "Seguir palpites",
        risco: "médio",
        regra: Regra::Theo { modo: Modo::NaHora, confianca: true },
        frase: "Os mesmos palpites com o valor pela confiança dele no vídeo: R$ 30 quando está muito seguro, R$ 20 no normal e R$ 10 quando hesita. Mostra se a confiança dele vale alguma coisa.",
    },
];

pub const FRASE: &str = "Aposta (no papel) quando a odd da casa paga mais do que a chance real do jogo vale; a chance real vem das odds da Pinnacle sem a margem.";

pub const COMO_FUNCIONA: [&str; 7] = [
    "Uma casa paga, por exemplo, 2,10 pela vitória do Flamengo: a chance que ela dá é 1 ÷ 2,10 ≈ 47,6%. Somando as chances das três saídas do jogo (vitória, empate, derrota) passa de 100%: o que passa é a margem da casa.",
    "A Pinnacle tem a margem mais baixa e aceita apostadores profissionais, então as odds dela são a melhor estimativa pública da chance real. Tirando a margem dela (pelo método da potência, que tira mais margem dos azarões, onde as casas cobram mais), sobra a odd justa.",
    "Valor = odd da casa × chance justa − 1. Se a Betano paga 2,10 e a justa é 1,95 (chance de 51,3%), o valor é 2,10 × 0,513 − 1 = 7,7%: em média, R$ 7,70 a cada R$ 100 apostados assim, no longo prazo. No papel, a aposta é feita 6 h antes do jogo (ou no último preço até 1 h antes), com odds de 1,50 a 4,00.",
    "Mesmo com valor, perde-se muito: a 2,10 perde-se quase metade das vezes, e o lucro só se separa da sorte depois de centenas de apostas. Por isso o papel mede o CLV (valor contra o fechamento): a odd que pegamos × a chance justa da Pinnacle na hora do jogo − 1. Pegar odds melhores que o fechamento quase sempre é o sinal mais confiável de vantagem de verdade, e aparece em semanas, muito antes do lucro.",
    "Banca: toda conta começa com 1.000 de saldo fictício (em R$). A aposta fixa é 1% da banca inicial (R$ 10); a versão Kelly aposta mais quando a vantagem é maior (¼ do critério de Kelly, no máximo 2% da banca).",
    "Aposta grátis sem devolução do valor: ganhando a 2,00, recebe-se só o lucro de R$ 5. Ela vale, em média, R$ 5 × chance × (odd − 1): numa odd justa de 2,00 (50%), R$ 2,50; numa de 5,00 (20%), R$ 4,00. Como o valor apostado não volta, as odds mais altas aproveitam melhor a aposta grátis (perto de 100% − a chance).",
    "Teste no passado: planilhas do football-data.co.uk (Brasileirão e as 5 maiores ligas da Europa, nas últimas temporadas), com a Bet365 no lugar da Betano, que não está nesses dados. O ao vivo usa a OddsPapi, gratuita com limite de ~250 pedidos por mês: segue até 8 jogos por dia, começando pelo Brasileirão.",
];

pub const AVISOS: [&str; 9] = [
    "As casas limitam ou fecham as contas de quem ganha com aposta de valor: depois de algumas semanas a Betano costuma cortar o valor máximo para centavos. O papel não tem limite.",
    "No teste no passado a casa é a Bet365, no lugar da Betano (a Betano não está nas planilhas); no Brasileirão, onde só há odds de fechamento, a aposta é feita no fechamento e o CLV não é medido.",
    "O papel pega a odd de 6 h antes sem atraso; de verdade a odd pode mudar ou a seleção ficar suspensa enquanto você aposta, e a casa pode recusar ou reduzir a aposta.",
    "Sorte pesa muito: com algumas dezenas de apostas, ganhar ou perder não diz quase nada. Olhe o CLV e o número de apostas antes do resultado.",
    "A aposta grátis tem regras (odd mínima, prazo, mercados aceitos) que mudam; o papel supõe uma por semana, sempre.",
    "As apostas estão suspensas no Brasil agora, e os ganhos podem pagar imposto de renda. Apostar pode viciar: aqui é só para ver como o método se sairia.",
    "O ao vivo segue poucos jogos por dia por causa do limite gratuito da OddsPapi; as médias do ao vivo demoram mais para firmar que as do teste no passado.",
    "Seguir o Theo: os palpites são lidos da transcrição automática do vídeo, que pode errar o jogo, o mercado ou a odd; o papel aposta só no que dá para conferir (o jogo achado num dos campeonatos acompanhados, antes do início, num mercado que o teste sabe precificar) e mostra quantos palpites ficaram de fora e por quê. Nas versões com gatilho, a odd justa é a da Pinnacle sem a margem, não a frequência histórica: é mais dura, e 15% acima dela quase nunca aparece nas ligas grandes.",
    "Theo + histórico e Theo + convergência: o histórico vem das planilhas gratuitas do football-data, que não cobrem a Libertadores e chegam com uns 2 dias de atraso; sem pelo menos 5 jogos de cada time no mando certo, o palpite fica de fora dessas duas contas (\"sem histórico\"). Escanteios e cartões não entram: não há odds gratuitas.",
];

pub const FRASE_EVOLUCAO: &str = "Versões da aposta de valor que evoluem: toda semana as piores regras saem, as melhores se cruzam e, às vezes, um gene muda. Só no papel, em R$ fictícios.";

pub const AVISOS_EVOLUCAO: [&str; 4] = [
    "Só no papel, com saldo fictício: nenhuma conta em casa de apostas, nenhuma aposta.",
    "As contas saem das planilhas gratuitas do football-data (a Bet365 no lugar da Betano; no Brasileirão, só as odds de fechamento), que chegam com uns 2 dias de atraso: a liga anda conforme os jogos entram nelas.",
    "A casa \"melhor\" pega a maior odd entre as casas comuns da planilha, como quem tem conta em todas; de verdade, as casas limitam quem ganha com aposta de valor.",
    "O controle é o Valor 3% refeito por este simulador; apostas decididas e liquidadas no dia do jogo.",
];
