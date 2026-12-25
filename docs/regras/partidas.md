# Várias partidas (`rust/src/partidas.rs`)

Pedido do Alediov, 25/12/2026 (a 1ª das seis ideias novas).

O teste ao vivo é **uma partida só**: começou num dia, e o dia em que começou pesa muito. Uma versão pode estar bem na
frente só porque entrou na semana certa. As várias partidas começam a mesma versão do zero, com US$ 1.000, em **cada dia
do passado** e deixam cada uma andar **30 dias**. O que se olha:

- a **mediana**: a partida do meio, o que se deve esperar de um mês;
- em quantas a versão **vence** a régua dela (o CDI; no Looping e nas Opções, a régua de cada versão) no mesmo período;
- a pior e a melhor.

É diferente das `janelas`, que cortam uma conta só, começada uma vez: aqui cada partida escolhe, monta e paga as taxas de
novo. Pesa principalmente nos Cofres, onde o dia do começo decide a escolha.

**De onde vêm os dados.** Só do que cada forma já guarda ou já baixa; nenhum pedido a mais.

| Forma | Dados | Quando |
|---|---|---|
| Cofres | o banco da Evolução (cota e TVL de um ponto por dia, com os cofres que fecharam), com o simulador do teste fora da amostra | uma vez por dia |
| Funding, Robôs, Opções | os mesmos do teste no passado (180 dias) | quando ele é refeito (7 dias) |
| Looping | os mesmos do teste no passado (365 dias) | uma vez por dia |

**Suposições.** Tudo é aproximado, como no teste no passado de cada forma. As partidas se sobrepõem (a de segunda e a de
terça têm 29 dias em comum), então 100 partidas não valem 100 provas independentes: servem para ver o quanto o resultado
depende do dia, e não para somar certeza. Nos Cofres, a parte do líder não entra (não se sabe a de antes), e a história
que o banco jogou fora volta como três pontos (a cota do começo, o topo e a pior queda).

**No "Pronto para o real?"** é a condição `partidas`: a mediana positiva e a régua vencida em pelo menos 7 de cada 10.
