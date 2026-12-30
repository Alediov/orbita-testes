# Even3: os eventos online com certificado

Código em `rust/src/even3`, programa `even3 --dados <pasta do ramo eventos> [--data AAAA-MM-DD]`, workflow `even3.yml`.

## De onde vêm os eventos (descoberto em 03/11/2026)

- A busca do site (`/eventos?…`, POST em `/auxiliar/retornarlistaevento/`) manda um token do reCAPTCHA v3 a cada página e
  devolve a lista vazia quando a nota é baixa, que é o caso de qualquer navegador num servidor.
- Os JSONs estáticos (`static.even3.com/json/lista_de_eventos-*.json`) são só os destaques (~160 eventos).
- O sitemap (robots.txt → `/sitemap2/sitemap/`) tem `eventoindividual-futuros_NNN` com todos os eventos futuros (~8 mil,
  refeito todo dia às 06h UTC), e cada página traz no começo um JSON-LD (schema.org Event) com a data, o modo e os
  ingressos com a disponibilidade.

Por isso, a cada rodada:

1. lê o sitemap;
2. lê só o começo de cada página nova, vista há 7 dias ou perto da data, e guarda a data e o modo em `even3/indice.json`;
3. abre no Chrome (o que já vem na máquina do GitHub, sem janela, pelo protocolo de depuração) só as online que começam no
   dia pedido, e classifica pelo texto e pelo JSON-LD;
4. desde 27/12/2026 (pedido do Alediov), faz o mesmo com as online dos próximos 400 dias que têm ingresso aberto (saem em
   `proximos`) e com as que já passaram nos critérios e saíram da lista (`acompanhados`). `eventos` continua só o dia
   seguinte, e cada evento leva `novoEm`, o dia em que passou nos critérios pela 1ª vez.

## O que entra

Online, com inscrição aberta e certificado para o participante ("certificação ISO" e "certificado digital A1" não são).
Os de Odontologia vão marcados com o porquê: um termo forte no nome ou no resumo basta; no texto, só com repetição. O horário
de outro fuso vem para Brasília; sem horário na página, `inicio` e `fim` são "" (nunca nulos). Mais de uma semana de evento é
curso com encontros espalhados: vai em `vaiAte`, não em `dataFim`. O nome sai no padrão dos títulos do app (os mesmos casos
de `regras/src/nomes.rs`, no repositório do app).

## O que grava (ramo órfão `eventos`, commit único, nenhum segredo)

- `even3/<data>.json` (os últimos 14 dias) e `even3/ultimo.json`, a cópia que o app lê;
- `even3/vistos.json`: id → o dia em que passou pela 1ª vez ("" = já estava na 1ª busca com a novidade);
- `even3/indice.json`: o que poupa as leituras do dia seguinte;
- `log.txt`: o desta rodada em cima dos anteriores, até 800 linhas.

Se o Even3 bloquear ou mudar, o JSON sai com `erro` e o que deu para salvar.
