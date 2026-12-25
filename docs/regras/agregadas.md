# agregadas

Contas de carteira de carteiras e o Consenso (pedidos do Alediov, 09/11/2026; só simulação, saldo fictício).

Carteiras de carteiras (`atualizar`, refeitas do zero a cada rodada, então nada se acumula errado):
- o `banco` do estado guarda, de toda carteira que já foi seguida (também as que saíram), a série diária da cópia no
  jeito padrão (3× e 1 min), o dia em que começou, o dia em que saiu e o selo robô/pessoa de agora;
- uma conta começa com US$ 1.000 e, toda semana (a cada 7 dias desde a 1ª troca), divide o dinheiro em partes iguais
  entre as carteiras da regra; entre as trocas, cada parte anda como a cópia daquela carteira. Carteira que entra no
  meio da semana espera a troca seguinte; a que sai do teste no meio da semana vira dinheiro parado até a troca;
- carteira que saiu do teste e voltou (22/12/2026): a cópia nova começa de novo em US$ 1.000, então a série dela é
  emendada no último valor da anterior (`emendar`; sem isso, a volta parecia uma queda). Os dias em que ela ficou fora
  não têm ponto: neles ela não conta como ativa;
- cada troca paga `CUSTO_LADO` (0,15%) de cada dólar que sai de uma carteira e de cada dólar que entra noutra (taxa de
  0,045% e a diferença de preço ao fechar e abrir as cópias; uma aproximação, porque a cópia de 3× pode ter mais de 1×
  de exposição).
  As regras: **As 5 melhores** (as 5 com o maior % ao mês ao vivo no jeito padrão até o dia da troca, só as com 7 dias
  ou mais), **Só robôs** e **Só pessoas** (todas com o selo robo, ou humano, de agora; o selo é o palpite do perfil e
  quase não muda, mas é o de hoje, não o de cada semana).
- Refeitas pela série das carteiras: na 1ª rodada (09/11/2026) as contas nascem com a história desde o começo do teste
  (02/11/2026), menos as carteiras que saíram antes de existir o banco (elas não têm mais série): um pouco otimista.

Consenso (`consenso_rodada`): uma conta de US$ 1.000, 3× e 1 min, que só fica posicionada numa moeda quando 2 ou mais
carteiras seguidas estão do mesmo lado nela (e mais do que do lado contrário); sai quando isso deixa de valer. Cada
posição do consenso usa `FRACAO_CONSENSO` (30%) do patrimônio da conta (margem de 10% a 3×). As posições das carteiras
são as que as operações delas mostram desde que o consenso começou (a cópia também só entra na próxima operação);
restos abaixo de US$ 10 contam como zero. Usa a mesma conta da cópia (sim.Conta): taxa, deslize, financiamento e
liquidação iguais.
