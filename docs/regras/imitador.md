# imitador

O robô imitador (pedido do Alediov, 02/11/2026, 22h27: "descobrir os parâmetros dos robôs"). Só para as carteiras
com perfil de robô (perfil.md, nota ≥ 62) e negócios suficientes. Regras simples, ajustadas nos primeiros 20 dias
dos 30 (treino) e conferidas nos 10 últimos (teste), para não se enganar:
  - moedas: as que ela negociou pelo menos 3 vezes no treino;
  - gatilho: o preço andou pelo menos `limiar` na `janela` antes (15, 30, 60 ou 120 min), CONTRA o lado ("compra
    depois de queda") ou A FAVOR ("segue o movimento");
  - lado: os que ela usa (cada um com pelo menos 25% dos negócios);
  - saída: alvo e stop pelas medianas de ganho e perda dela; tempo máximo pelo 3º quartil do tempo dela (até 3 dias).
Escolha da regra: a melhor nota F1 (acertos ÷ entradas reais e ÷ entradas inventadas) no treino, numa grade de
janelas, limiares e dos dois modos. Acerto = mesma moeda e mesmo lado com até 30 min de diferença. No teste: quantas
entradas reais ele acertou, quantas inventou, e uma conta de US$ 1.000 (3×, sem atraso: ele não espera a carteira).
Tudo no papel, sobre as velas de 15 min que o teste no histórico já baixou.
