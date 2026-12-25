# genetica

A genética das versões que evoluem (tirada do evolucao.md em 16/11/2026, sem mudar nada, para o copy trading usar a
mesma: docs/regras/evolucao_copia.md). Pura: sem rede, sem os Robôs.

Uma espécie é `{ id, genes: [gene] }`; um gene é `{ k, tipo: "num" | "int" | "bool" | "op", min, max, passo, opcoes,
neutro, so }` ("so": o gene só vale quando os outros têm esses valores; senão fica no `neutro`, para duas versões
iguais terem a mesma chave).
