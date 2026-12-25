# opcoes_evolucao

Evolução das Opções, NO PAPEL (pedido do Alediov, 15/11/2026; item 4 do plano de melhorias, "Previsões e Opções por
último"; feito em 19/11/2026, junto do resto das Finanças e dos Testes antes do APK).

A espécie é a **venda de prêmio** (vender o seguro contra a queda ou a alta e ficar com o prêmio, como "Put 0,15", que
é o controle e a versão padrão da forma): toda versão começa com US$ 1.000 fictícios. Os genes (o que evolui):

- `moeda`: BTC ou ETH;
- `tipo`: put (garantia em dólar), call coberta (a moeda comprada), strangle coberto (metade de cada) ou a roda (puts
  até ser exercida, calls até ser chamada);
- `delta`: a distância do preço (0,10 a 0,40: quanto menor, mais longe, menor o prêmio e mais raro o prejuízo);
- `prazo`: a opção da semana ou a do fim do mês seguinte;
- `stop` (só nas que vendem toda semana): recompra quando a opção passa a valer 2, 3 ou 4 vezes o prêmio (0 = nunca);
- `caro`: só vende na semana em que a implícita ÷ a realizada de 30 dias passa de 1,1, 1,2 ou 1,35 (0 = sempre);
- `caixa`: a garantia em dólar rendendo no empréstimo de USDC da Aave enquanto espera.

Não precisa de rede a mais além de um pedaço por rodada: as contas saem do **banco de horas** (`est["bancoEv"]`): de
cada moeda, o fechamento de cada hora (as velas de 1 h da Hyperliquid que a rodada já baixa) e o DVOL da Deribit de
cada hora (a volatilidade implícita de 30 dias), até 200 dias. Semeado uma vez pelos 180 dias do teste no passado e
andado a cada rodada (as velas dos últimos 31 dias que a forma já baixa e o DVOL desde a última hora guardada).

O simulador é a própria `Conta` do `opcoes.md` com o `MercadoHist` (o mesmo do teste no passado: Black-Scholes com o
DVOL e o sorriso medido na cadeia, a oferta de compra estimada, as taxas da Deribit, a entrega pelo fechamento das
07h–08h UTC, a Aave), mas com UM PASSO A CADA 4 HORAS (o vencimento das 08h UTC cai num passo). Por isso o controle é o
"Put 0,15" REFEITO aqui: aproximado e sem bater centavo a centavo com a conta do teste no passado, que anda de hora em
hora.

O laboratório e a liga são os do motor comum (`evolucao_series.md`). Estado em `est["evolucao"]` (o da forma);
saída em `opcoes.json` → `evolucao` (FORMATO.md, "Evolução").
