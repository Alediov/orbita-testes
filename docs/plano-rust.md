# A reescrita em Rust

Pedido do Alediov (22/12/2026): reescrever o repositório inteiro em Rust, em blocos, conferindo os dois resultados e já
corrigindo os problemas do código antigo. O Python continua rodando os testes até o bloco dele provar que dá o mesmo.

## Como se confere

1. **A fita** (`tools/papel/fita.py`, `papel.py --fita <pasta>`): o Python grava uma rodada inteira, isto é, o estado de
   antes, cada pedido com a resposta, cada leitura do relógio, o log, a saída e o estado de depois.
2. **O Rust repete** a mesma rodada pela fita, sem rede, e `rust/target/release/conferir <fitas>` compara **campo a
   campo**, com a última casa dos números: a saída, o estado, o log e os pedidos feitos. Os números precisam ser os
   mesmos do Python; as contas que imitam o Python (a soma, a potência, o arredondamento, o sorteio) estão em `num.rs` e
   `sorte.rs`, conferidas contra valores dele.
3. **No mercado de mentira**: `python3 tools/papel/gravar_fitas.py <pasta> <forma>` (centenas de rodadas:
   seguidas, com fixados, com buracos de dias, com falhas de rede, com preços e taxas extremos, com pouco tempo, sem
   tempo, com a Evolução inteira). O copy trading: `python3 tools/mercado/gravar_fitas.py <pasta>`. O robô do intervalo é a
   forma `intervalo` (voltas de 7 em 7 min com jogos rolando). As ideias: `python3 tools/ideias/gravar_fita.py
   <pasta>/ideias.json.gz --dados <pasta> --falso <semente>`, um YouTube de mentira sorteado pela semente.
4. **Com dados reais**: `rust.yml` (4 vezes por dia) roda o Python numa cópia dos dados do ramo `papel` e confere, em 3
   variantes: a rodada de agora, a de uma segunda-feira (escolha e testes no passado refeitos) e do zero. Só lê. O copy
   trading tem o job dele, com os dados do ramo `mercado` (`tools/mercado/gravar_reais.py`). As APIs com cota (a OddsPapi
   e a The Odds API) nunca são pedidas ali: recusam tudo, e o resto segue. As ideias, o resumo para o app
   (`conferir --json`) e o vigia (`--olhar`: só diz o que dispararia) têm um job à parte.
5. **O cliente da corretora** (`rust/src/hl.rs`): no mesmo `rust.yml`, os dois clientes fazem os mesmos pedidos
   (`conferir_cliente.py`) e o Rust faz uma rodada inteira com a rede dele, que não é guardada.
6. **A volta** (`conferir_volta.py`): o Python continua do estado que o Rust deixou e a rodada seguinte tem de dar o
   mesmo. É o que permite desligar o Rust a qualquer momento.

7. **A rodada inteira** (bloco 9): com `--fita`, o `papel.py` e o `mercado.py` gravam também `<tipo>-rodada.json.gz`: os
   arquivos da pasta antes e depois, o bitcoin, o CDI e as formas que falharam. O `conferir` repete a rodada numa pasta à
   parte, com as fitas das formas ao lado, e compara todos os arquivos (`rust/src/rodada/fita.rs`). Só ficam de fora o
   tempo e a contagem de pedidos.

Um defeito do código antigo é corrigido **nos dois**, para a comparação continuar exata, e entra na lista abaixo.

## A troca

O `papel.py` continua cuidando do estado, do CDI, dos arquivos e do índice; com `--rust rust/target/release/forma`, as
formas da lista `EM_RUST` rodam no programa em Rust (`rust/src/bin/forma.rs`), que recebe o estado e devolve a saída. Se
ele falhar, vale a regra de sempre: a forma fica `ok: false` e o que estava guardado não muda. As chaves das outras formas
não passam para ele.

