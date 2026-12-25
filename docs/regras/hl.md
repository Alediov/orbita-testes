# hl

Cliente de LEITURA da API pública da Hyperliquid (só biblioteca padrão). Nada de ordens, contas ou chaves.

- `POST https://api.hyperliquid.xyz/info` (documentação oficial, hyperliquid.gitbook.io → For developers → API → Info
  endpoint): userFills, userFillsByTime, clearinghouseState, candleSnapshot, fundingHistory, meta, portfolio, userRole.
- O ranking: `GET https://stats-data.hyperliquid.xyz/Mainnet/leaderboard`. NÃO está na documentação oficial: é o arquivo
  que o próprio site usa para a página Leaderboard, e bibliotecas abertas o leem (hyperliquid no Hex, eth_defi):
  {"leaderboardRows": [{"ethAddress", "accountValue", "windowPerformances": [["day"|"week"|"month"|"allTime",
  {"pnl", "roi", "vlm"}]], "prize", "displayName"}]}.

Limite (documentação "Rate limits and user limits"): 1.200 de peso por minuto por IP; clearinghouseState pesa 2,
userRole 60, o resto 20; userFills/userFillsByTime/fundingHistory somam 1 a cada 20 itens devolvidos e candleSnapshot
1 a cada 60. O cliente leva a conta num balde (com folga) e espera quando precisa; 429 ou erro de rede: espera e tenta
de novo. Respostas por intervalo de tempo vêm em páginas (no máximo 500 itens; userFillsByTime até 2.000): a próxima
começa no último horário devolvido.
