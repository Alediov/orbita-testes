# mercado

Testes de mercado do Órbita: cópia de carteiras da Hyperliquid NO PAPEL (saldo fictício; nenhuma ordem, nenhuma
conta, nenhuma chave). Roda no GitHub Actions (`.github/workflows/mercado.yml`) a cada 2 h e grava no ramo órfão
`mercado`: `estado.json` (o que a próxima rodada precisa), `resumo.json` (o que o app lê, aba Finanças → Testes) e
`log.txt` (as últimas rodadas). Só dados públicos.

Uma rodada:
1. ao vivo: para cada carteira seguida, as execuções novas desde o cursor (até agora − 8 min, para as velas de 1 min do
   atraso de 5 min já existirem); as velas e o financiamento das moedas envolvidas; cada uma das 18 contas fictícias
   (`combos()`: 1×, 3× e 5× com 1 min, o controle 3× com 5 min e as versões, todas com 1 min) copia e anda até o fim da
   janela (sim.md); e a conta do Consenso (agregadas.md), que só entra quando 2+ carteiras estão do mesmo lado;
2. uma vez por semana (ou com menos de 20 carteiras): a escolha (carteiras.md), com o teste no período da escolha das
   candidatas (as execuções dos últimos 30 dias, velas de 15 min); as que já estão sendo seguidas ficam pelo menos 4
   semanas;
3. os perfis e a reavaliação do risco (aos poucos), as carteiras de carteiras (As 5 melhores, Só robôs, Só pessoas) e,
   com o tempo que sobrar, o teste no passado fora da amostra (passado.md, em várias rodadas);
4. as referências: comprar e segurar bitcoin (velas diárias) e o CDI (série 12 do Banco Central; sem ela, a taxa fixa).

A rodada em si é `rodar(ctx)`, no mesmo formato das outras formas (papel), para a conferência e a troca
pelo Rust (docs/plano-rust.md); `rodada` cuida dos arquivos, do CDI e do log.
