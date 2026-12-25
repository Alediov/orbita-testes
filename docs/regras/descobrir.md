# descobrir

Canais parecidos para a antena de ideias (pedido do Alediov, 11/11/2026: "aumentar o leque", com uma busca bem
menos frequente, uma vez por semana). Só SUGERE: quem decide seguir é ele, pelo app (o botão Seguir grava o canal em
`config/ideias-canais.json`; Dispensar o põe em `dispensados`, e ele não volta).

De onde vêm os candidatos (só páginas públicas, sem chave e sem conta):
1. os canais em destaque dos canais seguidos (a aba "Canais" de cada um, `/@handle/channels`);
2. a busca do YouTube filtrada por canais (`/results?search_query=…&sp=EgIQAg%3D%3D`), com as buscas de cada canal
   seguido (`buscas` na config; sem elas, o `foco` e as 3 palavras mais típicas dos títulos dele) e as `buscas` gerais;
3. os @canais citados nas descrições dos vídeos que a antena já guardou.

Para cada candidato (até `MAX_CANDIDATOS`): o channel_id (pela página do @handle, se veio sem ele) e o feed RSS (os 15
últimos vídeos). A nota (0 a 100) soma: o quanto os títulos se parecem com os de algum canal seguido (cosseno das
palavras, pesadas pela raridade), a frequência (vídeos nos últimos 30 dias), se ainda posta (último vídeo) e por quantos
caminhos ele apareceu (destaque e citação valem mais que a busca). Fica de fora: quem não posta há 60 dias, quem não
parece escrever em português (`idiomas` da config, padrão só "pt"), os seguidos e os dispensados.

Saída: `sugestoes.json` na pasta `--dados` (o ramo `ideias`): {versao, em, proxima, buscas, fontes, canais: [{chave,
nome, handle, channel_id, url, nota, parecidoCom, parecenca, videos30, ultimo, inscritos, origens, motivo, titulos,
novo}], dispensados, erros}. Roda dentro do ideias.yml, só quando a última descoberta tem 7 dias ou mais (`--cada`).

O YouTube às vezes recusa os IPs do Actions: cada fonte que falha vai para `erros`, e a rodada segue com o resto.
