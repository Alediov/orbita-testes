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
3. **No mercado de mentira**: `python3 tools/papel/gravar_fitas.py <pasta>` (325 rodadas em 7 cenários: seguidas, com
   fixados, com buracos de dias, com falhas de rede, com pouco tempo, sem tempo, com a Evolução inteira).
4. **Com dados reais**: `rust.yml` (2 vezes por dia) roda o Python numa cópia dos dados do ramo `papel` e confere, em 3
   variantes: a rodada de agora, a de uma segunda-feira (escolha e testes no passado refeitos) e do zero. Só lê.

Um defeito do código antigo é corrigido **nos dois**, para a comparação continuar exata, e entra na lista abaixo.

## A troca

Um bloco passa a rodar em Rust de verdade depois de dias seguidos iguais nos dados reais. Falta para isso o cliente da
API da corretora em Rust (os pedidos, os limites e as novas tentativas de `tools/mercado/hl.py`). O estado tem o mesmo
formato nos dois, então dá para trocar e voltar sem perder nada.

## Os blocos

| Bloco | O que é | Estado |
|---|---|---|
| 1 | A base e os **Cofres** (escolha, versões, testes no passado, cofre × líder, Evolução) | escrito, em conferência |
| 2 | O cliente da corretora, o `papel.py` e a troca dos Cofres | |
| 3 | Funding, Robôs e a Evolução deles | |
| 4 | Copy trading (`tools/mercado`) | |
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

Visto e **não** mudado: a Constância olha 90 dias, mas dos cofres mais velhos só os últimos 30 têm pontos finos; os
outros 60 vêm de pontos espaçados, que escondem parte da oscilação e favorecem esses cofres. Mudar isso muda a regra.
E uma forma que falha no meio deixa no estado o que já tinha andado.
