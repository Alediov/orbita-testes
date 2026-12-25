# cofres_passado

Cofres: o teste FORA DA AMOSTRA (pedido do Alediov, 09/11/2026; formato em FORMATO.md, "Cofres"). Só simulação.

O teste de antes (`historico` de cada versão, agora "no período da escolha (otimista)") refaz os últimos 180 dias com os
cofres que a escolha de HOJE detalhou: os ~40 que mais lucraram no último mês. Escolher pelo que foi bem e medir nos
mesmos dias é otimista (com 6 dias ao vivo: 5 melhores −0,06% ao vivo × +7,7% nesse teste). Este teste pergunta: quanto
as regras teriam rendido se fossem usadas no passado sem saber o que veio depois.

- O período: as últimas `SEMANAS` (12) semanas, de uma segunda-feira até agora. Toda segunda, cada versão escolhe com os
  números de cada cofre só até aquele dia (a cota e o patrimônio do `vaultDetails` até T0: lucro do mês, desde o
  início, pior queda, idade, TVL de T0, a constância de 90 dias) e o dinheiro anda pelos dias seguintes.
- O universo NÃO sai dos que foram bem: é a lista inteira da corretora (`stats-data …/vaults`), sem o HLP e os filhos
  dele, com pelo menos 37 dias de vida no fim. Os abertos, pela ordem do TVL de HOJE (com US$ 30 mil ou mais; até
  `ABERTOS`), e os FECHADOS (quebraram ou o líder fechou), pela ordem do lucro desde o início em valor absoluto (até
  `FECHADOS`): assim os que deram errado no meio do caminho também entram. O HLP vai primeiro.
- Cada cofre do universo custa um `vaultDetails` (peso 20; o balde é de 1.100 por minuto): o trabalho anda aos poucos,
  `TEMPO_MAX` por rodada, nas sobras de tempo (fases detalhar → simular → pronto, no estado `passado`). Fica só um
  resumo de cada cofre (a cota e o patrimônio, um ponto por dia desde 100 dias antes do começo, e os pontos antigos,
  semanais), e nada se o cofre acabou antes do começo ou nunca teve US$ 100 mil no período. Refeito a cada 7 dias.
- Cofre que fechou no meio: os dados param no último ponto (`fimDados`) e a versão sai dele no dia seguinte, pelo
  último valor.

Limitações (aparecem no Como funciona do app): só entram os cofres que ainda estão na lista (os apagados, não); os
abertos são escolhidos pelo TVL de hoje (um cofre que era grande e encolheu mais de 70% fica de fora); a parte do líder
é a de hoje (os fechados: não se sabe, a regra não confere) e por isso o sinal do líder não entra neste teste; não se
sabe quando um cofre fechou para depósitos; o histórico antigo de cada cofre tem poucos pontos (a constância de 90 dias
fica mais lisa que a de verdade); as comissões são as de hoje.

No fim (`fechar`), a cota e o patrimônio de cada cofre com dados semeiam o banco da Evolução dos Cofres
(`cofres_evolucao.semear`), que depois anda sozinho, um ponto por dia.
