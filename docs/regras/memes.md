# memes

Memecoins do pump.fun (Solana) como OBSERVATÓRIO, NO PAPEL (plano: docs/plano-testes-mercado-2.md, seção 6; formato:
docs/FORMATO.md). Nenhuma carteira, nenhuma ordem, nenhuma chave: só fontes públicas e gratuitas.

O papel não consegue imitar quem compra no mesmo bloco do lançamento (os robôs de quem lança), e os golpes acontecem em
segundos. Por isso esta forma é um observatório honesto, sem viés de sobrevivência: "de N lançamentos, quantos
dobraram, quantos morreram, quantos foram golpe, e quanto cada regra simples teria dado". A conta de cada regra existe
(para o Placar), mas o aviso é que o real tende a ser pior.

Como funciona ("amostra de 24 h atrás"; job próprio, `memes.yml`, 3 vezes por dia desde 09/11/2026):
1. **Ouvir**: o websocket do PumpPortal (`subscribeNewToken`, grátis) por até `OUVIR_S` s (6 min; ~7 lançamentos do
   pump.fun por minuto → ~40 por rodada, ~120 por dia; eram 10 min até 22/12/2026, mais do que o GeckoTerminal deixa ver). A amostra é TODO lançamento do pump.fun ouvido na
   janela; se passar de `AMOSTRA`, um sorteio simples sem reposição (`random.Random(agora).sample`): todos com a mesma
   chance, inclusive os que vão morrer (o destino não é conhecido na hora). O viés que sobra é o do horário: 3 janelas
   fixas por dia (00h41, 08h41 e 16h41 de Brasília), anotado no `config.amostragem`.
2. **Logo depois de ouvir** (os sinais da hora do lançamento; tokens com 0 a ~14 min de vida): RugCheck (riscos
   "danger"); os metadados do token no IPFS (só SIM/NÃO para site ou redes: o link e o nome nunca são guardados); pelo RPC
   público da Solana, as assinaturas da curva do token (`getSignaturesForAddress`: quantas compras no MESMO slot da
   criação, o "bundle", e as do 1º minuto), as primeiras `TX_POR_TOKEN` compras (`getTransaction`: quem comprou cedo e
   quanto SOL o bundle pôs), os maiores donos (`getTokenLargestAccounts`, tirando a própria curva: a concentração dos 10
   maiores), quantas transações a carteira do criador já tinha (`getSignaturesForAddress`, carteira nova = menos de
   `NOVA_TX`) e se o criador já vendeu tudo (`getTokenAccountsByOwner`). O histórico do criador são contagens por
   endereço do que o próprio observatório viu (lançamentos ouvidos, analisados, mortos, que dobraram), com limite. Só
   depois disso a rodada olha as amostras antigas, com o tempo que sobra (no mínimo `RESERVA_ANALISE_S`); o que não couber
   fica para a próxima.
3. **24 h depois**: a DexScreener (até 30 tokens por pedido) diz quais tiveram negociações, os pares (a curva do pump.fun
   e, se graduou, a PumpSwap) e o preço de agora; quem falta nela é procurado no GeckoTerminal (só contam a curva
   em SOL e o pool da PumpSwap em SOL: um pool qualquer não é a graduação); para os que negociaram,
   as velas de minuto do GeckoTerminal (`currency=token`: o preço em SOL; as primeiras `VELAS` minutos da curva e, se
   graduou, `VELAS` minutos do pool a partir da graduação). Com elas, a curva de cada token (5 min, 1 h, 6 h e 24 h), as
   regras, os sinais de golpe e as carteiras que chegaram cedo (contadas pela semana). E o criador de novo (vendeu tudo
   em 24 h?).
4. **7 dias depois**: os que ainda negociavam em 24 h (ou graduaram) são vistos de novo com velas de 1 h do GeckoTerminal
   (o ponto de 7 dias, a máxima da semana e, nos graduados, as 24 h depois da graduação); os mortos em 24 h contam como
   mortos em 7 dias.
5. **As regras** (US$ 10 por token): na curva, a compra e a venda saem da conta da própria curva (reservas virtuais de 30
   SOL e 1,073 bi de tokens: k = vSol × vTokens; dado o preço, vSol = √(preço × k)), então o deslize da nossa compra é
   exato; no pool depois da graduação, o mesmo com o pool inicial de `AMM_SOL` SOL × `AMM_TOKENS` tokens. Custos (ver
   `CUSTOS`): a taxa do pump.fun (`TAXA_CURVA` por lado na curva, `TAXA_AMM` no pool), a taxa base da rede, a de
   prioridade (a mediana medida × `CU_OPERACAO`) e a gorjeta da Jito (a mediana dos últimos blocos; sem ela,
   `GORJETA_PADRAO`). "1º minuto" compra pelo fechamento do 1º minuto, DEPOIS dos robôs do bloco do lançamento (sem vela
   no minuto, pelo preço depois do bundle). Saída: dobrou → vende; −50% → vende; 30 min → vende (dentro de uma vela, a
   pior hipótese: o −50% antes do dobro).

Nomes, símbolos e links dos tokens NÃO são guardados nem mostrados (qualquer um escolhe o nome, inclusive ofensivos): só
o endereço encurtado. Os endereços das carteiras (públicos) ficam no estado com contagens; na saída, encurtados.

Amostras conferidas (log da 1ª rodada real, 07/11/2026): PumpPortal `signature, mint, traderPublicKey, txType,
initialBuy, solAmount, bondingCurveKey, vTokensInBondingCurve, vSolInBondingCurve, marketCapSol` (e `pool`); DexScreener
`chainId, dexId, url, pairAddress, baseToken, quoteToken, priceNative, priceUsd, txns, volume`; velas do GeckoTerminal
`data.attributes.ohlcv_list`. NÃO conferidos (a 1ª rodada de verdade registra a estrutura no log): `uri` do PumpPortal,
`liquidity`/`pairCreatedAt` da DexScreener, `risks[].level` do RugCheck, as respostas do RPC (`slot`, `blockTime`,
`transaction.message.accountKeys`, `meta.pre/postTokenBalances`, `value[].uiAmount`), as gorjetas da Jito
(`landed_tips_50th_percentile`), os metadados (`twitter`, `telegram`, `website`) e as velas de hora; e a tabela de taxas
do pump.fun (muda com o valor de mercado).
