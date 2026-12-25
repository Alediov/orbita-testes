# robos

Robôs de grade e DCA, NO PAPEL (plano: docs/plano-testes-mercado-2.md, seção 5; formato: docs/FORMATO.md).
Nenhuma ordem, nenhuma conta, nenhuma chave: só as velas públicas da Hyperliquid (à vista e perpétuo) e o
financiamento de hora em hora.

Como a simulação anda:
- ao vivo, nas velas de 1 minuto: cada rodada continua do último minuto já processado (guardado no estado) até agora;
  se o buraco for maior do que as velas de 1 minuto alcançam (~3,5 dias), usa o intervalo mais fino que ainda cobre
  (5 min, 15 min, 1 h; `hl.intervalo_para`);
- teste no passado nas velas de 1 hora, ~180 dias, refeito no máximo uma vez por semana;
- dentro de cada vela o caminho do preço é o PIOR para o robô: abre → mínima → máxima → fecha ou abre → máxima →
  mínima → fecha (simula os dois e fica com o de menor patrimônio no fechamento);
- ordem limite só executa se o preço passar um tique além dela (`TIQUE`, 0,01%: a fila do livro);
- taxas: ordem limite 0,015% no perpétuo e 0,04% no à vista; a mercado 0,045% e 0,07%, mais um deslize de 0,05%
  (como no sim.md para BTC e ETH);
- perpétuo: financiamento de hora em hora (comprado paga a taxa positiva), margem isolada da conta e liquidação quando
  o patrimônio cai abaixo da manutenção, mmr = 1 / (2 × alavancagem máxima do ativo), como no sim.md; liquidada, a
  conta perde a margem e para.

Revisão de 09/11/2026 (pedido do Alediov, pelos 6 primeiros dias ao vivo):
- réguas (`grupo` "Referência"): só segurar BTC (que é também o "tudo no dia 1" do DCA: os US$ 1.000 que o DCA compra em
  20 semanas, de uma vez) e só segurar ETH;
- grade com saída (`saida`): fecha tudo quando o preço passa SAIDA_ALEM degrau além da borda OU a conta cai SAIDA_QUEDA
  do melhor momento desde a montagem; remonta em volta do preço depois de SAIDA_ESPERA, quando o vai e vem das últimas
  24 h (máxima − mínima ÷ preço) fica em SAIDA_CALMA ou menos;
- grade pela oscilação (`vol` = k): meia-largura = k × a oscilação diária (desvio dos retornos de hora em hora dos
  últimos 7 dias × √24), recentrada toda segunda (Brasília), pagando a troca;
- grade neutra 1× em SOL e HYPE; DCA com o caixa na Aave (os custos e o juro do funding.md);
- a conta por dentro (`extra.porDentro`) em toda conta e as janelas de 30 dias a cada 7 no teste no passado
  (`historico.janelas`, contra o CDI do mesmo período).

Indicadores (pedido do Alediov, 25/11/2026, pelas ideias dos vídeos de análise técnica): uma versão por indicador
(`grupo` "Indicadores"), no bitcoin à vista, 1×, decidindo na virada de cada hora pelas velas de 1 h: Ichimoku
(`ichimoku`), DMI/ADX (`dmi`), VWAP (`vwap`, pelo volume das velas, guardado no 4º número de cada hora do buffer), KST
(`kst`), Chande Kroll (`chande`), pivôs do dia anterior (`pivo`) e o cruzamento de médias com alvo e stop (`mmalvo`:
alvo `alvo` checado a cada vela, como o stop, e sem a pausa de um dia depois do stop, `pausa` 0). O RSI da família é o
`rrsi`, que já existia. As réguas são o segurar BTC e o CDI (as métricas de toda conta).

Estado (`ctx.est`):
    {"pares": {"BTC": "@142", …}, "paresEm": ms, "levMax": {"BTC": 40}, "levEm": ms,
     "vivo": {id: {"curva": Curva.para_json(), "bot": {estado do robô, "ate": ms já processado}}},
     "hist": {"em": ms, "contas": {id: conta do teste no passado}}, "eventos": [...]}
