# looping_evolucao

Evolução do Looping, NO PAPEL (pedido do Alediov, 25/11/2026: o 3º do plano docs/plano-evolucao.md do repositório do
app, "faremos uma por uma").

Duas espécies, porque as contas são medidas em coisas diferentes e não dá para comparar uma com a outra:

- **Laço** (wstETH × ether, medido em ether como as versões `wst*`; controle `wst3`). Genes: `alav` (1,5 a 6×, a regra
  dele: 6× só no looping), `regra` (sempre montado | só quando compensa) e, no "quando compensa", `entra` (a diferença
  staking − juro do ether, por × a mais, para montar), `diasEntra` (a média de quantos dias), `pagaDias` (o ganho extra
  desses dias precisa pagar montar e desmontar), `sai` (abaixo disso desmonta), `diasSai`, `dispara` (o juro do dia
  acima do staking por isso desmonta já) e `fica` (fica montado pelo menos).
- **Ether alavancado** (ETH × USDC, em dólar; controle `eth2`). Genes: `alav` (1,25 a 3×), `regra` (sempre | só na
  alta, acima da média de `media` dias, com o dólar no Aave fora dela) e `defesa` (desalavanca quando o fator de saúde
  cai a 1,2/1,3/1,5; 0 = sem).

As contas são refeitas pela própria `looping.Conta`, um passo por dia, pelas velas de 1 dia do ether e pelas taxas
diárias do Aave e do staking que a forma já guarda (`est["taxas"]`): nenhum pedido a mais. O controle é a versão `wst3`
ou `eth2` REFEITA aqui (é o mesmo jeito do teste no passado da forma, de 1 dia em 1 dia; o ao vivo da forma anda de
hora em hora e não bate centavo a centavo).

O laboratório e a liga são os do motor comum (`evolucao_series.md`), uma vez para cada espécie (estado em
`est["evolucoes"][id]["evolucao"]`); a saída `looping.json` → `evolucao` traz as duas espécies (FORMATO.md,
"Evolução").