**Ligados desde 23/12/2026:** Cofres, Funding, Robôs, Looping e Opções (`papel.yml`, a lista `EM_RUST` do passo "Rodada") e
a Evolução (`evolucao.yml`). Os resultados de antes estão no ramo `papel-antes-do-rust-23-12`. Calendário (pedido do Alediov, 22/12/2026: tudo em Rust até 25/12), se todas as
conferências com dados reais de cada forma derem igual até o dia dela: 23/12, Cofres, Funding, Robôs, Evolução, Looping e
Opções; 24/12, copy trading, Pools, Apostas, robô do intervalo, Previsão, Memecoins, Ideias e o resumo para o app; 25/12,
os programas que comandam as rodadas (`papel`, `mercado` e `intervalo`, no lugar dos `.py`). Para ligar
mais uma forma: pôr o nome dela na lista do `papel.yml`. Os programas são compilados por `.github/actions/rust`, que os guarda
até o código de `rust/` mudar.
O copy trading é igual, no `mercado.yml` (`mercado.py --rust`).
Para desligar: tirar a forma da lista (na Evolução, o `--rust`). O `papel.py` vai para o Rust no fim, quando todas as formas estiverem nele.

## Os blocos

| Bloco | O que é | Estado |
|---|---|---|
| 1 | A base e os **Cofres** (escolha, versões, testes no passado, cofre × líder, Evolução) | **ligado** (23/12), conferindo todo dia |
| 2 | O cliente da corretora, a ligação com o `papel.py` e a troca dos Cofres | **ligado** (23/12) |
| 3 | **Funding** (PR 13), **Robôs** (PR 14) e a **Evolução** deles (PR 15) | **ligado** (23/12) |
| 4 | **Copy trading** (`tools/mercado`: a cópia, as escolhas, ao contrário, agregadas, fora da amostra e a Evolução) | pronto; falta ligar (no `mercado.yml`) |
| 5 | **Looping**, **Opções** e **Pools** | Looping e Opções **ligados** (23/12); falta ligar as Pools |
| 6 | **Apostas** (as contas, o Theo, o ranking e a Evolução), **cartões** e o **robô do intervalo** | pronto, falta ligar (o robô, no `intervalo.yml`: `intervalo.py --rust`) |
| 7 | **Previsão** e **Memecoins** | pronto, falta ligar (as Memecoins, no `memes.yml`) |
| 8 | **Ideias** (a antena, os canais parecidos e os perfis), o **resumo para o app** e o **vigia** dos agendamentos | pronto, falta ligar (no `ideias.yml`, no `app.yml` e no `intervalo.yml`) |
| 9 | O que segura as formas: `papel.py`, `mercado.py` e `intervalo.py` (o estado, o CDI, os arquivos e o índice) | pronto (`rust/src/rodada`, programas `papel`, `mercado` e `intervalo`); liga por último |

`espelho/` não entra: são cópias, e a fonte é o repositório do app.

## Defeitos achados e corrigidos

Bloco 9 (22/12/2026):

- **O robô do intervalo com estado ilegível recomeçava** (nos dois): um `estado.json` corrompido virava vazio, e a volta
  apagaria os créditos gastos e as odds guardadas. Agora a volta para, como nas formas. Os arquivos dele passaram a ser
  gravados ao lado e trocados, para uma volta interrompida não deixar um pela metade.
- **Estado de outra versão recomeçava tudo** (só no Rust): a forma falha e diz a versão, em vez de começar do zero.
- **Uma sorte só mandava no laboratório das Memecoins** (nos dois): o retorno de poucos dias levado ao mês dava uma nota
  de trilhões, e nenhuma outra versão contava. Agora o mês vai até +1.000% (vale para todas as Evoluções por séries).
- **O CDI pela metade** (nos dois): uma linha ilegível no meio da série deixava a primeira parte dela guardada.

Bloco 1 (22/12/2026), nos dois códigos:

