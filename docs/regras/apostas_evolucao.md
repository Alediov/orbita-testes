# apostas_evolucao

Evolução das Apostas, NO PAPEL (pedido do Alediov, 25/11/2026: "Anote todas em um plano e faremos uma por uma …
já começamos com as Apostas"; plano em docs/plano-evolucao.md do repositório do app).

A espécie é o **Valor** (apostar quando a odd da casa paga mais do que a chance justa, a das odds da Pinnacle sem a
margem, como as versões `valor3`…): toda versão começa com R$ 1.000 fictícios. Os genes (o que evolui):

- `limiar`: o valor mínimo (1% a 12%);
- `de` e `ate`: a faixa de odd (de 1,20 a 3,00; até 2,20 a 10,00; sempre `ate` > `de`);
- `mercados`: o 1X2, o mais/menos de 2,5 gols ou os dois (no máximo uma seleção por mercado e por jogo, a de mais valor);
- `stake`: aposta fixa (`aposta`: 0,5%, 1% ou 2% da banca inicial) ou Kelly (`kf`: a fração do critério, de 0,1 a
  0,5, no máximo 2% da banca de agora);
- `casa`: a Bet365 (a das versões de sempre no passado) ou a melhor odd entre as casas comuns da planilha (Bet365,
  bwin, William Hill, 1xBet, Interwetten e VC Bet: como quem tem conta em todas e aposta onde paga mais; no
  Brasileirão a planilha só tem a Bet365);
- `liga`: todas, só a Europa ou um campeonato.

Não gasta pedido nenhum da OddsPapi: as contas saem de um **banco** dos jogos das planilhas gratuitas do
football-data (as mesmas do teste no passado da forma: 3 temporadas das 5 ligas grandes da Europa e o Brasileirão,
que só tem as odds de fechamento), guardado compacto no estado (`est["bancoEv"]`: de cada jogo o início, o campeonato,
o placar, as odds da Bet365, a melhor comum, as chances justas e o mais/menos de 2,5). Semeado quando a forma baixa as
3 temporadas (o teste no passado, 1×/semana) e posto em dia uma vez por dia pela temporada de agora (sem chave). As
planilhas chegam com uns 2 dias de atraso: a liga anda conforme os jogos novos entram nelas.

No laboratório, uma versão com menos de MIN_APOSTAS apostas no período fica sem nota (as que quase não apostam não
dizem nada). Cada aposta é decidida e liquidada no dia do jogo, pelo placar final (o mesmo `ganhou` da forma). O controle é o
`valor3` REFEITO aqui (não bate centavo a centavo com a conta valor3 do teste no passado, que marca a curva jogo a jogo).

O laboratório e a liga são os do motor comum (`evolucao_series.md`). Estado em `est["evolucao"]` (o da forma); saída
em `apostas.json` → `evolucao` (FORMATO.md, "Evolução").
