# carteiras

Escolha das carteiras a copiar: o ranking público, os filtros e as medidas de cada candidata (puro, sem rede).

Filtros (CRITERIOS): conta de pelo menos US$ 10 mil; lucro positivo em 30 dias e no total; lucro do mês de no máximo
150% da conta (acima disso é aposta ou conta que acabou de receber depósito; na 1ª rodada de verdade, 02/11/2026, as
melhores pelo retorno do ranking tinham +200% a +350%); volume do mês entre 1× e 300× o valor da conta (abaixo, quase parada; acima, giro de formador de mercado ou de alta frequência); não é cofre
(userRole "vault"; e nomes com "vault"/"HLP"); nas execuções dos últimos 30 dias: pelo menos 10 operações e no máximo
48 por dia, tempo médio de posição de pelo menos 1 h (com 3 posições fechadas ou mais), e 80% do volume ou mais em
perpétuos da Hyperliquid (o que dá para copiar). Robôs de velocidade (posições de segundos ou minutos) não são copiáveis
com atraso de 1 a 5 min.

Contra o "quase nunca perde" (pedido do Alediov, 02/11/2026, 19h08; `risco`): carteiras que ganham pouco quase sempre e
seguram as perdas até virarem um tombo. Três medidas, com limites folgados (RISCO): a maior perda numa ordem ÷ o ganho
médio das ordens que ganharam (> 25× recusa, > 10× nota menor); a maior queda do lucro acumulado do pico ao fundo em 30
dias ÷ a conta (`portfolio`, pnlHistory; > 50% recusa, > 30% nota menor); e o tempo que a pior posição ficou no
vermelho (preço contra a entrada média, pelas velas de 15 min do teste no histórico; também a posição ainda aberta;
> 10 dias recusa, > 4 dias nota menor). Vale para as novas escolhas; as já seguidas não saem por isso.

Moedas boas (`moedas_boas`): pelas execuções da carteira ANTES do início da cópia (sem olhar o futuro), as moedas com
pelo menos `MIN_OPS_MOEDA` ordens que realizaram resultado e resultado somado (menos taxas) positivo.
