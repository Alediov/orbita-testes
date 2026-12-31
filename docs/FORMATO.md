# Formato dos resultados das outras formas (ramo `papel`)

O workflow `papel.yml` roda `papel` a cada 6 h (e só as apostas a cada hora, desde 22/11/2026) e grava, num commit único do ramo órfão `papel`:

- `indice.json`: o que existe e quando cada forma rodou (o app lê primeiro e só baixa a forma que mudou);
- `<forma>.json`: um por forma (`cofres.json`, `funding.json`, `robos.json`, `bolsa.json`, `apostas.json`, `looping.json`,
  `opcoes.json`, `pools.json`, `previsao.json`, `amanha.json`; e `memes.json`, gravado pelo job próprio `memes.yml`, 3 vezes por dia desde 09/11/2026, no mesmo ramo;
  e `evolucao.json`, do job próprio `evolucao.yml`, 1 vez por dia desde 16/11/2026, que NÃO segue o formato das formas:
  ver "Evolução" no fim);
- `estado.json`: o que a próxima rodada precisa (o app não lê);
- `log.txt`: as últimas rodadas.

Tudo em US$ fictícios. **Toda conta começa com US$ 1.000** (`CAPITAL` em `conta`), como no copy trading, para
comparar. Datas: `ms` = milissegundos UTC; `dia` = "AAAA-MM-DD" no horário de Brasília (`conta.dia_de`, o mesmo do
`sim.md` e do app).

## indice.json

```json
{
  "v": 1,
  "agora": 1762180000000,
  "formas": {
    "cofres":  { "arquivo": "cofres.json",  "agora": 1762180000000, "nome": "Cofres", "ok": true },
    "funding": { "arquivo": "funding.json", "agora": 1762180000000, "nome": "Funding", "ok": false, "erro": "HTTP 500 em fundingHistory" }
  },
  "ref": { "btc": [["2026-10-01", 64000.5], …], "cdi": [["2026-10-01", 1.0], …] },
  "exemplo": false
}
```

`ok: false` = a forma falhou nesta rodada; o `<forma>.json` continua sendo o da última rodada boa (o `agora` dela).
`ref.btc` = fechamento diário do bitcoin (velas de 1 dia da Hyperliquid); `ref.cdi` = índice acumulado do CDI
(série 12 do Banco Central), 1,0 no primeiro dia; os dois desde 400 dias atrás, para o app comparar qualquer período.
`ref.cdiAno` = a taxa ao ano dos últimos 20 dias úteis da série (desde 09/11/2026; antes era fixa em 14,9%), usada
depois do último dia publicado; `ref.cdiFonte` = "bcb" quando a série veio nesta rodada (o BC às vezes responde 304 ou
cai: a rodada tenta 3 vezes e, se não der, fica com os dias já guardados).

## <forma>.json

```json
{
  "v": 1,
  "forma": "funding",
  "nome": "Funding",
  "agora": 1762180000000,
  "frase": "Compra a moeda e vende a mesma quantidade no perpétuo: o preço deixa de importar e você recebe a taxa de financiamento.",
  "comoFunciona": ["parágrafo curto 1", "parágrafo curto 2"],
  "padrao": "btc1",
  "versoes": [
    {
      "id": "btc1",
      "nome": "BTC 1×",
      "frase": "Metade comprada no à vista, metade de margem do vendido no perpétuo.",
      "risco": "baixo",
      "alav": 1,
      "aoVivo": {
        "inicio": 1762000000000,
        "serie": [["2026-11-03", 1000.0], ["2026-11-04", 1000.8]],
        "retorno": 0.0008,
        "piorQueda": 0.001,
        "ops": 2,
        "taxas": 1.12,
        "extra": { "recebido": 1.9, "pago": 0.1 },
        "liquidacoes": [],
        "nLiq": 0
      },
      "historico": {
        "inicio": 1746000000000,
        "serie": [["2026-05-03", 1000.0], …],
        "retorno": 0.031, "piorQueda": 0.004, "ops": 14, "taxas": 6.3,
        "de": "2026-05-03", "ate": "2026-11-02",
        "aproximado": false,
        "liquidacoes": [], "nLiq": 0
      }
    }
  ],
  "eventos": [
    { "em": 1762100000000, "versao": "btc1", "tipo": "abriu", "texto": "Montou a posição: comprou 0,0071 BTC e vendeu 0,0071 no perpétuo a US$ 70.120." }
  ],
  "itens": [],
  "avisos": ["O que o papel não mostra 1", "…"],
  "config": { "frequencia": "a cada 6 h", "moedas": ["BTC", "ETH", "HYPE", "SOL"] },
  "rodada": { "pedidos": 41, "segundos": 52.3, "erros": [] }
}
```

### Conta (`aoVivo` e `historico`)

O mesmo formato que as contas do copy trading (o app usa as mesmas contas de `testes/calculo.js`: `curva`, `trecho`,
`razao`, `nota`):

- `inicio` (ms): quando a conta começou (a curva do app parte de US$ 1.000 nesse dia);
- `serie`: [dia, patrimônio em US$] um ponto por dia (o último ponto do dia; o dia de hoje é refeito a cada rodada);
- `retorno`: patrimônio de agora ÷ 1.000 − 1; `piorQueda`: a maior queda do topo (0,12 = 12%), medida no passo da
  simulação (não só no fechamento diário);
- `ops`: quantas operações (ordens executadas, depósitos, saques, trocas de posição); `taxas`: US$ pagos em taxas,
  deslize e rede;
- `liquidacoes`: [{ "em": ms, "moeda": "BTC", "perda": 312.5 }] e `nLiq` (o total; a lista guarda as últimas 50);
- `extra`: números próprios da forma (o app mostra os que conhece; ver abaixo).
- Opcionais, como no copy trading: `acerto` (fração de operações fechadas com lucro), `gm`/`pm` (ganho e perda
  médios em US$); `aproximado: true` também no `aoVivo` quando o próprio ao vivo é uma estimativa (funding entre
  corretoras).
- `metricas` (desde 09/11/2026, em TODA conta com série: versões, itens dos cofres e, no `resumo.json` do copy trading,
  cada conta do `aoVivo`): os mesmos números para decidir em todas as formas, calculados em `conta.metricas` pela série
  diária e pelo CDI do Banco Central no MESMO período (dias sem ponto repetem o valor anterior):

  ```json
  { "dias": 21, "retorno": 0.0123, "cdi": 0.0109, "excesso": 0.0014, "venceCdi": true,
    "aoMes": 0.0176, "aoAno": null, "volAno": 0.083, "sharpe": 0.41, "retornoPorQueda": null,
    "piorDia": -0.0071, "diasPositivos": 0.57 }
  ```

  `cdi` = o CDI acumulado do início ao último ponto; `excesso` = (1 + retorno) ÷ (1 + cdi) − 1; `aoMes` só com 7 dias
  ou mais e `aoAno` só com 30 (antes disso, null: extrapolar engana); `volAno` = desvio dos retornos diários × √365;
  `sharpe` = (retorno diário médio − CDI do dia) ÷ desvio × √365, só com 14 dias ou mais e limitado a ±10 (abaixo de 0: o CDI rendeu
  mais com menos risco); `retornoPorQueda` = `aoAno` ÷ `piorQueda` (a "Calmar"), só com 30 dias e queda ≥ 0,5%. Nas
  apostas os valores estão em R$, e nas versões wstETH do looping, em ether: os números são frações, então valem igual.

`aoVivo` começa quando a versão foi criada e anda a cada rodada (a rodada "alcança" o tempo perdido pelos
históricos: um horário pulado pelo GitHub não muda o resultado). `historico` é o teste no passado, refeito de tempos
em tempos (`aproximado: true` quando os dados são grossos, como os poucos pontos dos cofres): o app mostra separado e
com a etiqueta "aproximado". Qualquer um dos dois pode ser `null`.

### Versões

- `id`: curto e estável (vira chave no app e no estado); `nome`: curto (cabe num chip); `frase`: uma frase simples;
- `risco`: "baixo", "médio" ou "alto" (pela regra da forma; o app mostra a etiqueta);
- `alav`: a alavancagem (1 quando não há); `padrao` (na forma) é a versão do número grande e do Placar.
- Opcional: `fixa: true` (cofres fixados por ele), `grupo` (para separar versões no ranking, como "BTC" e "ETH").

### eventos

A linha do tempo da forma, mais nova primeiro, no máximo 300: `em` (ms), `versao` (id ou null para a forma inteira),
`tipo` (curto: abriu, fechou, comprou, vendeu, entrou, saiu, liquidou, trocou, reequilibrou, recebeu, pagou, aviso) e
`texto` (a frase em português que o app mostra como está; valores com vírgula decimal e "US$"). Opcional `motivo`
(nos cofres, desde 09/11/2026, nas saídas e trocas): o código do porquê ("stop", "tvl", "lider", "deposito",
"fechou", "sumiu", "lista", "semana", "fixos").

### itens

Lista própria da forma (opcional). Nos **cofres**: os cofres seguidos e os fixados:

```json
{ "endereco": "0xdfc2…", "nome": "Hyperliquidity Provider (HLP)", "tvl": 380000000, "apr": 0.12, "idadeDias": 900,
  "comissao": 0.1, "seguidoresMax": null, "fixo": false, "motivo": "TVL de US$ 380 mi; lucro no mês e no total",
  "desde": 1762000000000, "aoVivo": {conta}, "historico": {conta}, "saiu": null, "listas": ["seguidos"] }
```

`listas` (desde 09/11/2026): em quais listas ele está agora: "seguidos" (os 10 da regra), "grandes", "constancia".

No **funding**, `itens` traz uma linha por moeda: `{ "moeda", "par" (o par à vista, "@142"), "alavMax", "fundingAgora",
"media3d", "hl", "binance", "bybit" }` (taxas ao ano, fração: 0,11 = 11% a.a.; `binance`/`bybit` podem ser null). As
versões do funding têm `grupo` ("1×", "3×", "Caixa na Aave", "Mais cuidadosas" ou "Entre corretoras").

E `candidatos` (só nos cofres): os que passaram na regra e os maiores abertos, para ele escolher quais fixar
(no máximo 40): `{ "endereco", "nome", "tvl", "apr", "idadeDias", "lucroMes", "lucroTotal", "piorQueda", "comissao",
"passou": true, "motivo": "…" }`.

**Cofres fixados à mão**: `config/cofres-fixos.json` na `main` deste repositório, `{ "fixos": [{ "endereco": "0x…",
"em": "AAAA-MM-DD" }] }`. O app grava esse arquivo pela API de conteúdo do GitHub (com o token do app, se ele tiver
acesso a este repositório); a rodada lê o arquivo do checkout. Cofre fixado vira um item com `"fixo": true` e entra
na versão "Os que você fixou" (partes iguais), e não sai pela regra.

### extra (o que o app conhece)

- funding: `recebido`, `pago` (US$ de financiamento), `base` (diferença média entre à vista e perpétuo, fração),
  `fundingAno` (taxa média anualizada no período), `moeda` (a da posição agora, no rodízio), `dentro` (true/false na
  seletiva). A versão **`entre`** (entre corretoras, desde 09/11/2026; `grupo` "Entre corretoras", `aproximado: true`
  na versão e no `aoVivo`, `historico` sempre null) traz também `longo` e `curto` (o nome da corretora de cada perna:
  "Hyperliquid", "Binance" ou "Bybit"; null fora), `diferencaAno` (a diferença das taxas previstas agora, fração ao
  ano; igual a `fundingAno`), `montagens` e `leituras`; `base` é null. `config.entre` = { `entra`, `sai`, `troca`,
  `taxas`, `ponte` };
  **Revisão de 09/11/2026** (detalhes no começo de `funding.md`): versões `seletivaC` e `rodizioC` (`grupo` "Caixa na
  Aave": o dinheiro fora de posição rende o juro de depósito de USDC da Aave v3 na Base; ir custa `config.caixa.ida`
  US$ + `ponte` × valor, voltar `volta` + `ponte` × valor; `extra.naAave` true/false) e `compensa` e `rodizioCalmo`
  (`grupo` "Mais cuidadosas"; números em `config.compensa` { `dias`, `ficaDias`, `previstoHoras`, `entraAno` (por moeda,
  o financiamento ao ano a partir do qual a ida e a volta se pagam em `dias`) } e `config.calmo` { `dias`, `pagaDias`,
  `diferencaAno` }). `config.caixa.juroAgora` = o juro da Aave agora (fração ao ano). Toda conta do funding (também a
  `entre`, também no `historico`) traz **`extra.porDentro`** (US$): `financiamento` (= `recebido` − `pago`), `juros` (da
  Aave), `taxas` (da corretora), `deslize`, `reequilibrio` (o custo dos reequilíbrios, já dentro de `taxas` + `deslize`),
  `ponte` (saque, ponte e gás; na `entre`, a ponte entre corretoras), `liquidacoes` (margem perdida), `custos` (`taxas` +
  `deslize` + `ponte`), `resultado` (patrimônio − 1.000), `resto` (o que sobra: preço e base), `ritmoDia` (ganho por dia
  com financiamento + juros, nos últimos 7 dias; na `entre`, pela diferença de agora), `empateDias` (dias, nesse ritmo,
  para os ganhos cobrirem custos + liquidações; 0 = já cobriram; null = o ritmo não é positivo) e `naAave` (null fora
  das versões com caixa). Contas de antes de 09/11/2026 não sabiam separar taxa e deslize: a divisão delas é estimada.

  O funding.json traz ainda, no topo:

  - **`foraDaAmostra`** (null até haver 5 semanas de dados): `{ "aproximado": true, "de", "ate", "semanas",
    "treinoDias": 56, "minimoDias": 28, "nota", "regras": [{ "id": "seletiva" | "rodizio", "nome", "grade": [{"entra",
    "sai"}] ou [{"dif"}], "fixa" (os limites de sempre), "conta" (a conta fora da amostra, com `metricas`,
    `aproximado: true`, `de`, `ate`), "escolhas": [{ "de" (a segunda), "treino" (o retorno da escolhida nas 8 semanas
    antes), "entra", "sai" | "dif" }], "trocas" (semanas com limites diferentes dos de sempre), "fixaNoPeriodo" (o
    retorno da regra fixa no mesmo período), "melhorNoPeriodo" ({limites, "retorno"}: a melhor da grade olhando para
    trás, otimista), "gradeNoPeriodo" }] }`. A cada segunda, a escolha usa só as 8 semanas anteriores. O `historico` das
    versões continua "teste no passado": os limites de sempre (10%/3% e 5 pontos) foram escolhidos antes destes dados,
    não por eles; o otimista é o `melhorNoPeriodo`.
  - **`observatorio`** (só observando, nenhuma conta): `{ "em", "candidatas" (moedas fora da lista com volume de 24 h ≥
    `criterio.volumeMin`), "lidas", "criterio": { "volumeMin", "candidatas", "dias", "alta", "mostrar" }, "nota",
    "moedas": [{ "moeda", "ano3d", "ano7d", "agora" (frações ao ano), "volumeDia", "oi" (US$), "alavMax", "altaDias"
    (dias seguidos, até agora, com a média do dia acima de `alta`), "altaDesde" (ms), "altaTodoPeriodo" (alta nos 14
    dias lidos), "negativas7d" (fração das horas negativas em 7 dias) }] }`, ordenadas pelo `ano7d`.