- **Depósito em cofre que recusaria**: a corretora não aceita um depósito que deixe o líder com menos de 5% do cofre, e o
  papel aceitava. Agora a versão pula esse cofre e entra no próximo da lista (`cabe`).
- **Estado ilegível recomeçava tudo**: um `estado.json` corrompido ou vazio era tratado como "ainda não existe", e a
  rodada apagaria o histórico. Agora ela para (`papel.ler_estado`).
- **Empates sorteados**: a ordem de um conjunto do Python muda a cada execução e decidia empates na escolha e na ordem
  dos pedidos. Agora a ordem é fixa.
- **Operações perdidas na cópia do líder**: com mais de 4.000 execuções entre duas rodadas, as que não vinham eram
  puladas para sempre. Agora a cópia anda até a última que veio e continua na próxima.
- **Escolha interrompida**: um cofre sem histórico, mas com pontos na semana, derrubava a escolha da segunda-feira.
- **Pedidos repetidos**: um cofre que sumiu era pedido uma vez por lista em que estava, e a lista inteira (14 MB) podia
  ser baixada duas vezes na mesma rodada.

Bloco 2 (22/12/2026), só no cliente em Rust: cada nova tentativa conta no limite por minuto (o do Python contava só a
primeira), e uma resposta cortada no meio é pedida de novo em vez de derrubar a forma.

Bloco 3, Robôs e a Evolução deles (22/12/2026), nos dois códigos:

- **DCA na queda parava de comprar**: com o caixa rendendo na Aave, a versão só olhava o dinheiro fora dela e, depois da
  1ª compra, não comprava mais.
- **A taxa de entrada fora da conta**: o resultado de cada operação fechada à vista (e o 1º ciclo do DCA com proteção)
  não descontava a taxa de entrada, então o acerto e o lucro médio saíam melhores que a realidade. O patrimônio já saía
  certo.
- **Robô pela metade**: uma falha no meio das velas deixava o robô andado até ali, e a rodada seguinte repetia um
  pedaço. Agora anda numa cópia, que só vale se chegar ao fim.
- **Teste no passado esquecido**: se a moeda de uma versão não respondesse no dia de refazer, ela ficava com o teste velho
  até a semana seguinte. Agora é refeita na próxima rodada (`atrasadas`).
- **Evolução sem velas**: num dia em que a corretora não respondia por uma moeda, o laboratório apagava as notas de quem a
  usa e podia aprovar versões sem controle para comparar. Agora valem as notas de ontem.
- **A semana de entrada** de uma versão na liga saía errada quando a virada atrasava mais de uma semana.

Bloco 4, Copy trading (22/12/2026), nos dois códigos:

- **Operação perdida**: se os preços de uma moeda falhassem ou o tempo acabasse antes deles, as operações novas daquela
  carteira eram dadas como copiadas e sumiam. Agora a carteira espera a próxima rodada (`adiar`).
- **A volta parecia um tombo**: uma carteira que saiu e voltou recomeça com US$ 1.000, e nas carteiras de carteiras (As
  5 melhores, Evolução) esse recomeço contava como perda ou ganho. Agora a série é emendada (`emendar`).
- **Grade perfeita não era grade**: no perfil, ordens com espaço exatamente igual davam variação 0, lida como "sem dado".
- **Perfil perdido**: um erro de índice ao imitar os sinais derrubava o perfil de algumas carteiras.
- **CDI fixo**: depois do último dia do Banco Central, a comparação usava 14,9% ao ano em vez da taxa de agora.
- **Teste no passado com os preços de outra carteira**: o de uma conta nova reaproveitava a janela de velas de quem veio
  antes, às vezes mais curta.
- **Estado ilegível recomeçava tudo**, como nos Cofres. Agora a rodada para.

Bloco 5, Looping (22/12/2026), nos dois códigos:

- **O dólar na Morpho rendia 0%**: a API da Morpho mudou e recusava o pedido; a reserva (DefiLlama) escolhia um pool
  vazio. A régua ficou 43 dias parada. Agora lê a API nova, a reserva só aceita pools de US$ 1 milhão ou mais, e a conta
  parada recomeça.
