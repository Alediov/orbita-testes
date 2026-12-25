# Em reais, depois do imposto (`rust/src/app/reais.rs`)

Pedido do Alediov, 25/12/2026 (a 2ª das seis ideias novas).

As contas são em dólar e o CDI é em reais: comparar os dois direto engana, porque o dólar anda mais num mês que o CDI num
semestre. O resumo para o app calcula, para cada versão em dólar, no período em que ela está ao vivo:

- `bruto`: o ganho em reais, com o câmbio do 1º e do último dia (`(1 + retorno) × (1 + dólar) − 1`);
- `dolar`: quanto o dólar andou, que é o que ganharia quem só ficasse parado nele;
- `liquido`: o bruto menos 15% de imposto quando há ganho (Lei 14.754/2023, aplicações no exterior; a variação do câmbio
  entra no ganho). A MP 1.303/2025, que mudaria a alíquota, [perdeu a
  validade](https://www.contabeis.com.br/artigos/73399/a-queda-da-mp-1303-2025-o-que-muda-na-tributacao-de-investimentos-e-criptoativos/);
- `cdiLiquido`: o CDI do mesmo período com o imposto da renda fixa (22,5% até 180 dias, 20% até 360, 17,5% até 720, 15%
  depois), e `vence`.

**Câmbio:** a série 1 do Banco Central (dólar de venda, dias úteis), da mesma API do CDI, sem chave. Fica em `ref.dolar`
do `indice.json` (400 dias); num dia sem cotação vale a última.

**Fora da conta:** o custo de levar e trazer o dinheiro (câmbio, IOF, saque), as perdas de um ano abatidas em outro e as
contas que não são em dólar (as Apostas, em reais; as do Looping e das Pools medidas em ether ou em bitcoin). Não é
orientação de imposto: é para comparar testes.
