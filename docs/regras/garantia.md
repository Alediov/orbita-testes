# garantia

BTC de garantia no Aave e o empréstimo numa pool de ETH, NO PAPEL (ideia do Órbita 1.0, vídeo do Canal do Marinho
ava0lOIC8qY; montada a pedido do Alediov em 08/12/2026). Roda dentro do Looping (`looping.md`): as versões entram na
mesma saída, no grupo "BTC de garantia + pool".

A ideia do vídeo: pôr bitcoin de garantia no Aave, pegar uns 30% do valor em dólar emprestado e pôr esse dólar numa pool
de ETH/USDG na rede Robinhood (Crystal Finance), que anunciava de 22% a 300% ao ano. O papel faz o mesmo onde há dados
públicos e grátis:

- **Garantia**: cbBTC (o bitcoin da Coinbase) no Aave v3 da Base, com o juro do depósito do dia e o limite de
  liquidação e o bônus da reserva (getReserveData, pelo looping); o preço pelas velas do BTC da Hyperliquid.
- **Dívida**: USDC no mesmo Aave, com o juro do empréstimo do dia (`bor:USDC`).
- **Pool**: a pool de WETH/USDC da Base com mais dinheiro na DefiLlama, como faixa cheia (o par ether × dólar, a
  matemática do produto constante: o valor anda com a raiz do preço do ether), com a taxa do dia (`apyBase`, sem as
  recompensas) posta de volta na posição. A pool da Robinhood não tem dados públicos: a Base fica no lugar dela
  (aviso na saída). Sem a taxa da pool, usa `POOL_APR_PADRAO` e avisa.

Liquidação pela regra do Aave v3 (metade da dívida, ou toda abaixo de 0,95, com o bônus para o liquidante), conferida
pela MÍNIMA de cada vela do bitcoin. A versão com defesa tira da pool e paga a dívida quando o empréstimo passa de
`DEFESA_LTV` do valor da garantia, voltando a `LTV_ALVO`. Régua: "Só BTC no Aave" (o bitcoin parado rendendo o depósito).
Montar e desmontar pagam a troca, o deslize e o gás de `looping.md`.