- **A taxa de amanhã**: o dia que acaba à meia-noite usava os juros do dia seguinte. No teste no passado isso era ver o
  futuro, e a decisão de montar o laço também usava a taxa que ainda não existia.
- **Taxa velha de uma semana**: a pool de ether usava como "de agora" a taxa da lista semanal; agora, a do último dia.
- **Regras do Aave perdidas**: uma falha de rede no dia de reler o limite de liquidação trocava os valores lidos pelos
  padrões por uma semana. Agora ficam os de antes, e a próxima rodada tenta de novo.
- **Liquidação do bitcoin**: vendia a garantia pela mínima do dia, e não no preço em que o limite é atingido (como o
  ether já fazia), e não contava no número de liquidações.
- **Teste no passado sumia**: a régua sem taxa no dia de refazer ficava sem o teste; agora fica o de ontem.
- **O texto da liquidação** dizia "em parte" e "metade da dívida" também quando era toda.

Bloco 5, Opções (22/12/2026), nos dois códigos:

- **A volatilidade de daqui a uma hora**: o DVOL vem com a hora em que a vela começa, e o valor é o do fim dela. O teste
  no passado e a Evolução decidiam e cotavam com uma hora de adiantamento. O banco da Evolução é semeado de novo.
- **O juro de um dia que não acabou**: o dólar na Aave rendia, no passado, a taxa média do dia ainda em curso.
- **Teste no passado com dados pela metade**: uma falha de rede no dia de refazer trocava o teste bom por um incompleto, e
  ele ficava assim por uma semana. Agora fica o de antes, e a próxima rodada tenta de novo.
- **Evolução sem semente**: se a 1ª rodada não tivesse tempo de baixar os 180 dias, o banco começava com 31 e nunca mais
  aceitava os dias de antes: a Evolução só começaria semanas depois.
- **Sem o DVOL, a ordem importava**: a volatilidade de reserva de cada dia dependia de qual versão perguntava primeiro.

Bloco 5, Pools (22/12/2026), nos dois códigos:

- **O relógio 10 vezes errado**: em 05/11/2026 a Base passou de um bloco a cada 2 s para um a cada 0,2 s (atualização
  Denim), e o código seguiu contando 2 s. "Uma hora fora da faixa" eram 6 minutos, as versões que olham uma vez por dia
  olhavam dez, os 28 dias do passado eram menos de 3 e o AERO do gauge rendia dez vezes mais. Os preços e a ordem das
  trocas estavam certos; as horas, não, e não há como refazer. **As contas das Pools recomeçam** (menos as arrojadas,
  que não usam os blocos). Agora cada rodada mede o ritmo da rede e para, com aviso, se ele mudar de novo.
- **O nó recusava os blocos do ao vivo**: depois de alguns dias sem rodar, a forma falhava para sempre. Agora pula de
  dia em dia e registra.
- **O começo errado das versões novas**: Krystal, "remonta com as taxas" e outras que entraram depois guardavam o dia em
  que o pool começou. O CDI e os dias da comparação eram os de um período maior que o delas. As guardadas são consertadas.
- **A rede caiu, a leitura ficou lenta para sempre**: uma falha geral fazia o teste aprender que só dava para pedir de 375
  em 375 blocos, e isso ficava guardado. Agora vale só na rodada.
- **Dias que não deram para ler contavam como dentro da faixa.**
- **A oscilação dos pools parados** saía exagerada: a variação de várias horas sem troca contava como a de uma. Isso
  alargava as faixas dos pools pequenos.
- **24 horas de até 25**: o volume e as trocas de 24 h somavam a primeira hora inteira.
- **A parte do gauge**: se o Aerodrome não respondesse, a conta de fora do gauge ganhava a taxa cheia; agora, o padrão
  (10% a menos).
