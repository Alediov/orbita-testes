# evolucao

Evolução: versões de cada forma que evoluem sozinhas, NO PAPEL (pedido do Alediov, 16/11/2026).

A ideia dele: "construímos algumas versões com parâmetros variáveis; depois de um ciclo (semanal) os piores são
eliminados, os melhores se cruzam, recebendo parte do pai e parte da mãe e, a depender da sorte, uma mutação", para
chegar ao melhor de cada estratégia (hoje há bons parâmetros, mas não se sabe se são os melhores). Começa pelos Robôs
(grade, bandas, tendência e, desde 25/11/2026, os indicadores e o DCA; desde 25/11/2026 a moeda também é gene: BTC,
ETH, SOL ou HYPE); o copy trading vem depois.

Duas velocidades (decisão de 16/11/2026):

- **Laboratório** (no passado, "aproximado"): todo dia, com as velas de 1 h dos últimos HIST_DIAS dias, roda até
  GERACOES_DIA gerações de uma população de POP versões por espécie. Cada versão roda uma vez o período inteiro; os
  primeiros 3/4 são o TREINO, em 3 janelas (45 dias cada com 180 dias): a nota de cada janela é o retorno ao mês menos
  metade da pior queda dentro dela, e a nota da versão é a média das janelas menos metade do desvio entre elas
  (premia a constância, não um mês de sorte). O último 1/4 é a PROVA (validação): fica de fora da escolha, e só passa
  para a liga quem também for melhor que o controle nela. Menos de MIN_OPS operações = sem nota; conta liquidada = −1.
  Em cada geração ficam as SOBREVIVEM melhores; FILHAS nascem de duas sobreviventes (cada uma escolhida num torneio de
  3; cada gene vem do pai ou da mãe, sorteado, com MUT_FILHA de chance de um gene mudar); MUTANTES são cópias de uma
  sobrevivente com 1 ou 2 genes sorteados de novo; NOVATAS são sorteadas do zero (para a população não ficar toda
  igual). A primeira população tem a versão padrão de hoje e as outras versões da mesma família nos Robôs.
- **Liga** (ao vivo): POP_LIGA versões de cada espécie nas velas de 1 min, como as versões dos Robôs, e o controle (um
  clone da versão padrão de hoje, começado junto com a liga). Todo começo de semana (segunda, Brasília) cada uma ganha
  a nota da semana (retorno − ½ pior queda, pelos pontos diários); saem as SAEM_LIGA piores pela média das últimas
  SEMANAS_NOTA semanas e entram até DO_LAB aprovadas do laboratório, filhas das melhores da liga e uma mutante da
  melhor. **Campeã**: a que vence o controle SEMANAS_COROA semanas seguidas (entre as que conseguem, a de melhor
  média). Ela NÃO substitui a versão padrão dos Robôs (decisão dele: "manteremos as duas, como duas frentes"), não
  pode ser eliminada e perde a coroa se perder do controle SEMANAS_COROA semanas seguidas.

Cada versão tem um nome de gente, com a família (pedido do Alediov, 16/11/2026): a novata e a semente fundam uma
família ("Ana Ferraz"); a filha leva o sobrenome da mãe e o do pai, como no Brasil ("Clara Ferraz Lima", filha de Ana
Ferraz e Bento Lima; o pai é sempre o de nota melhor dos dois, então o último sobrenome segue a linha que vence); a
mutante fica com os sobrenomes de quem veio. Nome repetido entre as vivas e as da árvore ganha II, III… `pais` (pai e
mãe; a mutante tem um só) e `origem` (de onde veio cada gene: "pai", "mae", "mut" ou "novo") contam o resto. A árvore
guarda os antepassados das versões vivas até ARVORE_NIVEIS gerações.

Roda num job próprio (`.github/workflows/evolucao.yml`, 1 vez por dia, no ramo `papel` com o mesmo grupo de
concorrência das outras formas) e grava `evolucao.json` (formato em FORMATO.md, "Evolução"). Sem `versoes` (a lista
fica vazia): o app mostra numa aba própria (Testes → Evolução), não entre as formas.
