# Seguir o próprio Placar (`rust/src/app/seguir.rs`)

Pedido do Alediov, 25/12/2026 (a 3ª das seis ideias novas).

**A pergunta:** olhar o Placar ajuda a escolher? Uma conta de US$ 1.000 se divide, toda segunda, em partes iguais entre as
5 primeiras do Placar daquele dia (a melhor versão de cada forma, pelo % ao mês), e segue assim até o domingo. Ao lado,
200 contas de controle fazem o mesmo com 5 formas sorteadas e uma versão sorteada em cada. `venceu` é a parte das
sorteadas que a conta do Placar passou: perto de 50%, o Placar vale tanto quanto o sorteio.

**Sem saber o futuro.** Cada segunda usa só a série de cada versão até o domingo: a nota é refeita com aqueles dias, e uma
versão só entra com 7 dias de vida e fora do cemitério daquele dia. Começa na 1ª segunda com 5 formas para seguir.

**Refeita inteira a cada resumo**, pelas séries que as formas já gravam: não há estado a guardar, e o sorteio tem a semente
fixa (a segunda e o número da conta), então dá sempre o mesmo.

**Suposições.** Entra e sai pelo valor da conta no fim do domingo, sem custo de troca (os de cada versão já estão nela). As
Apostas são em reais e entram pelo rendimento. Uma versão que recomeçou do zero perde a história de antes, e uma apagada do
código some também das semanas passadas: por isso as semanas antigas podem mudar um pouco.