- **O gauge parado, sem aviso**: os do Aerodrome não pagam AERO desde 22/10/2026 (ou não respondem), e as versões "no
  gauge" ficavam em zero sem explicação. Agora o pool leva uma nota.
- **Arrojadas presas**: os 7 dias eram contados por vela, e um pool sem trocas não tem vela: a posição nunca saía.
  Agora são dias do calendário.
- **Arrojadas, volume de hoje pela metade**: o dia em curso entrava na conta do volume constante.
- **Arrojadas zeradas à toa**: um erro qualquer num pool com "404" no endereço valia por "o pool sumiu".

Bloco 6, Apostas, cartões e o robô do intervalo (22/12/2026), nos dois códigos:

- **Um terço dos pedidos do mês sobrava**: a cota de cada dia da OddsPapi era dividida também pelos campeonatos europeus,
  que quase nunca pedem a lista de jogos. Agora, só pelos de sempre: mais jogos com odds por dia, no mesmo limite.
- **Prorrogação e pênaltis**: o placar da ESPN vem com eles, e as apostas valem os 90 minutos. Um 1×1 decidido na
  prorrogação era pago como vitória. Agora valem os dois tempos; sem eles, a aposta é anulada.
- **Versão que nunca apostaria**: na Evolução, uma filha podia nascer com a faixa de odd ao contrário (de 3 até 2) e
  ocupar uma vaga da liga sem nunca apostar. Agora a faixa sempre abre.
- **O robô do intervalo podia parar para sempre**: quando os créditos do mês chegavam ao mínimo, ele não pedia mais, e
  por isso nunca via que o mês seguinte tinha renovado. Agora o saldo de um mês não vale no outro.
- **O registro do robô cheio de linhas iguais**: depois do 1º crédito do dia, cada volta de 5 min escrevia a mesma linha,
  e as capturas sumiam das 400 guardadas. Agora só escreve a volta que fez algo.
- **O handicap de quartos** aparecia com uma casa só (−1,25 como "−1,3" ou "−1,2").
- **O time nas planilhas**: quando dois nomes serviam, a escolha dependia da ordem de um conjunto. Agora é fixa.
- **A API-Football**, suspensa desde 26/11/2026, ainda ocupava umas 500 linhas e campos do estado. Saiu.

Bloco 7, Mercados de previsão (22/12/2026), nos dois códigos:

- **"Diferença entre casas" nunca comparou quase nada**: a Polymarket entrega no máximo 100 mercados por pedido; o código
  pedia 500, recebia 100 e parava. Agora lê até 10 páginas.
- **A taxa errada**: usava o teto (10%) no lugar da taxa de cada mercado, e sobre a menor ponta do preço. Agora é a
  fórmula da Polymarket (cotas × taxa × preço × (1 − preço)). As posições abertas antes ficam com o que já pagaram.
- **Vender era de graça**: "Seguir os melhores" não pagava a taxa na venda.
- **"$1.25" e "$1.50" eram a mesma pergunta**, e "5 maio" virava 5 milhões: o casamento entre casas separava os números no
  ponto e lia a letra seguinte como grandeza.
- **O observatório cheio relia mercados velhos** a cada rodada para descartá-los em seguida.
- **Buscas diferentes a cada execução**: a ordem de um conjunto decidia as palavras da busca na Manifold.
- **Um mercado sem preços derrubava a forma.**

Visto e **não** mudado na Previsão: em "Seguir os melhores", as vendas de uma carteira que saiu da lista da semana não são
mais vistas (a posição fica até a resolução); e o teste no passado e a Evolução não descontam a taxa.

Bloco 7, Memecoins (22/12/2026), nos dois códigos:

- **Nada era ouvido desde 18/12**: a rodada analisava primeiro as amostras de 24 h, o GeckoTerminal passou a deixar só ~5
  pedidos por minuto e o tempo acabava antes de ouvir. Agora ouvir vem primeiro, a amostra cabe no limite (40 tokens em 6
  min) e o que a análise não alcança fica para a próxima rodada, em vez de virar "sem dados".
