# cofres_lider

Cofres: o cofre × copiar o líder no papel (pedido do Alediov, 09/11/2026; formato em FORMATO.md, "Cofres").

Pergunta: vale pagar 10% do lucro ao líder ou seria melhor copiar as operações dele? Para os 5 melhores cofres de agora
(a ordem da regra), cada um ganha uma conta de US$ 1.000 que copia NO PAPEL as operações do cofre desde o dia em que
começamos a acompanhá-lo (o mesmo dia em que começa a conta própria do cofre, o `item`), como no copy trading
(`docs/regras/sim.md`): proporcional 1×, 1 minuto de atraso, taxa de 0,045%, deslize, financiamento de hora em hora,
margem isolada. O tamanho é proporcional ao patrimônio do cofre (`accountValueHistory` do vaultDetails).

As operações são as do PRÓPRIO cofre (o endereço do cofre nas execuções: é onde o líder opera o dinheiro dos
depositantes). A carteira pessoal do líder (`leader`) costuma ser outra coisa (às vezes nem opera); ela vai junto na
saída só como informação. Só perpétuos da Hyperliquid entram (`copiavel`): à vista e outros dex ficam de fora, e isso é
uma diferença que a comparação mostra.

Anda a cada rodada a partir de um cursor (as execuções novas desde a última vez), com velas de 15 min só das moedas que
aparecem; um cofre que fica para a próxima rodada (tempo curto) alcança depois. Cofre que deixa os 5 melhores sai da
comparação (o último resultado fica em `saidos`, os 10 mais recentes).
