# funding_evolucao

Evolução do Funding, NO PAPEL (pedido do Alediov, 17/11/2026, item 4 do plano de melhorias: depois dos Robôs e do
copy trading, "os Cofres e o Funding").

A espécie é o **carry** (comprar a moeda no à vista e vender a mesma quantidade no perpétuo, como "BTC 1×", que é o
controle): toda versão começa com US$ 1.000 fictícios. Os genes (o que evolui):

- `moedas`: uma das 4 (BTC, ETH, HYPE, SOL) ou o rodízio entre elas;
- `alav`: 1×, 2× ou 3× (nunca mais: a regra do Alediov para o funding);
- `regra`: sempre dentro, ou só com a taxa alta (a seletiva);
- `media`: de quantos dias é a média do financiamento que a regra olha (1, 3, 7 ou 14);
- `entra` e `folga` (só na seletiva): entra quando a média passa de `entra` ao ano e sai quando cai `folga` abaixo disso;
- `troca` e `dif` (só no rodízio): troca de moeda no máximo a cada `troca` dias, e só se a outra pagar `dif` a mais;
- `caixa` (só na seletiva): o dinheiro parado vai para o empréstimo de dólar da Aave.

Não precisa de rede a mais: as contas saem do **banco de dias** (`est["bancoEv"]`): de cada moeda, por dia de
Brasília, a soma do financiamento das 24 horas, o fechamento e a máxima do perpétuo e o fechamento do à vista. O banco
é escrito a cada rodada com as velas e as taxas que o Funding já baixou (na 1ª vez, os 180 dias do teste no passado);
o juro da Aave é o `est["aave"]["serie"]` que a forma já guarda.

O simulador repete a conta do `funding.md` (a mesma `Posicao`: as duas pernas, as taxas e o deslize, a liquidação pela
máxima, o reequilíbrio da margem, os custos de ir e voltar da Aave), mas com UM PASSO POR DIA em vez de um por hora:
o financiamento do dia entra de uma vez pelo preço do fechamento, e a regra decide no fim do dia (no dia de hoje,
ainda incompleto, ela não decide). Por isso o controle é o "BTC 1×" REFEITO aqui: não bate centavo a centavo com a
conta do teste, que anda de hora em hora.

O laboratório e a liga são os do motor comum (`evolucao_series.md`). Estado em `est["evolucao"]` (o do Funding);
saída em `funding.json` → `evolucao` (FORMATO.md, "Evolução").
