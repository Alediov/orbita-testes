# opcoes

Venda de opções de bitcoin e ether NO PAPEL (plano: docs/plano-testes-mercado-2.md, seção 7; formato:
docs/FORMATO.md). Nenhuma ordem, nenhuma conta, nenhuma chave: só a API pública da Deribit (e as velas da
Hyperliquid no teste no passado e na volatilidade realizada; o juro do dólar pelo GraphQL público do Aave).

A ideia: vender a alguém o direito de vender (put) ou de comprar (call) a moeda a um preço combinado (o strike) numa
data, e receber o prêmio já. Na maior parte das semanas a opção vence sem valor e o prêmio fica; numa queda (put) ou
numa alta (call) forte, a conta paga a diferença.

Ao vivo (fiel, "daqui para frente"): a cada rodada (6 h) a cadeia inteira da Deribit (`get_book_summary_by_currency`,
uma chamada por moeda). Toda sexta, depois do vencimento das 08h UTC, a versão vende a opção da semana seguinte (ou a do
fim do mês seguinte, na mensal) pela MELHOR OFERTA DE COMPRA da cadeia (`bid_price`), escolhendo o strike de delta mais
perto do alvo (o delta vem da fórmula de Black-Scholes com a volatilidade da marca, `mark_iv`, e o preço do futuro do
vencimento, `underlying_price`). Marca a mercado pela `mark_price`; no vencimento paga a diferença pelo preço de entrega
oficial (`get_delivery_prices`; sem ele, o índice da rodada). Taxa de 0,03% do valor da moeda por opção (no máximo
12,5% do prêmio) e a de entrega de 0,015% (no máximo 12,5% do que a opção valeu). **O ao vivo só começa na 1ª sexta
de vencimento depois de a versão nascer**: até lá a versão não tem `aoVivo`.

Garantia em dólar (simplificação): a put fica "coberta por dólar" (o dinheiro inteiro guardado para comprar no strike);
a call fica coberta pela própria moeda (comprada na hora da venda, com taxa e deslize). Na Deribit de verdade as opções
clássicas usam a moeda como garantia e o mínimo é 0,1 BTC / 1 ETH (≈ US$ 7 mil); com US$ 1.000 o papel vende frações.

Teste no passado (aproximado): velas de 1 h da Hyperliquid (~180 dias) e o DVOL da Deribit (a volatilidade implícita de
30 dias, de hora em hora) no lugar da cadeia: preço pela fórmula de Black-Scholes com o DVOL ajustado pelo "sorriso"
(`iv_do_sorriso`), vendido pela oferta de compra estimada (o meio spread medido na cadeia, ou 3%, arredondada para baixo
no tique de 0,0001 da moeda), strikes de 1.000 (BTC) e 50 (ETH), vencimentos toda sexta às 08h UTC e entrega pelo
fechamento da vela das 07h–08h. Sem o DVOL, a volatilidade realizada de 30 dias × 1,1.

**Revisão de 09/11/2026** (pedido do Alediov, pelo teste no passado: put30 +3,3%, putstop +3,6%, eth_put15 +4,3%, mas
calls cobertas, strangle e a mensal negativas, Sharpe negativo em todas e o CDI ~6,7% no período):

- **Réguas** (`grupo` "Referência", por último): `segbtc` (só segurar BTC), `segeth` (só segurar ETH; as calls
  cobertas se comparam com elas) e `usdc` (USDC na Aave; as puts se comparam com ela). Começam na mesma 1ª sexta que as
  outras. Sem o juro da Aave, o `usdc` fica com `semDados`.
