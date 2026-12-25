# arrojadas

Pools arrojadas pelo filtro do Marinho (pedido do Alediov, 11/11/2026, pelo vídeo de 04/11 do Canal do Marinho:
"escolhe pool de risco, ~300% ao ano, por filtro: volume de US$ 100 mil+ por dia e constante, não só picos; meses de
histórico; a maior carteira abaixo de ~10% do supply; site e redes vivos"). SÓ no papel, como o resto do pools.md.

Uma vez por dia (o dia fechado do GeckoTerminal, em UTC), na mesma rodada do pools.md:

1. **Atualiza** as posições abertas com a vela diária de cada pool (`/ohlcv/day`, o preço da base em US$; a cotação
   pelo preço do ether ou do bitcoin do dia, ou 1 nos dólares estáveis): posição de faixa inteira (como um pool v2):
   valor = segurar × 2√k/(1+k), k = a variação da base ÷ a da cotação; taxas = (nossa parte da liquidez) × volume do
   dia × taxa do pool. Aproximado: num pool v3 a liquidez concentrada de outros ganha mais que a nossa de faixa inteira,
   e o volume é o do GeckoTerminal (não troca a troca).
2. **Sai** das posições que completaram os 7 dias (ou cujo pool sumiu / caiu 95%: conta como perda).
3. **Escolhe** o pool do dia: a lista dos pools da Base de maior volume (`/networks/base/pools`, 2 páginas) →
   pré-filtro pelos atributos (um token fora dos grandes, volume 24 h ≥ US$ 100 mil, liquidez ≥ US$ 50 mil, idade ≥ 60
   dias, taxas estimadas ≥ 100% ao ano) → para até `MAX_FUNDO` deles, as velas de 30 dias (mediana ≥ US$ 100 mil, ≥ 24
   de 30 dias com US$ 50 mil+, a última semana ≥ metade da mediana: "constante, não só picos") e os donos do token
   (`/tokens/<x>/info`: os 10 maiores com até 40% — o GeckoTerminal não dá a maior carteira sozinha; aproximação do "abaixo
   de 10%"). Entre os que passam, um sorteado pela data. O CONTROLE sorteia entre os do pré-filtro de volume e taxa, sem
   idade, constância nem donos: diz se o filtro ajuda.
4. **Entra** no preço de fechamento do dia, pagando a troca de metade (taxa do pool + deslize pelo tamanho + 0,2%) e o gás.

Versões (US$ 1.000 cada, grupo "Arrojada (Marinho)"): `arrEscada` (o padrão: o saldo em 7 partes, cada dia uma parte
entra no pool do dia por 7 dias), `arrSemana` (tudo num pool por semana, toda segunda), `arrControle` (a escada sem o
filtro). Sem teste no passado: não dá para saber quais pools passariam no filtro em cada dia de antes sem cair no viés de
só ver os que sobreviveram (`historico` null, com a nota). Os campos das respostas do GeckoTerminal foram escritos sem
acesso daqui: a 1ª rodada registra a estrutura no log.
