# funding

Taxa de financiamento (cash-and-carry) NO PAPEL (plano: docs/plano-testes-mercado-2.md, seção 2; formato:
docs/FORMATO.md). Nenhuma ordem, nenhuma conta, nenhuma chave: só as APIs públicas de leitura da Hyperliquid.

A ideia: comprar a moeda no à vista e vender a MESMA quantidade no perpétuo. O que uma perna ganha com o preço a outra
perde, e quem está vendido no perpétuo recebe o financiamento a cada hora quando a taxa é positiva (os comprados pagam
o "aluguel" de apostar na alta). Taxa negativa: o vendido paga.

Simulação (de hora em hora, passo `t` = hora cheia):

- duas pernas: à vista (taxa de quem tira liquidez 0,07%, `TAXA_SPOT`) e perpétuo vendido (0,045%, `TAXA_PERP`),
  mais um deslize fixo por moeda (`DESLIZE`) nas duas; supomos ordem a mercado sempre (o papel fica do lado
  conservador: a ordem limite pagaria menos, mas pode não ser executada);
- preços: fechamento da vela de 1 h que termina em `t` (perpétuo pelo nome da moeda; à vista pelo par "@N", achado no
  `spotMetaAndAssetCtxs`); sem vela naquela hora, o último preço conhecido;
- financiamento: a taxa da hora `t` (`fundingHistory`) × quantidade vendida × preço do perpétuo, somada à margem;
- alavancagem L (1× ou 3×, nunca mais que `ALAV_MAX`): à vista = L ÷ (L + 1) do dinheiro, margem do vendido = 1 ÷ (L + 1)
  (1×: metade e metade; 3×: 75% e 25%); o vendido sempre do mesmo tamanho do à vista;
- liquidação do vendido (convenção do docs/regras/sim.md): margem de manutenção = 1 ÷ (2 × alavancagem máxima da
  moeda); conferida pela MÁXIMA da vela; liquidado, perde a margem inteira e o à vista fica; na mesma hora a posição é
  remontada com o que sobrou (as versões que querem estar dentro);
- reequilíbrio: quando a margem do vendido (com o resultado dele) cai abaixo de 60% do que deveria ter pelo tamanho de
  agora, ou passa de 200%, vende (ou compra) um pouco do à vista e ajusta o vendido para voltar à divisão certa,
  pagando as taxas das duas pernas;
- base = (perpétuo − à vista) ÷ à vista, pelas velas; entra no valor marcado (as duas pernas a preços diferentes).

Entre corretoras (`entre`, só ao vivo e aproximada): comprado no perpétuo de uma corretora e vendido no da outra, na
mesma moeda, onde o financiamento previsto (`predictedFundings` da HL, que traz a Hyperliquid, a Binance e a Bybit) é
mais alto. O preço some (as duas pernas são perpétuos da mesma moeda) e sobra a DIFERENÇA das taxas. A taxa de cada
corretora só é lida a cada rodada (~3 a 4 vezes por dia) e vale até a rodada seguinte: por isso é aproximada e não há
teste no passado (a API não guarda o previsto antigo). Metade do dinheiro de margem em cada corretora (1×); entra com
diferença ≥ `ENTRE_ENTRA` ao ano (média das 2 últimas leituras), sai abaixo de `ENTRE_SAI`, troca para outra
combinação só se ela pagar `ENTRE_TROCA` a mais e a posição tiver 3 dias; taxas de quem tira liquidez das duas
corretoras + deslize nas duas pernas, e `ENTRE_PONTE` US$ para mandar dólar de uma corretora à outra a cada montagem.

Versões em `VERSOES`. O ao vivo começa quando a versão é criada e "alcança" as horas que o GitHub pulou; o teste no
passado (~180 dias de velas de 1 h) é refeito no máximo 1× por semana.

Revisão de 09/11/2026 (pedido do Alediov, pelos 6 primeiros dias ao vivo: quase tudo entre −0,08% e +0,02%, com o CDI
em +0,2%):

- **Caixa na Aave** (`seletivaC`, `rodizioC`): o dinheiro fora de posição vai ao empréstimo de USDC da Aave v3 na Base
  (o juro de depósito do dia, lido como no looping.md) e volta quando o financiamento volta. Ir custa o saque da HL
  (US$ 1) + o gás + a ponte (0,04% do valor); voltar, o gás + a ponte (`CAIXA_IDA`, `CAIXA_VOLTA`, `PONTE`). No rodízio
  + caixa, sai da moeda quando nem a melhor paga, sobre o dinheiro todo, o juro da Aave, e volta com 3 pontos de folga.
- **Só quando compensa** (`compensa`): monta na moeda cujo financiamento PREVISTO paga as taxas de ida e volta em até
  `COMPENSA_DIAS` (14) dias; fica no mínimo `COMPENSA_FICA` (3 dias) e sai quando a média de 24 h fica negativa. O
  "previsto" é a média das últimas 8 h do financiamento (o que a HL paga na hora seguinte anda colado na última taxa): o
  `predictedFundings` só existe na hora da rodada, então não serve para alcançar as horas que o GitHub pulou nem para o
  passado. Ida e volta ÷ ganho por dia = 2 × (custo do à vista + do perpétuo) ÷ (taxa por hora × 24): no BTC, entra com
  ~9% ao ano ou mais; no HYPE e no SOL, ~14%.
- **Rodízio calmo** (`rodizioCalmo`): só troca quando a outra moeda está à frente por 5 pontos ao ano, a diferença paga
  a troca em até 14 dias e isso dura `CALMO_DIAS` (3) dias seguidos. O rodízio antigo fica para comparar.
- **A conta por dentro** (`extra.porDentro` de cada conta): financiamento recebido e pago, juros da Aave, taxas da
  corretora, deslize, reequilíbrios, ponte e gás, liquidações, o resto (preço e base) e o empate (dias para os ganhos
  cobrirem os custos no ritmo dos últimos 7 dias).
- **Teste fora da amostra** dos limites (`foraDaAmostra`): a cada semana escolhe, numa grade pequena, os limites da
  seletiva e a diferença do rodízio que mais renderam nas 8 semanas anteriores, e só então anda a semana; aproximado.
- **Só observando** (`observatorio`): as 5 moedas da HL fora da lista com o maior financiamento médio de 7 dias (volume
  de 24 h ≥ US$ 5 mi), sem conta nenhuma.

17/11/2026: a **Evolução** do Funding (`funding_evolucao.md`, bloco `evolucao` da saída): o carry como espécie (moeda,
alavancagem até 3×, entrar e sair, rodízio, caixa na Aave), refeito por um banco de dias que esta forma escreve.
