# memes_evolucao

Evolução das Memecoins, NO PAPEL (pedido do Alediov, 25/11/2026: o 6º e último do plano docs/plano-evolucao.md do
repositório do app, "faremos uma por uma").

A espécie é a **Caçada** (controle `min1rc`, o "1º minuto + RugCheck"): toda versão aposta US$ 10 em cada lançamento
da amostra do observatório que passa nos filtros dela, entrando e saindo pela regra dela. Os genes (o que evolui):

- `entra`: no fim do 1º minuto, no 5º ou no "momento" (quando o valor de mercado chega a 60 SOL, só na 1ª hora);
- os filtros da hora do lançamento (os sinais que o observatório já anota): `rc` (sem risco alto no RugCheck),
  `criador` (o criador comprou no máximo X da oferta), `donos` (os 10 maiores donos com no máximo X), `bundle` (sem
  compras no mesmo bloco da criação), `redes` (com site ou redes) e `velha` (a carteira do criador não é nova). Com o
  filtro ligado, o token sem o sinal anotado (a fonte falhou) fica de fora;
- a saída: `alvo` (vende quando multiplica por isso; 0 = sem alvo), `stop` (vende quando cai a essa fração da
  entrada; 0 = sem stop) e `tempo` (vende depois de tantos minutos; 1440 = segura até as 24 h).

**Os dados**: o banco (`est["bancoEv"]`, até MAX_BANCO tokens) guarda, de cada token analisado com velas, os sinais, o
preço do lançamento e de 24 h, a liquidez de 24 h, o preço do SOL e o custo de rede da amostra e as velas de minuto da
2 primeiras horas (`VELAS_MIN`) em múltiplos do preço do lançamento. Gravado pelo `memes.analisar` daqui para frente (as velas de
antes não foram guardadas). As apostas usam as mesmas contas da forma (`memes.entrar`/`sair`: a curva, as taxas, a
rede e o deslize). A entrada só vale na 1ª hora; com o `tempo` de 24 h, o alvo e o stop só são vistos na 1ª hora
depois da entrada e, depois, a saída é pelo preço de 24 h (com o teto da liquidez). Cada aposta conta no dia do lançamento.

O laboratório e a liga são os do motor comum (`evolucao_series.md`; estado em `est["evolucoes"]["cacada"]`); o
laboratório começa com MIN_DIAS_LAB dias de banco e, nele, versão com menos de MIN_APOSTAS apostas fica sem nota.
Saída: `memes.json` → `evolucao` (FORMATO.md, "Evolução").
