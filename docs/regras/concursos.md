# Concursos de Cascavel

Código em `rust/src/concursos.rs`, programa `concursos --dados <pasta do ramo concursos> [--materiais <pasta>]…`, workflow
`concursos.yml`.

Fonte: o PCI Concursos (páginas abertas a robôs no robots.txt dele; os PDFs e os .php ficam de fora). Entram:

- os da página de Cascavel (`sede`: o órgão é daqui);
- os do resto do Paraná e os nacionais cuja notícia cita Cascavel (`citado`: pode ser vaga ou prova aqui).

De cada um, a notícia dá os cargos com a escolaridade, a taxa e a data da prova. Os sites das bancas podem recusar robôs (a
FAFIPA recusa): aqui não se tenta passar por cima, e o edital fica para quem o lê no navegador.

O `material`, para estudar, junta as provas passadas dos mesmos cargos no mesmo órgão (só o endereço; o arquivo fica no PCI) e,
quando alguém já leu o edital, as explicações simples de `espelho/tools/concursos/materiais/*.json` ou do ramo
`cue-concursos` (um arquivo por concurso, achado pelo órgão e pela data da prova; formato no LEIA-ME de lá). Um material
torto fica de fora, com o motivo no log.

Uma notícia é relida depois de 3 dias ou quando o prazo muda. Notícia nova de um concurso conhecido guarda o `id` de antes,
para as escolhas feitas no app não se perderem.

Grava no ramo órfão `concursos` (commit único, nenhum segredo e nada sobre quem lê): `concursos/ultimo.json` (o que o app lê),
`concursos/indice.json` (as notícias e as provas já lidas) e `log.txt`. Se a fonte falhar ou mudar, sai `erro` e ficam os
concursos de antes que ainda estão no prazo.