- **Ganhos de 47.000 vezes que nunca existiram**: valiam as velas de qualquer par, também dos cotados em outra moeda. Só
  contam a curva do pump.fun e o pool da PumpSwap, os dois em SOL.
- **Graduações falsas**: qualquer pool numa corretora contava. Nos dados guardados, 23 tokens fora de escala e 19
  graduações foram desfeitos: os que se formam caem de 4,8% para 3,3%, e os que chegam a 10×, de 4,2% para 3,4%.
- **Site ou redes nunca foi medido**: o ipfs.io não respondia, e as esperas (8 × 60 s) tiravam o tempo dos outros sinais:
  ~60% dos tokens ficavam sem RugCheck. Agora é a Pinata primeiro, com 8 s de prazo e um freio por gateway.
- **Os 10 maiores donos e "o criador vendeu" nunca foram medidos**: o nó público passou a pedir chave para esses dois
  pedidos. Vão para o nó oficial da Solana.
- **Criador que não comprou nada contava como "não vendeu"** no medidor de golpe, e o que vendeu antes de a checagem fazer
  3 s de vida era perguntado de novo.
- **Um token por pedido** na busca de pares do GeckoTerminal: agora 30.
- **O último dia repetido** na série de uma versão da Evolução.

Visto e **não** mudado nas Memecoins: o "preço de 24 h" é o da hora da análise, que pode ser até 3 dias depois. As
apostas já fechadas nas contas ficam como estão.

Bloco 8, Ideias, o resumo para o app e o vigia (22/12/2026), nos dois códigos:

- **Cinco bloqueios do YouTube só paravam a rodada se fossem os cinco primeiros**: no meio dela, seguia gastando as 6
  tentativas de cada vídeo. Agora, cinco seguidos em qualquer ponto. O "ficaram para a próxima rodada" também não contava
  esses.
- **A transcrição de reserva só tentava um idioma**: com o vídeo sem legenda em português, o inglês não era pedido.
- **O motivo da falha se perdia**: do youtube-transcript-api ficava só a última linha, que é um pedido de ajuda.
- **A ordem pela data errada**: as datas dos blogs vinham cada uma no seu fuso e eram comparadas como texto. Agora tudo
  em UTC.
- **E-mails viravam canais**: "contato@site.com" numa descrição era lido como o canal @site.com, e gastava um pedido.
- **Buscas repetidas** entre os canais seguidos eram feitas uma vez para cada um.
- **O id do canal errado**: nos canais parecidos valia o primeiro id da página, que podia ser o de um canal em destaque.
- **Quem perdeu tudo aparecia como "cedo"**: no resumo para o app, uma conta com −100% ficava sem o resultado por mês e
  sem o selo de "perdendo". E o "-0,0%" virou "0,0%".
- **O vigia media a rodada inteira só pelos Cofres**: enquanto eles falhassem, ele a dispararia sem parar. Agora vale a
  forma mais nova, e uma que falhou só é disparada de novo depois de 30 min.

Visto e **não** mudado nas Ideias: dos 7 canais seguidos, só um mostra canais em destaque (uma das três origens dos
canais parecidos); quase todos os candidatos vêm da busca. E o YouTube bloqueia as transcrições nos IPs do Actions.

Visto e **não** mudado nas Apostas: a justa das planilhas vem da média das casas em 38% dos jogos (as que não trazem a
Pinnacle), e o total de escanteios da ESPN pode contar a prorrogação.

Visto e **não** mudado: a Constância olha 90 dias, mas dos cofres mais velhos só os últimos 30 têm pontos finos; os
outros 60 vêm de pontos espaçados, que escondem parte da oscilação e favorecem esses cofres. Mudar isso muda a regra.
E uma forma que falha no meio deixa no estado o que já tinha andado.
