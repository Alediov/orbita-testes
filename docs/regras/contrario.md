# contrario

Copiar AO CONTRÁRIO (pedido do Alediov, 11/11/2026; só no papel, saldo fictício).

A pergunta dele: "se um teste é muito ruim, mas consistente, não daria para apostar contra ele?". A conta mostra o
limite: o resultado de qualquer estratégia = o que ela ganha ANTES dos custos − os custos; o contrário ganha
−(antes dos custos) − os MESMOS custos (taxa, diferença de preço e financiamento são pagos dos dois lados). Então o
contrário só dá lucro quando a carteira perde mais do que os custos já antes de pagá-los. Este teste mede isso de
verdade, daqui para frente (fora da amostra: escolhe pelo passado e mede no que vem depois).

Escolha (uma vez por semana, ou de novo no dia seguinte se houver menos de `MINIMO`): o ranking público da Hyperliquid,
as carteiras que PERDEM de forma consistente (conta ≥ US$ 10 mil; prejuízo na semana, nos 30 dias e no total; perdeu
10% ou mais da conta nos 30 dias; giro entre 1× e 300× a conta) e que dá para copiar (os mesmos filtros finos da cópia:
operações por dia, tempo de posição, perpétuos, não ser cofre). Até `ALVO` carteiras, as que mais perderam primeiro
(pesadas pelo tamanho da conta). Uma carteira sai quando volta a ganhar nos 30 dias ou some do ranking.

Contas por carteira (US$ 1.000 cada, 1 min de atraso, a mesma conta da cópia: sim.Conta, com taxa, deslize,
financiamento e liquidação):
- `n1`: a cópia normal 1× (para saber o quanto ela perde, e quanto disso é custo);
- `i1` e `i3`: a cópia AO CONTRÁRIO com 1× e 3× (cada compra dela vira venda e vice-versa, na mesma fração do patrimônio).

Para cada conta: o resultado, os custos (taxas, deslize e financiamento) e o "antes dos custos". E as carteiras de
carteiras de cada tipo (partes iguais entre as que estão no teste, refeitas toda semana, como em agregadas.md).
