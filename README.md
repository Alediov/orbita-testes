# Órbita · testes de mercado no papel

Simulações de formas arriscadas de "investir" em cripto, **só no papel**: saldos fictícios de US$ 1.000, nenhuma
conta, nenhuma ordem, nenhuma chave de negociação, nenhum segredo. Só APIs públicas de leitura. Os resultados são lidos
pelo app pessoal Órbita (Finanças → Testes).

Nada aqui é recomendação de investimento. O papel não mostra boa parte dos riscos reais (cada forma lista os seus).

## O que roda

| Workflow | Quando | Ramo de saída | O que é |
|---|---|---|---|
| `mercado.yml` | a cada 2 h | `mercado` | cópia de carteiras da Hyperliquid (copy trading), [regras](docs/copy-trading.md) |
| `papel.yml` | a cada 6 h | `papel` | as outras formas (cofres, funding, robôs de grade e DCA…), [regras](docs/regras) |

Os ramos de saída são órfãos e levam um commit só (forçado a cada rodada): `resumo.json`/`<forma>.json` para o app,
`estado.json` para a rodada seguinte e `log.txt`.

Planos: `docs/plano-testes-mercado.md` (copy trading) e `docs/plano-testes-mercado-2.md` (as outras formas).

## Código

Tudo em Rust, em `rust/`. As regras de cada teste e o porquê dos números: `docs/regras/`; o formato dos resultados:
`docs/FORMATO.md`. A pasta `espelho/` são cópias de scripts do app.

## Testar

```
cd rust
cargo test --release     # as contas e as rodadas de exemplo (ouro), sem rede
```
