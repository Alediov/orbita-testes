# odds

Cliente HTTP pequeno das apostas no papel (docs/regras/apostas.md). Só biblioteca padrão, só leitura.

Três fontes gratuitas:

- football-data.co.uk: planilhas CSV com resultados e odds de fechamento e de antes do jogo (sem chave);
- OddsPapi v4 (https://api.oddspapi.io/v4): odds ao vivo e o histórico delas; plano GRATUITO com chave (sem cartão),
  ~250 pedidos por mês. A chave vem SÓ da variável de ambiente ODDSPAPI_KEY (o workflow passa o segredo do
  repositório): nunca vai para arquivo, log ou mensagem de erro (os erros citam só o caminho, sem a consulta);
- o placar público da ESPN (site.api.espn.com, sem chave), para conferir resultados.

`pedidos` conta todas as tentativas; `contagem` separa por tipo ("csv", "oddspapi", "espn"). Na OddsPapi cada
tentativa conta no limite do mês, por isso lá as novas tentativas são poucas.
