# theodds

A The Odds API (the-odds-api.com, plano grátis: 500 créditos por mês, a chave no segredo ODDSAPI_KEY, na URL e
nunca no log; 26/11/2026, no lugar da API-Football, que suspendeu a conta grátis por causa dos endereços compartilhados
do GitHub Actions).

O que a sonda de 26/11/2026 mostrou (`sonda_theodds`): 46 campeonatos de futebol (o Brasileirão, a Libertadores e
os europeus), 29 casas nas regiões eu+uk (a Pinnacle e a Betano do Reino Unido entre elas) e o /odds traz os jogos
AO VIVO. Nos mercados extras de um jogo da Europa League rolando: `alternate_totals_cards` (só a Pinnacle),
`alternate_totals_corners` (só a LeoVegas), `alternate_totals` (5 casas) e `btts` (7).

Custos: a lista de eventos (`/events`) não gasta; as odds de um jogo (`/events/{id}/odds`) gastam 1 crédito por mercado
que VOLTA × região. Os créditos restantes vêm no cabeçalho `x-requests-remaining`.
