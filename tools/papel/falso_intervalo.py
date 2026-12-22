"""As fontes do robô do intervalo (intervalo.py) no futebol de mentira (falso_apostas.py), sem rede: os placares da ESPN
com o jogo rolando (o minuto, o intervalo, os gols de cada hora) e a The Odds API (os eventos, as odds ao vivo e os
créditos). Uma parte dos pedidos falha, sempre os mesmos (sorteio com semente)."""
from __future__ import annotations

import datetime as dt
import random

import falso_apostas as FA
import odds
import theodds as T

MIN = 60_000
HORA = 60 * MIN
DIA = 24 * HORA


def no_minuto(j, agora):
    """(estado, no intervalo?, período, relógio, gols) de um jogo do mundo de mentira em `agora`."""
    m = (agora - j["inicio"]) / MIN
    if m < 0:
        return "pre", False, 0, "0'", [0, 0]
    if m >= 110:
        return "post", False, 2, "90'", j["placar"]
    if m < 47:
        periodo, minuto = 1, min(45, int(m) + 1)
    else:
        periodo, minuto = (1, 45) if m < 62 else (2, min(90, int(m) - 62 + 46))
    ids, gols = {FA.id_time(j["casa"]): 0, FA.id_time(j["fora"]): 1}, [0, 0]
    for e in FA.resumo_espn(j).get("keyEvents") or []:
        if e.get("scoringPlay") and e["clock"]["value"] // 60 <= minuto:
            gols[ids[e["team"]["id"]]] += 1
    return "in", 47 <= m < 62, periodo, f"{minuto}'", gols


class Fonte:
    """`json_url` e `theodds`, como a `Fonte` do robô."""

    def __init__(self, chance=0.0, resto=500, diz_o_gasto=True):
        self.futebol, self.agora = FA.Futebol(), 0
        self.chance, self.resto, self.diz_o_gasto, self.sorte = chance, resto, diz_o_gasto, random.Random(22)

    def _talvez(self, nome):
        if self.sorte.random() < self.chance:
            raise odds.Erro(f"HTTP 503 em {nome}", 503)

    def json_url(self, url):
        self._talvez("ESPN")
        cod, dia = url.split("/soccer/")[1].split("/scoreboard?dates=")
        liga = FA.ESPN_COD.get(cod)
        if not liga:
            return {"events": []}
        ini = int(dt.datetime.strptime(dia, "%Y%m%d").replace(tzinfo=dt.timezone.utc).timestamp() * 1000)
        evs = []
        for j in self.futebol.entre(liga, ini, ini + DIA - 1):
            st, ht, periodo, relogio, gols = no_minuto(j, self.agora)
            lados = [{"homeAway": h, "score": None if self.sorte.random() < self.chance / 4 else str(g),
                      "team": {"displayName": FA.ESPN.get(j[k], j[k])}} for h, k, g in zip(("home", "away"), ("casa", "fora"), gols)]
            tipo = {"state": st, "name": "STATUS_HALFTIME" if ht else "STATUS_X", "shortDetail": "HT" if ht else relogio}
            evs.append({"id": j["id"], "date": FA._iso(j["inicio"]), "competitions": [
                {"status": {"displayClock": relogio, "period": periodo, "type": tipo}, "competitors": lados}]})
        return {"events": evs}

    def theodds(self, caminho, **q):
        self._talvez("The Odds API")
        partes = caminho.split("/")
        liga = next(k for k, v in T.LIGAS.items() if v[0] == partes[2])
        if partes[-1] == "events":
            jogos = self.futebol.entre(liga, self.agora - 3 * HORA, self.agora + 5 * DIA) if liga in FA.LIGAS else []
            return [{"id": j["id"], "commence_time": FA._iso(j["inicio"]), "home_team": j["casa"], "away_team": j["fora"]}
                    for j in jogos if FA.semente(j["id"]) % 9], self.resto, 0 if self.diz_o_gasto else None
        r = random.Random(FA.semente(caminho, q["markets"]))
        casas, voltaram = [], set()
        for casa in ("betway", "leovegas", "pinnacle", "betfair", "betway"):
            mercados = []
            for m in q["markets"].split(","):
                if r.random() < 0.45:
                    continue
                voltaram.add(m)
                linhas = [r.randint(0, 9) + 0.5 for _ in range(3)] + [r.randint(1, 5)]
                mercados.append({"key": m, "outcomes": [
                    {"name": lado, "point": ln, "price": round(r.uniform(1.0, 4), 2)} for ln in linhas for lado in ("Over", "Under")]
                    + [{"name": "Exactly", "point": 2, "price": 7}, {"name": "Over", "price": 2}]})
            casas.append({"key": casa, "markets": mercados + [{"key": "h2h", "outcomes": []}]})
        self.resto -= len(voltaram)
        return {"id": partes[4], "bookmakers": casas}, self.resto, len(voltaram) if self.diz_o_gasto else None
