# looping

Empréstimo em cascata (looping) no Aave v3 da Base, NO PAPEL (plano: docs/plano-testes-mercado-2.md, seção 8;
formato: docs/FORMATO.md). Nenhuma carteira, nenhuma ordem, nenhuma chave: só leituras públicas.

A ideia: depositar uma moeda, tomar outra emprestada contra o depósito, trocar pela primeira e depositar de novo,
várias vezes (na vida real, de uma vez só, com um empréstimo relâmpago). O rendimento do depósito e o juro do empréstimo
ficam multiplicados. Se a garantia passar a valer pouco perto da dívida (fator de saúde < 1), o protocolo vende parte
dela com multa: a liquidação.

- **wstETH × WETH** (modo eficiente do Aave, "e-mode" das moedas ligadas ao ether): o wstETH é ether em staking (rende
  ~3% ao ano pelo próprio preço em ether); a dívida é em ether. O preço do ether não importa: o Aave avalia o wstETH
  pela taxa de troca do staking (não pelo mercado), então o fator de saúde só anda pelo juro contra o staking. O perigo
  é o juro do ether passar o rendimento do staking (aí cada × multiplica o prejuízo). Até 6× (regra do Alediov).
  **A conta destas versões é medida em ether**, convertida em dólar pelo preço do ether no dia em que a conta começou
  (`pref`): o que sobra é só o laço (staking contra juro), comparável com a régua "Só wstETH". Em dólar de verdade a
  conta subiria e cairia junto com o ether (quem começa com dólar compra ether); esse valor vai em `extra.emDolar` e o
  retorno e a pior queda em dólar em `extra.dolar`.
- **ETH × USDC**: deposita ether, toma dólar, compra mais ether: uma aposta alavancada na alta, com liquidação de
  verdade quando o ether cai. 1,5× e 2×, uma delas com defesa (desalavanca quando o fator de saúde cai a 1,3).
- **Só USDC**: depositar dólar sem laço, a régua (na Aave e, desde 09/11/2026, num cofre de USDC da Morpho e na
  Moonwell).

Simulação: juros compostos dos dois lados com a taxa diária do Aave (`supplyAPYHistory`/`borrowAPYHistory`, 365 dias);
o staking do wstETH pela taxa diária do Lido na DefiLlama; o ether pelas velas da Hyperliquid (1 h ao vivo, 1 dia no
teste no passado), com o fator de saúde = garantia × limite de liquidação ÷ dívida conferido pela MÍNIMA da vela;
liquidação pela regra do Aave v3 (metade da dívida, ou toda abaixo de 0,95, com o bônus do ativo para o liquidante),
em cascata enquanto o fator continuar abaixo de 1. Montar e desmontar: troca de 0,05% + deslize de 0,03% sobre o que é
trocado, empréstimo relâmpago de 0,05% sobre a dívida e o gás da Base.

**Revisão de 09/11/2026** (pedido do Alediov, depois de ver o teste no passado):

- **Por que wst1, wst3 e wst6 davam quase o mesmo no passado (+2,35%, +2,36%, +2,36% em ether)**: NÃO era defeito.
  As taxas já eram as de cada dia (o staking do Lido muda todo dia na DefiLlama, e o juro do ether também; refazendo a
  conta pelas curvas do looping.json real de 09/11/2026, o staking implícito andou entre 2,2% e 2,6% e o juro do ether
  entre 1,6% e 2,5% ao longo do ano). O que aconteceu: na média do ano o staking pagou só uns 0,14 ponto ao ano a mais
  que o juro do ether (e em 36% dos dias o juro passou o staking), então cada × a mais rendeu ~0,14% do dinheiro no
  ano, e montar custa ~0,13% do dinheiro por × a mais (troca 0,05% + deslize 0,03% + relâmpago 0,05%). Um empatou com o
  outro: o laço só ganhou da régua nos meses
  em que a diferença foi maior, e devolveu nos meses em que o juro do ether passou o staking. Hoje (09/11) a diferença
  é ~0,25 ponto e por isso o "rende agora" do 6× (3,26%) é maior que o do 1× (2,26%). Para ver isso de perto: a conta
  por dentro (`extra.porDentro`) e o empate (`extra.empate`).
- **Laço quando compensa** (`wstAuto3`, `wstAuto6`): começa no 1× (só wstETH) e monta o laço quando a diferença entre o
  staking (+ o depósito do wstETH) e o juro do ether passa de `AUTO_ENTRA` (0,5 ponto ao ano) na média de
  `AUTO_DIAS_ENTRA` (14) dias, com o juro do dia abaixo do staking e o ganho do laço pagando montar e desmontar em
  `AUTO_PAGA_DIAS` (60); desmonta para 1× quando a diferença, na média de `AUTO_DIAS_SAI` (7) dias, fica negativa
  (`AUTO_SAI`), depois de `AUTO_FICA_DIAS` (30) dias montado, ou já quando o juro do ether passa o staking por
  `AUTO_DISPARA` (2 pontos: disparou). Decide uma vez por dia (UTC), só com as taxas até o dia que acabou, paga montar e
  desmontar (troca + deslize sobre o que muda, relâmpago sobre a dívida que muda, gás) e o evento leva o `motivo`
  ("compensa", "diferenca", "juro").
- **ETH 2× só na alta** (`eth2tend`): 2× (ETH × USDC) só com o ether acima da média de `MEDIA_DIAS` (50) dias de
  fechamentos (com menos dias, a dos que houver, mínimo `MEDIA_MIN`); abaixo, vende tudo, paga a dívida e deixa o
  dólar no depósito de USDC do Aave. Decide uma vez por dia pelo fechamento do dia anterior; motivo "alta" ou "queda".
- **Onde o dólar rende mais** (`morpho`, `moonwell`, réguas): o mesmo "Só USDC", num cofre grande de USDC da Morpho na
  Base (API pública `api.morpho.org`; reserva pela DefiLlama) e na Moonwell (pela DefiLlama, `/pools` e
  `/chart`). Os nomes dos campos foram escritos sem acesso às fontes: a 1ª rodada registra a estrutura no log. Fonte que
  falha: a versão fica com `semDados` (o motivo) e `aoVivo`/`historico` null; nunca derruba a forma.
- **Teste de estresse** (`estresse` em cada versão de laço): o juro em que o laço passa a perder, quantos dias de juro
  a 2× e 5× o de hoje apagam um ano de ganho, e no wstETH o efeito de um desvio de −2%, −5% e −6% do wstETH no mercado
  (como o stETH em 2022) no fator de saúde: o oráculo do Aave para o wstETH usa a taxa de câmbio do staking (wstETH →
  stETH, com o stETH = ether), não o preço de mercado; então um desvio NÃO liquida, mas quem precisar sair na hora
  vende com o desconto, e o desconto pesa alavancagem × desvio no patrimônio (6% × 6 = 36%).
- **Empate** (`extra.empate`): quanto custou montar e em quantos meses o ganho extra do laço sobre a régua paga isso,
  pelas taxas de agora; `jaPagou` pelo acumulado.
- **A conta por dentro** (`extra.porDentro`): staking, juro recebido, juro pago, troca, deslize, relâmpago, gás,
  liquidações, preço (o que sobra) e o resultado.
- **Janelas de 30 dias** (`historico.janelas`): contra a régua certa (as de ether contra "Só wstETH", o "Só wstETH"
  contra o ether parado, as de dólar contra o CDI).
