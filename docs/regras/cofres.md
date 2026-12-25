# cofres

Cofres da Hyperliquid NO PAPEL (plano: docs/plano-testes-mercado-2.md, seção 1; formato: docs/FORMATO.md).

Um cofre é uma conta que negocia pelos depositantes: o HLP (da própria corretora: faz mercado e liquidações, sem
comissão) e os cofres de traders (o líder fica com 10% do lucro de quem sai). Aqui o depósito é fictício (US$ 1.000 por
versão) e nada é enviado à corretora: só leitura da API pública.

Simulação
- O depósito segue o RETORNO POR COTA do cofre, não o patrimônio dele (que sobe e desce com os depósitos e saques dos
  outros): entre dois pontos seguidos de `vaultDetails`, r = Δlucro ÷ patrimônio anterior (pnlHistory e
  accountValueHistory alinhados pelo horário). Cada cofre acompanhado tem uma "cota" (índice que começa em 1) guardada
  no estado; uma posição é quantas cotas compramos. A cada rodada a cota anda pelos pontos novos da janela "week"
  (~58 pontos, a cada ~3 h); se a rodada anterior ficou mais longe que a semana, usa "month" e depois "allTime" e
  avisa no log (o trecho que nenhuma janela cobre fica com retorno zero). Um ponto que começa antes do último
  processado conta só a parte depois dele (proporcional ao tempo).
- Comissão: o valor mostrado é o valor das cotas menos comissão do líder × lucro da nossa entrada (como se saísse
  agora); ao sair, a comissão é paga de verdade (entra em `taxas` e em `comissaoPaga`). O HLP não tem.
- Trava: depois de entrar, não dá para sair antes de 4 dias no HLP e 1 dia nos outros; uma saída pedida antes espera.
  Cofre FECHADO devolve o dinheiro na hora (sem trava); cofre que SUMIU da API também sai pelo último valor (aviso).
- Saque maior que `maxWithdrawable` do cofre sai em partes (o resto sai na próxima rodada). Com US$ 1.000 isso quase
  nunca acontece.

Escolha (toda segunda-feira, na 1ª rodada da semana; os escolhidos ficam pelo menos 4 semanas, a não ser que o cofre
feche, pare de aceitar depósitos ou suma): aberto, aceitando depósito, TVL ≥ US$ 100 mil, ≥ 30 dias de vida, líder com
≥ 5% do cofre, lucro (por cota) no mês e no total, pior queda do topo (por cota) ≤ 30%, não ser filho do HLP. A lista
(`stats-data …/vaults`, ~14 MB) é baixada só na escolha e pré-filtra de graça; `vaultDetails` (peso 20) só dos ~40
melhores pelo lucro do mês e dos que já seguimos.

Nota (para ordenar): (0,6 × lucro do mês × 12 + 0,4 × lucro anualizado desde o início) ÷ (pior queda + 5%), com os
lucros limitados a 300% ao ano e um bônus pequeno pelo tamanho (até +40%: 1 + 0,1 × log10(TVL ÷ 100 mil)). É uma
"Calmar" simples: ganha quem rende bem caindo pouco.

Versões: hlp (HLP sozinho), top5 (5 melhores, partes iguais; padrão), top10, top5s (5 melhores saindo de um cofre que
cair 15% do NOSSO topo nele; o dinheiro vai para o próximo da fila na mesma rodada), semana (o melhor da semana passada,
troca toda segunda) e fixos (os que ele fixou em config/cofres-fixos.json, partes iguais). Uma posição sai quando o
cofre deixa a lista da versão; o dinheiro liberado vai, dividido igualmente, para os que entram (sem reequilíbrio
periódico). Cada cofre seguido ou fixado também é um item com conta própria (US$ 1.000 só nele).

Teste no passado (`historico`, refeito a cada 7 dias na escolha): as mesmas regras, dia a dia nos últimos 180 dias,
sobre os cofres que existem HOJE e foram detalhados (viés de sobrevivência; os pontos "allTime" são grossos) →
aproximado.
