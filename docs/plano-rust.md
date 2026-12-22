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
   tempo, com a Evolução inteira). O copy trading: `python3 tools/mercado/gravar_fitas.py <pasta>`.
4. **Com dados reais**: `rust.yml` (2 vezes por dia) roda o Python numa cópia dos dados do ramo `papel` e confere, em 3
   variantes: a rodada de agora, a de uma segunda-feira (escolha e testes no passado refeitos) e do zero. Só lê. O copy
   trading tem o job dele, com os dados do ramo `mercado` (`tools/mercado/gravar_reais.py`).
5. **O cliente da corretora** (`rust/src/hl.rs`): no mesmo `rust.yml`, os dois clientes fazem os mesmos pedidos
   (`conferir_cliente.py`) e o Rust faz uma rodada inteira com a rede dele, que não é guardada.
6. **A volta** (`conferir_volta.py`): o Python continua do estado que o Rust deixou e a rodada seguinte tem de dar o
   mesmo. É o que permite desligar o Rust a qualquer momento.

Um defeito do código antigo é corrigido **nos dois**, para a comparação continuar exata, e entra na lista abaixo.

## A troca

O `papel.py` continua cuidando do estado, do CDI, dos arquivos e do índice; com `--rust rust/target/release/forma`, as
formas da lista `EM_RUST` rodam no programa em Rust (`rust/src/bin/forma.rs`), que recebe o estado e devolve a saída. Se
ele falhar, vale a regra de sempre: a forma fica `ok: false` e o que estava guardado não muda. As chaves das outras formas
não passam para ele.

**Ainda desligado no `papel.yml`.** Um bloco só passa a rodar em Rust de verdade depois de dias seguidos iguais nos dados
reais. Para ligar: compilar no `papel.yml` (como no `rust.yml`, com a pasta `rust` no `sparse-checkout`) e pôr o `--rust`.
O copy trading é igual, no `mercado.yml` (`mercado.py --rust`).
Para desligar: tirar o `--rust`. O `papel.py` vai para o Rust no fim, quando todas as formas estiverem nele.

## Os blocos

| Bloco | O que é | Estado |
|---|---|---|
| 1 | A base e os **Cofres** (escolha, versões, testes no passado, cofre × líder, Evolução) | pronto, conferindo todo dia (PR 11) |
| 2 | O cliente da corretora, a ligação com o `papel.py` e a troca dos Cofres | pronto (PR 12); falta ligar |
| 3 | **Funding** (PR 13), **Robôs** (PR 14) e a **Evolução** deles (PR 15) | pronto; falta ligar (a Evolução, no `evolucao.yml`) |
| 4 | **Copy trading** (`tools/mercado`: a cópia, as escolhas, ao contrário, agregadas, fora da amostra e a Evolução) | pronto; falta ligar (no `mercado.yml`) |
| 5 | Looping, Opções e Pools | |
| 6 | Apostas, intervalo e cartões | |
| 7 | Previsão e Memecoins | |
| 8 | Ideias, o resumo do app e o vigia | |

`espelho/` não entra: são cópias, e a fonte é o repositório do app.

## Defeitos achados e corrigidos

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

Visto e **não** mudado: a Constância olha 90 dias, mas dos cofres mais velhos só os últimos 30 têm pontos finos; os
outros 60 vêm de pontos espaçados, que escondem parte da oscilação e favorecem esses cofres. Mudar isso muda a regra.
E uma forma que falha no meio deixa no estado o que já tinha andado.
