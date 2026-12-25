# intervalo

O robô do intervalo (pedido do Alediov, 22/11/2026): de 5 em 5 minutos (`intervalo.yml`), guarda as odds AO VIVO de
cartões, escanteios e gols quando um jogo dos campeonatos acompanhados chega ao intervalo (e de novo perto dos 75', para o
"gol no fim"). O placar, o intervalo e o minuto vêm da ESPN; as odds, da The Odds API (desde 26/11/2026, quando a
API-Football suspendeu a conta grátis). Só leitura: nenhuma aposta de verdade, nenhuma conta.

Saída no ramo órfão `intervalo`: `intervalo.json` {v, agora, cap {id: {ms, liga, c, f, ht {t, gols, m}, m75 {t, min,
gols, m}}}} (m = {mercado: [[texto, linha, odd]]}), `estado.json` e `log.txt`. Quem lê: o Observatório dos cartões (as
contas do intervalo).