- **Garantia rendendo** (`put30C`, `putstopC`, `eth_put15C`, `grupo` "Garantia rendendo"): a garantia em dólar fica no
  empréstimo de USDC da Aave v3 na Base, rendendo o juro de cada dia (o mesmo GraphQL do looping/funding). Pôr lá custa
  `CAIXA_IDA` (o saque da corretora + o gás) uma vez; cada pagamento (vencimento dentro ou recompra) tira o valor da Aave
  pagando `CAIXA_VOLTA` (o gás). SUPOSIÇÃO: o dólar vai e volta pela própria Base (a Deribit recebe e manda USDC em
  mais de uma rede), então sem ponte; se precisasse de ponte, somaria ~0,04% por ida. Na Deribit de verdade a garantia
  precisa estar na corretora: guardá-la na Aave e só mandar o que for pago é a simplificação desta versão (como numa
  corretora que aceitasse um depósito que rende como garantia).
- **Prêmio caro** (`put30vrp`, `eth_put15vrp`, `grupo` "Prêmio caro"): só vende na sexta em que a volatilidade
  implícita (o DVOL; sem ele, a da opção no dinheiro da cadeia) ÷ a realizada de `VRP_DIAS` dias (de hora em hora,
  √(24 × 365)) ≥ `VRP_MIN` (1,2: a implícita costuma ficar ~10–15% acima da realizada; 20% a mais é um prêmio
  claramente caro). Nas semanas de fora, a garantia fica no USDC da Aave. Os eventos levam `motivo` "caro" (vendeu) ou
  "barato" (ficou de fora), com os dois números.
- **A roda** (`roda`, `eth_roda`, `grupo` "A roda"): vende a put de delta 0,30; se ela vence dentro, fica com a moeda
  (comprada no strike) e passa a vender a call de delta 0,30 sobre ela até ser chamada (vende a moeda no strike) e volta
  para a put. Eventos `trocou` com `motivo` "exercida" (put → moeda) e "chamada" (moeda → put); `extra.fase`.
- **Teste no passado mais realista** (`HIST_V` 2): o sorriso (a razão volatilidade do strike ÷ DVOL por delta, medida em
  cada rodada na cadeia da semana e guardada nas últimas `SORRISO_RODADAS`; sem medida, `SORRISO_PADRAO`), o meio spread
  medido na cadeia (mediana por delta; sem medida, 3%) e a oferta arredondada para baixo no tique; `historico.janelas`
  (30 dias a cada 7) contra a régua certa (`contra`: "usdc" nas puts, "segbtc"/"segeth" nas calls cobertas, "cdi" no
  strangle, na roda e nas réguas).
- **A conta por dentro** (`extra.porDentro`), o empate (`extra.empate`: quantas semanas de prêmio pagam os custos e
  quanto os prêmios já deixaram) e a pior semana (`extra.piorSemana`: o pior vencimento e quantas semanas de prêmio
  médio ele apagou).
- **Evolução** (19/11/2026, `opcoes_evolucao.md`): a espécie "venda de prêmio" (controle = put15), refeita pela
  `Conta` com o `MercadoHist` sobre um banco de horas (velas e DVOL, `est["bancoEv"]`); bloco `evolucao` da saída.
- **Teste de estresse** (`estresse` na versão): queda de 15% e 30% num fim de semana (2 dias, volatilidade × 1,3) e,
  nas que seguram a moeda ou vendem call, alta de 15% e 30% (volatilidade × 1,1), sobre as posições abertas agora (ou,
  sem elas, as que a versão venderia agora pela cadeia), em US$, em % da conta e em semanas de prêmio médio do passado.

Amostras conferidas (Teste de alcance, 03/11/2026): book summary
`{"instrument_name": "BTC-13NOV26-83000-P", "bid_price": 0.071, "ask_price": 0.0755, "mark_price": 0.07326236,
"mark_iv": 38.31, "underlying_price": 77679.18, "estimated_delivery_price": 77548.61, …}` (preços na moeda);
índice `{"index_price": 77550.59, "estimated_delivery_price": …}`; entrega `{"data": [{"date": "2026-11-03",
"delivery_price": 76731.9}], "records_total": 2658}`; DVOL (resolução 3600) `{"data": [[ms, abre, máx., mín., fecha]]}`.
