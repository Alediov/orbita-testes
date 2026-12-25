# cartoes

Observatório dos cartões no intervalo (pedido do Alediov, 21/11/2026, pela planilha de apostas dele de agosto: os
"Over cartões no intervalo" deram 7 de 7). SÓ OBSERVAÇÃO: não há odds gratuitas de cartões, então nenhuma conta aposta.

O método dele (o prompt "Cartões" do AI Studio): apostar em mais cartões no 2º tempo, no intervalo, só nos jogos em que
o 1º tempo terminou SEM cartão. Aqui se mede, nos jogos de verdade, com que frequência isso acontece:

- dos jogos terminados nos campeonatos que o prompt aceita, os que tiveram 0 cartão no 1º tempo;
- desses, em quantos o 2º tempo teve mais de 1,5, 2,5 e 3,5 cartões (a taxa, o intervalo de Wilson de 95% e a odd
  justa = 1 ÷ taxa: se a casa paga mais que ela no intervalo, o método tem valor);
- o mesmo em todos os jogos (sem a condição), para ver se o "0 no 1º tempo" muda alguma coisa;
- por campeonato e os times com mais cartões por jogo.

Fonte: o placar público da ESPN (sem chave), o mesmo das apostas: a lista de jogos do dia de cada campeonato e, de cada
jogo terminado, os lances (`keyEvents` do resumo do jogo: tipo, minuto, período e time). Cada cartão conta 1 (o 2º
amarelo e o vermelho que vem com ele contam 2, como a ESPN registra). Prorrogação não conta. Os nomes dos campos foram
escritos sem acesso à ESPN daqui: a 1ª rodada registra no log a estrutura de um lance para conferir.

O árbitro (22/11/2026): o resumo da ESPN de verdade NÃO traz a arbitragem (o `gameInfo` só tem o estádio e o público).
Outras fontes, todas gratuitas, preenchem o nome (`completar_arbitros`, a ordem abaixo):
1. a API "core" da ESPN (`/events/<id>/competitions/<id>/officials`), sem chave: tentada nos jogos novos; se 12 jogos
   seguidos não trazem ninguém, para por 14 dias (o log diz);
2. as planilhas do football-data.co.uk (sem chave): `Referee` e os cartões (HY, AY, HR, AR) da Premier League, 1×/dia,
   a temporada atual e a anterior; servem também de HISTÓRICO do árbitro (`arb.hist`: a média dele vem só dos jogos de
   antes, sem contar duas vezes o mesmo jogo);
3. a football-data.org (chave grátis no segredo `FOOTBALLDATA_KEY`, cabeçalho `X-Auth-Token`; 10 pedidos por minuto):
   `referees` dos jogos do Brasileirão A e das ligas grandes da Europa, até 10 dias por pedido;
A chave só por variável de ambiente (papel.yml), nunca em arquivo, URL ou log. (A API-Football, a 4ª fonte, suspendeu a conta em
26/11/2026.) O casamento com os jogos da ESPN é pela
data (±36 h) e pelos dois times (`apostas.mesmo_time`); o nome vira uma chave "inicial + sobrenome" (`chave_arbitro`),
porque a planilha escreve "A Taylor" e as APIs "Anthony Taylor".

Escanteios, faltas e chutes (22/11/2026, pedido do Alediov; também SÓ OBSERVAÇÃO, sem odds grátis de escanteio): do
MESMO resumo do jogo (nenhum pedido a mais), a narração lance a lance (`commentary`: "Corner, …", "Foul by …",
"Attempt …", com o minuto) separa cada tempo, e as estatísticas (`boxscore.teams[].statistics`, `wonCorners`) dão o
total de escanteios de cada time. Guardado na 10ª posição do jogo: [esc. 1º tempo, esc. 2º, esc. casa, esc. fora,
esc. total, faltas 1º, faltas 2º, chutes 1º, chutes 2º] (None no que a ESPN não trouxe). As planilhas do football-data
das 5 ligas grandes (HC e AC, o jogo inteiro, 2 temporadas, 1×/dia) dão o histórico de cada liga. As faltas do 1º tempo
entram nos cartões (o recorte "0 cartão e muitas faltas no 1º tempo"). Os nomes dos campos foram escritos sem acesso à
ESPN daqui: a 1ª rodada registra a estrutura de um item da narração e das estatísticas.

Gols no intervalo e no fim (22/11/2026, pedido do Alediov): pelos gols dos lances (`keyEvents`, `scoringPlay`) e pelos
chutes da narração, a 11ª posição do jogo: [gols 1º, gols 2º, gols depois dos 75', empatado aos 75' (1/0), chutes
entre 60' e 75', chutes 1º] (None se os gols dos lances não batem com o placar final do resumo). Mede: depois de 0×0 no
intervalo, o gol no 2º tempo (com mais ou menos chutes no 1º que a mediana dos jogos) e, empatado aos 75', o gol depois
(com mais ou menos chutes entre 60' e 75').

As contas do intervalo (22/11/2026, pedido do Alediov): o robô do intervalo (`intervalo.md`) guarda as odds AO VIVO da
API-Football no intervalo e perto dos 75'; aqui cada método vira uma conta no papel de R$ 20 por aposta, na odd que a
casa pagava naquela hora, liquidada pelo que a ESPN conta do jogo: mais cartões que a linha principal da casa e mais de 1,5 e
2,5 cartões no 2º tempo depois de 0 no 1º, mais escanteios que a linha principal, mais de 3,5 escanteios no 2º tempo (a linha do jogo = os do 1º + 3,5), gol no 2º tempo depois do 0×0 (e só com
mais chutes no 1º que a mediana dos jogos de antes) e gol depois dos 75' com o jogo empatado.