- robôs: `comprado` (US$ na moeda agora), `caixa` (US$), `degrausExecutados`, `precoMedio`, `foraDaGrade` (true/false);
  Nas versões no perpétuo (grade neutra, DCA com proteção 3×), `comprado` tem sinal (negativo = vendido) e `caixa` é o
  patrimônio inteiro; `fundingPago` (US$) e, no DCA com proteção, `ciclos` (fechados). `degrausExecutados` conta as
  ordens da grade, as compras do DCA ou, no DCA com proteção, as compras de proteção. As versões têm `grupo` ("Grade"
  ou "DCA");
  **Robôs de sinal (14/11/2026, pedido do Alediov: tendência, compra na baixa e venda na alta, e o inverso)**: `tipo`
  interno "sinal", decidem na virada de cada hora pelas velas de 1 h guardadas e entram e saem a mercado; o stop é
  conferido a cada vela e, depois dele, a versão espera um dia para entrar de novo (evento `saiu` com `motivo` "stop";
  as entradas e saídas pela regra levam `motivo` "sinal"; `vendeu` é ficar vendido). `grupo` "Tendência" (`tcruz`,
  `tcruzls`, `tcruzeth`: médias exponenciais de 24 e 120 h; `trompe`: rompimento da máxima de 168 h, saída na mínima de
  72 h; `tmovel`: o mesmo rompimento com stop móvel de 2,5 oscilações diárias abaixo do melhor preço), "Compra na baixa,
  vende na alta" (`rfaixa`: baixa e alta a 3% da média de 72 h; `rfaixavol`: a uma oscilação diária; `rbandas`: 2
  desvios da média de 48 h, saída na média; `rbandastend`: só compra acima da média de 168 h; `rrsi`: RSI 14 h abaixo de
  30 / acima de 70; `rbandasls`: as bandas nos dois lados) e "Ao contrário" (`irbandas`, `irsi`, `icruzls`: a mesma
  regra com o lado trocado, no perpétuo 1×). `extra.lado` (−1, 0, 1), `extra.entradas`, `extra.regra` (25/11/2026) e
  `extra.indicadores` (por regra: `rapida`/`lenta`, `topo`/`fundo`/`stopMovel`, `media`/`baixa`/`alta`/`z`, `rsi`,
  `tenkan`/`kijun`/`nuvemTopo`/`nuvemBase`, `diMais`/`diMenos`/`adx`, `vwap`, `kst`/`sinal`, `linhaCima`/`linhaBaixo`,
  `P`/`R1`/`S1`/`R2`/`S2`).
  **Indicadores (25/11/2026, pedido do Alediov, pelos vídeos de análise técnica que a Antena achou)**: `grupo`
  "Indicadores", uma versão por indicador, BTC à vista 1×, contra o `segbtc` e o CDI: `indichi` (comprado com o preço
  acima da nuvem do Ichimoku 9/26/52 e a tenkan acima da kijun), `inddmi` (entra com ADX de 14 h ≥ 25 e +DI > −DI, sai
  quando o −DI passa o +DI), `indvwap` (comprado acima do VWAP das últimas 24 h; o volume de cada hora é o 4º número
  das horas guardadas, `hb`, vindo do `v` das velas da Hyperliquid; sem volume, sem sinal), `indkst` (KST de Pring
  acima da sua média de 9), `indck` (Chande Kroll 10/1/9: entra acima das duas linhas, sai abaixo das duas; a
  oscilação média é a simples), `indpivo` (pivôs clássicos do dia UTC anterior: compra entre o S2 e o S1, vende no R1
  ou abaixo do S2) e `indmm` (EMA 9 × 21 h: entra no cruzamento para cima, sai só no alvo de 2% ou no stop de 1%,
  conferidos a cada vela, evento com `motivo` "alvo" ou "stop", sem a pausa de um dia). O RSI da família é o `rrsi`.
  **Revisão de 09/11/2026** (detalhes no começo de `robos.md`): versões novas `gsaida1`/`gsaida3` (`grupo` "Grade com
  saída": a grade neutra de BTC que fecha tudo quando o preço passa `config.saida.alemDegraus` degrau além da borda ou a
  conta cai `queda` (15%) do melhor momento desde a montagem, e remonta em volta do preço passadas `esperaHoras` (24) com
  a oscilação das últimas 24 h, máxima − mínima ÷ preço, até `calma` (4%); o evento da saída leva `motivo` "grade" ou
  "stop"; `extra.parada` true/false e `extra.remontes`), `gvol2`/`gvol4` (`grupo` "Grade pela oscilação": BTC à vista,
  meia-largura = k × a oscilação diária, o desvio dos retornos de hora em hora dos últimos `config.vol.dias` dias × √24,
  entre `min` e `max`, `padrao` sem 24 h de dados; recentrada toda segunda em Brasília, pagando a troca; `extra.volDia` e
  `extra.faixaAgora`), `gsol1`/`ghype1` (a grade neutra 1× em SOL e HYPE, `grupo` "Grade"), `dcaC` (o DCA semanal com o
  caixa no empréstimo de USDC da Aave v3 na Base, com os custos do funding: `config.caixa` { `ida`, `volta`, `ponte`,
  `juroAgora` }; `extra.naAave` = US$ lá agora) e as réguas `segbtc` ("Só segurar BTC", também o "tudo no dia 1" do DCA:
  os US$ 1.000 que o DCA compra em 20 semanas, de uma vez) e `segeth` (`grupo` "Referência", por último). Toda versão traz
  `moeda`; sem velas da moeda, `semDados` (texto com o motivo) e `historico` null. Toda conta (ao vivo e teste no
  passado) traz **`extra.porDentro`** (US$): `pares` (lucro BRUTO, antes das taxas, dos pares fechados da grade ou dos
  ciclos do DCA com proteção), `preco` (o que sobra: o ganho ou a perda da moeda que a conta segura), `financiamento`
  (positivo = recebeu), `juros` (Aave), `taxas`, `deslize`, `ponte` (saque, ponte e gás da Aave), `liquidacoes`,
  `custos` (taxas + deslize + ponte) e `resultado` (patrimônio − 1.000) = pares + financiamento + juros − custos −
  liquidações + preço; `estimado: true` nas contas ao vivo de antes de 09/11/2026 (taxa e deslize juntos em `taxas`). O
  `historico` traz **`janelas`**: `{ "dias": 30, "passo": 7, "n", "venceCdi" (em quantas o retorno passou o CDI do mesmo
  período), "mediana", "pior": { "de", "retorno", "cdi" }, "melhor": {…}, "lista": [[de, retorno, cdi]] (as últimas 30) }`
  (null com menos de 30 dias); `config.janelas` = { `dias`, `passo` }.
- cofres: `cofres` (quantos na versão), `travadoAte` (ms; não dá para sair antes), `comissaoPaga` (US$).

## estado.json

Livre por forma: `{ "v": 1, "formas": { "<forma>": { … } } }`. Cada módulo guarda o que precisa (contas abertas,
cursores de horário, escolha dos cofres). Mudar o formato de uma forma: subir a `VERSAO` dela; o módulo decide se
recomeça ou converte.

## Cofres (`cofres.json`): o que entrou em 09/11/2026

Pedidos do Alediov depois de 6 dias ao vivo (5 melhores −0,06% ao vivo × +7,7% no teste no passado). `VERSAO` da
forma continua 1: as versões novas nascem com US$ 1.000 na 1ª rodada depois da mudança e as listas novas são escolhidas
numa escolha fora da segunda, uma vez.

- **Versões** (todas com `grupo`): "Pela regra" = `top5` (padrão), `top10`, `top5s` e **`sinais`** (5 melhores com
  sinais de saída: o stop de 15% do topo e, a cada rodada, o líder com menos de 5% do cofre, o TVL caindo 30% em 7 dias
  pelo `accountValueHistory` da semana, o cofre fechado para depósitos; sai depois da trava, 4 semanas de castigo, o
  dinheiro vai para o próximo da fila); "Outras escolhas" = **`constancia`** (os 5 de maior lucro de 90 dias ÷
  (desvio dos retornos diários × √90), pela cota interpolada dia a dia; recusa quem tem menos de 90 dias, prejuízo em 90
  dias ou um dia com mais de 50% do lucro), **`grandes`** (os 5 melhores pela nota entre os de TVL ≥ US$ 1 milhão; a
  escolha detalha também os 15 maiores do pré-filtro) e `semana`; "Com o HLP" = `hlp`, **`mix50`** (50% HLP + 50% nos
  5 melhores) e **`mix25`** (25% + 75%), que voltam às partes certas toda segunda (vendendo de quem passou da parte, se
  a trava deixa); "Seus" = `fixos`. As listas de `constancia` e `grandes` ficam no estado (`listas`) com a regra dos
  seguidos (4 semanas no mínimo; sai antes só se fechar, sumir ou parar de aceitar depósitos).
- **`historico`** das versões continua (refeito a cada 7 dias, e uma vez quando faltam as versões novas), agora chamado
  no app de "no período da escolha (otimista)": usa os cofres que a escolha de HOJE detalhou.
- **`passado`**: o teste FORA DA AMOSTRA (`cofres_passado.md`). As últimas 12 semanas, de uma segunda até a rodada que
  montou; toda segunda (a cada 7 dias desde o começo) cada versão escolhe só com os números até aquele dia e anda pelos
  dias seguintes (`simular_regras`, o mesmo motor do `historico`). O universo é a lista inteira (sem o HLP e os filhos,
  37+ dias de vida): os abertos com US$ 30 mil ou mais pela ordem do TVL de hoje (até 300) e os fechados pela ordem do
  lucro total em valor absoluto (até 100), mais o HLP. Um `vaultDetails` por cofre, aos poucos (até 240 s por rodada,
  só com 10 min ou mais de folga na rodada); refeito a cada 7 dias.

  ```json
  { "aproximado": true, "semanas": 12, "proximo": 1763600000000,
    "andamento": null | { "fase": "detalhar", "de": ms, "universo": 401, "detalhados": 120, "comDados": 64, "criado": ms },
    "resultado": { "de": ms, "ate": ms, "feitoEm": ms, "semanas": 13, "aproximado": true,
      "funil": { "lista": 9478, "candidatos": { "abertos": 380, "fechados": 2100 }, "universo": 401, "detalhados": 401,
                 "comDados": 150, "recusas": { "nunca teve US$ 100 mil no período": 200 }, "fechados": 12, "usados": 19 },
      "contas": { "top5": {conta com metricas}, "…": {} },
      "escolhas": [ { "semana": "2026-08-17", "top5": [{ "endereco", "nome" }], "passaram": 30, "comDados": 140 } ],
      "previsto": { "top5": 0.077 } },
    "rodadas": [ { "de": ms, "ate": ms, "retorno": 0.01, "previsto": 0.07, "comDados": 150 } ] }
  ```

  `previsto` = o que o `historico` (otimista) dava no mesmo período. Limitações: só cofres que ainda estão na lista (os
  apagados não), os abertos pelo TVL de hoje, a parte do líder de hoje (o sinal do líder não entra; nos fechados a regra
  não confere a parte), não se sabe quando um cofre fechou para depósitos, o histórico antigo tem poucos pontos.
- **`lider`**: o cofre × copiar o líder (`cofres_lider.md`) para os 5 melhores de agora: US$ 1.000 copiando no papel as
  operações do PRÓPRIO cofre (o endereço do cofre nas execuções; o `leader` vai só como informação) com o motor do copy
  trading (`docs/regras/sim.md`: proporcional 1×, 1 min de atraso, taxa, deslize, financiamento), desde o dia em que o
  cofre passou a ser acompanhado, contra a conta própria do cofre (já sem a comissão de 10%).

  ```json
  { "atraso": 1, "alav": 1,
    "cofres": [ { "endereco", "nome", "lider", "desde": ms, "em": ms, "fonte": "operações do próprio cofre",
                  "muitas": false, "cofre": {conta com metricas}, "copia": {conta com metricas; extra.financiamento},
                  "diferenca": 0.012 } ],
    "total": { "cofre": {conta}, "copia": {conta}, "diferenca": 0.004, "n": 5, "copiaGanhou": 3 },
    "saidos": [ { "endereco", "nome", "desde", "saiu", "cofre", "copia", "diferenca" } ] }
  ```

  `diferenca` = retorno da cópia − retorno do cofre (positivo: copiar teria rendido mais). Só perpétuos entram na cópia;
  posições que o cofre já tinha e não mexeu depois não são copiadas; `muitas`: chegou ao teto de 4.000 execuções numa
  rodada (as mais antigas podem faltar).
- `config` ganhou `sinais`, `constancia`, `tvlGrande` e `misturas`.

## Apostas (`apostas.json`; "Apostas de valor" até 25/11/2026)

Futebol, só no papel (`apostas.md`). Diferenças das outras formas:

- **Mercados**: o 1X2 (mercado 101 da OddsPapi) e o mais/menos de 2,5 gols (mercado 1010; até 09/11/2026 o ao vivo não
  lia este, porque a resposta não traz o nome do mercado). Um 404 na lista de jogos de um campeonato = sem jogos no
  período (não é erro).
- **Moeda**: as contas são em **R$ fictícios** (1.000 = saldo fictício, como a banca da Betano); `config.moeda` = "R$".
  As contas têm o mesmo formato (`inicio`, `serie`, `retorno`…); `taxas` = 0 (a margem já está na odd) e `ops` = apostas
  liquidadas. `historico` traz também `nota` (a casa do teste é a Bet365, no lugar da Betano).
- **Versões** (`grupo` "Valor", "Aposta grátis" ou "Referência"; `alav` sempre 1): `valor3` (padrão),
  `kelly`, `favoritos`, `gratis`, `semfiltro` (fechadas em 25/12/2026, ver "Contas fechadas"). A `gratis` só soma o que ganha com uma aposta grátis de R$ 5 por
  semana: o patrimônio é 1.000 + os ganhos (nunca cai).
- **extra**: `apostas` (liquidadas), `acerto` (fração ganha), `roi` (resultado ÷ valor apostado), `oddMedia`,
  `clvMedio` (média de odd pega × chance justa da Pinnacle no fechamento − 1; null sem fechamento), `clvPositivo` (fração
  das apostas com CLV > 0), `piorSequencia` (derrotas seguidas), `fonteSoft` (a casa comum: "Betano", "Betano
  (internacional)" ou "Bet365 (no lugar da Betano)"), `anuladas` (sem placar em 10 dias; o valor voltou) e, na `gratis`,
  `ganhoGratis` (R$ ganhos com as apostas grátis).
- **itens**: as apostas no papel esperando o placar: `{ "jogo": "Flamengo × Vasco", "liga", "inicio" (ms),
  "selecao": "Flamengo vence" | "empate" | "mais de 2,5 gols"…, "odd", "justa" (odd justa = 1 ÷ chance), "valor"
  (fração), "casa", "versoes": ["valor3", …] }`. A aposta ao vivo é reconstruída depois do jogo pelo histórico de preços
  (o preço de 6 h antes), então não há "próximas apostas".
- **config**: `aoVivo` ("ligado" ou "falta a chave gratuita da OddsPapi"), `fonteSoft`, `softDescartadas`, `orcamento`
  { `mes`, `usados`, `limite` 250, `paraEm` 225, `maxPorDia`, `cotaHoje`, `puladosPeloLimite`, `semOdds` },
  `campeonatosAoVivo`, `historico` { `jogos`, `temporadas`, `porLiga`, `justaPinnacle`, `fechamentoPinnacle`,
  `casaBet365`, `comGols`, `fonte` } e `pedidosRodada` (por fonte: csv, oddspapi, espn).
- **eventos** (tipos `ganhou`, `perdeu`, `anulou`, `resumo`, `aviso`): até 3 apostas da versão padrão por dia de jogo, a
  aposta grátis de cada semana, um resumo semanal por versão (com o CLV) e os avisos da forma (`versao` null).
- **Seguir o BDM** (versão `bdm`, `grupo` "Seguir palpites", desde 09/11/2026): os palpites do programa diário "Bom Dia
  Mercado" do Theo Borges, lidos de `config/bdm/<data>.json` deste repositório (publicados pelo repositório do app,
  `tools/ideias/bdm.py` de lá; a transcrição NUNCA vem para cá). Arquivo:
  `{ "versao": 1, "data": "AAAA-MM-DD", "video": { "id", "publicado" }, "palpites": [{ "id": "<vídeo>-N", "mandante",
  "visitante", "competicao", "inicio" ("AAAA-MM-DDTHH:MM:00-03:00" ou só a data), "mercado" ("1x2" | "dupla" | "dnb" |
  "ou" | "ah" | "btts" | "cartoes" | "escanteios" | "outro"), "linha" (número ou null), "selecao" ("mandante" |
  "empate" | "visitante" | "1x" | "12" | "x2" | "mais" | "menos" | "sim" | "nao" | null), "oddCitada" (1,01 a 50 ou
  null), "fora" (plano condicional/ao vivo), "motivo" ("ao_vivo" | "condicional" | "cartoes" | "sem_jogo" | "outro" |
  "retirado" | null) }] }`. **Retirado** (27/12/2026): a extração errou e o arquivo foi corrigido; o palpite já visto que
  ainda espera sai do teste ("retirado antes do jogo"), só se o jogo não começou. Apagar a linha do arquivo não basta: o
  estado já o guardou. A conta aposta R$ 20 fixos (2% da banca inicial) em cada palpite de **1X2** ou de **mais/menos de 2,5
  gols** (os mercados que o teste já precifica; os outros ficam "fora do teste" com o nome do mercado no motivo) cujo
  jogo está nos campeonatos acompanhados (times em qualquer ordem; início ±3 h, ou o dia), na odd da casa comum do 1º
  preço a partir da hora em que a rodada VIU o palpite e antes do início (reconstruída depois do jogo pelo mesmo
  /historical-odds; os jogos com palpite vão primeiro na fila do limite do dia). Só ao vivo: `historico` null e
  `soAoVivo: true`. Um push em `config/bdm/**` roda o papel.yml só com as apostas. O `extra` dela tem também
  `palpitesVistos`, `noTeste` (viraram aposta), `cobertura` (noTeste ÷ vistos), `esperando`, `fora` [{ `motivo`, `n` }]
  (plano para o ao vivo, mercado fora do teste: …, jogo fora dos campeonatos acompanhados, visto depois do início do
  jogo, sem odds antes do jogo, limite gratuito da OddsPapi, sem saldo na conta), `oddCitadaMedia` e `oddPegaMedia` (nas
  apostas com odd citada), `ultimos` (até 12: { `jogo`, `competicao`, `inicio`, `dia`, `mercado`, `selecao`,
  `oddCitada`, `odd`, `situacao` esperando | apostado | liquidado | anulado | fora, `motivo`, `resultado` (R$),
  `placar`, `clv` }) e `desde`. Os eventos dela (`versao` "bdm") trazem cada aposta liquidada com a odd citada.
  `config.bdm` { `aposta`, `mercados`, `fonte`, `desde` }.
- **Seguir o Theo** (21/11/2026): a versão `bdm` passou a se chamar "Seguir o Theo": depois da suspensão das bets, o
  Theo trocou o Bom Dia Mercado pela "Análise de Futebol" diária (os favoritos do dia, sem odd), que agora também vira
  `config/bdm/<data>.json` (extraída pela tarefa da madrugada do repositório do app, porque os minutos do Actions de lá
  acabaram). Versões novas `bdmG15` e `bdmG5` (`grupo` "Seguir palpites", `soAoVivo`; pedido do Alediov, pelo prompt
  que ele usava no AI Studio: a "Odd Mínima de gatilho" = a odd justa + um fator de erro de 15 a 20%; abaixo dela,
  esperar a odd subir ou não entrar): os mesmos palpites, mas só entra no 1º momento entre a hora em que o palpite foi
  visto e o início em que a odd da casa ≥ a justa da Pinnacle sem a margem × (1 + 0,15 ou 0,05) (`preco_gatilho`).
  Cada palpite guarda `gat` { versão: "apostado" | "não chegou ao gatilho" | "sem saldo na conta" }. Os eventos das
  três trazem o nome da versão. A `bdmG15` foi fechada em 25/12/2026.
