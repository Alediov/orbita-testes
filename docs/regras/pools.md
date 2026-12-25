# pools

Pools de liquidez concentrada na Base, NO PAPEL (plano: docs/plano-testes-mercado-2.md, seção 3; formato:
docs/FORMATO.md). Nenhuma carteira, nenhuma ordem, nenhuma chave: só o RPC público da Base.

A ideia: emprestar as duas moedas de um par para quem troca uma pela outra no pool e ganhar a taxa de cada troca. Numa
faixa de preço estreita a mesma quantia rende mais taxa, mas quando o preço sai da faixa a posição para de ganhar e fica
toda na moeda que caiu (a perda impermanente). Reposicionar (tirar, trocar e pôr de novo em volta do preço novo) custa
a troca e o gás e "realiza" a perda.

Desde 09/11/2026 (pedido do Alediov: de um pool para cinco), `POOLS`:

- `weth_usdc`: Uniswap v3 WETH/USDC 0,05% (o de sempre; as 10 versões e o histórico ficam como estavam);
- `cbbtc_usdc`: Uniswap v3 cbBTC/USDC (a faixa de taxa com mais trocas, escolhida na 1ª rodada pela fábrica);
- `weth_cbbtc`: Uniswap v3 WETH/cbBTC (par correlacionado; a conta é MEDIDA EM BITCOIN, convertida em dólar pelo
  preço do bitcoin no dia em que começou, como as versões wstETH do looping: mostra só o pool contra segurar bitcoin);
- `aero_weth_usdc`: Aerodrome Slipstream WETH/USDC (liquidez concentrada; cada versão em dois jeitos: "sem gauge",
  que ganha as taxas das trocas menos a parte que vai ao gauge (`unstakedFee`), e "no gauge", que NÃO ganha taxa e
  sim AERO, vendido uma vez por dia);
- `estavel`: o par de dólares estáveis com mais trocas entre USDC/USDT e EURC/USDC, no Uniswap v3 ou no Slipstream;
- `brz`: o real digital (BRZ) contra USDC só como OBSERVADOR (volume e liquidez; em 09/11/2026, todos os 28 pools do
  BRZ na Base somavam ~US$ 10 mil de volume por dia e ~US$ 100 mil de liquidez: pequeno demais para o papel; o BRLA
  não tem pool com volume na Base). Vira teste quando passar de `OBSERVADOR_VIRA` de volume por dia.

Fonte: CADA TROCA do pool, pelos eventos `Swap` no RPC público `base-rpc.publicnode.com` (o `mainnet.base.org` dá 429 no
getLogs). O Slipstream (fork do Uniswap v3) emite o MESMO evento (mesmo tópico); o PancakeSwap v3, não (tem dois campos
a mais: não é usado). Cada evento traz o preço depois da troca (`sqrtPriceX96`), a liquidez ativa e o tick. Como só as
trocas mexem no preço, o caminho do preço entre uma troca e a seguinte é conhecido, e a taxa da nossa posição sai EXATA
pela matemática do v3: numa subida de √P de a até b dentro da faixa, entra L·(b − a) do token1; numa descida,
L·(1/a − 1/b) do token0; a taxa é esse valor × taxa ÷ (1 − taxa), na moeda que entrou. Não depende da liquidez dos outros
(a nossa é pequena demais para mexer no preço). As faixas são arredondadas aos ticks do pool. Gás medido a cada rodada
(`eth_gasPrice`) × as unidades de cada operação + uma estimativa fixa da taxa de dados da L1 (`L1_US`).

Faixas pela volatilidade (pools novos): "estreita", "média" e "larga" = 1, 3 e 8 vezes a volatilidade DIÁRIA medida no
próprio pool (média exponencial dos retornos de hora em hora, meia-vida de 7 dias, `Volatilidade`), calculada na hora de
pôr ou reposicionar (a largura usada vai no `extra.largura`). O WETH/USDC continua com as faixas fixas de ±1/±3/±10%.

Emissões do Aerodrome (aproximado): o gauge paga `rewardRate` AERO por segundo, dividido entre a liquidez EM STAKE que
está ativa no preço de agora. A nossa parte numa troca = rewardRate × tempo × L ÷ (liquidez em stake ativa + L). A
liquidez em stake só é lida a cada rodada (`stakedLiquidity()` ÷ `liquidity()` = a fração em stake); entre as rodadas,
supõe-se a mesma fração da liquidez ativa de cada evento. A taxa de emissão e o preço do AERO (GeckoTerminal) também só
são lidos a cada rodada; no passado (antes da 1ª leitura) vale a primeira. Por isso as versões "no gauge" saem
`aproximado: true`.

Limites do publicnode (Teste de alcance, 03/11/2026): no máximo 20.000 eventos por pedido (o pedaço começa em 10 mil
blocos e se ajusta: erro → metade; poucos eventos → dobra até 40 mil) e nada além de ~30 dias para trás ("Archive
requests require a personal token"). Por isso o "teste no passado" são os 28 dias antes do começo e depois anda junto
com o ao vivo (as mesmas trocas); na 1ª vez leva vários minutos e, se o prazo da rodada acabar, continua na rodada
seguinte. Com vários pools, o ao vivo de todos vem primeiro e os passados se revezam (`vez`): cada rodada começa por um
pool diferente. Um pedido a cada `rede.INTERVALO["base"]` s.

Tempo: a Base faz um bloco a cada 0,2 s, exatos, desde 05/11/2026 às 18h UTC (atualização Denim; antes, 2 s); a hora de
um bloco = a do bloco de referência da rodada (`latest`) ± 0,2 s por bloco. Cada rodada confere esse ritmo com o bloco de
um dia antes e PARA se ele mudar: até 22/12/2026 o código ainda contava 2 s, e tudo o que depende da hora ("1 h fora", a
olhada do dia, os 28 dias do passado, o AERO por segundo) saiu 10 vezes errado. Por isso as contas recomeçaram
(`relogio_certo`).

CONFERIDO (Teste de alcance): `eth_getLogs` do WETH/USDC com o tópico do Swap. CONFERIDO daqui só pelo cálculo: o
tópico do Swap e os seletores (keccak de `keccak`, que bate com os valores conhecidos). NÃO conferidos (a 1ª rodada de
verdade registra no log a escolha de cada pool, com os candidatos, token0/token1, taxa, espaço dos ticks, decimais e o
volume da última hora, e a 1ª leitura do gauge): os endereços dos pools candidatos (de páginas públicas: DexPaprika,
TradingStrategy, Portals, 09/11/2026), as fábricas (Uniswap v3 `UNI_FABRICA`; Slipstream `AERO_FABRICAS`), as funções
do Slipstream (`gauge()`, `stakedLiquidity()`, `unstakedFee()`, `rewardRate()`/`periodFinish()` do gauge) e o caminho
do preço do AERO no GeckoTerminal. Um candidato que não responde ou não é o par certo é ignorado; um pool sem candidato
bom fica de fora da rodada (com o erro), e os outros seguem.
