# perfil

O perfil de cada carteira (pedido do Alediov, 02/11/2026, 22h27): robô × humano por sinais com peso, e os
"parâmetros" dela em linguagem simples, tudo pelas execuções dos 30 dias que a escolha já baixa (nenhum pedido a
mais, a não ser as velas de 15 min para "o que o preço fazia antes de ela entrar", as mesmas do teste no histórico).

Sinais de robô (cada um dá s de −1, cara de pessoa, a +1, cara de robô, e um peso; peso 0 quando não há amostra):
  a) "não dorme": a maior pausa do dia (horas UTC quase sem operação, somadas nos 30 dias, em círculo);
  b) tamanhos repetidos: o mesmo tamanho exato ou o mesmo valor em US$ com até 0,5%;
  c) intervalos regulares entre as entradas ou entradas concentradas em minutos fixos (:00, :15, :30, :45);
  d) grade: várias ordens limite na mesma hora com o mesmo espaço entre os preços;
  e) preço redondo nas ordens limite (gente digita 62.300; robô calcula 62.347,5);
  f) velocidade: ordens a menos de 3 s da anterior.
Nota de 0 a 100 = 50 + 50 × média ponderada de s. ≥ 80 robô (quase certo), ≥ 62 robô provável, ≥ 38 não dá para
dizer, abaixo humano provável.
