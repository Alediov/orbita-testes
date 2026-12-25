# passado

Teste no passado FORA DA AMOSTRA (pedido do Alediov, 09/11/2026; só simulação, saldo fictício).

O teste de antes (`historico` de cada carteira) copia a carteira nos MESMOS 30 dias em que ela foi escolhida por ter ido
bem: é otimista (nos dados de 02 a 09/11/2026 dava +37% em média contra ~+1% ao vivo). Este teste pergunta outra coisa:
quanto a REGRA de escolha teria rendido se tivesse sido usada no passado, sem saber o que veio depois.

- T0 = 30 dias antes do começo do teste. A regra olha só os dados de T0 − 30 dias a T0 (o "passado do passado") e
  escolhe até 30 carteiras; a cópia delas é simulada de T0 até o fim (os 30 dias seguintes, que a regra não viu).
- O ranking público só tem o "agora" (lucro dos últimos 30 dias, conta de hoje): usar o de hoje seria olhar o futuro.
  Então, para cada candidata, o "ranking de T0" é refeito pelo `portfolio` dela (o histórico desde o começo da conta:
  valor da conta e lucro acumulado): conta em T0, lucro de T0 − 30 a T0, da semana e o total até T0, e o volume pelas
  execuções de T0 − 30 a T0. Depois, os mesmos filtros, o risco, o teste no período da escolha (em T0, velas de 1 h) e a
  mesma nota da escolha ao vivo. Entre as aprovadas, na ordem da nota do ranking, as 60 primeiras; dessas, as 30 de
  maior nota (como a escolha ao vivo).
- O universo: as linhas do ranking de hoje com volume total de pelo menos US$ 10 mil (o volume só cresce, então isso
  não depende de ter ganhado depois de T0; quem tinha conta de US$ 10 mil e girou 1× no mês já passa) e que não são
  cofre pelo nome. Uma amostra sorteada (semente = o dia de T0) de até `AMOSTRA` delas, não o ranking inteiro: o
  `portfolio` de cada uma custa 20 de peso e o balde é de 1.100 por minuto.
- O trabalho anda aos poucos, nas sobras de tempo das rodadas (fases pre → fino → copia → pronto, no estado
  `passado`); refaz a cada 7 dias com um T0 novo e guarda os resultados anteriores (`rodadas`).

Limitações (aparecem no LEIA-ME e no Como funciona do app): quem saiu do ranking antes de hoje (conta zerada e
esquecida) não entra no universo (viés de sobrevivência, otimista); o histórico "desde o começo" do `portfolio` é
espaçado (o valor mais perto de T0, até 5 dias); a API só guarda as 10.000 execuções mais recentes de cada carteira
(as muito ativas podem chegar sem as operações antigas); a escolha usa velas de 1 h e a cópia, de 15 min; o selo e o
papel (cofre) são os de hoje.
