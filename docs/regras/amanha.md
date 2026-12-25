# Bitcoin amanhã (`rust/src/amanha`)

Pedido do Alediov, 25/12/2026 (a 5ª das seis ideias novas). Todo dia a Hyperliquid abre uma aposta de sim ou não: "o
bitcoin vai estar em X ou acima às 06h UTC de amanhã?" (HIP-4, `outcomeMeta`, `class:priceBinary`). O preço do sim é a
chance que quem aposta dá. O mercado de opções da Deribit, muito maior, dá outra. **Quando os dois discordam, quem acerta?**

## A chance pelas opções (`opcoes/chance.rs`)

O preço de uma call cai quando o strike sobe, e a inclinação dessa queda é a chance de terminar acima dele. A conta usa o
primeiro vencimento a partir do fim da aposta (o das 08h UTC do mesmo dia), a volatilidade de cada strike (média da put
e da call, em linha reta entre os vizinhos) e o tempo até o fim da aposta. As duas horas entre um fim e o outro são a
aproximação.

## As contas

- US$ 20 por aposta, no máximo uma por mercado e por conta, comprada pelo livro na hora da rodada (o deslize é o de
  verdade). Não paga taxa para entrar; quem ganha paga 0,07% ao receber (a do à vista a mercado).
- `dif3` e `dif5`: compram o lado cujo preço está pelo menos 3 ou 5 centavos abaixo da chance das opções, já sem a taxa.
- `contra3`: compra o outro lado sempre que a `dif3` compraria. Se as duas perdem, são os custos.
- `semfiltro`: a régua, sem mínimo.
- **Os 7 primeiros dias são só de observação**: nenhuma conta aposta.
- Uma aposta sem resultado 3 dias depois do fim é devolvida pelo preço pago.

## O acerto (`acerto`)

Para cada mercado, as duas chances na **primeira** vez que a rodada o viu, contra o que aconteceu: a nota de Brier (a
média do erro ao quadrado; menor é melhor; dizer sempre 50% dá 0,25). Conta desde o primeiro dia.

Substitui as contas `difK` e `difM` da Previsão (Polymarket × Kalshi e Manifold), que nunca acharam um par para apostar.
Os nomes dos campos vieram da documentação, sem acesso à API daqui: a 1ª rodada escreve a estrutura e alguns exemplos no
log. Sem teste no passado: a corretora não guarda os livros antigos.
