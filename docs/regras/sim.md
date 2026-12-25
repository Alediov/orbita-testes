# sim

Cópia no papel de uma carteira da Hyperliquid (só simulação: nenhuma ordem, nenhuma conta, nenhuma chave).

Uma `Conta` fictícia (US$ 1.000 por padrão) copia as operações de UMA carteira com uma alavancagem máxima e um atraso:

- a cada operação da carteira (grupo de execuções da mesma moeda em até 60 s), o robô põe a SUA posição naquela moeda
  na mesma fração do patrimônio que a carteira tem (posição depois da operação × preço ÷ valor da conta dela);
- garantia ISOLADA por posição: margem = valor da posição ÷ alavancagem (a menor entre a da conta fictícia e a máxima do
  ativo); sem caixa livre para a margem, a posição fica menor (é o limite da alavancagem);
- preço de execução = preço do mercado no instante da operação + atraso (vela que contém o instante, interpolada entre a
  abertura e o fechamento) piorado por uma diferença de preço conservadora (`deslize`);
- taxa de quem tira liquidez (nível base da Hyperliquid: 0,045%) sobre o valor negociado; mudanças menores que US$ 10
  (a ordem mínima da Hyperliquid) são ignoradas, menos o fechamento;
- financiamento de hora em hora (`fundingHistory`): posição comprada paga a taxa positiva, vendida recebe; sai da margem
  isolada, como na Hyperliquid;
- liquidação quando margem + resultado não realizado < margem de manutenção, que é metade da margem inicial na
  alavancagem máxima do ativo (documentação de margem da Hyperliquid): mmr = 1 / (2 × alavancagem máxima). Conferida
  pelas máximas e mínimas das velas; liquidada, a conta perde a margem daquela posição e segue com o resto. Na vela em
  que a posição abriu, só o fechamento conta (a máxima ou a mínima podem ter vindo antes da entrada).

Variantes (pedidos do Alediov, 02/11/2026, 19h08; `variante` da conta, chave "3x1s" etc.):
- "s" SAÍDAS DE SEGURANÇA: além de seguir a carteira, fecha a posição aberta há mais de 3 dias (`TEMPO_MAX_MS`) e a que
  perder mais de 5% da conta (`STOP_CONTA`, sobre o patrimônio na entrada; conferido pelas velas, como a liquidação).
  Depois de sair (e de uma liquidação), fica fora daquela moeda até a carteira ABRIR uma operação nova nela (sair do zero
  ou virar de lado).
- "l" ORDEM LIMITE (melhor caso): nas operações em que a carteira usou ordem limite (maior parte do volume com
  `crossed` false), a cópia paga a taxa de quem deixa ordem no livro (0,015%) e não tem deslize; nas outras, igual.
- "m" SÓ AS MOEDAS BOAS: só copia as moedas da lista `moedas` (escolhidas antes do início da cópia).
- "a2"/"a3" AMPLIFICADA (02/11/2026, 19h43): a fração do patrimônio da carteira × 2 ou × 3 (até `FRACAO_MAX`); a
  margem continua isolada e o teto é a alavancagem da conta e a máxima do ativo.
- "f" ENTRADA FIXA ("como no vídeo"): cada operação nova da carteira (abertura ou aumento) usa US$ 50 de margem
  (`MARGEM_FIXA`) × a alavancagem da conta (até a máxima do ativo); quando a carteira reduz ou fecha, a cópia reduz ou
  fecha na mesma proporção; virada de lado: fecha e abre com a margem fixa; sem caixa para os US$ 50, não abre. Não
  depende do patrimônio da carteira.
- "p20"/"p25"/"p30" PARAR DE COPIAR (09/11/2026, pedido do Alediov: "parar de copiar quem afunda"): copia como a
  proporcional, mas confere o patrimônio da cópia DE HORA EM HORA (e a cada operação); quando ele fica 20, 25 ou 30%
  abaixo do melhor momento da cópia, fecha tudo (a mercado: taxa cheia e deslize) e larga a carteira para sempre (o
  dinheiro fica parado). Conferir de hora em hora quer dizer que a saída pode vir um pouco depois do limite exato.

Tudo em milissegundos UTC. Puro: os preços e o financiamento chegam prontos (`Mercado`).
