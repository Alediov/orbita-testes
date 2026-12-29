# Editais explicados

Um arquivo `.json` por concurso, escrito por quem leu o edital. A busca o junta ao concurso do mesmo `orgao` (igual ao de
`ultimo.json`) e da mesma data de `prova`. Só o que está no edital ou numa prova passada; o que não se sabe fica de fora.

- `resumo`: frases curtas, sem termo de edital. `conferidoEm`: o dia da leitura.
- `prazos`: `nome`, `tipo` (`isencao` ou `pagamento`), `de`, `ate`, `texto`.
- `cargos`: `nome` (o começo do nome na notícia basta), `nivel` (só se a notícia não disser: `fundamental`, `medio`, `tecnico`,
  `magisterio`, `superior`), `exige` (além da escolaridade), `materias` (`nome`, `questoes`, `texto`).
- `arquivos`: `tipo` (`edital`, `prova`, `gabarito`, `conteudo`), `nome`, `url` do original e `cargo`, se for só de um. Os
  PDFs não são copiados para cá. As provas do PCI entram sozinhas; não repetir.

Nada sobre quem vai fazer a prova. Conferir: `python3 espelho/tools/concursos/teste_concursos.py`.

Os do agente que lê os editais chegam no ramo `cue-concursos`, pasta `materiais/`, neste mesmo formato: a busca os confere
(`defeito`), só aproveita os campos daqui e recusa o arquivo torto, com o motivo no `log.txt`. Havendo os dois, vale o desta pasta.
