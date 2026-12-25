# Bolsa (`rust/src/bolsa`)

Pedido do Alediov, 25/12/2026 (a 4ª das seis ideias novas). Ouro, S&P 500, um índice das 100 maiores de tecnologia,
Nvidia e Tesla nos perpétuos que a trade.xyz criou em cima da Hyperliquid (HIP-3), que rodam 24 horas por dia.

A pergunta: **as tendências que testamos no bitcoin funcionam também fora dele?** Uma regra que só dá certo num mercado
pode ser sorte. E uma carteira com ouro, bolsa e bitcoin cai menos do que cada um sozinho?

## As versões

- As duas tendências dos Robôs (`trompe`, o rompimento de 7 dias, e `tcruz`, as médias de 1 e 5 dias) em cada um dos cinco.
- `orompeS` e `nrompeS`: o rompimento que não decide nada com a bolsa de verdade fechada.
- `mixseg` e `mixrompe`: um terço em ouro, em Nasdaq e em bitcoin, segurando ou no rompimento; voltam a partes iguais
  toda segunda, pagando a troca. Saem das séries diárias das partes, refeitas a cada rodada (sem estado próprio).
- Réguas: segurar cada um, e o bitcoin (segurar e o rompimento) também no perpétuo, para a mistura e a comparação.

Tudo comprado ou fora, sem alavancagem. O motor é o dos Robôs (`robos::Mundo`): a mesma simulação, vela a vela, o mesmo
teste no passado e as várias partidas.

## O que é diferente do bitcoin

- **Taxa** (docs da Hyperliquid, "Fees", e da trade.xyz, dezembro de 2026): mercado de terceiros cobra o **dobro** da taxa normal, 0,09% a
  mercado; no modo de crescimento (`growthMode`), um décimo disso. A rodada lê qual vale para cada um; o ouro não pode
  entrar nesse modo. O teste no passado usa a taxa de hoje em todos os dias.
- **Fim de semana**: de sexta 22h a domingo 23h UTC (17h e 18h em Nova York no horário de inverno; no de verão muda
  uma hora, e as ações param umas 3 horas depois dos índices: aproximado) não há preço de fora, só o do próprio livro.
  Toda ordem a mercado dessas horas paga 3 vezes o deslize (0,15%): é uma suposição, não uma medida.
- **Financiamento**: o de verdade, de hora em hora, pelo `fundingHistory` (a trade.xyz já o cobra pela metade).
- Não há dividendos: o contrato acompanha só o preço.

## O que a forma mostra dos mercados (`mercados`)

Preço, prêmio sobre a fonte, volume do dia, contratos abertos, taxa, financiamento ao ano (média de 30 dias) e quanto o
preço anda, em média, num fim de semana e numa semana (90 dias). Medido uma vez por dia. Sem conta.

Os nomes dos campos vieram da documentação, sem acesso à API daqui: a 1ª rodada escreve no log o começo da resposta.
