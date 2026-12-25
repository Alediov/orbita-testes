# cofres_evolucao

Evolução dos Cofres, NO PAPEL (pedido do Alediov, 17/11/2026, item 4 do plano de melhorias: depois dos Robôs e do
copy trading, "os Cofres e o Funding").

A espécie é a **carteira de cofres** (como "5 melhores", que é o controle): toda versão começa com US$ 1.000 fictícios
e, toda semana, escolhe os cofres pela regra dela. Os genes (o que evolui):

- `ordem`: como os cofres que passam na regra são ordenados: a nota de hoje (mês e ano ÷ pior queda, com o bônus do
  tamanho), o lucro do mês, o lucro de 90 dias ou a constância (lucro de 90 dias ÷ oscilação, sem quem fez mais da
  metade do lucro num dia só);
- `n`: quantos cofres (1 a 10);
- `tvl`, `idade` e `queda`: o tamanho mínimo, a idade mínima e a pior queda que a regra aceita;
- `fica`: quantos dias um escolhido fica antes de poder sair por não passar mais na regra;
- `stop`: sai do cofre que cai tanto assim do topo da nossa posição e não volta por 4 semanas (0 = sem);
- `hlp`: a parte que fica no HLP (0 = nada).

Não precisa de rede a mais: as contas saem do **banco de cofres** (`est["bancoEv"]`), um ponto por dia da cota e do TVL
(este em milhares de dólares) de cada cofre. O banco é semeado pelo teste fora da amostra (`cofres_passado.md`: o universo largo, com os cofres que
fecharam; a `semear` é chamada antes de ele jogar os detalhes fora) e anda uma vez por dia: pela cota dos cofres
acompanhados (a do `vaultDetails`) ou, nos outros, pela lista da corretora (r = Δ lucro desde o início ÷ TVL de ontem,
a mesma conta da `encadear`). A cada semeadura a história de um cofre é trocada pela do `vaultDetails`, mais fina.

O simulador é próprio e simples (um ponto por dia): partes iguais, reequilíbrio na escolha da semana, a comissão do
líder paga no saque (o valor mostrado já desconta a que seria paga hoje), sem a trava do depósito e sem a parte do
líder (o banco não tem a de cada semana). Por isso o controle é a regra dos 5 melhores REFEITA aqui: não bate centavo
a centavo com a conta "5 melhores" do teste.

O laboratório e a liga são os do motor comum (`evolucao_series.md`). Estado em `est["evolucao"]` (o dos Cofres);
saída em `cofres.json` → `evolucao` (FORMATO.md, "Evolução").
