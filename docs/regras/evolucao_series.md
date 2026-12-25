# evolucao_series

O motor comum da Evolução das formas que são REFEITAS POR SÉRIES DIÁRIAS (pedido do Alediov, 16 e 17/11/2026, item 4
do plano de melhorias: depois dos Robôs e do copy trading, os Cofres e o Funding). Saiu do `evolucao_copia.md` sem mudar as regras nem o estado (a liga do copy trading que já roda continua de onde estava).

Uma espécie é descrita por duas peças que a forma entrega:

- a **definição** (`df`): `esp` (id, nome, ícone, prefixo, controle, frase e os genes, no formato da `genetica.md`),
  `versao` (mudou = a espécie recomeça), `nome_controle`, `da_liga` ("das carteiras de carteiras"), `rotulo` (o do log),
  `genes_controle()`, `sementes()` → [(de, genes)] e `descrever(genes)`;
- os **dados** (`D`): `tem_dados` (já dá para começar a liga), `primeiro` (o 1º dia do laboratório, ou None),
  `simular(genes, inicio, hoje)` → { serie: [[dia, US$]], retorno, piorQueda, ops, montou, … } (a conta de uma versão,
  refeita do zero pelas séries: por isso uma conta é só os genes e o dia em que começou) e `extras(conta)` (o que mais
  vai no `aoVivo` da saída).

Duas frentes, as mesmas dos Robôs:

- **Laboratório** (no passado, "aproximado"): uma vez por dia, até GERACOES_DIA gerações de POP versões, cada uma
  rodando de `D.primeiro` até hoje. Só começa com MIN_DIAS_LAB dias (antes disso `labEspera` diz quantos faltam): os
  primeiros 3/4 são o treino, em 3 janelas (nota = média das janelas − ½ desvio; cada janela = retorno ao mês − ½ pior
  queda), o último 1/4 é a prova. Versão que nunca chegou a montar a posição fica sem nota.
- **Liga** (ao vivo): POP_LIGA versões + o controle, todas começando no dia em que entram. Toda segunda (Brasília) cada
  uma ganha a nota da semana (retorno − ½ pior queda pelos pontos diários); saem as SAEM_LIGA piores pela média das
  últimas SEMANAS_NOTA notas e entram aprovadas do laboratório, filhas das melhores, uma mutante da melhor e sorteadas.
  **Campeã**: venceu o controle SEMANAS_COROA semanas seguidas; não substitui a versão padrão (as duas frentes
  continuam) e perde a coroa se perder do controle SEMANAS_COROA semanas seguidas.

Estado em `est["evolucao"]`; saída no formato das espécies do `evolucao.json` dos Robôs (FORMATO.md, "Evolução").
Quem usa: `docs/regras/evolucao_copia.md`, `cofres_evolucao.md` e `funding_evolucao.md`.
