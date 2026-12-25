# perfis

Os canais acompanhados, com foto e números (pedido do Alediov, 10/12/2026: "ver quais são os canais do YouTube que
estão sendo acompanhados, com foto, nome e estatísticas de cada canal", na aba Ideias do Órbita 2.0).

Só páginas públicas, sem chave e sem conta (o mesmo caminho da antena):
- a página do canal (`/channel/UC…`): a foto (`channelMetadataRenderer.avatar`), a descrição e, no cabeçalho, os
  inscritos e o total de vídeos ("16,7 mil inscritos", "875 vídeos");
- o feed RSS (os 15 últimos vídeos): visualizações e curtidas de cada um (`media:statistics`, `media:starRating`),
  daí a média e a mediana recentes, o melhor vídeo e quantos por mês;
- o `indice.json` da antena (mesma pasta): quantos vídeos ela achou, quantos com transcrição, o último visto.

Guarda um histórico diário (inscritos e vídeos, até `DIAS_HISTORICO` dias) para mostrar o crescimento em 30 dias.
Roda dentro do ideias.yml, no máximo uma vez a cada `--cada` horas (padrão 20). O YouTube às vezes recusa os IPs do
Actions: o canal que falha fica com os números da vez anterior e o `erro`.

Saída: `canais.json` na pasta `--dados` (o ramo `ideias`): {versao, em, canais: [{chave, nome, handle, channel_id,
url, foto, descricao, foco, seguidoEm, sugerido, inscritos, videos, cresc30 {inscritos, videos, dias}, historico
[{dia, inscritos, videos}], recentes {n, viewsMedia, viewsMediana, curtidasMedia, porMes, ultimo, melhor {id, titulo,
views, url}}, antena {achados, comTranscricao, ultimoVisto}, atualizado, erro}]}.
