# concurso

O ranking de palpites do clube do Theo (27/11/2026, pedido do Alediov: "automatizarmos os palpites… simular por
variações, como seguindo a odd, seguindo algum outro fator"). Só no papel: nenhum palpite é enviado a lugar nenhum.

A regra do clube (desde novembro de 2026): só o 1X2 dos 90 minutos; palpite até 1 h antes do jogo, sem mudar depois;
acerto +2, erro −1, jogo anulado 0; no mês, mais pontos primeiro, depois o aproveitamento, depois os acertos; os 5
primeiros dividem R$ 1.000 (R$ 500, 250, 125…).

A conta que importa: um palpite com chance p vale, em média, 2p − (1 − p) = 3p − 1 pontos. O favorito de qualquer
jogo tem p ≥ 1/3, então palpitar no favorito nunca tira ponto em média, e quanto mais jogos, mais pontos. As
estratégias abaixo testam isso contra as variações (só os favoritos claros, o empate nos equilibrados, o mandante, os
palpites do próprio Theo) e duas réguas (o sorteio, que fica perto de zero, e o azarão).

- Teste no passado (aproximado): os jogos do banco da Evolução das Apostas (`apostas_evolucao.Dados`: as planilhas
  do football-data, a chance justa pela Pinnacle sem a margem, o placar), mês a mês.
- Ao vivo: cada jogo que o ao vivo das apostas processa (`Vivo.processar`, a OddsPapi) entra com a chance justa da
  Pinnacle 65 min antes do início (o último preço que um robô ainda poderia usar), ou 6 h antes; o placar vem da ESPN
  como nas apostas. Os palpites do Theo (1X2) entram na estratégia `theo`.
