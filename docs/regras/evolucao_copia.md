# evolucao_copia

Evolução do copy trading, NO PAPEL (pedido do Alediov, 16/11/2026, item 4 do plano de melhorias: depois dos Robôs,
"o Copy trading: jeito de copiar, multiplicador, atraso, quem copiar, a regra de largar a carteira").

A espécie é a **carteira de carteiras** (como "As 5 melhores" das agregadas, que é o controle): toda versão começa com
US$ 1.000 fictícios e, a cada troca, divide o dinheiro em partes iguais entre as carteiras que a regra dela escolhe.
Os genes (o que evolui):

- `jeito`: com qual das contas de cópia a carteira é seguida ("3x1", "5x1", "3x1s", "5x1a2", "3x1p20"…: a alavancagem,
  o atraso, as saídas de segurança, a amplificada, a entrada fixa e o parar de copiar já são contas que o teste roda
  para toda carteira; o gene escolhe uma);
- `quem`: as melhores (pelo % ao mês da cópia naquele jeito), só robôs, só pessoas ou todas;
- `n`, `minDias` e `olhar` (só nas melhores): quantas, com quantos dias de cópia no mínimo e olhando quantos dias para
  trás (0 = desde o começo);
- `troca`: de quantos em quantos dias refaz a escolha (3, 7 ou 14);
- `largar`: a fatia de uma carteira que cai tanto assim do topo dela vira dinheiro parado até a próxima troca
  (0 = não larga);
- `lado` e `alavC` (25/11/2026, o 4º do plano `docs/plano-evolucao.md` do app): "normal" segue as carteiras do teste
  (as que ganham) ou "ao contrário" segue as do `contrario.md` (as que perdem de forma consistente), com cada compra
  delas virando venda, em 1× ou 3× (`alavC`, as contas `i1`/`i3` de lá, com os custos de verdade). No contrário, as
  "melhores" são as que mais renderam AO CONTRÁRIO; o selo robô/pessoa vem das medidas que o contrário guarda.
  Versões de antes ficam no lado normal (o gene novo entra no neutro, sem recomeçar).

Não precisa de rede: as contas saem do **banco de séries** (`est["bancoEv"]`: a série diária de TODOS os jeitos de
copiar de cada carteira que já foi seguida; o `banco` das agregadas guarda só o jeito padrão, e dele vêm o começo, a
saída e o selo robô/pessoa de cada carteira). Cada troca paga `CUSTO_LADO` de cada dólar que sai e que entra (a mesma
aproximação das agregadas). Como tudo é refeito pelas séries, uma conta é só os genes e o dia em que começou.

Duas frentes, como nos Robôs (as mesmas regras e números; a genética é a mesma, `docs/regras/genetica.md`, e o
motor do laboratório e da liga é o comum das formas refeitas por séries, `docs/regras/evolucao_series.md`):

- **Laboratório** (no passado, "aproximado"): uma vez por dia, até GERACOES_DIA gerações de POP versões, cada uma
  rodando do 1º dia do banco até hoje. Só começa com MIN_DIAS_LAB dias de banco (antes disso `labEspera` diz quantos
  dias faltam): os primeiros 3/4 são o treino, em 3 janelas (nota = média das janelas − ½ desvio; cada janela = retorno
  ao mês − ½ pior queda), o último 1/4 é a prova. Versão que nunca chegou a montar a carteira fica sem nota.
- **Liga** (ao vivo): POP_LIGA versões + o controle, todas começando no dia em que entram. Toda segunda (Brasília) cada
  uma ganha a nota da semana (retorno − ½ pior queda pelos pontos diários); saem as SAEM_LIGA piores pela média das
  últimas SEMANAS_NOTA notas e entram aprovadas do laboratório, filhas das melhores, uma mutante da melhor e sorteadas.
  **Campeã**: venceu o controle SEMANAS_COROA semanas seguidas; não substitui "As 5 melhores" (as duas frentes
  continuam) e perde a coroa se perder do controle SEMANAS_COROA semanas seguidas.

Aviso que vai no resultado: o selo robô/pessoa é o de hoje (não o de cada semana) e as carteiras que saíram do teste
antes de 16/11/2026 só têm no banco a série do jeito padrão.

Estado em `est["evolucao"]`; saída em `resumo["evolucao"]` (o mesmo formato das espécies do `evolucao.json` dos Robôs,
docs/FORMATO.md, "Evolução", para o app mostrar na mesma aba).
