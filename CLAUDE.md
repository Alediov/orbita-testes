# orbita-testes

Repositório PÚBLICO (criado pelo Alediov em 03/11/2026) só com os testes de mercado no papel do app Órbita, que mora
no repositório privado `Alediov/odonto-quest` (lá estão o app, a aba Finanças → Testes que lê estes resultados e o
CLAUDE.md com o histórico dos pedidos). Veio para cá porque os minutos gratuitos do Actions do repositório privado
acabavam; aqui os executores padrão não têm limite.

## Regras (pedidos do Alediov)

- **Tudo é público.** Nunca pôr aqui token, chave, PIN, e-mail, nada das Finanças pessoais dele (Ping-Pong, saldos,
  macros, issue #1), nada do OdontoScan nem de outra área do app. Só código de simulação e dados públicos de mercado
  (endereços públicos de carteiras e cofres são públicos).
- **A exceção, o espelho** (pedido do Alediov, 17/11/2026, quando os minutos do Actions do repositório privado
  acabaram: "pode montar o máximo que der no público"): a pasta `espelho/` tem CÓPIAS de alguns scripts do app que só
  lidam com coisa pública (lista fechada, `ESPELHO` em `tools/publico.py` do repositório do app). Nunca editar aqui:
  a fonte é lá (`python3 tools/publico.py espelhar`). Nada de paciente, ficha, calouro, livro, conteúdo do app, canal
  do YouTube ou transcrição entra no espelho.
- **Só no papel**: nenhuma ordem, nenhuma conta, nenhuma chave de negociação, nenhum segredo nos workflows (o push
  nos ramos de saída usa o `GITHUB_TOKEN` automático).
- **Tudo gratuito**: só APIs públicas sem chave e sem cartão (as testadas estão no plano 2, "Teste de alcance").
- Valor inicial de toda conta fictícia: US$ 1.000. Alavancagem máxima nas formas novas: 3× no funding e nos robôs,
  6× só no looping. Moedas: BTC, ETH, HYPE e SOL na Hyperliquid; pools e looping na Base; opções BTC e ETH.
  Memecoins só como observatório. Teste no passado mostrado como "aproximado", separado do ao vivo. Cofres pela regra,
  com a opção de fixar alguns à mão.

## Estrutura

- `rust/`: **todos os testes, só em Rust** (reescrita pedida pelo Alediov em 22/12/2026, ligada até 25/12; o Python foi apagado
  em 25/12, a pedido dele: "usaremos somente Rust"). Programas em `rust/src/bin`: `papel`, `mercado`, `intervalo`,
  `ideias` e `app` (as rodadas dos workflows), `vigia` e `conferir`; compilados e guardados por `.github/actions/rust`. O
  código de cada forma está em `rust/src/<forma>`.
- **As regras e o porquê dos números**: `docs/regras/<nome>.md` (uma por módulo; vieram do código antigo), o formato dos
  resultados em `docs/FORMATO.md` e o copy trading em `docs/copy-trading.md`. Mudou uma regra? Mudar o texto junto. O
  código antigo está no histórico do git (commit `ac04c49`); a história da reescrita, em `docs/plano-rust.md`.
- **Testes** (fora do GitHub Actions, escolha dele): `cargo test --release` em `rust/`: as contas e as **rodadas de
  exemplo** de `ouro` (gravadas com o código antigo, sem rede), que têm de dar o mesmo até a última casa. Mudou uma
  regra de propósito? `cargo run --release --bin conferir -- --aceitar <fitas>` mostra o que mudou e regrava o esperado; uma
  fita em que a rodada passou a fazer outros pedidos à rede não serve mais: apagar. E `cargo clippy --all-targets`.
- `espelho/` + `tools/dados/` + `dados.yml`, `even3.yml`, `whisper.yml`, `llama.yml`: **o espelho do app** (17/11/2026).
  `dados.yml` (SIA/SUS dos dois CNES da clínica da UNIOESTE, agregado, todo dia 22; `qual` = xadrez: problemas do
  Lichess, CC0; `qual` = enderecos: ruas e números de casa de Cascavel do OSM, ODbL, desde 23/11/2026), `whisper.yml` e `llama.yml` (whisper.cpp e llama.cpp, MIT, compilados para arm64 com as pontes JNI;
  `guardar` = não só confere) gravam o ramo órfão `dados` (`tools/dados/ramo.sh abrir|guardar`, commit único, nos
  mesmos caminhos do repositório do app, que puxa com `tools/publico.py puxar`); os três têm o grupo de concorrência
  `dados` (um por vez; disparar um de cada vez, porque um 2º na fila derruba o 1º que espera). `even3.yml` (3h30, pelo
  vigia; o cron é a reserva) traz todos os eventos online abertos e com certificado do Even3 (com a programação de cada dia) e os que passaram há até 60 dias (`espelho/tools/eventos/`,
  editado aqui desde 27/12/2026: o `odonto-quest`, de onde era cópia, parou) e grava o ramo órfão `eventos`, que o app lê
  sem token.
  Teste: `python3 espelho/tools/eventos/teste_even3.py`.
- `concursos.yml` (29/12/2026, pedido do Alediov: os concursos de Cascavel chegando ao app como os eventos do Even3): todo dia,
  os concursos com inscrição aberta da cidade ou que a citam, com cargos, escolaridade, taxa e data da prova, lidos do PCI
  Concursos (`espelho/tools/concursos/`, editado aqui), no ramo órfão `concursos`. Traz todos; o que cada um pode fazer é
  filtro do app. Cada um leva o `material`: as provas passadas dos mesmos cargos (endereço no PCI) e o edital explicado em frases
  simples, com os links dos originais (`materiais/`, formato no LEIA-ME de lá; os do Cue chegam pelo ramo `cue-concursos`).
  Teste: `python3 espelho/tools/concursos/teste_concursos.py`.

- Copy trading: `mercado.yml`, ramo `mercado`. As outras formas: `papel.yml`, ramo `papel`.
- `docs/regras/apostas.md` (+ `odds.md`): **Apostas** ("Apostas de valor" até 25/11/2026; pedido do Alediov,
  03/11/2026; só futebol, só no papel, como ele fazia na Betano antes da suspensão das bets): odd justa = Pinnacle sem a
  margem (método da potência), aposta quando a casa comum paga ≥ 3/5/8% a mais, Kelly ¼, favoritos, azarões, a aposta
  grátis de R$ 5 por semana e "sem filtro" como referência; contas em R$ fictícios (1.000). Teste no passado pelas
  planilhas gratuitas do football-data (Bet365 no lugar da Betano; Brasileirão só no fechamento); ao vivo pela OddsPapi
  (gratuita, 250 pedidos/mês, chave SÓ no segredo `ODDSPAPI_KEY` deste repositório, passado como variável de ambiente
  no `papel.yml`; nunca em arquivo nem no log) e os placares pela ESPN. Os nomes dos campos das fontes foram escritos sem
  acesso a elas daqui: a 1ª rodada real registra a estrutura no log para conferir.
- **Fases 2 a 4** (07/11/2026): `looping.md` (Aave v3 na Base: wstETH × ETH 3×/6× medidos em ether, ETH × USDC 1,5×/2×,
  2× com defesa, só USDC), `opcoes.md` (venda de puts e calls na Deribit pública; o ao vivo começa na 1ª sexta; o
  passado pelo DVOL, "aproximado"), `pools.md` (Uniswap v3 WETH/USDC 0,05% na Base troca a troca pelo RPC público
  `base-rpc.publicnode.com`: faixas ±1/±3/±10%, cheia, sem reposicionar e segurar 50/50; o passado são os 28 dias antes
  do começo, o máximo que o RPC grátis guarda) e `memes.md` (observatório do pump.fun: amostra sorteada de 24
  lançamentos pelo websocket do PumpPortal, analisada 24 h depois pela DexScreener, GeckoTerminal e RugCheck; job
  próprio `memes.yml`, 3 vezes por dia desde 09/11/2026, no mesmo ramo `papel`; nomes dos tokens nunca guardados). As fontes fora da
  Hyperliquid passam por `rede.md` (freio por fonte; `ws` é o websocket mínimo, só biblioteca padrão), e cada uma
  registra no log a estrutura da 1ª resposta de verdade (os nomes dos campos foram escritos sem acesso daqui: conferir
  no log da 1ª rodada).
- `docs/regras/ideias.md` + `config/ideias-canais.json` + `ideias.yml`: **Antena de ideias** (pedido do Alediov, 09/11/2026:
  achar cedo nos canais que ele acompanha ideias de macros novas e de testes no papel). Só COLETA: feed RSS de cada canal
  (channel_id na config; se falhar, procurado de novo na página do @handle), na 1ª rodada de um canal os últimos 30
  envios pelo yt-dlp, e a transcrição (legendas pt/en pelo yt-dlp, senão youtube-transcript-api; bloqueio do IP do
  Actions vai para o `motivoSemTranscricao` e o vídeo é tentado de novo até 6 vezes). Ramo órfão `ideias` (2×/dia):
  `videos/<id>.json`, `indice.json` (sem os textos) e `log.txt`. Quem lê e classifica é a tarefa do repositório privado
  (`gerador/IDEIAS.md` de lá).
- **Blogs, newsletters e podcasts** (pedido do Alediov, 11/11/2026): `feeds` em `config/ideias-canais.json` (RSS ou
  Atom; `palavras`, `max`, `ativo`), coletados pelo `ideias.md` (`coletar_feeds`) na mesma rodada: cada item vira um
  `videos/<id>.json` (id "r" + 10 hex do link, `tipo` blog|newsletter|podcast, `url` do item) com o texto do próprio
  item no lugar da transcrição (sem yt-dlp). Começou com Livecoins, Portal do Bitcoin e Cointelegraph Brasil, filtrados
  pelas palavras; a 1ª rodada real confere se os feeds respondem.
- **Canais parecidos** (pedido do Alediov, 11/11/2026: "aumentar o leque", 1×/semana): `docs/regras/descobrir.md`, passo
  do `ideias.yml` com `--cada 7` (input `descobrir` = sim força): candidatos pelos canais em destaque dos seguidos
  (`/@handle/channels`), pela busca do YouTube filtrada por canais (as `buscas` de cada canal e as gerais da config;
  sem elas, o `foco` e as palavras típicas dos títulos) e pelos @canais citados nas descrições; feed RSS de cada um;
  nota 0–100 (títulos parecidos com algum seguido, frequência, se ainda posta, por quantos caminhos veio); fora os
  seguidos, os `dispensados`, quem não posta há 60 dias e quem não escreve em português (`idiomas`). Saída
  `sugestoes.json` no ramo `ideias`. Só sugere: Seguir/Dispensar é no app, que grava `config/ideias-canais.json`
  (o canal novo em `canais`, o dispensado em `dispensados`).
- **Canais acompanhados com foto e números** (pedido do Alediov, 10/12/2026, aba Ideias do Órbita 2.0):
  `docs/regras/perfis.md`, passo do `ideias.yml` (1×/dia, `--cada 20` h): da página pública de cada canal a foto, a
  descrição, inscritos e total de vídeos; do feed, visualizações e curtidas dos 15 últimos; do `indice.json`, o que a
  antena achou. Grava `canais.json` no ramo `ideias` com histórico diário (crescimento em 30 dias). Sem chave.
- **Revisão de 09/11/2026** (pedido do Alediov: "aprimorar cada um dos Testes"; olhando as rodadas reais de 03 a
  09/11): (1) **métricas comuns** em toda conta com série (`conta.metricas`, posto pelo `papel` em todas as formas e
  pelo `mercado.md` em cada conta do copy trading): CDI no MESMO período,
  excesso sobre ele, ao mês (só com 7 dias) e ao ano (só com 30), volatilidade, Sharpe contra o CDI (só com 14 dias),
  retorno por queda, pior dia e dias positivos; o CDI tenta 3 vezes (o BC respondeu 304 em 08/11) e, sem ele, usa a taxa
  dos últimos 20 dias guardados (`cdiAno`). (2) **Apostas**: o mais/menos de 2,5 gols nunca era lido ao vivo (o
  `/historical-odds` não traz o nome do mercado; agora pelo id 1010) e o 404 da lista de jogos (Libertadores sem jogos)
  vira lista vazia. Achado: "Valor 3%" quase não aposta (29 em 4.922 jogos no passado, 0 em 6 dias ao vivo); é a
  realidade da Betano (internacional) contra a Pinnacle nas ligas grandes, não um defeito. (3) **Funding**: a versão
  `entre` (entre corretoras, que tinha ficado de fora), só ao vivo e aproximada, pelas taxas previstas da Binance e da
  Bybit que a própria HL publica (o Actions não alcança a Binance nem a Bybit). (4) **Looping**: as réguas `wst1` (só o
  staking) e `eth1` (só o ether). (5) **Pools**: `dia10`/`dia5`, o jeito de cuidar da pool à mão (olha 1×/dia, reinveste
  as taxas a cada 7 dias), inspirado no que o Canal do Marinho (Victor Marinho, "Mestre das Pools") ensina; os vídeos
  não abriram daqui, então os números são uma suposição a confirmar com ele; versão nova recomeça o passado das pools.
  (6) **Memecoins** (`VERSAO` 2, recomeçou): o PumpPortal manda lançamentos de outras plataformas (filtro `pool` "pump")
  e a DexScreener não lista os tokens pequenos (GeckoTerminal confere; nenhum dos dois = "sem dados", fora das apostas).
  Detalhes no `docs/FORMATO.md`.
- **Seguir o Theo + gatilho** (21/11/2026): o Theo trocou o BDM pela "Análise de Futebol" diária, que também vira
  `config/bdm/<data>.json` (a tarefa da madrugada do repositório do app extrai: os minutos do Actions de lá acabaram);
  versões `bdmG15`/`bdmG5` das apostas: os mesmos palpites só quando a odd da casa chega à justa (Pinnacle sem a margem)
  × 1,15 ou × 1,05 antes do jogo (a "Odd Mínima de gatilho" do prompt dele). Mais três (21/11/2026, as melhorias 1 a
  3): `bdmFav` (controle: o favorito do 1X2 nos mesmos jogos), `bdmH15` (a chance pelo histórico do football-data:
  mandante em casa, visitante fora e confrontos diretos com desconto pela média da liga, e a odd mínima = essa justa
  × 1,15) e `bdmConv` (só quando o histórico concorda). FORMATO.md, "Seguir o Theo" e "Controle, histórico e
  convergência".
- **Recortes e cartões** (21/11/2026, pela planilha de apostas do Alediov): toda conta das apostas ganha
  `acertoEmpate` e `recortes` (seleção, faixa de odd, campeonato) no `extra`; `cartoes.md` é o observatório dos
  cartões no intervalo (0 cartão no 1º tempo → mais de 1,5/2,5/3,5 no 2º, pelos lances da ESPN, sem conta), bloco
  `cartoes` do `apostas.json`. FORMATO.md, "Recortes e o acerto que empata" e "Cartões no
  intervalo". Em 22/11/2026: o árbitro e o filtro do prompt nos cartões (`comFiltro`, `arbitros`), a dupla chance e o
  empate anula pelo 1X2 nas contas do Theo e a conta `bdmConf` (R$ 30/20/10 pela `conviccao`). FORMATO.md, "Dupla
  chance, empate anula e a confiança" e "O árbitro nos cartões" (a ESPN de verdade não traz o árbitro: desde 22/11 vem da API core da ESPN, das
  planilhas inglesas, da football-data.org e da API-Football, as duas com chave grátis nos segredos `FOOTBALLDATA_KEY` e
  `APIFOOTBALL_KEY`; a chave só no papel.yml). Também em 22/11: escanteios, faltas e chutes de cada tempo pela narração
  lance a lance do mesmo resumo da ESPN (`cartoes.escanteios`, o recorte `comFaltas`; FORMATO.md, "Escanteios") e os
  gols depois do 0×0 no intervalo e no fim, pela pressão dos chutes (`cartoes.gols`; FORMATO.md, "Gols no intervalo e
  no fim"); no app, a parte virou "Observatório". E o **robô do intervalo** (`intervalo.md` + `af.py`, `intervalo.yml`:
  um laço de 5 em 5 min que se redispara a cada ~5h40, ramo `intervalo`; a cada volta, o **vigia** dispara
  pela API o workflow atrasado, porque o agendamento do GitHub pula rodadas: o copy trading de 2 em 2 h rodou 4 vezes
  em 40 h em 21–22/11): as odds ao vivo da API-Football no intervalo e perto dos 75' viram as contas de R$ 20
  do Observatório (`cartoes.intervalo`), e as fotos de antes do jogo da API-Football (Pinnacle e Betano) precificam os
  palpites do Theo sem gastar a OddsPapi (FORMATO.md, "As contas do intervalo" e "Os palpites do Theo pela
  API-Football"). Desde 22/11 as apostas rodam também a cada
  hora (`papel.yml`, cron "53 * * * *" = só as apostas) e o theo.json leva a odd de antes do jogo (`agora`).
- **Sem a API-Football** (26/11/2026): a conta grátis foi suspensa (endereços compartilhados do GitHub Actions); a
  chave saiu do `papel.yml` e do `intervalo.yml`, e o código dela (`af.py` e a sonda) em 22/12/2026. Os palpites do Theo na Champions, Europa League e Conference vêm pela
  OddsPapi (`LIGAS_THEO`, só os jogos dos palpites) e o ambas marcam entrou no teste. FORMATO.md, "Sem a API-Football".
  No mesmo dia o robô do intervalo passou para a **The Odds API** (chave grátis no segredo `ODDSAPI_KEY`, 500 créditos
  por mês, até 14 por dia; o placar e o minuto pela ESPN): FORMATO.md, "O robô do intervalo pela The Odds API".
- **Ranking de palpites do clube do Theo** (27/11/2026, pedido do Alediov: simular os palpites de 1X2 do ranking mensal,
  acerto +2 e erro −1, "por variações, como seguindo a odd"): `concurso.md`, bloco `concurso` do `apostas.json`, o
  passado pelo banco da Evolução e o ao vivo pelos jogos que as apostas processam. FORMATO.md, "O ranking de palpites".
- **Indicadores** (25/11/2026, pedido do Alediov pela proposta da Antena de ideias): `grupo` "Indicadores" dos Robôs
  (`indichi`, `inddmi`, `indvwap`, `indkst`, `indck`, `indpivo`, `indmm`; o RSI é o `rrsi`), BTC à vista 1×, contra
  segurar BTC e o CDI; o volume das velas entra no buffer (`robos.Vela`, para o VWAP); e a 4ª espécie da Evolução,
  `indicadores` (o indicador é um gene). FORMATO.md, "Robôs de sinal" e "Evolução".
- **Evolução das Memecoins** (25/11/2026, o 6º e último do plano): `memes_evolucao.md`, a espécie `cacada` (controle
  `min1rc`; genes: quando entra, os filtros RugCheck, criador, os 10 maiores, bundle, redes e carteira velha, e a saída
  alvo, stop e tempo), refeita pelas contas da própria forma (`memes.entrada`/`entrar`/`sair`) sobre o banco de tokens
  analisados (`bancoEv`: os sinais, o p24 e as velas das 2 primeiras horas em múltiplos do lançamento, sem nome nem
  endereço; gravado pelo `analisar` daqui para frente). Saída: `evolucao` no `memes.json`.
- **Evolução das Pools** (25/11/2026, o 5º do plano): `pools_evolucao.md`, a espécie `faixa` (controle `r3h`; genes:
  o pool WETH/USDC ou cbBTC/USDC, a largura ou cheia, a regra de remontar, as horas fora, os dias de espera e de quanto
  em quanto reinvestir), refeita pela própria `pools.Conta` (as constantes viraram `opc`; a `troca` ganhou o `peso`)
  pelo **caminho do preço de hora em hora** (`bancoEv` de cada pool: abertura, extremos, fechamento e o vai e vem em
  baldes de 0,1% de √P, gravado com o ao vivo e semeado com os 28 dias do RPC grátis). Aproximado. Saída: `evolucao`
  no `pools.json`.
- **Evolução do Copy trading: o lado** (25/11/2026, o 4º do plano): genes `lado` (normal | ao contrário) e `alavC`
  (1×/3×) na carteira de carteiras; o contrário segue as carteiras do `contrario.md` pelas séries `i1`/`i3` do banco de
  lá (com o selo). `docs/copy-trading.md`, "Evolução do copy trading".
- **Evolução do Looping** (25/11/2026, o 3º do plano): `looping_evolucao.md`, duas espécies (o `laco`, wstETH ×
  ether em ether, controle `wst3`; o `alavancado`, ETH × USDC em dólar, controle `eth2`), refeitas pela própria
  `looping.Conta` um passo por dia (as constantes do laço quando compensa e a média viraram opções da conta, `opc`).
  Saída: `evolucao` no `looping.json`.
- **Evolução dos Robôs: o DCA e a moeda** (25/11/2026, o 2º do plano `docs/plano-evolucao.md` do app): a 5ª espécie,
  `dca` (o jeito semanal, na queda ou com proteção é um gene), e o gene `moeda` (BTC, ETH, SOL, HYPE) em todas as
  espécies dos Robôs, com os dados separados por "mercado|moeda" e as contas de antes migradas para "BTC"
  (`migrar_moeda`); `genetica.ativo` aceita lista no `so`. FORMATO.md, "Evolução".
- **Evolução das Apostas** (25/11/2026, a 1ª do plano `docs/plano-evolucao.md` do app; a forma virou só "Apostas"):
  `apostas_evolucao.md`, a espécie "valor" (controle `valor3`; genes: valor mínimo, faixa de odd, mercados, fixa ou
  Kelly, a casa Bet365 ou a melhor comum da planilha, o campeonato), refeita por um banco compacto dos jogos das
  planilhas do football-data (`bancoEv`, semeado pelo teste no passado e posto em dia 1×/dia pela temporada de agora;
  nenhum pedido da OddsPapi). Saída: `evolucao` no `apostas.json`.
- **Krystal nas Pools** (25/11/2026, proposta da Antena aprovada): `krystal10`/`krystal5` no WETH/USDC (`grupo`
  "Automático (Krystal)"): remonta depois de 1 h fora e reinveste as taxas todo dia, com as taxas da Krystal;
  FORMATO.md, "Pools".
- **Ideias do 1.0 da Caixa** (08/12/2026, pedido do Alediov: "pode montar todas, exceto as das macros"): nas Pools,
  a versão `taxas` (as taxas ganhas como orçamento da perda); no Looping,
  `garantia.md` (BTC de garantia no Aave + 30% emprestado numa pool de WETH/USDC: `btcPool`, `btcPoolDef`, régua
  `btc1`). FORMATO.md, "BTC de garantia + pool" e "Pools".
- **A melhor casa** (24/11/2026): `valor3m`/`valor5m` das apostas, a maior odd entre a Betano e a Bet365 (e as casas da
  API-Football nos jogos do Theo), sem pedido a mais; FORMATO.md, "Apostas, a melhor casa".
- **Seguir o BDM** (pedido do Alediov, 09/11/2026; só esta conta, nenhum mercado novo): versão `bdm` das apostas, que
  segue os palpites do programa diário "Bom Dia Mercado" do Theo Borges. O repositório PRIVADO extrai os palpites da
  transcrição (que o celular baixa; `tools/ideias/bdm.py` + `ideias-bdm.yml` de lá, com a IA gratuita do filtro) e
  publica aqui SÓ os campos do palpite em `config/bdm/<data>.json` (jogo, campeonato, início, mercado, seleção, odd
  citada, id e data do vídeo; nunca o texto). R$ 20 fixos por palpite de 1X2 ou mais/menos de 2,5 gols, na odd da hora
  em que a rodada viu o palpite (antes do jogo), liquidado pela ESPN, CLV contra o fechamento; o resto conta como "fora
  do teste" com o motivo. Só ao vivo. Um push em `config/bdm/**` roda o papel.yml só com as apostas. Formato e regras no
  `docs/FORMATO.md`.
- **Cinco pools** (pedido do Alediov, 09/11/2026; `pools.md`): além do WETH/USDC do Uniswap (as 10 versões e o histórico
  continuam; o estado antigo vai para `pools.weth_usdc` sem recomeçar, `migrar`), cbBTC/USDC e WETH/cbBTC no Uniswap v3
  (o par correlacionado é medido em bitcoin), WETH/USDC no Aerodrome Slipstream (cada versão "sem gauge", com as taxas
  menos a parte do gauge, e "no gauge", com o AERO vendido todo dia: aproximado, porque a parte em stake, a emissão e o
  preço do AERO só são lidos a cada rodada) e o par de dólares estáveis com mais trocas (USDC/USDT ou EURC/USDC). O
  BRZ/USDC é só observado (em 09/11/2026 os 28 pools do BRZ na Base somavam ~US$ 10 mil por dia; o BRLA não tem pool com
  volume na Base). Cada pool novo é ESCOLHIDO na 1ª rodada pelo maior volume da última hora entre os candidatos (fábricas
  do Uniswap e do Slipstream + endereços conhecidos de páginas públicas), conferindo token0/token1/fee/tickSpacing/
  decimals na rede, e a escolha fica (`pools.<id>.escolha`; o log da 1ª rodada registra tudo). As faixas dos pools novos
  seguem a oscilação diária medida em cada um (estreita/média/larga = 1/3/8 vezes). O ao vivo de todos vem primeiro e os
  passados se revezam entre as rodadas. Seletores e o tópico do Swap pelo keccak de `keccak` (`rust/src/pools`). Saída
  `pools[]` com volume, liquidez, giro, taxas ao ano e o gauge (FORMATO.md, "Pools").
- **Pools arrojadas** (pedido do Alediov, 11/11/2026, pela ideia do Canal do Marinho de 04/11: pool de risco escolhida
  por filtro; `arrojadas.md`, chamado pelo `pools.md` uma vez por dia fechado do GeckoTerminal): pré-filtro (uma moeda
  fora das grandes, volume ≥ US$ 100 mil, liquidez ≥ US$ 50 mil, taxas ≥ 100% ao ano), filtro (60 dias de idade, 24 de 30
  dias com US$ 50 mil+, os 10 maiores donos com até 40%) e um sorteado pela data; posição de faixa inteira pela vela
  diária (aproximado). Versões `arrEscada` (padrão: 7 partes, uma por dia, 7 dias cada), `arrSemana` e `arrControle`
  (sem o filtro, para ver se ele ajuda). Sem teste no passado (viés de sobrevivência). Formato no `FORMATO.md`, "Pools".
- **Copy trading revisto** (pedido do Alediov, 09/11/2026, pelos dados reais de 02 a 09/11; detalhes no
  `docs/copy-trading.md`): 18 contas por carteira (sem 10×; 5 min só no controle `3x5`); versões `p20`/`p25`/`p30`
  que largam a carteira quando a cópia cai 20/25/30% do topo; `agregadas.md` (As 5 melhores, Só robôs, Só pessoas,
  refeitas pelo `banco` de séries, e o Consenso, 2+ carteiras do mesmo lado) em `agregadas` no resumo; `passado.md`, o
  teste FORA DA AMOSTRA (a regra aplicada aos dados de 60 a 30 dias atrás, a cópia nos 30 seguintes; ranking de T0
  refeito pelo `portfolio`; aos poucos, refeito a cada 7 dias; "aproximado") em `passado`; e o risco reavaliado nas
  carteiras que estavam sem ele. O teste de antes de cada carteira continua (`historico`): é o "período da escolha",
  otimista.
- **Ao contrário** (pedido do Alediov, 11/11/2026; `docs/regras/contrario.md`): as carteiras que perdem de
  forma consistente, copiadas normal 1× e ao contrário 1× e 3×, com o "antes dos custos" de cada conta. `contrario` no
  resumo do ramo `mercado`.
- **Cofres revistos** (pedido do Alediov, 09/11/2026, pelos 6 dias ao vivo: 5 melhores −0,06% ao vivo × +7,7% no teste
  no passado; detalhes no `docs/FORMATO.md`, "Cofres"): versões novas `sinais` (o stop + o líder com < 5%, o TVL
  −30% em 7 dias e o cofre fechado para depósitos; motivo no evento, `motivo`), `constancia` (lucro de 90 dias ÷
  oscilação, sem quem fez > 50% do lucro num dia), `grandes` (TVL ≥ US$ 1 mi) e as misturas `mix50`/`mix25` com o HLP
  (rebalanceio toda segunda), todas com `grupo`; o teste antigo virou "no período da escolha (otimista)" e o motor das
  versões é um só (`simular_regras`); `cofres_passado.md`, o teste FORA DA AMOSTRA (12 semanas, escolha toda segunda só
  com o que se sabia, universo = a lista inteira com os fechados; aos poucos, 240 s por rodada, refeito a cada 7 dias) em
  `passado`; `cofres_lider.md`, o cofre × copiar as operações do cofre no papel com o `sim.md` do copy trading (1×,
  1 min) para os 5 melhores, em `lider`.
- **Funding revisto** (pedido do Alediov, 09/11/2026, pelos 6 dias ao vivo: quase tudo entre −0,08% e +0,02% contra o
  CDI em +0,2%; detalhes no começo do `funding.md` e no `FORMATO.md`): versões `seletivaC`/`rodizioC` (o dinheiro parado
  no empréstimo de USDC da Aave v3 na Base, com saque, ponte e gás), `compensa` (só monta se o financiamento previsto, a
  média de 8 h, paga ida e volta em 14 dias; fica 3 dias) e `rodizioCalmo` (troca só com 3 dias de vantagem que pague a
  troca em 14 dias); `extra.porDentro` em toda conta (financiamento, juros, taxas, deslize, reequilíbrio, ponte, resto e o
  empate em dias); `foraDaAmostra` (walk-forward semanal dos limites da seletiva e do rodízio numa grade pequena,
  aproximado) e `observatorio` (as 5 moedas fora da lista com o maior financiamento de 7 dias, volume ≥ US$ 5 mi; sem
  conta). O teste no passado é refeito pelo `HIST_V`.
- **Robôs revistos** (pedido do Alediov, 09/11/2026; detalhes no `docs/FORMATO.md`, "robôs"): réguas `segbtc`
  (só segurar BTC, também o "tudo no dia 1" do DCA) e `segeth` (`grupo` "Referência"); grade neutra com saída
  (`gsaida1`/`gsaida3`: fecha com o preço 1 degrau além da grade ou a conta −15% do topo, remonta depois de 24 h com
  menos de 4% de vai e vem; evento com `motivo`); grade pela oscilação (`gvol2`/`gvol4`: largura = k × oscilação diária
  de 7 dias, recentrada toda segunda); grade neutra 1× em SOL e HYPE; DCA com o caixa na Aave (`dcaC`, os custos do
  `funding.md`); `extra.porDentro` em toda conta e `historico.janelas` (30 dias a cada 7, contra o CDI do mesmo
  período). Moeda sem velas: `semDados`. O teste no passado é refeito pelo `HIST_V`.
- **Looping revisto** (pedido do Alediov, 09/11/2026; detalhes no começo do `looping.md` e no `FORMATO.md`, "Looping"):
  o 1×/3×/6× iguais no passado NÃO era defeito (taxas de cada dia; o staking pagou ~0,14 ponto a mais que o juro do
  ether no ano, e cada × a mais custa ~0,13% para montar); versões `wstAuto3`/`wstAuto6` (laço só quando compensa, com
  `motivo` nos eventos), `eth2tend` (2× só acima da média de 50 dias, senão USDC no Aave) e as réguas `morpho` (API da Morpho,
  reserva DefiLlama) e `moonwell` (DefiLlama), com `semDados` se a fonte falhar; `estresse` por versão de laço,
  `extra.empate`, `extra.porDentro`, `extra.dolar` (wstETH em dólar), `historico.janelas` contra a régua certa (`contra`:
  "wst1", "ether" ou "cdi") e `dolar` no topo. O teste no passado é refeito pelo `HIST_V`.
- **Opções revistas** (pedido do Alediov, 09/11/2026, pelo teste no passado: puts levemente positivas, calls cobertas,
  strangle e a mensal negativas, Sharpe negativo em todas; detalhes no começo do `opcoes.md` e no `FORMATO.md`,
  "Opções"): réguas `segbtc`/`segeth`/`usdc` (`grupo` "Referência"); garantia rendendo na Aave (`put30C`, `putstopC`,
  `eth_put15C`, sem ponte: a suposição está no código); prêmio caro (`put30vrp`, `eth_put15vrp`: vende só com implícita ÷
  realizada de 30 dias ≥ 1,2, eventos com `motivo` "caro"/"barato"); a roda (`roda`, `eth_roda`, eventos `trocou` com
  "exercida"/"chamada"); o passado com o sorriso e o spread medidos na cadeia de cada rodada (`config.sorriso`) e a
  oferta no tique; `historico.janelas` contra a régua certa (`contra`); `extra.porDentro`, `extra.empate`,
  `extra.piorSemana`; `estresse` (quedas e altas de 15/30% num fim de semana). O passado é refeito pelo `HIST_V`.
- **Memecoins revistos** (pedido do Alediov, 09/11/2026, as 7 melhorias; detalhes no começo do `memes.md` e no
  `FORMATO.md`, "Memecoins"; não recomeça): a curva de cada token (5 min, 1 h, 6 h, 24 h e 7 dias, numa 2ª olhada com
  velas de 1 h) com as taxas "de cada 100" e o intervalo de Wilson; os sinais da hora do lançamento (criador, os 10
  maiores donos, bundle pelas assinaturas da curva no RPC público da Solana, site/redes SIM/NÃO pelos metadados no IPFS,
  histórico do criador visto aqui, carteira nova, RugCheck), comparados só com 20 tokens de cada lado; amostra de até ~120
  por dia (3 rodadas de 6 min, `memes.yml` 3×/dia; ~200 até 22/12/2026, mais do que o GeckoTerminal deixa ver); custos medidos (gorjeta da Jito, prioridade, deslize pela curva e
  pelo pool, o 1º minuto depois do bundle); regra `grad1h` e a curva depois da graduação; carteiras que chegam cedo
  (contagens por semana, marcas de criador e bundle) e a regra `copia` fora da amostra (as 10 da semana anterior); e o
  medidor de golpe (criador vendeu tudo, queda, RugCheck, liquidez; fração das apostas de cada regra). Os links e nomes
  dos tokens nunca são guardados; carteiras só pelo endereço público.
- **Mercados de previsão** (pedido do Alediov, 09/11/2026; `previsao.md`, no
  `papel.yml`; formato no `FORMATO.md`): SÓ observação e papel (o Brasil bloqueou a Polymarket e a Kalshi em abril de
  2026). Observatório de calibração (preço 24 h/7 d/30 d antes do fim × o que aconteceu, faixas com Wilson, Brier por
  categoria), favorito perto do fim (≥ 90/95%, ≤ 7 dias), azarão (≤ 10%), diferença entre casas (Kalshi e Manifold,
  casamento conservador), seguir as 10 carteiras da semana anterior (fora da amostra, aproximado) e as réguas CDI e USDC;
  passado aproximado pelos mercados do observatório. Fontes públicas sem chave pela `rede.md` (gamma, clob, pmdata,
  pmlb, kalshi, manifold): conferir a estrutura no log da 1ª rodada.
- **Evolução** (pedido do Alediov, 16/11/2026; `docs/regras/evolucao.md` + `evolucao.yml`, 1×/dia, ramo `papel`,
  `FORMAS_A_PARTE`): as versões dos Robôs (grade, bandas e tendência no BTC) viram populações que evoluem: o
  **laboratório** (até 10 gerações por dia nos últimos 180 dias de velas de 1 h, nota pela constância em 3 janelas,
  os últimos 45 dias como prova) e a **liga** (24 ao vivo + o controle; toda segunda saem as 6 piores e entram
  aprovadas do laboratório, filhas e uma mutante; campeã = venceu o controle 4 semanas seguidas e roda ao lado da versão
  padrão, não no lugar dela: "manteremos as duas, como duas frentes"). Formato no `FORMATO.md`, "Evolução" (sem
  `versoes`: o app tem a aba própria Testes → Evolução). Cada versão tem nome de gente com a família (a filha leva o
  sobrenome da mãe e o do pai; repetido ganha II, III) e clones (o mesmo resultado) contam como uma. O copy trading entra
  depois.
- **Evolução do copy trading** (pedido do Alediov, 16/11/2026; `docs/regras/evolucao_copia.md`): a espécie
  "carteira de carteiras" (controle = As 5 melhores) com os genes jeito de copiar, quem, quantas, dias mínimos, olhar para
  trás, troca e largar; contas refeitas pelas séries diárias (`bancoEv` no estado); liga desde a 1ª rodada, laboratório
  com 28 dias de séries. `evolucao` no resumo do ramo `mercado`. A genética comum saiu do `evolucao.md` para
  `docs/regras/genetica.md`.
- **Evolução dos Cofres e do Funding** (pedido do Alediov, 17/11/2026; FORMATO.md, "Evolução"): o motor do laboratório e
  da liga das formas refeitas por séries saiu do `evolucao_copia.md` para `docs/regras/evolucao_series.md` (a forma
  entrega a definição da espécie e os dados com o `simular`; o estado da liga do copy trading não mudou).
  `cofres_evolucao.md`: a espécie "carteira de cofres" (controle = 5 melhores; genes: como ordenar, quantos, TVL, idade,
  queda aceita, quanto fica, stop e a parte no HLP), refeita por um banco de cota e TVL por dia (`bancoEv` no estado dos
  Cofres), semeado pelo `cofres_passado.md` no `fechar` (sem banco, o teste fora da amostra é refeito uma vez) e andado
  uma vez por dia pela lista da corretora. `funding_evolucao.md`: a espécie "carry" (controle = BTC 1×; genes: moeda ou
  rodízio, alavancagem até 3×, sempre dentro ou seletiva, a média, entrar e sair, a troca do rodízio e o caixa na Aave),
  refeita com UM PASSO POR DIA por um banco de dias (financiamento somado, fechamento e máxima do perpétuo, à vista) que
  o `funding.md` escreve a cada rodada. Saída: `evolucao` no `cofres.json` e no `funding.json`.
- **Evolução das Opções e das Previsões** (19/11/2026, as duas últimas do plano; FORMATO.md, "Evolução"):
  `opcoes_evolucao.md`, a espécie "venda de prêmio" (controle = Put 0,15; genes: moeda, tipo, delta, prazo, recompra,
  prêmio caro e a Aave), refeita pela própria `Conta` das Opções com o `MercadoHist` de 4 em 4 h sobre um banco de horas
  (velas e DVOL, `bancoEv`, até 200 dias, semeado uma vez com os 180 dias); `previsao_evolucao.md`, a espécie
  "colheita" (controle = Favorito ≥ 90%; genes: lado, faixa de preço, dias para o fim, categoria, volume, aposta e
  abertas), refeita pelo observatório de calibração, sem rede a mais. `_filtro_caro` lê o mínimo de cada versão
  (`vrp_min`). Saída: `evolucao` no `opcoes.json` e no `previsao.json`.
- **O que o app baixa: inteiro de novo desde 19/11/2026** (ligado em
  `config/publicar.json`): em 18/11 o app (até a 0.3.99) guardava o `resumo.json` e as formas no localStorage,
  junto do progresso dos estudos, e os dois deixaram de caber (o progresso do Alediov voltava a cada abertura); por
  um dia, `papel` e `mercado.md` tiraram o `historico` e deixaram as 6 últimas operações por conta NA HORA DE
  GRAVAR o arquivo do app (marca `semPassado`). A 0.4.3 guarda os Testes fora do localStorage e ele instalou nos
  dois aparelhos: `semPassado` = false e `ultimas` = 0. O interruptor fica (para emagrecer de novo: true e 6).
  Forma nova ou bloco novo grande no que o app baixa: medir mesmo assim.
- **Bolsa** (25/12/2026, a 4ª das seis ideias novas): `rust/src/bolsa`, forma nova do `papel.yml`: as tendências dos Robôs
  em ouro, S&P 500, Nasdaq, Nvidia e Tesla nos perpétuos da trade.xyz (HIP-3) na Hyperliquid, as misturas com o bitcoin e
  os custos do fim de semana, com o motor dos Robôs. Regras em `docs/regras/bolsa.md`.
- **Bitcoin amanhã** (25/12/2026, a 5ª das seis): `rust/src/amanha`, forma nova do `papel.yml`: as apostas diárias "o
  bitcoin fecha acima de X?" da Hyperliquid (HIP-4) contra a chance das opções da Deribit (`opcoes/chance.rs`); a 1ª
  semana só observa. Regras em `docs/regras/amanha.md`.
- **Contas que nunca operaram** (25/12/2026, a 6ª das seis): sete fechadas (`valor5`, `valor8`, `azaroes`, `valor5m`,
  `bdmG15`, `difK`, `difM`, com a Kalshi e a Manifold) e o filtro dos donos das Pools arrojadas de 40% para 70%.
  FORMATO.md, "Contas fechadas"; `docs/regras/arrojadas.md`.
- **Várias partidas** (25/12/2026, a 1ª das seis ideias novas): `rust/src/partidas.rs`, cada versão dos Cofres, Funding,
  Robôs, Looping e Opções começada do zero em cada dia do passado, 30 dias de cada vez; condição `partidas` do "Pronto
  para o real?". Regras em `docs/regras/partidas.md`.
- **Em reais e seguir o Placar** (25/12/2026, a 2ª e a 3ª): `rust/src/app/reais.rs` (câmbio do BC, série 1, em `ref.dolar` do
  índice; 15% de imposto; contra o CDI líquido) e `rust/src/app/seguir.rs` (5 primeiras do Placar toda segunda × 200
  contas sorteadas, refeita inteira a cada resumo). Regras em `docs/regras/reais.md` e `seguir_placar.md`.
- **Resumo para o app** (03/12/2026, Órbita 2.0): `rust/src/app` + `app.yml` gravam no ramo órfão `app` um
  `app.json` pequeno com as contas da tela já feitas (selo, semáforo, placar, cemitério, campeãs da Evolução), depois de
  cada rodada. FORMATO.md, "O resumo para o app". Mudou uma conta da tela
  dos Testes? Mudar aqui também.
- Os exemplos que o app usa sem rede ficam no repositório do app; o código que os refazia saiu com o Python (25/12/2026).
- **O estado nunca recomeça por falta de rede** (21/12/2026): em 18/12 às 20h03 (UTC) o `git fetch` do ramo `papel`
  falhou ("Could not connect to server"), o passo achou que o ramo não existia, a rodada começou do zero e o
  `push -f` apagou ~45 dias ao vivo (cópia guardada no ramo `papel-backup-18-12`). Agora o passo do estado tenta 4
  vezes e só começa vazio se o `ls-remote` disser que o ramo não existe (código 2); senão o job para e o passo
  "Guardar" não roda (`steps.estado.outcome`). Vale para todos os workflows com ramo de estado.
- Os workflows (`mercado.yml`, `papel.yml`, `memes.yml`, `ideias.yml`, `dados.yml`, `even3.yml`; o `papel.yml` também religa o `app.yml`) religam os agendamentos pela API a cada rodada (num
  repositório público o GitHub os desliga depois de 60 dias sem atividade).

## Commits

Mensagens em português; terminar com as linhas de atribuição pedidas pela sessão.
