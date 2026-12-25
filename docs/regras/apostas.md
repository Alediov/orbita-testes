# apostas

Apostas de valor no futebol, NO PAPEL (formato: docs/FORMATO.md). Nenhuma aposta de verdade, nenhuma conta em
casa de apostas: só dados públicos e gratuitos. O Alediov apostava na Betano com robôs simples de "aposta de valor" e
com a aposta grátis semanal (R$ 5, sem devolução do valor); as apostas estão suspensas no Brasil e ele NÃO vai apostar
agora: o papel é só para ver como o método se sairia.

O método:

- chance justa = as odds da Pinnacle (a casa de margem mais baixa, que aceita profissionais) sem a margem, pelo
  MÉTODO DA POTÊNCIA: p_i = (1/o_i)^k, com k tal que as chances somem 1 (tira mais margem dos azarões, onde as casas
  cobram mais; `sem_margem`). No 1X2 (vitória, empate, derrota) e, quando há, no "mais/menos de 2,5 gols";
- valor = odd da casa comum (Betano; no teste no passado, a Bet365) × chance justa − 1; aposta quando o valor passa do
  limiar da versão, com a odd dentro da faixa (1,50 a 4,00 por padrão), no máximo uma seleção por mercado e por jogo
  (a de maior valor);
- quando: ao vivo, 6 h antes do jogo (sem preço nessa hora, o último até 1 h antes); no passado, as odds "de antes do
  jogo" das planilhas (coletadas na sexta à tarde para o fim de semana e na terça para o meio de semana);
- banca: 1.000 de saldo fictício (em R$, como a Betano; o app mostra igual às outras formas); aposta fixa de 1% da banca
  inicial (R$ 10) ou ¼ do critério de Kelly, no máximo 2% da banca de agora;
- liquidação pelo placar final (90 minutos); jogo sem placar por 10 dias: aposta anulada (o valor volta);
- CLV (valor contra o fechamento) = odd que pegamos × chance justa da Pinnacle no fechamento − 1 (`clv`).

Fontes (`odds.md`): o teste no passado usa as planilhas do football-data.co.uk (sem chave); o ao vivo usa a OddsPapi
(gratuita, com chave na variável de ambiente ODDSPAPI_KEY, ~250 pedidos por mês: `Orcamento`), um `/historical-odds`
por jogo terminado (o histórico de preços da Pinnacle e da Betano do começo ao fechamento, de onde se reconstrói a
aposta de 6 h antes, sem olhar o futuro) e alguns `/fixtures`; os placares vêm da OddsPapi, se trouxer, ou da ESPN.
Sem a chave, o ao vivo não roda (`aoVivo` null) e só o teste no passado aparece.

"Seguir o BDM" (versão `bdm`, pedido do Alediov, 09/11/2026): os palpites do programa diário "Bom Dia Mercado" do
Theo Borges (YouTube), extraídos no repositório privado do app (tools/ideias/bdm.py) e publicados aqui em
`config/bdm/<data>.json` SÓ com os campos do palpite (jogo, campeonato, início, mercado, seleção, odd citada, o id e a
data do vídeo; nunca o texto da transcrição). A conta aposta R$ 20 fixos (2% da banca inicial) em cada palpite que o
teste sabe precificar (1X2 e mais/menos de 2,5 gols, os mesmos mercados das outras versões; os outros contam como
"fora do teste"), na odd da casa comum da hora em que a rodada VIU o palpite (antes do início do jogo; reconstruída
depois do jogo pelo mesmo /historical-odds das outras versões, sem pedido a mais à OddsPapi). Só ao vivo (`historico`
null): não há teste no passado.
