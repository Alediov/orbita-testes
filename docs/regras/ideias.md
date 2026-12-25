# ideias

Antena de ideias do Órbita: os vídeos novos dos canais de `config/ideias-canais.json`, com a transcrição em texto.

Pedido do Alediov (09/11/2026): achar cedo, nos canais que ele acompanha, as ideias que viram macros novas (faucets,
check-ins, airdrops que duram pouco) ou testes novos no papel. Este programa só COLETA (público, sem chave, sem conta):
a leitura e a classificação são da tarefa agendada do repositório privado (roteiro `gerador/IDEIAS.md` de lá), que lê
o ramo `ideias` daqui pelo raw.githubusercontent, sem token.

Saída (pasta `--dados`, que o workflow ideias.yml grava no ramo órfão `ideias` num commit único):
- `videos/<id>.json`: {canal, id, titulo, publicado, url, duracao, descricao, transcricao | null, idioma, fonte,
  motivoSemTranscricao, tentativas, visto, atualizado};
- `indice.json`: os canais (com o channel_id usado e se o feed respondeu), os vídeos (sem o texto; mais novo primeiro),
  as últimas rodadas e como cada método de transcrição se saiu;
- `log.txt`: o log desta rodada.

Descoberta: o feed RSS de cada canal (`/feeds/videos.xml?channel_id=…`, os 15 últimos); se o feed falhar, o
channel_id é procurado de novo na página do @handle. Na 1ª rodada de um canal (nenhum vídeo dele no índice) também a
lista dos últimos `--inicio` (30) envios pelo yt-dlp (`--flat-playlist` na playlist de envios "UU…", que inclui os
Shorts). Transcrição: legendas (automáticas ou não, pt e depois en) pelo yt-dlp; se falhar, pelo
youtube-transcript-api (os dois pela linha de comando). O YouTube às vezes bloqueia IPs de datacenter: o motivo vai para o vídeo e para o log, os
metadados ficam assim mesmo e o vídeo é tentado de novo nas rodadas seguintes (`MAX_TENTATIVAS`).

Além do YouTube (pedido do Alediov, 11/11/2026): os feeds RSS/Atom de blogs, newsletters e podcasts de `feeds` na
config ({chave, nome, url, tipo blog|newsletter|podcast, foco, palavras?, max?}). Cada item vira um registro igual ao
de vídeo (id "r" + 10 hex do link, `tipo` = o da fonte, `url` = o link do item) e o "texto" é o próprio conteúdo do
item (content:encoded > description > summary, sem HTML; nos podcasts, as notas do episódio): não há o que
transcrever. `palavras` (opcional) só deixa entrar os itens com uma delas no título ou no resumo (sites de notícia
postam dezenas por dia; o filtro de IA tem 30 pedidos por dia); `max` (padrão 5) itens novos por rodada por fonte.

Sites sem feed (pedido do Alediov, 14/12/2026): `sites` na config ({chave, nome, url, tipo, foco, canal?, max?,
ignorar?, padrao?}). A página `url` dá os links dos artigos (mesmo site, um só pedaço de caminho, fora os de `ignorar`
e os comuns como contato/sobre; ou os que casam com a regex `padrao`), na ordem da página; até `max` (padrão 4) artigos
novos são abertos por rodada. Artigo com vídeo do YouTube embutido completa o registro DO VÍDEO (canal = `canal`): o
texto do artigo vira a transcrição (fonte "site") e `site` guarda o link. Sem vídeo: registro como o dos blogs (id "s" +
10 hex do link, `tipo` = o da fonte).

Só biblioteca padrão; o yt-dlp e o youtube-transcript-api são opcionais (o workflow instala os dois).