- **Controle, histórico e convergência** (21/11/2026, pedido do Alediov, as melhorias 1 a 3 da análise do prompt
  dele). Mais três contas do grupo "Seguir palpites" (`soAoVivo`, R$ 20 fixos, mesmo `/historical-odds`, nenhum
  pedido a mais à OddsPapi):
  - `bdmFav` "Favorito nos jogos do Theo": o controle. Uma aposta por jogo com palpite casado, no favorito do 1X2 (a
    maior chance justa da Pinnacle) no 1º momento, a partir da hora do 1º palpite desse jogo, em que as duas casas têm
    os três preços (`favorito_em`). `bdm.fav` { fixture: "apostado" | motivo }; `extra.jogos`/`jogosApostados`.
  - `bdmH15` "Theo + histórico 15%": o método do prompt. `chance_historico`: pelas planilhas do football-data das 2
    últimas temporadas (baixadas só nas rodadas com jogo do Theo para fechar, uma vez por liga, rótulo de pedido
    `times`; nada guardado no estado), os últimos `HIST_N` (8) jogos do mandante EM CASA, os do visitante FORA e os
    últimos `HIST_H2H` (4) confrontos diretos, todos de antes da hora em que o palpite foi visto; p = (acertos nos três
    + média da liga × `HIST_PESO` (6)) ÷ (jogos + 6), o desconto conservador; menos de `HIST_MIN` (5) jogos de um lado,
    time não achado (`time_na_liga`, ambíguo = não achado) ou liga sem planilha (Libertadores) = "sem histórico". Entra
    no 1º momento em que a odd da casa ≥ (1 ÷ p) × 1,15 (`preco_minimo`); a aposta guarda `ph` (a chance do histórico)
    e o `p` é o da Pinnacle naquela hora, para o valor e o CLV serem medidos contra o mercado.
  - `bdmConv` "Theo + convergência": na odd da hora da `bdm`, só se `forte` (as taxas do mandante em casa, do
    visitante fora e dos confrontos, este só com 2 ou mais, acima da média da liga para a seleção) e p × odd ≥ 1.
  Cada palpite guarda `hist` {p, base, taxas [casa, fora, confrontos], n, forte} e `gat` com os motivos ("sem
  histórico", "não chegou à odd mínima", "histórico não concorda", "histórico diz que a odd não paga"); o `extra` das
  contas tem `situacoes` [{motivo, n}], `comHistorico` e `convergentes`; os `ultimos` da `bdm` ganham
  `chanceHistorico` e `convergencia`; `config.bdm.historico` traz os parâmetros.

- **Recortes e o acerto que empata** (21/11/2026, pedido do Alediov, pelas tabelas "Desempenho por…" da planilha de
  apostas dele): toda conta (menos a grátis), no ao vivo e no passado, ganha no `extra`:
  - `acertoEmpate`: a média de 1 ÷ odd das apostas (o acerto que as odds pegas pediam; acima dele, a conta ganha);
  - `recortes` { `selecao` | `faixa` | `liga`: [{k, nome, n, acerto, empate, resultado, roi, clv}] }: por seleção
    ("Vitória do mandante", "Empate", "Vitória do visitante", "Mais de 2,5 gols", "Menos de 2,5 gols"), por faixa de
    odd (`FAIXAS_ODD`: até 1,49, 1,50 a 1,99, 2,00 a 2,99, 3,00 ou mais, nessa ordem) e por campeonato (os outros por
    número de apostas). Cada recorte soma as apostas da conta;
  - `recortesDesde` (ms): nas contas ao vivo que já tinham apostas em 21/11/2026, os recortes contam dali em diante.
  Dia da semana, mês, mandante e visitante ficaram de fora de propósito: com dezenas de apostas, só mostram sorte.
- **Cartões no intervalo** (21/11/2026; `cartoes.md`, bloco `cartoes` no topo do `apostas.json`; SÓ observação, sem
  conta: não há odds gratuitas de cartões). O método do prompt "Cartões" do Alediov: mais cartões no 2º tempo, apostado
  no intervalo, só se o 1º tempo terminou sem cartão. Pelo placar público da ESPN: a lista de jogos de cada dia
  (`scoreboard?dates=`) dos 12 campeonatos que o prompt aceita (`LIGAS`; código desconhecido = 404 = 7 dias parado,
  em `ligasForaDaEspn`) e, de cada jogo terminado, os lances do resumo (`summary?event=`, `keyEvents`: tipo, período
  ou minuto, time; cartão = "card"/"yellow"/"red" como palavra; prorrogação fora). De ontem para trás até 30 dias, no
  máximo 24 listas, 40 resumos e 150 s por rodada (deixando 400 s para as formas seguintes); um dia só fica lido quando
  todos os jogos acabaram. Estado `cartoes` { jogos { id: [ms, liga, casa, fora, cartões 1º tempo, 2º tempo, da casa,
  de fora] } (120 dias), pend, dias, pausa, semLances }. Saída: `desde`, `jogos`, `zero1t`, `esperando`, `semLances`,
  `oddRef` (1,9, a odd típica dele) e `empateRef`, `media` {jogo, t1, t2, t2SemCartao1t}, `regras` [{id o15|o25|o35,
  linha, nome, comZero, todos}] com {n, k, taxa, lo, hi (Wilson 95%), justa = 1 ÷ taxa}, `ligas` [{liga, nome, jogos,
  zero1t, media, o15}], `times` (os 8 com mais cartões por jogo, 4 jogos ou mais: time, liga, jogos, media, contra) e
  `ultimos` (os 10 últimos jogos sem cartão no 1º tempo: jogo, liga, inicio, t2). O 1º lance e a 1ª lista de jogos de
  verdade vão para o log (estrutura): os nomes dos campos foram escritos sem acesso à ESPN daqui.

- **Dupla chance, empate anula e a confiança** (22/11/2026, as melhorias 4 e 5): os palpites do Theo de `dupla`
  (1x, 12, x2) e `dnb` (mandante, visitante) entram em todas as contas do Theo pelo preço do 1X2 (a OddsPapi grátis
  não traz esses mercados): a odd da casa = 1 ÷ (soma de 1 ÷ odd dos resultados que ganham) na dupla e odd × (1 − 1 ÷
  odd do empate) no empate anula (`serie_sintetica`); a justa, pela Pinnacle sem a margem (`justas`: as chances
  somadas; no empate anula, a chance sem o empate); a aposta leva `aprox` (a casa de verdade cobra um pouco mais). No
  empate anula, o empate devolve (`devolve`): o dinheiro volta, a aposta não conta, `extra.devolvidas` e o evento
  `devolveu`. O histórico (`chance_historico`) também sabe os dois (no empate anula, sem os empates). Nova conta
  `bdmConf` "Theo pela confiança": R$ 30, 20 ou 10 pela `conviccao` do palpite (`alta` | `normal` | `baixa`, publicada
  pela extração desde 22/11; sem ela, normal); a aposta guarda `conf` e os recortes ganham `confianca` (na ordem alta,
  normal, baixa).
- **Quem leu o palpite** (31/12/2026, pedido dele: o Theo às vezes é ambíguo). A Íris extrai e o Claude confere a
  transcrição todo dia; vale a leitura do Claude. O arquivo do dia ganha `leitura` em cada palpite: `duas` | `claude` |
  `iris` (sem ela: ainda não conferido). O que só o Claude leu entra com id próprio (`<vídeo>-c1`…); o que só a Íris leu vai
  com `fora: true` e `motivo: "so_iris"` ("só a Íris leu") e não vira aposta; se já tinha sido visto, sai do teste
  enquanto o jogo não começou. A marca chega também ao palpite já visto. A aposta guarda `leit`, os `recortes` das contas do
  Theo ganham `leitura` (daqui para a frente) e o `theo.json`, `leitura` no palpite e `leituras` (o recorte da conta
  "Seguir o Theo"). Não há conta nova: as divergências são poucas.
- **O árbitro nos cartões** (22/11/2026, o filtro do prompt "Cartões" do Alediov): o árbitro principal vem do resumo do
  jogo (`gameInfo.officials`, pelo cargo; sem cargo, o 1º; assistente e VAR nunca) e vai na 9ª posição do jogo no
  estado (os jogos de antes ficam sem). `filtro_do_prompt`: um jogo passa quando a expectativa (a média de cartões dos
  jogos do mandante, a do visitante e, se conhecida, a do árbitro, só com os jogos de ANTES vistos aqui e pelo menos
  `MIN_MEDIA` (3) de cada) chega a 4,0 e o árbitro, quando tem média, também. Cada regra ganha `comFiltro` (os jogos sem
  cartão no 1º tempo que passam no filtro); o bloco ganha `filtro` {arbitro, expectativa, minimo, jogosComArbitro,
  zeroComFiltro, zeroComMedias} e `arbitros` (os 8 de média mais alta, 3 jogos ou mais: nome, jogos, media). O 1º
  `gameInfo` de verdade vai para o log (estrutura). **Na ESPN de verdade o `gameInfo` não traz a arbitragem** (só o
  estádio e o público): desde 22/11/2026 (pedido do Alediov) outras fontes grátis preenchem o nome, na ordem: a API core
  da ESPN (`/officials` do jogo, sem chave; para 14 dias se 12 jogos seguidos vêm vazios), as planilhas inglesas do
  football-data.co.uk (`Referee` e HY+AY+HR+AR, 1×/dia, a temporada atual e a anterior; também o histórico `arb.hist`
  {chave: [[início, cartões]]}), a football-data.org (`FOOTBALLDATA_KEY`, cabeçalho `X-Auth-Token`; 10 dias por pedido,
  até 3 por rodada; os dias de 2 ou mais dias atrás só uma vez). (A API-Football foi a 4ª até suspender a conta, em
  26/11/2026: `apif` são os jogos que ela preencheu.) A chave
  fica só no `papel.yml` (variável de ambiente), nunca na URL, no estado ou no log (`odds.Cliente.json_chave`). O
  casamento é pela data (±36 h) e pelos dois times; o nome vira `chave_arbitro` (inicial + último sobrenome: "A Taylor"
  = "Anthony Taylor"). O árbitro com histórico nas planilhas tem a média só por ele (os jogos de antes, sem contar o
  mesmo jogo duas vezes); os outros, pelos jogos vistos aqui. `filtro.fontes` {planilha, fdorg, apif, espnCore: jogos
  preenchidos por cada fonte} e cada item de `arbitros` ganha `fonte` ("planilha" ou "aqui").

- **Escanteios, faltas e chutes** (22/11/2026, pedido do Alediov; só observando, sem odds grátis): do MESMO resumo do
  jogo da ESPN (nenhum pedido a mais), `narracao` lê a narração lance a lance (`commentary`: escanteio, falta e chute
  pelo tipo do lance ou pelo começo do texto, "Corner, …", "Foul by …", "Attempt …"; o tempo pelo minuto) e
  `escanteios_box` o total de cada time (`boxscore.teams[].statistics`, `wonCorners`). No estado, a 10ª posição do jogo:
  [esc. 1º, esc. 2º, esc. casa, esc. fora, esc. total, faltas 1º, faltas 2º, chutes 1º, chutes 2º] (None no que faltou;
  se a narração não bate com o total, os tempos ficam None e o total vale). As planilhas do football-data das 5 ligas
  grandes (HC + AC, 2 temporadas, 1×/dia, junto com as do árbitro) dão `escHist`. Saída: `cartoes.escanteios` {jogos,
  comTempos, poucos1t (3), media {jogo, t1, t2}, regras [e85, e95, e105 no jogo: `todos`; s35, s45 no 2º tempo: `todos`
  e `poucos1t` (até 3 no 1º)], ligas [{liga, nome, jogos, media, e95}], times [{time, liga, jogos, aFavor, contra,
  media}], hist [{liga, nome, jogos, media, e85, e95, e105}]}. Nos cartões, cada regra ganha `comFaltas` (0 cartão e
  12+ faltas no 1º tempo) e o bloco ganha `faltas` {jogos, muitas, t1, t2, zeroComMuitas}. A 1ª rodada registra a
  estrutura de um item da narração e das estatísticas no log.

- **Gols no intervalo e no fim** (22/11/2026, pedido do Alediov; só observando): `gols_e_fim` lê os gols dos lances
  (`scoringPlay`; sem ele, "Goal"/"Penalty - Scored" e nunca "Missed"/"Saved"), o minuto (`minuto`: 45'+2' = 47) e os
  chutes da narração; confere com o placar final do cabeçalho do resumo (não bate = None). No estado, a 11ª posição do
  jogo: [gols 1º, gols 2º, gols depois dos 75', empatado aos 75' (1/0), chutes de 60' a 75', chutes 1º]. Saída:
  `cartoes.gols` {jogos, tarde (75), janela [60, 75], media {t1, t2, depois75}, zero1t, chutes1tMediana, regras [g2
  (gol no 2º tempo), g2m15 (mais de 1,5): `todos`, `zero` (0×0 no intervalo), `zeroPressao`/`zeroCalmo` (chutes no 1º
  acima / até a mediana)], fim {todos, empate (empatado aos 75'), empates, chutesMediana, empatePressao/empateCalmo
  (chutes de 60' a 75' acima / até a mediana)}}; cada taxa no formato {n, k, taxa, lo, hi, justa}.

- **As contas do intervalo** (22/11/2026, pedido do Alediov): o robô do intervalo (`intervalo.md`, `intervalo.yml`:
  como o agendamento do GitHub pula rodadas, um LAÇO de uma volta a cada 5 min por ~5h40 que dispara a si mesmo no fim,
  com o cron de 6 em 6 h só de reserva; ramo órfão `intervalo`) lê o placar da ESPN e as odds ao vivo da The Odds API
  (os detalhes estão em "O robô do intervalo pela The Odds API"). Guarda no intervalo `ht` {t, gols, m} e perto dos 75'
  (minuto 70 a 86) `m75` {t, min, gols, m}, com m = {mercado: [[over/under, linha, odd]]} (só cartões, escanteios e gols).
  As apostas leem o `intervalo.json` pelo raw do GitHub e `cartoes.contas_intervalo` abre uma aposta de R$ 20 por jogo e
  conta (`C["int"]["ap"]`, liquidada pelos dados da ESPN do jogo terminado; o mercado é o do jogo inteiro, sem time,
  tempo nem handicap): `cartL` e `escL` (o "mais" da linha principal da casa, a de odd mais perto de 2,0, só linhas
  x,5: ao vivo a casa costuma dar uma linha só de cartões e de escanteios, conferido em 22/11/2026), `cart15`/`cart25` (0 cartão no 1º tempo; mais de 1,5/2,5 no "Total Cards"), `esc35` (a linha de
  escanteios = os do 1º tempo + 3,5), `gol2t` (0×0 no intervalo, mais de 0,5), `gol2tP` (o mesmo, só com mais chutes no
  1º tempo que a mediana dos 10+ jogos de antes) e `fim75` (empatado perto dos 75', mais de gols + 0,5). Saída
  `cartoes.intervalo` {valor, robo (a hora da última rodada do robô), capturas, m75, mercados [[nome, n]], contas [{id,
  nome, quando, apostas, ganhas, acerto, lo, hi, empate, oddMedia, lucro, apostado, roi, ultimas [{jogo, liga, inicio,
  odd, ganhou}]}]}.

- **Sem a API-Football, os europeus e o ambas marcam pela OddsPapi** (26/11/2026): a API-Football suspendeu a conta
  grátis (os endereços do GitHub Actions são compartilhados, e a proteção contra várias contas grátis suspende sozinha;
  o suporte só reativa com um endereço fixo). A chave saiu do `papel.yml` e do `intervalo.yml` (o vigia segue; as fotos,
  os cartões ao vivo e os árbitros dela param). No lugar: (1) `LIGAS_THEO` (Champions, Europa League e Conference,
  `TORNEIOS` "ucl"/"uel"/"uecl", lista refeita pelo `TORNEIOS_V`): a lista de jogos da competição só é pedida quando há
  palpite do Theo esperando nela (`esperando_theo`, a competição pelo nome que ele deu, `COMP_THEO`), de 6 em 6 h, e só
  os jogos dos palpites entram no acompanhamento; o placar vem da ESPN ("uefa.champions", "uefa.europa",
  "uefa.europa.conf"). (2) o **ambas marcam** (`btts`, 0 = sim, 1 = não) entra no teste: lido do `/historical-odds`
  (id suposto 104/105, ou pelo nome "Both Teams To Score" com Yes/No; o log de 1ª vez num jogo do Theo lista os ids
  dos mercados, `viuMercados`), liquidado pelo placar; os palpites que tinham ficado "fora do teste" só por isso e cujo
  jogo não começou voltam a esperar (`bttsV`). As versões de valor continuam só no 1X2 e no mais/menos.

- **O robô do intervalo pela The Odds API** (26/11/2026, a chave grátis no segredo `ODDSAPI_KEY` do `intervalo.yml`;
  500 créditos por mês): `theodds.md` + `RoboTOA` do `intervalo.md` (o único desde 22/12/2026: o código da API-Football saiu). O
  placar, o intervalo e o minuto vêm do placar da ESPN (grátis: a agenda de cada campeonato de `theodds.LIGAS` de hora
  em hora e, com jogo entre 40 e 125 min do início, a cada volta). No intervalo, as odds ao vivo do evento
  (`/events/{id}/odds`, região eu): `alternate_totals_cards` (a Pinnacle; atenção: a Pinnacle conta "bookings", conferir
  se vermelho vale 2), `alternate_totals_corners` (a LeoVegas) e, só no 0 × 0, `alternate_totals`; perto dos 75' só se
  estiver empatado, `alternate_totals`. Cada mercado que volta gasta 1 crédito; freio de `LIMITE_TOA_DIA` (14) por dia e
  `FOLGA_TOA` (25) no mês; o que restava num mês não vale no seguinte (`toa.mes`). A saída é a mesma `cap` (chave "e" + id da ESPN, `fonte` "theodds"); os mercados viram
  "Cards Over/Under · pinnacle", "Corners Over/Under · leovegas" e "Goals Over/Under · casa", a Pinnacle primeiro, que o
  Observatório já reconhece. O fechamento dos palpites do Theo não usa a The Odds API (a OddsPapi já cobre quase todos).

- **theo.json, o arquivo do Placar** (22/11/2026, pedido do Alediov: "o Placar com mais detalhes do que o Theo
  escolheu"): a cada rodada das apostas o `papel` grava, ao lado do `apostas.json`, o `theo.json` (a forma devolve
  `_arquivos` {nome: dados}; o `papel` grava e tira da saída). `theo_publico`: {v 1, agora, dias (21), palpites
  [até 200, do mais novo: id, dia, video, mandante, visitante, competicao, inicio, mk, mercado, selecao, linha,
  oddCitada, conviccao, situacao (esperando | apostado | feito | fora), motivo, visto, odd (a da casa na hora do
  palpite), casa, oddEm, justa (1 ÷ chance da Pinnacle sem a margem naquela hora), valor (odd ÷ justa − 1),
  fechamento (a justa no início do jogo), clv, aprox, resultado, placar, historico {p, taxas, n, forte, base},
  contas {id: {st, o}} (cada conta do Theo, menos o controle: apostado com a odd ou o motivo)], contas [o resumo de
  cada conta do Theo: apostas, acerto, acertoEmpate, roi, resultado, clv, abertas], nota}. As odds de um palpite só
  existem depois do jogo (o teste busca o histórico de odds quando o jogo acaba, para caber na cota grátis); antes,
  só a odd citada. Só campos públicos.

### O ranking de palpites do clube do Theo (`concurso`, 27/11/2026)

Pedido do Alediov: o clube de membros do Theo tem um ranking mensal de palpites de 1X2 (palpite até 1 h antes, sem
mudar; desde novembro de 2026 acerto +2, erro −1, anulado 0; desempate pelo aproveitamento e depois pelos acertos; os 5
primeiros dividem R$ 1.000). `concurso.md` conta, só no papel, como cada estratégia pontuaria: `fav` (o favorito da
Pinnacle em todos os jogos, a padrão), `fav40`/`fav50`/`fav60` (só com o favorito acima disso), `empate` (o empate
quando mandante e visitante estão a menos de 10 pontos), `casa`, `theo` e `theoFav` (os palpites 1X2 do Theo; só ao
vivo) e as réguas `sorteio` e `azarao`. A conta de fundo: um palpite com chance p vale em média 3p − 1, então o favorito
(p ≥ 1/3) nunca perde em média e o volume ganha.

- Passado (aproximado): o banco da Evolução das Apostas (`apostas_evolucao.Dados`), mês a mês (só meses com 20+ jogos).
- Ao vivo: `Vivo.concurso_anotar` guarda cada jogo que o ao vivo processa com a chance justa da Pinnacle 65 min antes
  (ou 6 h antes) e o lado do Theo (`theo_1x2`); `concurso_liquidar` põe o resultado pelo placar da ESPN (sem placar em
  10 dias: anulado). Estado em `vivo.concurso.jogos` (120 dias).
- Saída `concurso` no `apostas.json`: `regra`, `conta`, `padrao`, `passado` {jogos, de, ate}, `aoVivo` {jogos,
  esperando}, `ligas` {chave: nome} e `estrategias[]` {id, nome, frase, grupo, soAoVivo, aoVivo, passado}, cada conta
  com `total`, `meses` e `ligas` ({palpites, acertos, pontos, esperado, aproveitamento, porPalpite}) e, no passado,
  `porMes` {meses, media, pior, melhor, palpitesPorMes}.

## Looping (`looping.json`)

Aave v3 na Base (`looping.md`): juros diários do GraphQL do Aave (`supplyAPYHistory`/`borrowAPYHistory`, 365 dias), o
staking do Lido pela DefiLlama, limites de liquidação pelo `getReserveData` (RPC) e o e-mode pelo GraphQL; o ether pelas
velas da HL (1 h ao vivo, 1 dia no teste no passado, que é `aproximado: true`). 
- **Versões** (`grupo` "wstETH × ETH", "ETH × USDC" ou "Referência"; `alav` até 6): `wst3` (padrão), `wst6`, `eth15`, `eth2`,
  `eth2def` (desalavanca quando o fator de saúde cai a 1,3), e as réguas (desde 09/11/2026, `grupo` "Referência"):
  `wst1` (só wstETH, sem empréstimo: o staking sozinho, medido em ether), `eth1` (só ether, sem empréstimo: o preço
  sozinho) e `usdc` (só depositar). Cada laço se compara com a régua do mesmo tipo.
- **As versões wstETH são medidas em ether**: a conta é convertida em dólar pelo preço do ether no dia em que começou
  (`extra.precoRef`), para mostrar só o laço (staking contra juro); o valor em dólar de verdade vai em `extra.emDolar`.
- **extra**: `hf` (fator de saúde; null sem dívida), `alavAgora`, `rendeAno` (o que a conta rende agora ao ano, fração),
  `ganhoJuros`/`custoJuros` (US$ acumulados), `defesas`, `garantia`/`divida` (símbolos), `precoLiquidacao` (ETH × USDC),
  `emDolar`/`precoRef` (wstETH).
- **itens**: uma linha por moeda: `{ "ativo", "deposito", "emprestimo", "staking", "lt", "bonus", "nota" }` (taxas ao ano).
- **config**: `rede`, `protocolo`, `pool`, `alavMax`, `emode` { `lt`, `bonus`, `ltv`, `nome` }, `fontesParametros`,
  `custos` { `troca`, `deslize`, `relampago`, `gas` }, `stakingFonte`.

**Revisão de 09/11/2026** (detalhes no começo de `looping.md`):

- **Por que wst1/wst3/wst6 davam o mesmo no teste no passado** (+2,35/+2,36/+2,36% em ether): não era defeito. As
  taxas já eram as de cada dia (staking do Lido pela DefiLlama, juros do Aave pelo GraphQL, uma por dia). No ano, o
  staking pagou em média só ~0,14 ponto a mais que o juro do ether (em 36% dos dias, menos), e montar custa ~0,13% do
  dinheiro por × a mais: o ganho extra de cada × pagou o próprio custo e nada mais. A rodada que refaz o passado
  escreve no log a diferença média do período.
- **Versões novas**: `wstAuto3`/`wstAuto6` (`grupo` "Laço quando compensa": começa no 1× e monta quando staking +
  depósito do wstETH − juro do ether, na média de `config.auto.diasEntra` (14) dias, passa de `entra` (0,5 ponto ao
  ano), com o juro do dia abaixo do staking e o ganho do laço pagando montar e desmontar em `pagaDias` (60); desmonta
  para 1× quando a diferença, na média de `diasSai` (7) dias, cai abaixo de `sai` (0), depois de `ficaDias` (30) dias
  montado, ou já quando o juro do dia passa o staking por `dispara` (2 pontos); uma decisão por dia UTC, só com as taxas
  até o dia que acabou, pagando troca + deslize sobre o
  que muda, relâmpago sobre a dívida que muda e o gás), `eth2tend` (`grupo` "ETH × USDC": 2× só com o fechamento do dia
  anterior acima da média de `config.tendencia.dias` (50) fechamentos, ou dos que houver a partir de `minimo` (20);
  abaixo, vende tudo, paga a dívida e deixa o dólar no depósito de USDC do Aave) e as réguas `morpho` e `moonwell`
  (`grupo` "Referência": o "Só USDC" num cofre grande de USDC da Morpho na Base, pela API dela, com a DefiLlama de
  reserva, e no depósito de USDC da Moonwell, pela DefiLlama; sem as recompensas em moedas dos protocolos). Sem a
  taxa da fonte: `semDados` (o motivo), `aoVivo` e `historico` null. Os eventos de montar e desmontar (`reequilibrou`)
  levam `motivo`: "compensa", "diferenca", "juro", "alta", "queda" (e "defesa" na defesa do `eth2def`).
- **Toda versão** traz `medida` ("ether" nas wstETH, "dolar" nas outras) e `contra` (a referência certa: "wst1" para
  os laços de wstETH, "ether" para o `wst1`, "cdi" para as de dólar). Nas de ether o CDI não serve de régua.
  As de dólar (`usdc`, `morpho`, `moonwell`) trazem `onde` ("Aave", "Morpho", "Moonwell").
- **extra.porDentro** (US$, em toda conta, ao vivo e no passado): `staking` (o ganho do wstETH em ether), `juroRecebido`
  (depósito; no `eth2tend`, também o do USDC quando fora), `juroPago`, `troca`, `deslize`, `relampago`, `gas`, `custos`
  (a soma dos quatro), `liquidacoes` (a multa), `preco` (o que sobra: o ether nas de ETH × USDC; ~0 nas wstETH, medidas
  em ether), `resultado` (patrimônio − 1.000) = staking + juroRecebido − juroPago − custos − liquidações + preço,
  `montagens`, `desmontagens`; `estimado: true` nas contas ao vivo de antes de 09/11/2026 (staking dentro de
  `juroRecebido` e todos os custos em `troca`).
- **extra.empate** (só nas versões de laço, `alav` > 1): `{ "custo" (US$ que o laço pagou a mais que a régua, que também
  compra a moeda uma vez), "custoTotal", "ganhoAno" (US$ ao ano que o laço rende a mais que a régua pelas taxas de
  agora; 0 quando a versão está no 1× ou fora), "meses" (custo ÷ ganho por mês; null se não paga pelo juro), "sobra"
  (o que o laço já ganhou além da régua, pagos os custos e as liquidações; null nas de ETH × USDC), "jaPagou",
  "pelo": "juro" | "preco" }` (nas de ETH × USDC o laço só paga pelo preço: o juro do dólar passa o do ether).
- **extra** novos: `dolar` (wstETH: `{ "retorno" (em dólar de verdade), "piorQueda" (em dólar), "ether" (o quanto o ether
  andou no período) }`), `laco` ("montado" | "1×" nas `wstAuto*`; "alta" | "fora" no `eth2tend`), `montadaEm` (a
  alavancagem montada agora: 1 ou a da versão; 0 = fora), `emUsdc` (US$ parados no `eth2tend`) e `onde` (réguas de dólar).
- **estresse** (na versão, só nas de laço; pelas taxas de agora e pela conta de agora quando montada, senão pela conta
  teórica da versão montada, `base` "agora" | "teorica"):
  - wstETH: `{ "tipo": "wst", "alav", "base", "juroAgora", "stakingAgora", "rendeAno", "juroPerde" (o juro do ether em
    que o laço passa a render menos que zero), "juroRegua" (acima dele o laço rende menos que o 1×), "juroAlto": [{
    "vezes": 2 | 5, "juro", "rendeAno", "diasApagam" (quantos dias desse juro apagam um ano de ganho; null se não
    apaga) }], "desvio": [{ "desvio": 0,02 | 0,05 | 0,06, "hfAave" (o fator de saúde não muda: o oráculo do Aave usa o
    câmbio do staking), "hfSeMercado" (o fator se o oráculo usasse o mercado), "liquidariaSeMercado", "perdaSaindo"
    (fração do patrimônio perdida vendendo com esse desconto: alavancagem × desvio) }], "desvioLiquida" (o desvio de
    mercado que liquidaria se o oráculo fosse o mercado), "oraculo" }`;
  - ETH × USDC: `{ "tipo": "eth", …, "depositoAgora", "juroPerde", "juroAlto", "quedas": [{ "queda": 0,2 | 0,4, "hf",
    "liquida", "perda" }], "quedaLiquida" (a queda do ether até a liquidação), "hfAgora", "oraculo" }`.
- **historico.janelas**: como nos robôs (30 dias, uma a cada 7), contra a referência da versão: `{ "dias", "passo", "n",
  "contra": { "id", "nome" }, "vence", "mediana", "pior": { "de", "retorno", "ref" }, "melhor": {…}, "lista": [[de,
  retorno, ref]] }`; contra o CDI também `venceCdi` e `pior.cdi`/`melhor.cdi`.
- **dolar** (no topo, "Onde o dólar rende mais"): `[{ "id": "usdc" | "morpho" | "moonwell", "nome", "agora", "media30",
  "media365" (frações ao ano), "fonte", "cofre" (o nome do cofre da Morpho), "tvl", "recompensa" (a parte em moeda do
  protocolo, fora da conta), "semDados" }]`.
- **config** novos: `auto` { `entra`, `sai`, `dispara`, `diasEntra`, `diasSai`, `pagaDias`, `ficaDias` }, `tendencia` { `dias`, `minimo` },
  `estresse` { `juro`, `desvio`, `queda` }, `janelas` { `dias`, `passo` }.
- Não conferidos daqui (a 1ª rodada registra a estrutura no log): a API da Morpho (`api.morpho.org`, desde 22/12/2026, porque a
  GraphQL de antes recusava o pedido: `/v0/vaults-v1/8453:<cofre>/state` com `data.total_assets` e
  `…/apy/history?lookback=one_year` com `data[]` de `timestamp` e `apy`, para os 4 cofres de `MORPHO_COFRES`) e o `/pools` da DefiLlama (`chain`, `project`, `symbol`, `tvlUsd`, `apyBase`, `apyReward`, `pool`).

## Opções (`opcoes.json`)

Venda de opções de BTC e ETH na Deribit pública (`opcoes.md`): ao vivo, toda sexta depois do vencimento das 08h UTC,
vende pela melhor oferta de compra da cadeia; marca pela `mark_price`; no vencimento paga pelo preço de entrega. **O ao
vivo de cada versão só começa na 1ª sexta depois de ela nascer** (antes, `aoVivo: null` e `config.aoVivoComeca` = ms da
sexta). Teste no passado (180 dias, `aproximado: true`): Black-Scholes com o DVOL (ou a volatilidade realizada,
`config.ivHistorico` "dvol" | "realizada").

- **Versões** (`grupo` "BTC" ou "ETH"; `alav` 1): `put15` (padrão), `put30`, `call15`, `strangle`, `putmes`, `putstop`
  (recompra se a put passar de 3 vezes o prêmio), `eth_put15`, `eth_call15`.
- **extra**: `premios`, `pagos` (US$), `vendas`, `dentro` (venceram com prejuízo), `semValor`, `recompras`, `emAberto`
  (texto curto: "Put 70.000 · vence 13/11"), `naMoeda` (US$ na moeda, nas cobertas), `moeda`.
- **itens**: as opções vendidas em aberto: `{ "versao", "instrumento", "moeda", "tipo", "strike", "vence" (ms), "delta",
  "premio" (US$ recebidos), "marca" (US$ que custaria recomprar), "vendidaEm" }`.
- **config**: `moedas`, `fonte`, `precos` (índice de agora), `taxas`, `ivHistorico`, `deltaAlvo`, `aoVivoComeca`.

**Revisão de 09/11/2026** (detalhes no começo de `opcoes.md`; o opcoes.json antigo continua valendo: as chaves novas
são opcionais):

- **Versões novas** (todas com `moeda` e `contra`): `put30C`, `putstopC`, `eth_put15C` (`grupo` "Garantia rendendo": a
  garantia em dólar no empréstimo de USDC da Aave v3 na Base, com o juro de cada dia; pôr lá custa `config.caixa.ida`
  US$ uma vez e cada pagamento tira o valor de lá por `volta` US$; `ponte` 0, supondo que a Deribit manda e recebe USDC
  na própria Base), `put30vrp`, `eth_put15vrp` (`grupo` "Prêmio caro": só vende na sexta em que a volatilidade implícita
  ÷ a realizada de `config.vrp.dias` dias ≥ `config.vrp.minimo` (1,2); nas outras, o dólar fica na Aave), `roda`,
  `eth_roda` (`grupo` "A roda": put de delta 0,30 até ser exercida, depois call de delta 0,30 sobre a moeda até ser
  chamada) e as réguas `segbtc`, `segeth` e `usdc` (`grupo` "Referência", por último; começam na mesma 1ª sexta; o
  `usdc` sem o juro da Aave: `semDados`, `aoVivo` e `historico` null). `contra` = a régua certa: "usdc" (puts),
  "segbtc"/"segeth" (calls cobertas), "cdi" (strangle, roda e as réguas).
- **eventos** novos: `trocou` com `motivo` "exercida" (a put da roda virou moeda) ou "chamada" (a moeda saiu pela call);
  `vendeu` com `motivo` "caro" (ou "semDados", sem a realizada) e `aviso` com `motivo` "barato" ("Ficou de fora esta
  semana: implícita X × realizada Y…") no prêmio caro; `caixa` (pôs o dólar na Aave).
- **extra** novos (em toda conta com opções, ao vivo e no passado):
  - `porDentro` (US$; também nas réguas): `premios`, `pagos` (no vencimento), `recompras`, `taxas` (opção + à vista),
    `entrega`, `aave` (os custos de ir e tirar), `juros` (da Aave), `custos` (taxas + entrega + aave), `emAberto` (o que
    custaria recomprar as opções abertas, ≤ 0), `preco` (o que sobra: a moeda que a conta segura) e `resultado`
    (patrimônio − 1.000) = prêmios − pagos − recompras − custos + juros + emAberto + preço;
  - `empate`: `{ "custos", "premioSemana" (o prêmio líquido médio por vencimento), "semanas" (custos ÷ prêmio da
    semana), "sobra" (prêmios + juros − pagos − recompras − custos, sem o preço da moeda), "jaPagou",
    "semanasParaRecuperar" (−sobra ÷ prêmio da semana; 0 se já pagou) }`;
  - `piorSemana`: `{ "de", "vence" (dias), "perda" (US$ ≥ 0), "resultado", "semanasDePremio" (perda ÷ prêmio médio),
    "premioMedio", "semanas" (vencimentos fechados) }` (o vencimento de pior resultado das opções; o strangle soma as
    duas pernas);
  - Garantia rendendo e réguas de dólar: `naAave` (US$ lá agora), `juros`, `juroAgora`;
  - roda: `fase` ("put" | "call"), `exercidas`, `chamadas`;
  - prêmio caro: `filtro`: `{ "vendeu", "fora" (semanas), "minimo", "dias", "ultima": { "em", "iv", "rv", "rv7",
    "razao", "vendeu" } }`.
- **estresse** (na versão, menos nas réguas): `{ "base": "agora" | "teorica" (sem posição aberta: o que a versão
  venderia agora pela cadeia, com US$ 1.000), "preco", "valor" (a conta agora), "dias" (2: um fim de semana), "vol"
  {"queda": 1,3, "alta": 1,1} (multiplica a volatilidade), "posicoes": [{ "tipo", "strike", "vence", "q" }], "naMoeda",
  "premioSemana" (o prêmio médio do teste no passado; sem ele, o do ao vivo), "premioFonte" ("passado" | "aoVivo"),
  "choques": [{ "variacao" (−0,15, −0,30 e, nas que seguram a moeda ou vendem call, +0,15, +0,30), "perda" (US$;
  negativo = ganho), "perdaPct" (÷ valor), "semanasDePremio" }] }`.
- **historico.janelas** (como no looping): 30 dias, uma a cada 7, contra a régua de `contra` (sem a série dela, o CDI):
  `{ "dias", "passo", "n", "contra": { "id", "nome" }, "vence", "mediana", "pior", "melhor", "lista" }`.
- **Teste no passado mais realista** (`HIST_V` 3 no estado: refeito na 1ª rodada; o DVOL de cada hora só vale depois que ela acaba, e uma falha de rede deixa o teste de antes): a volatilidade de cada strike = DVOL
  × a razão do **sorriso** pelo |delta| (`config.sorriso[moeda]`: `{ "fonte": "cadeia" | "padrao", "n" (medidas), "put":
  { "0.05": 1,18, …, "0.50": 1,0 }, "call": {…}, "spread": { "put": {delta: meio spread relativo}, "call": {…} } }`,
  medido a cada rodada no vencimento da semana da cadeia contra o DVOL de agora (as últimas 40 medidas); sem medida, a
  curva padrão 1 + 0,40 × (0,5 − |delta|) nas puts e 1 + 0,10 × (0,5 − |delta|) nas calls, com 3% de meio spread); a
  venda pela oferta de compra estimada (marca − meio spread), arredondada para baixo no tique de 0,0001 da moeda.
  `config.sorrisoHistorico` diz qual valeu no passado.
- **config** novos: `sorriso`, `sorrisoHistorico`, `vrp` { `minimo`, `dias`, `diasCurto`, `agora`: { moeda: { "iv",
  "rv", "rv7", "razao", "caro", "fonteIv": "dvol" | "atm" } } }, `caixa` { `ida`, `volta`, `ponte`, `juroAgora` },
  `estresse` { `choques`, `vol`, `dias` }, `janelas` { `dias`, `passo` }; `taxas` ganhou `spot` e `deslizeSpot`.

### BTC de garantia + pool (08/12/2026, `garantia.md`)

Ideia do Órbita 1.0 (Canal do Marinho, ava0lOIC8qY), montada a pedido do Alediov. Versões no mesmo `looping.json`,
`grupo` "BTC de garantia + pool": `btcPool` (cbBTC de garantia no Aave da Base, 30% do valor em USDC emprestado e posto
na pool de WETH/USDC da Base com mais dinheiro na DefiLlama, como faixa cheia, com a taxa `apyBase` de cada dia),
`btcPoolDef` (a mesma, tirando da pool e pagando a dívida quando ela passa de 45% da garantia) e a régua `btc1` (só o
bitcoin no Aave; `contra` das outras duas). `medida` "dolar"; `extra`: `hf`, `precoLiquidacao` (do bitcoin),
`emprestado`, `naPool`, `taxaPool`, `taxaPoolFonte` ("DefiLlama" | "padrão"), `precoBtc`, `precoEth` e `porDentro`
(dep, juro, pool, troca, desl, gas, liq, defesas). Cada versão com pool leva `pool` (projeto, tvl, taxa, fonte, motivo).
A pool do vídeo (Robinhood, Crystal Finance) não tem dados públicos: a Base fica no lugar (aviso). O estado da pool lida
fica em `looping.poolEth`; o teste no passado é refeito pelo `HIST_V` 4.

## Pools (`pools.json`)

Versão `taxas` (08/12/2026, ideia do Órbita 1.0, Canal do Marinho LxHQ2G-3X_Y) no WETH/USDC (±5%) e nos pools novos (faixa média): olha 1×/dia; fora há 3 dias e longe, as taxas ganhas desde a última remontagem são o orçamento da perda (`orc` no estado). Se a perda impermanente de remontar no centro cabe nele, remonta no centro; senão vende no máximo 3% da moeda que sobrou e monta a faixa do mesmo tamanho com o preço logo dentro. Reinveste a cada 15 dias. Grupo "Espera fora (Marinho)".

Pools de liquidez concentrada na Base (`pools.md`): cada troca do pool pelo RPC público (eventos `Swap`, o mesmo tópico no
Uniswap v3 e no Aerodrome Slipstream); a taxa e o valor da posição saem exatos pela matemática do v3. O "teste no
passado" (`aproximado: false`, menos nas versões "no gauge") começa 28 dias antes do ao vivo (o RPC gratuito não guarda
mais) e depois anda junto com ele; na 1ª vez pode levar algumas rodadas para alcançar (`pools[].passado`). Desde
09/11/2026 são vários pools (ver **pools**); cada versão diz de qual (`pool`). O WETH/USDC do Uniswap continua com as
mesmas versões, ids e histórico de antes (o estado antigo é levado para `pools.weth_usdc` sem recomeçar).

- **pools** (lista, desde 09/11/2026): um item por pool, na ordem `weth_usdc`, `cbbtc_usdc`, `weth_cbbtc`,
  `aero_weth_usdc`, `estavel`, `brz`:

  ```json
  { "id": "aero_weth_usdc", "nome": "WETH/USDC", "par": "WETH/USDC", "dex": "Aerodrome", "protocolo": "Aerodrome Slipstream",
    "endereco": "0xb2cc…", "taxa": 0.0005, "espacoTick": 100, "medida": "usd", "padrao": "aer-med",
    "versoes": ["aer-est", "aer-estg", …], "observador": false, "preco": 3120.5, "volume24h": 8690000, "trocas24h": 1900,
    "tvl": 3020000, "giro": 2.88, "rendTaxaDia": 0.0013, "aprTaxas": 0.47, "volDia": 0.031,
    "larguras": { "est": 0.031, "med": 0.093, … }, "passado": { "alcancou": true, "faltamDias": 0 },
    "trocasLidas": { "vivo": 4711, "hist": 88287 }, "parteGauge": 0.1,
    "gauge": { "endereco": "0x…", "aeroDia": 5184, "precoAero": 0.95, "fracStake": 0.6, "amostras": 12, "aproximado": true,
               "aprEmissoes": 0.61 },
    "escolha": { "em": 1762…, "origem": "fábrica do Slipstream, espaço 100", "candidatos": [{ "endereco", "dex", "fee",
                 "espaco", "par", "trocasHora", "volumeHora", "gauge" }] }, "nota": null }
  ```

  `par` = base/cotação (o preço é o da base na cotação: US$ por ether, US$ por bitcoin, bitcoin por ether, US$ por
  tether); `taxa` = a taxa da troca (fração); `medida` "usd" ou "btc" (o `weth_cbbtc`: a conta é medida em bitcoin,
  convertida pelo preço do bitcoin do dia em que começou, `extra.precoRef`, e o dólar de verdade em `extra.emDolar`);
  `volume24h` e `tvl` em US$ (o nosso volume, pelas trocas lidas; a liquidez pelo `balanceOf` dos dois tokens no pool);
  `giro` = volume ÷ liquidez; `rendTaxaDia`/`aprTaxas` = giro × taxa (× (1 − `parteGauge`) no Aerodrome), por dia e
  ×365: quanto o pool inteiro rende só de taxas; `volDia` = a oscilação diária medida no pool; `larguras` = a largura
  (fração para cada lado) que cada versão teria se pusesse agora. `observador: true` (o `brz`): sem versões, só volume,
  liquidez e a `nota`. A `nota` também avisa quando o gauge não responde ou não paga AERO (e desde quando). `gauge` só no Aerodrome com gauge: `aeroDia` = AERO pago por dia ao pool inteiro, `fracStake` = a
  parte da liquidez ativa em stake, `aprEmissoes` ≈ aeroDia × preço × 365 ÷ (liquidez × fracStake). A escolha (a 1ª
  rodada de cada pool) é o candidato de maior volume na última hora entre os que são o par certo (`escolha.candidatos`);
  fica para sempre.
- **Versões do WETH/USDC** (`pool` "weth_usdc"; `grupo` "Reposiciona", "À mão", "Parada" ou "Referência"; `alav` 1): `r1`, `r1h`, `r3`, `r3h` (padrão),
  `r10h`, `dia10`, `dia5`, `cheia`, `r3fixa`, `segurar` (50/50 parado, sem pool). "ao sair" reposiciona na troca em que
  o preço sai da faixa; "1 h fora" depois de 1 h fora. **"À mão"** (desde 09/11/2026: o jeito de quem cuida da pool
  pelo celular, como ensinam os canais brasileiros de pools): olha uma vez por dia ao meio-dia (Brasília), só
  reposiciona se estiver fora nessa hora e a cada 7 dias põe as taxas ganhas de volta na posição, na mesma faixa
  (`extra.reinvestimentos`). Uma versão nova faz o teste no passado recomeçar para todas do mesmo pool (28 dias antes
  da rodada em que ela nasceu).
- **"Espera fora (Marinho)"** (`grupo`, desde 10/11/2026, pedido do Alediov pelo vídeo #26 do Canal do Marinho; em
  TODOS os pools, ids `esp3`, `esp7`, `sobra`, com o prefixo nos novos; ±5% no WETH/USDC e a faixa média nos novos):
  olham 1×/dia e reinvestem como as "À mão", mas com o preço fora `esp3`/`esp7` só reposicionam depois de 3/7 dias e
  longe da faixa (a menos de meia largura da borda, não mexem); `sobra`, fora há 3 dias, remonta a faixa do mesmo
  tamanho logo do outro lado do preço (0,2% dele) só com a moeda que sobrou, sem troca (só o gás): fica de propósito
  fora da faixa e só volta a ganhar se o preço voltar; o evento é um `reequilibrou`.
- **"Automático (Krystal)"** (`grupo`, desde 25/11/2026, a proposta da Antena pelo vídeo do Canal do Marinho sobre o
  auto rebalance da Krystal, aprovada pelo Alediov; só no WETH/USDC: `krystal10` ±10% e `krystal5` ±5%, regra
  `krystal`): com o preço fora da faixa há 1 h (`KRYSTAL_ESPERA`, o "time buffer"), remonta a faixa do mesmo tamanho em
  volta do preço, pagando à Krystal 0,01% da posição (`KRYSTAL_REBAL`, a taxa dela nos pools de 0,05%); e a cada 24 h
  (`KRYSTAL_COMPOUND`, o gatilho por tempo) reinveste as taxas na mesma faixa, pague o gás ou não, com 2% delas para a
  Krystal (`KRYSTAL_COMP`). Taxas da página docs.krystal.app/ecosystem/fees (25/11/2026); o gás é nosso (suposição
  conservadora). `extra.taxaKrystal` = o pago à Krystal (US$). Compare com `r10h` (a mesma remontagem sem reinvestir),
  `dia10`, `esp3` e `segurar`.
- **Versões dos pools novos** (ids com o prefixo do pool: `cbu-`, `ecb-`, `aer-`, `stb-`): a faixa segue a oscilação
  diária medida no próprio pool (`volDia`): `est` (estreita, 1×), `med` (média, 3×; o padrão), `larga` (8×), as três
  reposicionando depois de 1 h fora; `maoM` e `maoL` (média e larga "à mão": 1×/dia + reinveste); `cheia`; `segurar`.
  No Aerodrome com gauge, `est`, `med`, `larga`, `maoM` e `cheia` ganham também a versão "no gauge" (id + `g`, `grupo`
  "No gauge (AERO)", `aproximado: true` no `aoVivo` e no `historico`): não ganha taxa e sim AERO (rewardRate × tempo
  dentro da faixa × L ÷ (liquidez em stake ativa + L)), vendido uma vez por dia; as outras ganham as taxas menos a parte
  que vai ao gauge (`parteGauge`). A largura é calculada na hora de pôr e de reposicionar (limitada a 50% e a um espaço
  de tick).
- **extra**: `taxasGanhas` (US$ de taxa do pool ganhos), `gasPago`, `reposicoes`, `reinvestimentos`, `preco` (a base
  na cotação), `naBase`/`naCotacao` (US$ em cada moeda agora, com as taxas não coletadas; no WETH/USDC também os antigos
  `precoEth`, `noEther`/`noDolar`), `perdaImp` (US$, ≤ 0: a realizada nos reposicionamentos + a de agora, contra segurar
  o que foi posto), `dentro`, `dentroFrac` (fração do tempo dentro da faixa), `faixa` [mín., máx.] (o preço da base na
  cotação), `largura` (nos pools novos), `aeroGanho` (AERO), `aeroVendido` (US$ líquidos da venda) e `aeroParado` (US$
  ainda por vender) no gauge, `precoRef`/`emDolar` no `weth_cbbtc`.
- **config**: `rede`, `protocolo`, `pool`, `par`, `taxaPool`, `precoEth`, `gasWei` (mediana medida), `custoReposicionar`
  (US$ de gás de um reposicionamento), `trocasLidas` { `vivo`, `hist` }, `passado` { `alcancou`, `faltamDias` },
  `volume24h` (o nosso) e `conferencia` { `fonte`: "GeckoTerminal", `volume24h`, `tvl` } (ou null): todos do WETH/USDC,
  como antes; e `pools` (quantos pools com contas).
- **eventos**: `abriu`; um `reequilibrou` por dia com reposicionamentos (o resumo do dia); na `r3fixa`, `saiu` depois de
  1 h fora da faixa e `entrou` quando volta.

### Arrojadas pelo filtro do Marinho (11/11/2026, `arrojadas.md`)

Um item a mais em `pools[]` com `id: "arrojada"`, `variavel: true` (o pool muda todo dia; sem preço, faixa nem
volume próprios), `aproximado: true`, `padrao: "arrEscada"`, `regras` {`volumeMin`, `volumeDiaMin`, `diasConstante`,
`liquidezMin`, `idadeDias`, `aprMin`, `top10Max`, `partes`, `seguraDias`}, `escolhaDoDia` {`dia`, `vistos`,
`preFiltro`, `filtro`, `motivos` {motivo: quantos}, `escolhido` e `controle` ({`pool`, `nome`, `dex`, `taxa`, `apr`,
`volume24h`, `liquidez`, `idadeDias`, `top10`} ou null), `passaram` [os mesmos campos]}, `escolhas` (os últimos 30
dias, o mais novo primeiro: {`dia`, `nome`, `pool`, `apr`, `preFiltro`, `filtro`}), `comoFunciona` e `nota`. Versões
`arrEscada`, `arrSemana`, `arrControle` com `pool: "arrojada"`, `grupo: "Arrojada (Marinho)"`, `aproximado: true`,
`historico: null` e `semHistorico` (por que não há passado). extra: `emPools` (posições abertas), `caixa`,
`taxasGanhas`, `perdaImp` e `arrPosicoes` [{`pool`, `nome`, `desde`, `dias`, `v0`, `valor`, `taxas`}]. eventos:
`entrou` e `saiu` (com `motivo`: "7 dias", "sumiu"). As contas vivem em `estado.json` → `arrojadas`.

## Memecoins (`memes.json`)

O observatório do pump.fun (`memes.md`, job `memes.yml`, 3 vezes por dia desde 09/11/2026: 03h41, 11h41 e 19h41 UTC):
todos os lançamentos do pump.fun ouvidos numa janela de 6 min (~40; acima de `AMOSTRA` = 40, sorteio simples sem
reposição; eram 10 min e 80 até 22/12/2026), analisados 24 h depois e os vivos de novo 7 dias depois. **Os nomes, símbolos e links dos tokens não
aparecem** (só o endereço encurtado). `historico` é sempre null. **Recomeçou do zero em 09/11/2026** (`VERSAO` 2): a 1ª
rodada real mostrou lançamentos de outras plataformas no PumpPortal (curva diferente; um deles saiu "28.904×" por erro de
unidade) e que a DexScreener não lista a maioria dos tokens pequenos (viravam "sem negócios"). Agora a amostra é só do
pump.fun (`pool` "pump"), quem falta na DexScreener é procurado no GeckoTerminal, e o que nenhum dos dois responde fica
"sem dados" (fora das apostas e das contagens de morto e vivo).

**Revisão de 09/11/2026** (pedido do Alediov, as 7 melhorias; NÃO recomeça: os campos novos só existem nas amostras
ouvidas depois dela, e o app esconde as seções sem eles):

1. **A curva de cada token**: o preço ÷ o do lançamento com 5 min, 1 h e 6 h (velas de minuto do GeckoTerminal), 24 h
   (o preço da DexScreener/GeckoTerminal na análise) e 7 dias (velas de 1 h na 2ª olhada; mortos em 24 h ficam mortos).
   Sem negócios = 0.
2. **Sinais na hora do lançamento** (logo depois de ouvir; tokens com 0 a ~12 min): criador comprou ≥ 10%; os 10 maiores
   donos fora a curva com ≥ 25% (`getTokenLargestAccounts`); ≥ 2 compras no MESMO slot da criação (bundle, pelas
   assinaturas da curva); site ou redes nos metadados (SIM/NÃO, só pelo IPFS/arweave; o link nunca é guardado); o
   criador já lançou outro que o observatório ouviu (contagens por endereço, até 4.000 criadores); a carteira do criador
   com menos de 10 transações; RugCheck alto. A comparação com/sem só vale (`ok`) com **20 tokens de cada lado**
   (`MIN_SINAL`), com o intervalo de Wilson.
3. **Amostra**: até ~120 por dia (3 rodadas × 40; de 09/11 a 22/12/2026, ~200). Pedidos por rodada com 40 tokens (o
   freio de `rede.md` entre parênteses): PumpPortal 1 conexão de 6 min; RugCheck ~40 (1,1 s); IPFS ~40 (0,5 s); RPC da
   Solana ~300 (0,3 s; `getSignaturesForAddress` 1 a 3 + `getTransaction` até 4 + 1 + 1 + 1 por token, e 1 por token na
   análise; depois de 8 falhas seguidas o nó sai da rodada e os sinais dele ficam sem dados); Jito 1; DexScreener ~2
   (até 30 tokens por pedido; limite de 300/min); GeckoTerminal ~40 (2,5 s, mas sem chave ele só deixa passar ~5 por
   minuto: é ele que limita a amostra); Hyperliquid 2. O viés que sobra é o do horário (3 janelas fixas).
4. **Custos de verdade**: taxa do pump.fun 1% por lado na curva e 0,30% no pool (0,25% + 0,05% do criador); rede = taxa
   base (5.000 lamports) + a prioridade (mediana de `getRecentPrioritizationFees` × 100 mil unidades) + a gorjeta da
   Jito (mediana do `tip_floor`; sem ela, 0,001 SOL); deslize pela própria curva (x·y = k) com a aposta de US$ 10, e no
   pool pela conta x·y = k com o pool da graduação (79 SOL × 206,9 mi de tokens: conferir). O "1º minuto" compra pelo
   fechamento do 1º minuto (depois dos robôs do bloco do lançamento; sem vela, pelo preço depois do bundle).
5. **Depois da graduação**: a curva típica a partir do preço da graduação (5 min, 1 h, 6 h; 24 h na olhada de 7 dias), a
   taxa de graduação com o intervalo, o tempo até se formar e as regras `graduacao` × `grad1h`.
6. **Carteiras que chegam cedo**: quem comprou no 1º minuto (até 4 compras abertas por token); por carteira, compras cedo
   e acertos (o token dobrou) por semana, até 3.000 carteiras; marcas de "já criou um token visto aqui" e "comprou no
   bundle". A regra `copia` escolhe as 10 mais certeiras da semana ANTERIOR (≥ 3 compras e ≥ 1 acerto) e a escolha fica
   guardada (`copiaSel`): fora da amostra.
7. **Medidor de golpe**: o criador vendeu tudo até a checagem logo depois de ouvir (com os minutos de vida na hora) e em
   24 h; queda de mais de 90% em minutos (com o minuto da queda); RugCheck alto; liquidez do pool abaixo de 5% da da
   graduação; e a fração das apostas de cada regra que caiu num destes.

- **Versões** (`grupo` "Regras" ou "Referência"; `alav` 1; US$ 10 por token): `min1` (padrão), `min5`, `momento`,
  `graduacao`, `grad1h` (1 h depois da graduação, desde 09/11/2026), `min1rc` (só tokens sem risco alto no RugCheck),
  `copia` (as carteiras da semana anterior, desde 09/11/2026), `segura` (segura ~24 h). A conta é marcada uma vez por
  amostra analisada (no fim das 24 h dela); só aposta o que a conta tem (`extra.semDinheiro` = apostas que não couberam).
  Versão nova numa conta que já existia começa no dia em que apareceu.
- **extra**: `apostas`, `ganhas`, `acerto`, `roi` (resultado ÷ apostado), `resultado` (US$), `apostado`, `dobrou` e `stop`
  (saídas pelo dobro e pelo −50%), `melhor`/`pior` (US$ de uma aposta); desde 09/11/2026 `emGolpe` (apostas em tokens com
  algum sinal de golpe), `resultadoGolpe`, `custos` { `taxa`, `rede`, `deslize` } (US$ somados) e `custoPct` (custos ÷
  apostado).
- **observatorio**: `{ "tudo": {contagens}, "semana": {contagens dos últimos 8 dias}, "desde" (ms), "amostras",
  "esperando" (tokens aguardando as 24 h), "proxima" (ms da próxima análise), "regras": [{ "id", "nome", "apostas",
  "acerto", "roi", "resultado", "melhor", "pior", "dobrou", "stop", "emGolpe", "resultadoGolpe", "custoPct", "custos" }],
  "lancamentosPorMin", "lancamentosPorDia" }`.
  Contagens: `tokens`, `dobraram` (máxima ≥ 2× o lançamento), `dezVezes`, `graduaram`, `golpes` (queda > 90% em até 5 min
  na 1ª hora), `morreram` (sem negociação depois do 1º minuto ou < 10% do lançamento em ~24 h, sem ter graduado),
  `semNegocios`, `semVelas` (tinham par, mas as velas não vieram), `rugcheckAlto`, `rugcheckSem`, `criadorGrande`
  (criador comprou ≥ 10% na criação), `medianaX24` (preço de ~24 h ÷ o do lançamento, dos que negociaram; pode ser null),
  `vivos24h`, `semDados` (nem a DexScreener nem o GeckoTerminal responderam: não se sabe; desde 09/11/2026). No
  `observatorio`, também `outrasPlataformas` (lançamentos de outras plataformas que o PumpPortal mandou e ficaram fora).
  **Desde 09/11/2026** (sempre de "tudo"):
  - `taxas`: [{ `id` (somem1h, dobram, vale24, vale7d, dez, graduam), `nome`, `k`, `n`, `p`, `ic` [baixo, alto] (Wilson
    95%), `dica` }];
  - `curva`: [{ `id` (5m, 1h, 6h, 24h, 7d), `nome`, `n`, `q1`, `mediana`, `q3`, `acima` (fração ≥ 1×) }];
  - `sinais`: { `minimo`, `tokens`, `linhas`: [{ `id` (criadorGrande, concentrado, bundle, redes, criadorRepetido,
    carteiraNova, rugcheck), `nome`, `com` e `sem` { `n`, `sobreviveram` (≥ 50% em 24 h), `icSobreviveram`, `dobraram`,
    `icDobraram` }, `semDados`, `ok` }] };
  - `graduacao`: { `n`, `graduaram`, `taxa`, `ic`, `minutosMediana`, `curva` [{ `id` (0, 5m, 1h, 6h, 24h), `nome`, `n`,
    `q1`, `mediana`, `q3` }] (÷ o preço da graduação), `regras` (as linhas de `graduacao` e `grad1h`) };
  - `golpe`: { `linhas` [{ `id` (criadorCedo, criador24h, queda, rugcheck, liquidez, qualquer), `nome`, `k`, `n`, `p`,
    `ic` }], `minutosQueda`, `minutosCriador` (mediana dos minutos de vida em que o criador já tinha vendido),
    `idadeChecagem`, `regras` [{ `id`, `nome`, `apostas`, `emGolpe`, `fracao`, `resultado` }] };
  - `cedo`: { `semana`, `observadas`, `comprasCedo`, `selecao` (as escolhidas desta semana, encurtadas), `carteiras`
    [{ `carteira` ("AbCd…WxYz"), `compras`, `acertos`, `taxa`, `criador`, `bundle`, `copiando` }] (as 15 de mais acertos
    nas 2 últimas semanas), `criadoras`, `bundle` };
  - `custos`: { `taxaCurva`, `taxaAmm`, `redeBaseSol`, `prioridade`, `prioridadeSol`, `gorjetaSol`, `gorjetaP75Sol`,
    `gorjetaMedida`, `porOperacaoSol`, `porOperacaoUsd`, `solUsd`, `porApostaPct` (ida e volta sem o deslize),
    `deslizeLancamento` (US$ 10 na curva vazia), `fontes` {de onde vem cada número} };
  - `amostra`: { `porRodada`, `ouvirSegundos`, `rodadasPorDia`, `porDia` (média dos últimos 7 dias), `metodo`, `pedidos`
    {fonte: pedidos desta rodada} }; `esperando7d`; `semDados`: [{ `fonte` (rpc, metadados, rugcheck, jito, rpc24h,
    tempo), `motivo` }] (as fontes que falharam nesta rodada; o resto segue).
- **itens**: os últimos 40 tokens analisados: `{ "mint" ("AbCd…pump"), "lancado" (ms), "maxX", "x24" (null sem
  negócios ou sem dados), "graduou", "golpe", "morreu", "rugcheck" ("alto" | "ok" | null), "criadorGrande",
  "semDados" }`; desde 09/11/2026 `curva` (os 5 pontos, ou null) e `golpeAlgum`.
- **config**: `rede`, `plataforma`, `aposta`, `amostra`, `ouvirSegundos`, `taxas` { `curva`, `amm`, `deslizeAmm` (0: o
  deslize do pool sai da conta), `redeSol` (sem medida) }, `prioridade` (mediana medida, micro-lamports por unidade),
  `saida` { `alta`, `baixa`, `minutos` }, `observatorio: true`; desde 09/11/2026 `amostragem`, `sinais` (os limites) e
  `copia` { `carteiras`, `minCompras`, `atrasoMin` }.
- **eventos** (`resumo`, `aviso`): o resumo de cada amostra (o da forma, `versao` null) e o da versão padrão.

## Mercados de previsão (`previsao.json`)

Desde 09/11/2026 (pedido do Alediov; `previsao.md`, no `papel.yml` a cada 6 h com as outras formas). **Só observação e
papel**: desde abril de 2026 o Brasil bloqueou a Polymarket e a Kalshi; nenhuma conta, carteira, ordem ou chave. Fontes
públicas e gratuitas pela `rede.md` (freio por fonte): Polymarket Gamma (`/markets`), CLOB (`/book`, `/prices-history`),
Data API (`/v1/leaderboard`, reserva `lb-api…/profit`; `/trades?user=`). Os campos foram escritos sem acesso a elas: a 1ª resposta de cada uma tem a estrutura registrada
no log ("previsão: estrutura de …"). Fonte que falha: `semDados` [{ `fonte` (gamma, clob, pmdata,
ranking), `motivo` }] e a forma segue. Tempo máximo por rodada: `ORCAMENTO_S` (420 s; no mercado de mentira ~0,1 s e
~130 pedidos na 1ª rodada, ~40 depois, mais os históricos do observatório, até 80 por rodada).

- **Versões** (`alav` 1; US$ 20 por posição; entrada = melhor oferta de venda do livro + o deslize de andar pelo livro
  com os US$ 20, `comprar_no_livro`; taxa da Polymarket só nos mercados que cobram, cotas × `feeSchedule.rate` × preço ×
  (1 − preço), na compra e na venda; marcadas pela melhor oferta de compra; saem pela resolução oficial, anulado = 50
  centavos): `fav90` (padrão) e `fav95` (`grupo` "Favorito perto do fim": o lado a ≥ 90%/95% e ≤ 99% faltando até 7
  dias), `azarao` ("Azarão": o lado entre 2% e 10% faltando até 30 dias), `seguir` ("Seguir os melhores", `aproximado: true` e `soAoVivo: true`: toda segunda as 10
  carteiras de maior lucro da semana no ranking; cada compra ≥ US$ 50 delas depois da escolha vira US$ 20 nossos pelo
  preço do histórico 5 min depois + 1 centavo, no máximo 3 por carteira por dia e 30 por rodada; a venda delas fecha a
  nossa) e as réguas `cdi` e `usdc` ("Referência"). Filtros de entrada: liquidez ≥ US$ 5 mil, volume de 24 h ≥ US$ 1
  mil, até 8 posições novas por versão por rodada. Mercados de esporte entram, com a categoria marcada.
- **extra** (menos nas réguas): `posicoes`, `abertas`, `resolvidas`, `vendidas`, `ganhas`, `anuladas`, `acerto`,
  `apostado`, `roi` (realizado ÷ US$ apostados nas fechadas), `precoMedio` (de entrada), `porCategoria` {cat: n},
  `porDentro` { `ganhos`, `perdas` (realizados), `taxas`, `deslize`, `custos`, `emAberto` (as abertas pela melhor compra
  − o custo), `realizado`, `resultado` } e `cauda` { `perdas`, `maiorPerda`, `perdaMedia`, `ganhoMedio`,
  `vitoriasPorPerda` (quantas vitórias médias paga a maior perda) }.
- **historico** (só `fav90`, `fav95`, `azarao`; `aproximado: true`, `de`, `ate`, `nota`, `janelas` de 30 dias a cada 7
  como nos robôs): os mercados encerrados do observatório, o preço de cada dia antes do fim, 1 centavo de deslize, sem
  taxas.
- **calibracao**: `{ "mercados", "desde", "ate" (ms do fim), "porCategoria" {cat: n}, "criterio" { "volumeMin",
  "duracaoMinDias", "dias" }, "andamento" { "lidosAgora", "listados", "alcancouDias", "meta" }, "nota", "azarao" (a
  faixa 0–10% a 24 h: { "previsto", "real", "n", "ic" }), "horizontes": [{ "id" ("24h" | "7d" | "30d"), "nome", "dias",
  "n", "brier", "porCategoria": [{ "cat", "n", "brier" }], "faixas": [{ "de", "ate", "n", "previsto" (preço médio),
  "real" (fração que aconteceu), "sim", "ic" [baixo, alto] (Wilson 95%) }] (10) }] }`. Mercados de sim ou não
  encerrados com resultado, volume ≥ US$ 5 mil, abertos por 2 dias ou mais; o fim é o `closedTime` (ou o `endDate`);
  lidos 80 por rodada, os novos primeiro e, para trás, até 180 dias; no máximo 3.000 guardados (cheio, só lê os novos).
  Desde 10/11/2026 (a 2ª rodada real deu Brier 0,27 a 24 h com 80 mercados, quase todos linhas de poucos jogos): a
  tabela e o teste no passado usam **um mercado por evento** (`events[0].id`, o de maior volume; as linhas de um jogo e os
  candidatos de um evento neg_risk andam juntos), `calibracao.eventos` = quantos sobraram e `calibracao.conferenciaLado`
  { `n`, `concordam`, `fracao`, `corte` } = dos eventos com o último preço do histórico já decidido (≤ 10% ou ≥ 90%),
  quantos concordam com o resultado (`o` = 1 se o lado 0 venceu; bem abaixo de 1 = lado trocado; o log avisa abaixo de
  0,6). O último preço NÃO é o de depois da resolução: os mercados de jogos param de negociar no início do jogo (o
  `endDate`), então `ult` = `pts[0]` = o preço de antes do jogo; na 3ª rodada real (10/11/2026) os 13 que discordavam
  eram zebras (quase todas linhas do mesmo jogo), não lado trocado. O lado 0 é o 1º de `outcomes` (a ordem de
  `clobTokenIds` e `outcomePrices` segue a dele); `["No", "Yes"]` é trocado para o "Sim" ser o lado 0; com nomes (times,
  pessoas), o 1º nome. Os mercados lidos antes disso (sem o evento) foram lidos de novo.
- **Data API**: a v1 respondeu HTTP 410 ("Data API v1 has been retired", migração para `/v2/`): as negociações são
  pedidas em `/v2/trades` (`?condition=<conditionId>` no ranking, `?user=` na cópia; a v2 recusa `market`); se a v2 pedir chave (401/403), `semDados`
  "ranking" e `seguir.motivo` dizem isso e o resto continua.
- **seguir**: `{ "semana" (a segunda), "escolhidaEm", "proxima", "fonte", "mercadosLidos", "motivo" (por que não há
  carteiras; null com elas), "regra" { "n", "atrasoMin", "deslize", "minimo" }, "carteiras": [{ "carteira"
  ("0x1234…abcd"), "copiadas", "fechadas", "ganhas", "abertas" }] }`. Nunca o apelido. **O ranking** (desde a 1ª rodada
  real, 09/11/2026: o `/v1/leaderboard` da Data API e o `lb-api…/profit` respondem HTTP 410, aposentados) é montado
  aqui: os 15 mercados de maior volume resolvidos na semana anterior (Gamma, `closed=true`, `order=volumeNum`), as
  negociações públicas de cada um (`/trades?market=<conditionId>&takerOnly=false`) e, por carteira com 3 negócios ou
  mais, o resultado se ficou até a resolução (compra = cotas × (pagamento − preço); venda = cotas × (preço −
  pagamento)); as 10 maiores com lucro. Sem nenhuma, `semDados` "ranking" e `seguir.motivo`.
- **prices-history**: desde 22/12/2026 pela Data API v2 (`/v2/prices-history`; o do CLOB responde HTTP 410). `token_id` =
  o id do token do CLOB (de `clobTokenIds`, nunca o conditionId); a API aceita `start`/`end` (no máximo 15 dias por
  pedido: janela maior vai em pedaços) OU `interval`, e `bucket_seconds` de 60 a 86400. A rodada tenta em ordem
  `start&end&bucket_seconds`, `start&end`, `interval=max&bucket_seconds` e `interval=1w|1m&bucket_seconds` (só no
  400), guarda o que funcionou (`estado.histJeitoV2`) e corta os pontos fora do
  período. Dois mercados seguidos sem histórico param os pedidos da rodada (`semDados` "pmdata"). Os 4xx dessas fontes
  levam o começo do corpo na mensagem do log.
- **itens**: as posições abertas (até 80, a que acaba primeiro antes): `{ "versao", "mercado" (id), "pergunta" (até 90
  caracteres; mercados são públicos), "lado" ("Yes"/"No" ou o nome), "preco" (entrada), "agora" (melhor compra), "valor",
  "em", "fim", "cat" }` + `carteira` (seguir).
- **abertos** { `lidos` (até 1.000, em 10 páginas de 100, o máximo da Gamma), `porCategoria` }; **config**: `frequencia`, `moeda` "US$", `aposta`, `bloqueio`,
  `soObservacao: true`, `fav`, `azarao`, `filtros`, `taxas`, `janelas`.
- **eventos** (`entrou`, `ganhou`, `perdeu`, `anulou`, `saiu`, `trocou`, `aviso`): até 25 por rodada.

## Evolução (`evolucao.json`, 16/11/2026)

(O **copy trading** também evolui, desde 16/11/2026: o bloco `evolucao` do `resumo.json` do ramo `mercado` tem este
mesmo formato, com `formas: [{ id: "copy", nome: "Copy trading", especies: [carteiras] }]`; a versão ao vivo traz mais
`membros`, `custos` e `largadas`, os genes de dias usam `un: "d"`, e, enquanto o laboratório espera os 28 dias de
séries, a espécie vem sem `lab` e com `labEspera: { faltam, dias, precisa }`. Regras em `docs/copy-trading.md`.)

(Os **Cofres** e o **Funding** também, desde 17/11/2026: o `cofres.json` e o `funding.json` trazem um bloco `evolucao`
com este formato, `formas: [{ id: "cofres", nome: "Cofres", especies: [cofres] }]` e `formas: [{ id: "funding", nome:
"Funding", especies: [carry] }]`. `null` enquanto não há dados (nos Cofres, até o teste fora da amostra semear o banco).
As três formas "refeitas por séries" usam o mesmo motor, `evolucao_series.md`: cada conta é só os genes e o dia em que
começou, refeita do zero a cada rodada por um banco de dias que a forma guarda no estado (`bancoEv`).

- **Cofres** (`cofres_evolucao.md`), espécie `cofres` ("Carteira de cofres", controle `top5` = "5 melhores"). Genes:
  `ordem` (nota de hoje | lucro do mês | de 90 dias | constância), `n` 1–10, `tvl` (US$ 100 mil a 3 mi), `idade`
  30–180 d, `queda` 15–50%, `fica` 7/14/28 d, `stop` 0–20% e `hlp` 0/25/50%. Sementes: top10, top5s, grandes,
  constancia, mix50 e mix25. Banco: de cada cofre, a cota e o TVL (em milhares) por dia, até 260 dias; semeado pelo
  `cofres_passado.md` (o universo largo, com os fechados) e andado uma vez por dia pela cota dos acompanhados ou pela
  lista (Δ lucro ÷ TVL de ontem). Simulador próprio, um ponto por dia: partes iguais, reequilíbrio semanal, comissão
  no saque (o valor já desconta a de hoje), sem a trava e sem a parte do líder. `aoVivo.membros` = os cofres de agora,
  `custos` = a comissão paga, `largadas` = os stops.
- **Funding** (`funding_evolucao.md`), espécie `carry` (controle `btc1` = "BTC 1×"). Genes: `moedas` (BTC, ETH, HYPE,
  SOL ou `todas` = rodízio), `alav` 1–3× (nunca mais), `regra` (fixa | seletiva), `media` 1/3/7/14 d, `entra` 5–20% e
  `folga` 3–10% (só na seletiva: sai a `entra − folga`), `troca` 3/7/14 d e `dif` 2–20% (só no rodízio) e `caixa`
  (bool, só na seletiva: o dinheiro parado na Aave). Sementes: eth1, hype1, sol1, btc3, seletiva, seletiva3, rodizio
  e seletivaC. Banco: de cada moeda, por dia de Brasília, a soma do financiamento, o fechamento e a máxima do
  perpétuo e o fechamento do à vista (até 260 dias; na 1ª vez a rodada baixa os 180 dias). O simulador usa a mesma
  `Posicao` do `funding.md`, com um passo por dia (o dia de hoje, incompleto, não decide). `aoVivo.membros` = onde o
  dinheiro está ("BTC 1×", "Aave (dólar)" ou nada), `custos` = taxas, deslize, ponte e gás, `nLiq` = liquidações;
  `regras.alavMax` = 3.

Nos dois o controle é a versão padrão REFEITA pelo simulador da evolução (aproximado): não bate centavo a centavo com a
conta da versão no teste.)

(As **Opções** e as **Previsões** também, desde 19/11/2026 (as duas últimas do plano): o `opcoes.json` e o
`previsao.json` trazem o bloco `evolucao`, `formas: [{ id: "opcoes", nome: "Opções", especies: [premio] }]` e
`formas: [{ id: "previsao", nome: "Previsão", especies: [colheita] }]`; `null` enquanto não há dados.

- **Opções** (`opcoes_evolucao.md`), espécie `premio` ("Venda de prêmio", 🛡️, controle `put15` = "Put 0,15"). Genes:
  `moeda` (BTC | ETH), `tipo` (put | call coberta | strangle coberto | a roda), `delta` 0,10–0,40, `prazo` (semana |
  mês), `stop` 0/2/3/4× (só na semanal; 0 = nunca recompra), `caro` 0/1,1/1,2/1,35 (só vende com implícita ÷ realizada
  de 30 dias acima disso; 0 = sempre) e `caixa` (a garantia na Aave). Sementes: put30, call15, strangle, putmes,
  putstop, eth_put15, put30C, put30vrp e roda. Banco (`bancoEv` no estado das Opções): de cada moeda, o fechamento e o
  DVOL de cada hora, até 200 dias; semeado uma vez pelos 180 dias (ou pelo teste no passado, quando ele é refeito na
  rodada) e andado a cada rodada pelas velas de 31 dias e pelo DVOL desde a última hora guardada. O simulador é a
  própria `Conta` com o `MercadoHist` (Black-Scholes, DVOL, sorriso medido, oferta estimada, taxas, Aave), um passo a
  cada 4 h (`regras.passoHoras`). `aoVivo.membros` = as opções abertas ("put de US$ 84.000") ou "BTC comprado",
  `custos` = taxas da Deribit e do à vista, `largadas` = recompras, `exercidas`.
- **Previsões** (`previsao_evolucao.md`), espécie `colheita` ("Colheita", 🌽, controle `fav90` = "Favorito ≥ 90%").
  Genes: `lado` (favorito | azarão), `piso` 80–97% e `teto` 97/98/99% (só no favorito), `faixa` 2–10/5–15/10–25% (só no
  azarão), `dias` 1/3/7/14/30, `cat` (todas ou uma categoria), `vol` US$ 5 mil/20 mil/100 mil, `aposta` US$ 10/20/40 e
  `max` 10/25/50 abertas. Sementes: fav95, azarao, fav90_3d e fav85. Sem banco próprio: o observatório de calibração
  (`cal.mercados`, um por evento), entrada pelo preço do dia + 1 centavo, saída pela resolução. Só os mercados que já
  acabaram entram (uma posição aparece quando o mercado dela acaba). `aoVivo.membros` = "N abertas", `acertos`,
  `resolvidas`; `regras.mercados` = quantos mercados o observatório tem.)

(As **Apostas** também, desde 25/11/2026 (a 1ª do plano de 25/11, `docs/plano-evolucao.md` do repositório do app): o
`apostas.json` traz o bloco `evolucao`, `formas: [{ id: "apostas", nome: "Apostas", especies: [valor] }]`; `null`
enquanto o banco tem menos de 300 jogos.

- **Apostas** (`apostas_evolucao.md`), espécie `valor` ("Valor", ⚽, controle `valor3` = "Valor 3%"). Genes: `limiar`
  1/2/3/5/8/12%, `de` 1,20/1,50/2,00/3,00 e `ate` 2,20/3,00/4,00/6,00/10,00 (a faixa de odd; `ate` sempre acima de
  `de`), `mercados` (1X2 e gols | só 1X2 | só mais/menos de 2,5), `stake` (fixa | Kelly), `aposta` 0,5/1/2% da banca
  inicial (só na fixa) e `kf` 0,1/0,25/0,5 (só no Kelly, no máximo 2% da banca de agora), `casa` (Bet365 | a melhor
  das casas comuns da planilha: Bet365, bwin, William Hill, 1xBet, Interwetten e VC Bet, `apostas.COMUNS_1X2`, só no
  1X2 e fora do Brasileirão) e `liga` (todas | só a Europa | um campeonato). Sementes: valor5, valor8, kelly, favoritos,
  azaroes, valor3m e valor5m. Banco (`bancoEv` no estado das Apostas, `{jogos: {crc32 do id: linha}, em}`): de cada
  jogo das planilhas do football-data (sem a Libertadores), [dia (dias desde 1970, Brasília, início + 2 h), liga, gols
  da casa, gols de fora, odds da casa ×100, odds de onde sai a justa ×1000, melhor comum ×100 ou 0, mais/menos ×100 ou
  0, a justa dele ×1000 ou 0], até 1.100 dias; semeado pelos jogos do teste no passado (quando é refeito, 1×/semana) e
  posto em dia uma vez por dia pela temporada de agora (6 planilhas, sem chave). As chances justas são refeitas na
  leitura pelo `sem_margem`, as mesmas do teste no passado (o controle faz as mesmas apostas que a conta `valor3`).
  Cada aposta é decidida e liquidada no dia do jogo; no laboratório, menos de 20 apostas no período = sem nota (as que
  quase não apostam ganhavam com nota ~0). Contas em R$ (`regras.moeda` = "R$"); `aoVivo.membros` = [],
  `acertos` e `resolvidas` (as apostas); `regras.jogos` = quantos jogos o banco tem.)

(O **Looping** também, desde 25/11/2026 (o 3º do plano): o `looping.json` traz o bloco `evolucao`, `formas: [{ id:
"looping", nome: "Looping", especies: [laco, alavancado] }]` (duas espécies, porque uma é medida em ether e a outra em
dólar); `null` enquanto não há 60 dias de velas e as taxas.

- **Laço** (`looping_evolucao.md`, espécie `laco`, 🔁, controle `wst3`; sementes wst6, wstAuto3, wstAuto6 e um 1,5×).
  Genes: `alav` 1,5–6× (a regra dele: 6× só no looping), `regra` (sempre | só quando compensa) e, no "quando compensa",
  `entra` 0/0,25/0,5/1/2% (a diferença staking − juro do ether por × a mais), `diasEntra` 3/7/14/30, `pagaDias`
  30/60/120/365, `sai` −0,5/0/0,25/0,5%, `diasSai` 3/7/14, `dispara` 1/2/4% e `fica` 7/14/30/60 dias (os mesmos números
  das constantes `AUTO_*` do `looping.md`, que viraram opções da `Conta`: `opc`). Medido em ether.
- **Ether alavancado** (espécie `alavancado`, 📈, controle `eth2`; sementes eth15, eth2def, eth2tend e um 3× só na
  alta). Genes: `alav` 1,25–3×, `regra` (sempre | só na alta), `media` 20/50/100/200 dias (só na alta; as velas de 1 dia
  são buscadas com `MEDIA_MAX` 200 dias de folga) e `defesa` 0/1,2/1,3/1,5 (o fator de saúde em que desalavanca).
  Em dólar.

Sem banco próprio: a própria `looping.Conta`, um passo por dia, pelas velas de 1 dia do ether e pelas taxas diárias que
a forma já guarda (`est["taxas"]`), como o teste no passado (os controles batem com ele). Estado em
`est["evolucoes"][laco|alavancado]["evolucao"]`. `aoVivo.membros` = "laço de 3×", "só wstETH (1×)", "ether 2×" ou "em
dólar no Aave (fora)", `largadas` = desmontagens e defesas, `nLiq` = liquidações; `regras.dias` = as velas de 1 dia.)

(As **Pools** também, desde 25/11/2026 (o 5º do plano): o `pools.json` traz o bloco `evolucao`, `formas: [{ id: "pools",
nome: "Pools", especies: [faixa] }]`; `null` enquanto o banco não tem 24 horas.

- **Faixa** (`pools_evolucao.md`, espécie `faixa`, 📏, controle `r3h`; sementes: as versões do WETH/USDC menos o r3h e
  o "segurar"). Genes: `pool` (weth_usdc | cbbtc_usdc, os dois em dólar), `largura` 0,5/1/2/3/5/8/10/15% ou 0 = cheia
  (a cheia sempre "nunca"), `regra` (sai | hora | dia | espera | sobra | krystal | nunca), `fora` 1/2/4/8/24 h (hora e
  Krystal), `espera` 1/2/3/5/7 dias (espera e sobra) e `reinv` 0/1/3/7/14 dias (à mão, espera, sobra e Krystal; 0 = não
  põe as taxas de volta). As constantes de cada regra viraram opções da `pools.Conta` (`opc`: `fora` em ms,
  `esperaDias`, `reinvDias`) e a `troca` ganhou o `peso`.
- **O banco de hora em hora** (`est["pools"][weth_usdc|cbbtc_usdc]["bancoEv"]`, até 60 dias): o `Gravador` anda junto
  com o ao vivo (mesmas trocas) e, quando novo, é semeado do bloco de 28 dias atrás com o tempo que sobra depois dos
  passados. Cada hora: `[abertura, mínima, máxima, fechamento (√P), s da mínima, s da máxima, salto, {balde: caminho}]`;
  os baldes são de 0,1% em √P (`BW`) e o caminho (o quanto o preço andou dentro do balde, idas e voltas) vai em
  décimos de milionésimo de ln √P. O simulador refaz a hora pelo caminho resumido (abertura → 1º extremo → 2º → fecha),
  cortado nos baldes, com o `peso` = caminho de verdade ÷ caminho resumido em cada balde: a taxa por balde é a do troca
  a troca; a ordem dentro da hora se perde (a hora da remontagem muda um pouco). No teste, as regras sem remontagem
  ficam a menos de 0,2% da conta troca a troca e as que remontam, a menos de 1,5%.

Estado em `est["evolucoes"]["faixa"]["evolucao"]`; o laboratório começa com 25 dias de banco. `aoVivo.membros` = a faixa
de agora ("US$ 2.900 a US$ 3.100", "(fora)") ou "faixa cheia", `largadas` = remontagens, `taxas` e `dentroFrac`;
`regras.horas` = as horas de banco de cada pool.)

(As **Memecoins** também, desde 25/11/2026 (o 6º e último do plano): o `memes.json` traz o bloco `evolucao`, `formas: [{
id: "memes", nome: "Memecoins", especies: [cacada] }]`; `null` enquanto o banco não tem tokens.

- **Caçada** (`memes_evolucao.md`, espécie `cacada`, 🐸, controle `min1rc`; sementes min1, min5, momento e segura).
  Genes: `entra` (min1 | min5 | momento: os 60 SOL, só na 1ª hora), os filtros `rc` (bool, RugCheck "ok"), `criador`
  1/0,1/0,05/0,02 (o criador comprou no máximo; 1 = sem filtro), `donos` 1/0,5/0,35/0,25 (os 10 maiores), `bundle`,
  `redes` e `velha` (bool; com o filtro ligado, o token sem o sinal anotado fica de fora) e a saída: `alvo`
  1,5/2/3/5/0 (×; 0 = sem alvo), `stop` 0,8/0,7/0,5/0,3/0 (a fração da entrada; 0 = sem stop) e `tempo` 5/15/30/60/1440
  min (1440 = segura até as 24 h: o alvo e o stop só na 1ª hora depois da entrada, depois o preço de 24 h com o teto da
  liquidez). As apostas usam as contas da forma (`memes.entrada`, `entrar`, `sair`): o controle e as sementes batem com
  as regras `min1rc`, `min1`, `min5`, `momento` e `segura` aposta a aposta.
- **O banco** (`est["bancoEv"]`, os últimos `MAX_BANCO` = 6.000 tokens), gravado pelo `analisar` em cada token com velas:
  `[t, p0, pB/p0, minuto da graduação (−1), SOL em US$, custo de rede em SOL, p24/p0 (−1), liquidez de 24 h, RugCheck,
  criador, os 10 maiores (−1), bundle (−1), redes (1/0/−1), carteira nova (1/0/−1), velas]`, as velas das 2 primeiras
  horas achatadas `[minuto, abre, máx., mín., fecha, …]` em múltiplos de p0. Nenhum nome, link ou endereço. Só daqui
  para frente (as velas de antes não foram guardadas).

Estado em `est["evolucoes"]["cacada"]["evolucao"]`; o laboratório começa com 14 dias de banco e, nele, menos de 20
apostas = sem nota. Cada aposta conta no dia do lançamento. `aoVivo.membros` = [], `resolvidas` (apostas) e `acertos`
(com lucro); `regras.tokens` = os tokens do banco e `regras.aposta` = US$ 10.)

Pedido do Alediov: versões que evoluem sozinhas (as piores saem, as melhores se cruzam, às vezes uma mutação), para
achar os melhores parâmetros de cada estratégia. Regras e números no começo do `evolucao.md`. Começa pelos Robôs (BTC):
cinco **espécies** (os Indicadores e o DCA desde 25/11/2026), cada uma com os seus **genes** (os parâmetros que mudam).
Desde 25/11/2026 todas têm também o gene `moeda` (BTC | ETH | SOL | HYPE; os controles continuam no bitcoin; as versões
de antes ganharam "BTC" com a origem "base", `migrar_moeda`, sem recomeçar), e os dados do laboratório, as velas
guardadas (`hb`) e o ao vivo são separados pela chave "mercado|moeda" (`onde`); o `so` de um gene aceita uma lista de
valores ({"tipo": ["dca", "queda"]}):

- `grade` (controle `gbtc10`): `mercado` spot/perp, `faixa` 3–25%, `degraus` 6–40, `alav` 1–3× (só perp), `recentrar`,
  `saida` e `saidaQueda` 5–30% (só com saída; o `saidaQueda` virou opção da versão em `robos.md`);
- `bandas` (controle `rbandas`): `mercado`, `ls` (só perp), `media` 12–168 h, `z` 1–3 desvios, `stop` 2–15%,
  `filtro` 0/72/120/168 h;
- `tendencia` (controle `tcruz`): `mercado`, `ls`, `rapida` 6–72 h, `lenta` 48–200 h (sempre ≥ 2 × a rápida),
  `stop` 0/3/5/8/12%;
- `indicadores` (controle `rrsi`, 25/11/2026; sementes as 7 versões do `grupo` "Indicadores"; só à vista, sem o gene
  `mercado`): `regra` (rsi | ichimoku | dmi | vwap | kst | chande | pivo | mmalvo) e os números de cada uma, que só
  valem com ela (`so`): `periodo` 6–30 h, `baixo` 15–40 e `alto` 60–85 (RSI); `tenkan` 5–20 h e `kijun` 18–60 h;
  `dmiN` 7–28 h e `adx` 15–40; `janela` 6–168 h (VWAP); `kstx` 0,5–3 (estica os prazos do KST); `ckp` 5–30 h, `ckx`
  0,5–3 e `ckq` 3–20 h (Chande Kroll); `pivoAlvo` P/R1/R2; `rapida` 4–30 h, `lenta` 12–80 h (sempre ≥ rápida + 4) e
  `alvo` 0,5–6% (médias com alvo); e `stop` 0/1/2/3/5/8% para todas (a média com alvo nunca fica sem: 1%);
- `dca` (controle `dca`, 25/11/2026; sementes `dcaqueda`, `dcam1`, `dcam3`, `dcaC`): `tipo` (dca | queda |
  martingale), `partes` 5/10/20/40 e `cada` 1/3/7/14 dias e `caixa` (o caixa na Aave, com o juro da Aave lido a cada
  rodada, `ler_juro`) nos dois primeiros, `queda` 2–15% da máxima de 7 dias (só na queda), e no martingale `mercado`
  (perpétuo com `alav` 1–3×), `passo` 1–6%, `seguranca` 2–8 compras a mais, `mult` 1–2,5× e `alvo` 0,5–5%.

Duas frentes: o **laboratório** (todo dia, até 10 gerações de 24 nos últimos 180 dias de velas de 1 h, "aproximado";
nota do treino = média das 3 janelas de 45 dias − ½ desvio entre elas, cada janela = retorno ao mês − ½ pior queda; os
últimos 45 dias são a prova) e a **liga** (24 ao vivo nas velas de 1 min + o controle; toda segunda saem as 6 piores
pela média das 4 últimas notas semanais, cada nota = retorno − ½ pior queda da semana; entram até 3 aprovadas do
laboratório, filhas e uma mutante; campeã = venceu o controle 4 semanas seguidas, não substitui a versão padrão).

```
{ v, forma: "evolucao", nome: "Evolução", agora, rodada, frase, comoFunciona, avisos, padrao: null, versoes: [],
  eventos: [{ em, versao: <espécie>, tipo: "liga" | "semana" | "coroa", texto }],
  regras: { pop, sobrevivem, filhas, mutantes, novatas, geracoesDia, histDias, janelas, minOps, popLiga, saemLiga,
            doLab, semanasNota, semanasCoroa, minDiasSemana, mutFilha },
  formas: [{ id: "robos", nome: "Robôs", especies: [<espécie>] }] }
```

**Espécie**: `{ id, nome, icone, frase, genes: [<gene>], controle: { id, nome, genes, descricao }, lab, liga, arvore }`.

- **gene**: `{ k, nome, tipo: "num" | "int" | "bool" | "op", min, max, passo, opcoes, rotulos, un: "%" (fração) |
  "×" | "h", neutro, so }`; `so` = só vale quando os outros genes têm esses valores (senão fica no `neutro`).
- **versão** (nos dois): `{ id ("g37"), nome (VERSAO 3, 16/11/2026: um prenome e a família, "Ana Ferraz"; a filha
  leva o último sobrenome da mãe e o do pai, "Clara Ferraz Lima", e o pai é sempre o de nota melhor; a mutante fica com
  os de quem veio; a novata e a semente fundam uma família; nome repetido entre as vivas e a árvore ganha II, III…),
  familia (o último sobrenome: a linha do pai), genes,
  descricao (curta), tipo: "semente" | "novata" | "filha" | "mutante" | "controle", pais: [id pai, id mãe] (a mutante tem
  um só), origem: { <gene>: "pai" | "mae" | "mut" | "novo" }, g (geração em que nasceu no laboratório) }`.
- **lab**: `{ g (gerações até hoje), dia, hoje (gerações de hoje), pop: [versão + nota, val, jan: [3], ret, queda, ops,
  morta, semNota, idade, de (a versão dos Robôs de onde veio a semente)] (pela nota, a melhor primeiro), controle:
  { nota, val, jan, ret, queda, ops }, hist: [{ g, dia, melhor, id, mediana, val, controle, valControle }] (as
  últimas 150), saiu: [{ id, nome, nota, clone }] e nasceu: [id] (a última geração), aprovadas: [id] }`. **Clones**
  (VERSAO 2, 16/11/2026): versões com o mesmo resultado (nota, prova, operações, retorno e queda iguais: genes que não
  mudam nada, como a queda da saída que nunca dispara) contam como uma só; fica a mais velha e as outras saem com
  `clone: true`; a liga e as aprovadas também não recebem clones.
- **liga**: `{ inicio, semana (robos.semana_de), semanaDe ("AAAA-MM-DD", a segunda), pop: [versão + fonte
  ("laboratório" | "liga" | "sorteada"), desde, semana (em que entrou), lab: { nota, val }, notas: [[semana, nota, ret,
  queda]], media, aoVivo: { retorno, piorQueda, ops, nLiq, morta, inicio, serie e metricas (só as 6 melhores, a
  campeã e o controle) }], controle (igual), campea: { id, nome, desde, genes, semana, descricao, vsControle: [[semana,
  nota, notaControle]] } | null, coroadas: [campeã + ate], semanas: [{ semana, de, melhor, nota, controle, mediana,
  venceram, notas, saiu: [{ id, nome, media }], entrou: [{ id, nome, fonte, tipo }] }] }`.
- **arvore**: `{ <id>: { n: nome, s: [sobrenomes], t: tipo, p: [pais], g } }`, só os antepassados (até 4 gerações) das versões vivas,
  da campeã e das coroadas.

Estado: `esp["robos.<espécie>"]` com `contador`, `lab`, `liga` (cada conta com `s`, o estado do robô, e `c`, a
`Curva`) e `arvore`; as velas de 1 h que os robôs de sinal guardam ficam uma vez por mercado em `hb` (cada conta
recebe a sua cópia, só com as horas antes de onde parou).

- **Previsões, 24/11/2026**: o observatório de calibração parou em 08/11 (565 mercados, o último encerrado em 08/11): o gamma
  respondia HTTP 500 a todo pedido dos encerrados com a janela do `novo` (dia 8) até agora; a sonda (`sonda_gamma.yml`)
  mostrou que janelas de 4 dias respondem 200. Agora os encerrados vêm em janelas de `CAL_JANELA` (2) dias, até
  `CAL_JANELAS_RODADA` por rodada em cada sentido. Sem o observatório, a liga da Evolução das Previsões (refeita por ele)
  ficou parada em zero desde 19/11. A causa de verdade (o 500 era de janelas antigas, de vez em quando): mais de 100
  mercados terminam na MESMA hora (08/11 12:00) e a página seguinte recomeçava nela; agora, sem andar, a próxima página
  usa o `offset` (`novoPular`/`velhoPular`). E um mercado sem histórico de preços 2 vezes vai para os pulados
  (`cal.falhas`). `CAL_POR_RODADA` 160 (era 80) para alcançar os dias parados.

- **Memecoins, 24/11/2026**: a referência «1º minuto e segura» mostrava +15.700% por UMA aposta de US$ 10 que virou
  US$ 157.795 em 13/11: o `priceNative` da DexScreener vem na moeda do par, e o par de maior liquidez daquele token era
  cotado em outra moeda (lido como SOL por token). Agora `ler_pares` só usa o `priceNative` de par em SOL (`SOL_MINT`);
  nos outros, o `priceUsd` ÷ o SOL do dia; a saída de 24 h leva no máximo `LIQ_SAIDA` (metade) da liquidez em US$ do
  par (`tok.liq24`); e `corrigir_segura_2411` tirou a aposta da conta uma vez (marca `corrigido2411` no estado).

- **Memecoins, 22/12/2026** (na reescrita em Rust; `corrigir_2212` conserta as contagens guardadas, uma vez): a amostra
  nova vem PRIMEIRO na rodada (a análise antiga comia o tempo todo e nada era ouvido desde 18/12), e os tokens que a
  análise não alcançar ficam para a próxima (depois de 3 dias, são descartados com aviso); só contam a curva do pump.fun
  em SOL e o pool da PumpSwap em SOL (outro pool não é graduação nem dá preço: token só com outros = `semDados`); os
  pares que faltam na DexScreener vêm em lotes de 30 do GeckoTerminal; os metadados, pelo gateway da Pinata e, se
  falhar, o ipfs.io (8 s cada); `getTokenLargestAccounts` e `getTokenAccountsByOwner`, pelo nó oficial da Solana. No
  medidor de golpe, criador que não comprou nada fica fora de "o criador vendeu tudo".

- **Apostas, a melhor casa (24/11/2026, pedido do Alediov)**: em 21 dias as versões de valor não fizeram nenhuma aposta
  (a Betano quase nunca paga mais que a Pinnacle sem a margem). `valor3m` e `valor5m` (grupo "Valor", só ao vivo,
  `MELHOR_CASA`) usam a MAIOR odd, a cada instante, entre as casas comuns que já vêm de graça: Betano e Bet365 na
  mesma resposta da OddsPapi (o `/historical-odds` aceita no máximo 3 casas por pedido, e são pinnacle + as duas; nenhum
  pedido a mais). `melhor_das_casas` junta as séries e guarda de quem é cada ponto; a aposta leva no `c` a casa
  que pagava (`casa_em`). As outras versões continuam com uma casa só.


## Contas fechadas (25/12/2026)

Sete contas nunca operaram ao vivo e saíram em 25/12/2026 das `versoes` (o app não as recebe mais):

- **Apostas**: `valor5`, `valor8`, `azaroes`, `valor5m` e `bdmG15`. Em 52 dias, nenhuma aposta: a casa comum quase nunca
  paga 5% a mais que a Pinnacle sem a margem (o teste no passado: 12, 4 e 29 apostas em 2,5 anos). Ficam a `valor3`, a
  `valor3m` e a `bdmG5`, as mais frouxas de cada tipo. Na Evolução das Apostas esses limites continuam como sementes.
- **Previsão**: `difK` e `difM`, com a Kalshi e a Manifold inteiras (os blocos `casas`, `config.dif` e `itens.outra`): por
  rodada só ~3 pares, com menos de 1 ponto de diferença. No lugar delas, a forma "Bitcoin amanhã".

As duas arrojadas com filtro (`arrEscada`, `arrSemana`) ficaram, com o filtro dos donos afrouxado
(`docs/regras/arrojadas.md`).

## Bolsa (`bolsa.json`, 25/12/2026)

O formato comum, com as contas como as dos Robôs (`docs/regras/bolsa.md`), e mais:

- `mercados[]`: `{ "id": "xyz:GOLD", "nome", "preco", "premio" (sobre a fonte do preço), "volumeDia", "abertos" (US$),
  "taxa" (a mercado), "crescimento" (paga um décimo), "financiamentoAno" (o que o comprado paga, média de 30 dias),
  "fimDeSemana": { "n", "fechada", "aberta" } }`: quanto o preço anda, para qualquer lado, num fim de semana e no resto
  da semana. Campos sem dado são null;
- `fechada`: a bolsa de verdade está fechada agora;
- as versões `mixseg` e `mixrompe` (`grupo` "Mistura") vêm primeiro e não têm `extra`.

## Bitcoin amanhã (`amanha.json`, 25/12/2026)

As apostas diárias da Hyperliquid contra as opções da Deribit (`docs/regras/amanha.md`). Contas como as da Previsão (o
mesmo `extra`), só ao vivo (`soAoVivo`), e mais:

- `observando`: o instante em que as contas começam a apostar, ou null depois da 1ª semana;
- `acerto`: `{ "n", "opcoes", "mercado" (a nota de Brier de cada um; menor é melhor), "moeda": 0.25, "distancia" (a
  diferença média entre as duas chances), "sim" (quantas deram sim) }`; null sem nenhuma terminada;
- `abertas[]` e `ultimas[]` (30, a mais nova primeiro): `{ "moeda", "alvo", "fim", "em", "opcoes", "mercado" (a chance do
  sim para cada um), "deu" (1, 0 ou null) }`;
- `itens`: como na Previsão, com `outra` "Opções" e `outraPreco` (a chance que elas davam).

## Várias partidas

Desde 25/12/2026, cada versão dos Cofres, do Funding, dos Robôs, do Looping e das Opções traz `partidas` (null com menos
de 10): a mesma versão começada do zero em cada dia do passado, 30 dias de cada vez (`docs/regras/partidas.md`).
`{ "dias": 30, "n", "de", "ate" (o 1º e o último começo), "mediana", "vence" (em quantas passou a régua), "pior" e
"melhor" { de, retorno, ref }, "contra" { id, nome }, "inicio", "retornos" }`; `retornos` tem um valor por dia a partir de
`inicio` (null: a versão não tinha como começar naquele dia). Aproximado.

## O resumo para o app (`app.json`, ramo `app`, 03/12/2026)

O Órbita 2.0 não baixa mais os arquivos inteiros a cada abertura (o 1.0 baixava ~3,6 MB). `app` lê os
ramos `papel` e `mercado` e faz aqui as contas que o app 1.0 fazia na tela (formas.js, pronto.js, placar.js, semana.js,
mistura.js: o selo "Pronto para o real?", o semáforo, o risco, o placar de cada forma, o cemitério e as campeãs da
Evolução). O workflow `app.yml` roda depois de cada rodada (`workflow_run`, e a cada 3 h se o GitHub pular) e só grava
quando o arquivo mudou. O app baixa o `app.json` só quando ele muda (ETag) e o arquivo de uma forma só quando ela abre.

- `v`, `agora`, `agoraCopia`, `cdi`
- `formas`: { id: { nome, arquivo, ramo, agora, ok, frase, padrao } } (o `arquivo` e o `ramo` dizem onde está o inteiro)
- `versoes`: uma por versão (o copy trading por combinação): `forma`, `id`, `nome`, `grupo`, `situacao`
  (pronto | quase | teste | cemiterio; "quase" = só falta tempo e já tem 30 dias ao vivo, desde
  25/12/2026; no mesmo dia, a condição `operacoes`: 10 ou mais, também para o "pronto"; não vale para Cofres, Funding,
  Looping e Pools, que são depósitos), `selo`, `passam`/`total`, `condicoes` [{id, ok, txt}], `dias`, `cedo`,
  `periodo`, `mes`, `faixaMes`, `ano`, `retorno`, `queda`, `nLiq`, `semaforo`, `risco`, `frente`, `aproximado`,
  `placar` (entra no placar), `semana` (variação de 7 dias), `ordem`, `sharpe`, `serie` (os últimos 120 dias) e, quando
  há, `cemiterio` {tipo, motivo}
  Desde 25/12/2026, `partidas` {n, vence, mediana, pior, melhor}, nas formas que têm as várias partidas
  Desde 25/12/2026, `reais` {bruto, dolar, liquido, cdiLiquido, vence}, nas contas em dólar (`docs/regras/reais.md`)
- `seguir` (null até haver 5 formas com uma semana): a conta que segue o Placar (`docs/regras/seguir_placar.md`): `de`,
  `ate`, `semanas`, `segue`, `retorno`, `serie`, `sorteadas` {n, mediana, de, ate (80% delas ficam entre os dois), serie (a
  mediana de cada dia)}, `venceu` (0 a 1), `cdi`, `ultimas` [{de, ate, retorno, seguidas [{forma, id, nome, nomeForma,
  retorno}]}] (12 semanas)
- `placar`: [{forma, id}] a melhor de cada forma, na ordem do app 1.0; `contagem`: quantas em cada situação
- `evolucao`: uma linha por espécie, campeãs primeiro: `forma`, `especie`, `nome`, `icone`, `campea`, `seguidas` (de
  `k` semanas), `versao`, `retorno` e `serie` dela, `controle` {nome, retorno no mesmo período} e `serieControle`
  (recomeçada em 1.000 no dia em que a versão entrou), `arquivo`/`ramo` (o arquivo com a liga e o laboratório
  inteiros: `evolucao.json`, `<forma>.json` ou, no copy trading, `resumo.json` do ramo `mercado`; desde 03/12/2026 com o
  `.json`, e o copy trading também em `formas.copia.arquivo`)

Quem perdeu tudo (−100%) tem `mes`, `ano` e `faixaMes` em −1, e não `cedo` (22/12/2026). Uma diferença de propósito do app 1.0: as janelas de 30 dias contam `vence` (contra a régua da forma) quando não há
`venceCdi` (o looping); o 1.0 não as contava.
