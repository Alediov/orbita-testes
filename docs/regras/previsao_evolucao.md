# previsao_evolucao

Evolução dos Mercados de previsão, NO PAPEL (pedido do Alediov, 15/11/2026; item 4 do plano de melhorias, "Previsões
e Opções por último"; feito em 19/11/2026, junto do resto das Finanças e dos Testes antes do APK).

A espécie é a **colheita** (comprar um lado perto do fim e esperar a resolução, como "Favorito ≥ 90%", que é o
controle): toda versão começa com US$ 1.000 fictícios. Os genes (o que evolui):

- `lado`: o favorito (o lado caro, que quase sempre ganha) ou o azarão (o barato, que quase sempre perde);
- `piso` e `teto` (só no favorito): compra o lado entre esses preços (de 80% a 97%, até 97/98/99%);
- `faixa` (só no azarão): o preço do lado (2–10%, 5–15% ou 10–25%);
- `dias`: entra faltando até N dias para o fim (1, 3, 7, 14 ou 30);
- `cat`: só uma categoria (Esportes, Política, Cripto, Economia, Cultura, Ciência e tecnologia, Outros) ou todas;
- `vol`: o volume mínimo do mercado (US$ 5 mil, 20 mil ou 100 mil);
- `aposta`: quanto por posição (US$ 10, 20 ou 40) e `max`, quantas abertas ao mesmo tempo (10, 25 ou 50).

Não precisa de rede a mais: as contas saem do **observatório de calibração** que a forma já guarda (`est["cal"]`): de
cada mercado encerrado (até 180 dias, volume ≥ US$ 5 mil), o preço do "Sim" em cada um dos 30 dias antes do fim, o
resultado, a categoria e o volume. Um mercado por evento (`um_por_evento`, as linhas do mesmo jogo andam juntas). A
entrada é o preço do dia + 1 centavo de deslize (como o teste no passado da forma), sem taxa; a saída é a resolução.

Limitação (nos avisos): o banco só tem os mercados que JÁ acabaram. Uma posição só entra na conta quando o mercado
dela acaba; o dinheiro das posições ainda abertas aparece como parado até lá. Vale para todas as versões e para o
controle, que é o "Favorito ≥ 90%" REFEITO aqui (não bate centavo a centavo com a conta fav90 ao vivo, que compra pelo
livro com o deslize medido e marca pela oferta de compra).

O laboratório e a liga são os do motor comum (`evolucao_series.md`). Estado em `est["evolucao"]` (o da forma);
saída em `previsao.json` → `evolucao` (FORMATO.md, "Evolução").
