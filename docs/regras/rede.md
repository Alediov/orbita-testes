# rede

Cliente HTTP pequeno das formas da fase 2 e 3 (looping, opções e pools), só leitura, só biblioteca padrão, sem chave.

Fontes gratuitas, todas testadas de dentro do GitHub Actions no "Teste de alcance" de 03/11/2026 (plano em
odonto-quest/docs/plano-testes-mercado-2.md; as amostras das respostas estão anotadas em cada módulo):

- Deribit pública (`www.deribit.com/api/v2/public/<método>`): cadeia de opções, índice, DVOL e preços de entrega;
- API GraphQL do Aave (`api.v3.aave.com/graphql`): mercados da Base e o histórico diário de juros;
- API de leitura da Morpho (`api.morpho.org`, pública, sem chave): os cofres de USDC na Base e o histórico
  diário da taxa (looping, régua "Só USDC na Morpho"; os nomes dos campos não foram conferidos daqui);
- DefiLlama (`yields.llama.fi`): o histórico diário do rendimento do staking (Lido) e, pelo `/pools` e `/chart`, o
  depósito de USDC da Moonwell na Base (e a reserva da Morpho);
- RPC público da Base (`base-rpc.publicnode.com`): eventos do pool da Uniswap, leitura de contratos e preço do gás.
  (O `mainnet.base.org` devolveu 429 no getLogs; o publicnode serviu. Mais de ~30 dias para trás o publicnode pede
  chave: "Archive requests require a personal token"; no máximo 20.000 eventos por pedido.)
- GeckoTerminal (`api.geckoterminal.com/api/v2`): pools e velas de minuto. Limite público de 30/min, mas o IP do
  Actions é dividido com outros (de 25 pedidos seguidos só 6 passaram): um pedido a cada `INTERVALO["gecko"]` e, no 429,
  espera de 30 s, 60 s e 90 s;
- DexScreener (`api.dexscreener.com`): os pares de até 30 tokens por pedido; RugCheck (`api.rugcheck.xyz`): os riscos
  de um token; RPC público da Solana (`solana-rpc.publicnode.com` e, para o que ele só dá com chave, o nó oficial,
  `api.mainnet-beta.solana.com`): os sinais do lançamento e a taxa de prioridade;
- PumpPortal (`wss://pumpportal.fun/api/data`): os lançamentos do pump.fun (grátis; as negociações por token são pagas
  e não são usadas), por um cliente de websocket mínimo (`ws`, só biblioteca padrão);
- Jito (`bundles.jito.wtf/api/v1/bundles/tip_floor`, público, sem chave): as gorjetas que entraram nos últimos blocos
  (percentis, em SOL), para o custo de cada operação dos memecoins;
- gateways IPFS públicos (o da Pinata e, se falhar, o `ipfs.io`): os metadados de um token (só para saber SE tem site ou redes; o link nunca é
  guardado), lidos até `LIMITE_META` bytes. O endereço vem do próprio lançamento e só é aberto quando aponta para um
  CID do IPFS (pedido sempre a eles) ou para o arweave.net.
- Polymarket (mercados de previsão, `previsao.md`; desde 09/11/2026, sem chave): a Gamma API
  (`gamma-api.polymarket.com`: mercados, eventos e a resolução), o CLOB (`clob.polymarket.com`: livro),
  a Data API (`data-api.polymarket.com`: negociações públicas, `prices-history` e o ranking) e, de reserva para o
  ranking, o `lb-api.polymarket.com`; a Kalshi (`api.elections.kalshi.com/trade-api/v2`, a lista pública de mercados) e
  a Manifold (`api.manifold.markets/v0`, dinheiro de mentira) como referência de preço. Os nomes dos campos foram
  escritos sem acesso a elas daqui: a 1ª rodada de verdade registra a estrutura de cada resposta no log.

`pedidos` conta todas as tentativas; `contagem` separa por fonte. `Erro.codigo` traz o código do erro do JSON-RPC
(o publicnode diz no texto o intervalo menor quando a resposta passaria de 20.000 eventos).
