# previsao

Mercados de previsão, NO PAPEL (formato: docs/FORMATO.md, "Mercados de previsão"). Pedido do Alediov,
09/11/2026. **Só observação**: desde abril de 2026 o Brasil bloqueou a Polymarket e a Kalshi; aqui não há conta,
ordem, carteira nem chave de verdade. Só dados públicos e gratuitos, lidos pela `rede.md` (com o freio por fonte):

- Polymarket Gamma (`gamma-api.polymarket.com/markets`): os mercados abertos (preço, melhor compra/venda, volume,
  liquidez, fim) e os encerrados (a resolução: `outcomePrices` vira ["1","0"] ou ["0","1"]);
- Polymarket CLOB (`clob.polymarket.com`): o livro de cada lado (`/book?token_id=`), para o preço de entrada com o
  deslize (o histórico de preços saiu daqui: aposentado com HTTP 410, visto em 22/12/2026);
- Polymarket Data (`data-api.polymarket.com`): o ranking da semana (`/v1/leaderboard`; reserva `lb-api…/profit`) e as
  negociações públicas de cada carteira (`/trades?user=`) e o histórico de preços
  (`/v2/prices-history?token_id=<token>&start&end&bucket_seconds`);
- Kalshi (`api.elections.kalshi.com/trade-api/v2/markets`, a lista pública) e Manifold (`api.manifold.markets/v0`,
  dinheiro de mentira) só como referência de preço no mesmo evento.

Os nomes dos campos foram escritos SEM acesso a essas fontes (a rede desta sessão as bloqueia): cada resposta tem a
estrutura registrada no log na 1ª vez (`estrutura`) e os campos são lidos com alternativas. Fonte que falha vira
`semDados` com o motivo; a forma continua com o resto.

As versões (contas fictícias de US$ 1.000; US$ 20 por posição; entrada = melhor oferta de venda do livro + o deslize
de andar pelo livro com os US$ 20; taxa da Polymarket onde o mercado tiver; saída pela resolução oficial; marcadas pela
melhor oferta de compra, o que se receberia vendendo agora):

1. **Observatório de calibração** (sem conta, `calibracao`): de cada mercado encerrado (volume ≥ US$ 5 mil, aberto por
   2 dias ou mais, sim ou não), o preço do "Sim" 24 h, 7 dias e 30 dias antes do fim × o que aconteceu; por faixa de
   10 pontos, a frequência real com o intervalo de Wilson, e o Brier score por categoria. "A multidão acerta?".
2. **Favorito perto do fim** (`fav90`, `fav95`): compra o lado a 90% (95%) ou mais faltando até 7 dias, até 99%. A
   "colheita de centavos": ganha pouco quase sempre; a conta mede a cauda (`extra.cauda`).
3. **Azarão** (`azarao`): compra o lado entre 2% e 10% faltando até 30 dias (para medir o viés do azarão: espera-se
   perder).
4. **Diferença entre casas** (`difK`, `difM`): quando o mesmo evento está na Kalshi (ou na Manifold) e a Polymarket
   está 5 pontos ou mais mais barata num lado, compra esse lado na Polymarket. O casamento é conservador (`casar`): os
   mesmos números na pergunta, as mesmas negações, ≥ 70% das palavras em comum e o fim a até 3 dias; na dúvida, não casa.
5. **Seguir os melhores** (`seguir`): toda segunda (Brasília), as 10 carteiras de maior lucro da semana anterior no
   ranking; na semana seguinte, cada compra delas (≥ US$ 50) é copiada com US$ 20 pelo preço 5 min depois (o histórico
   de preços) + 1 centavo de deslize estimado, e a venda delas fecha a nossa (fora da amostra: escolhe com a semana
   passada, mede na seguinte). Só o endereço público e contagens; nunca o apelido. `aproximado: true`.
6. **Réguas** (`cdi`, `usdc`): o CDI do Banco Central e o dólar digital parado.

**Evolução** (19/11/2026, `previsao_evolucao.md`): a espécie "colheita" (controle = fav90), refeita pelo observatório
de calibração; bloco `evolucao` da saída (FORMATO.md, "Evolução").

Teste no passado (aproximado, só fav90, fav95 e azarão): os mesmos mercados encerrados do observatório (até 180 dias),
com o preço de cada dia antes do fim (o histórico de 12 em 12 h) e 1 centavo de deslize; `historico.janelas` de 30 dias.
