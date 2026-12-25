# pools_evolucao

Evolução das Pools, NO PAPEL (pedido do Alediov, 25/11/2026: o 5º do plano docs/plano-evolucao.md do repositório do
app, "faremos uma por uma").

A espécie é a **Faixa** (controle `r3h`, a versão padrão do WETH/USDC): toda versão põe US$ 1.000 fictícios num pool
concentrado e cuida da faixa por uma regra. Os genes (o que evolui):

- `pool`: o WETH/USDC ou o cbBTC/USDC do Uniswap v3 na Base (os dois medidos em dólar; os outros pools da forma ficam
  de fora: o WETH/cbBTC é medido em bitcoin, o do Aerodrome ganha AERO pelo gauge e o dos dólares estáveis pede faixas
  cem vezes mais estreitas);
- `largura`: a faixa para cada lado do preço (0,5% a 15%, ou a cheia);
- `regra`: remonta ao sair, depois de um tempo fora, olha 1×/dia (à mão), espera dias fora (Marinho), remonta com o que
  sobrou, o automático da Krystal ou nunca remonta;
- `fora` (na "tempo fora" e na Krystal): quantas horas fora antes de remontar;
- `espera` (na espera e na sobra): quantos dias fora antes de mexer;
- `reinv` (à mão, espera, sobra e Krystal): de quantos em quantos dias põe as taxas de volta (0 = não põe).

**Os dados: o caminho do preço de hora em hora.** A taxa que uma faixa ganha só depende do caminho do preço por dentro
dela (`pools.taxa_no_trecho`: cada troca que move √P de s0 a s1 paga L × |Δ√P| × taxa), não do volume nem da liquidez
dos outros. Então o banco (`est["pools"][pool]["bancoEv"]`, gravado pelo `Gravador` junto com o ao vivo e semeado com
os 28 dias que o RPC grátis guarda) não guarda as trocas: guarda, de cada hora, a abertura, a mínima, a máxima, o
fechamento, qual extremo veio antes e, em baldes de 0,1% de √P, quanto o preço andou dentro de cada balde (o vai e vem
todo). O simulador refaz cada hora pelo caminho resumido (abertura → 1º extremo → 2º extremo → fechamento), cortado nos
baldes, e cada pedaço vale o tanto que o preço andou de verdade naquele balde dividido pelo tanto que o caminho resumido
anda nele (`peso`): a taxa total por balde bate com a de troca a troca; o que se perde é a ORDEM dentro da hora (uma
faixa que sai e é remontada no meio da hora ganha um pouco diferente). Por isso tudo é "aproximado". A conta é a própria
`pools.Conta` (as mesmas regras, gás, deslize, Krystal e reinvestimento), com as constantes de cada regra em `opc`.

O laboratório e a liga são os do motor comum (`evolucao_series.md`; estado em `est["evolucoes"]["faixa"]`); o
laboratório começa com MIN_DIAS_LAB dias de banco. Saída: `pools.json` → `evolucao` (FORMATO.md, "Evolução").
