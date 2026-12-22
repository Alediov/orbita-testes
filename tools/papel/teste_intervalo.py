"""Testes do robô do intervalo (intervalo.py) e das contas do intervalo nos cartões, sem rede."""
from __future__ import annotations

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import cartoes as C  # noqa: E402
import intervalo as I  # noqa: E402

MIN = 60 * 1000
HORA = 60 * MIN
AGORA = 1795370400000  # 2026-11-22 18:00 UTC


def iso(ms):
    import datetime as dt
    return dt.datetime.fromtimestamp(ms / 1000, dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S+00:00")


def _jogo(ms, casa, fora, c1, c2, nar=None, gols=None, liga="eng"):
    return [ms, liga, casa, fora, c1, c2, c1, c2, None, nar, gols]


def teste_contas():
    robo = {"v": 1, "agora": AGORA, "cap": {
        "101": {"ms": AGORA - 50 * MIN, "liga": "eng", "c": "Arsenal", "f": "Chelsea", "ht": {"t": AGORA, "gols": [0, 0], "m": {
            "Total Cards": [["over", 1.5, 1.8], ["under", 1.5, 2.0]], "Home Team Total Cards": [["over", 1.5, 9.0]],
            "Over/Under Line": [["over", 0.5, 1.4]], "Total Corners": [["over", 7.5, 1.9]]}}},
        "102": {"ms": AGORA - 95 * MIN, "liga": "eng", "c": "Liverpool", "f": "Everton",
                "m75": {"t": AGORA, "min": 76, "gols": [1, 1], "m": {"Over/Under Line": [["over", 2.5, 2.1]]}}}}}
    est = {"jogos": {}}
    # 10 jogos de antes com 5 chutes no 1º tempo (a mediana) e os dois capturados
    for k in range(10):
        est["jogos"][f"x{k}"] = _jogo(AGORA - (20 + k) * HORA, f"T{k}", f"U{k}", 1, 1, gols=[1, 1, 0, 0, 3, 5])
    est["jogos"]["a"] = _jogo(AGORA - 50 * MIN, "Arsenal", "Chelsea", 0, 3, nar=[4, 5, 5, 4, 9, 10, 11, 9, 8],
                              gols=[0, 1, 1, 1, 4, 9])
    est["jogos"]["b"] = _jogo(AGORA - 95 * MIN, "Liverpool", "Everton", 1, 2, gols=[1, 1, 0, 1, 2, 6])
    C.contas_intervalo(est, robo)
    aps = est["int"]["ap"]
    assert {a["c"] for a in aps.values()} == {"cartL", "cart15", "escL", "esc35", "gol2t", "gol2tP", "fim75"}, aps
    a = {a["c"]: a for a in aps.values()}
    assert a["cart15"]["o"] == 1.8 and a["cart15"]["g"]             # 3 no 2º tempo
    assert a["cartL"]["o"] == 1.8 and a["escL"]["o"] == 1.9 and a["escL"]["g"]  # a linha principal: 7,5 e 9 no jogo
    assert C._linha_principal({"Total Cards": [["over", 3.5, 1.73], ["over", 2.5, 1.3], ["over", 4.0, 2.0]]}, C.RX_INT_CART) == (3.5, 1.73)
    assert a["esc35"]["o"] == 1.9 and a["esc35"]["g"]               # 4 no 1º: a linha 7,5; 5 no 2º
    assert a["gol2t"]["o"] == 1.4 and a["gol2t"]["g"] and a["gol2tP"]["g"]
    assert a["fim75"]["o"] == 2.1 and not a["fim75"]["g"]           # 1×1 aos 76', acabou 1×1
    # sem repetir na rodada seguinte
    C.contas_intervalo(est, robo)
    assert len(est["int"]["ap"]) == 7
    r = C.resumo_intervalo(est, robo)
    cs = {c["id"]: c for c in r["contas"]}
    assert r["capturas"] == 1 and r["m75"] == 1 and r["valor"] == 20
    assert cs["cart15"]["apostas"] == 1 and cs["cart15"]["lucro"] == 16.0 and cs["fim75"]["lucro"] == -20.0
    assert cs["cart25"]["apostas"] == 0 and cs["cart25"]["acerto"] is None
    assert cs["gol2t"]["ultimas"][0]["jogo"] == "Arsenal × Chelsea" and cs["gol2t"]["ultimas"][0]["ganhou"]
    assert ["Total Cards", 1] in r["mercados"]
    # o resumo dos cartões leva o bloco
    assert C.resumo(est, AGORA, robo)["intervalo"]["contas"]




# ------------------------------------------------------------------------------------ pela The Odds API (26/11/2026)
def _espn(jogos):
    """Um placar da ESPN: jogos = [(id, início, casa, fora, gols, estado, intervalo, período, relógio)]."""
    ev = []
    for i, ms, c, f, g, st, ht, per, rel in jogos:
        ev.append({"id": i, "date": iso(ms), "competitions": [{
            "status": {"displayClock": rel, "period": per,
                       "type": {"state": st, "name": "STATUS_HALFTIME" if ht else "STATUS_SECOND_HALF", "shortDetail": "HT" if ht else rel}},
            "competitors": [{"homeAway": "home", "score": str(g[0]), "team": {"displayName": c}},
                            {"homeAway": "away", "score": str(g[1]), "team": {"displayName": f}}]}]})
    return {"events": ev}


PLACAR = _espn([("901", AGORA - 55 * MIN, "Arsenal", "Chelsea", [0, 0], "in", True, 1, "45'"),
                 ("902", AGORA - 95 * MIN, "Liverpool", "Everton", [1, 1], "in", False, 2, "76'"),
                 ("903", AGORA - 95 * MIN, "Spurs", "Fulham", [2, 0], "in", False, 2, "76'")])


class FalsaTOA:
    def __init__(self, resto=400):
        self.pedidos, self.resto, self.urls = [], resto, []

    def json_url(self, url):
        self.urls.append(url)
        return PLACAR if "eng.1" in url else {"events": []}

    def theodds(self, caminho, **q):
        assert "apiKey" not in q
        self.pedidos.append((caminho, q))
        if caminho.endswith("/events"):
            return [{"id": "ev1", "commence_time": iso(AGORA - 55 * MIN), "home_team": "Arsenal", "away_team": "Chelsea"},
                    {"id": "ev2", "commence_time": iso(AGORA - 95 * MIN), "home_team": "Liverpool", "away_team": "Everton"}], self.resto, 0
        mks = q["markets"].split(",")
        self.resto -= len(mks)
        casas = [{"key": "betway", "markets": [{"key": "alternate_totals", "outcomes": [{"name": "Over", "point": 0.5, "price": 1.3}]}]},
                 {"key": "pinnacle", "markets": [
                     {"key": "alternate_totals_cards", "outcomes": [{"name": "Over", "point": 1.5, "price": 1.8}, {"name": "Under", "point": 1.5, "price": 2.0}]},
                     {"key": "alternate_totals", "outcomes": [{"name": "Over", "point": 0.5, "price": 1.4}, {"name": "Over", "point": 2.5, "price": 2.1}]}]},
                 {"key": "leovegas", "markets": [{"key": "alternate_totals_corners", "outcomes": [{"name": "Over", "point": 7.5, "price": 1.9}]}]}]
        return {"id": caminho.split("/")[4], "bookmakers": casas}, self.resto, len(mks)


def teste_robo_theodds():
    import theodds as T
    E, logs = {}, []
    cli = FalsaTOA()
    R = I.RoboTOA(E, cli, AGORA, logs.append)
    n = R.ao_vivo()
    assert n == 2, (n, logs)
    a, b = E["cap"]["e901"], E["cap"]["e902"]
    assert a["liga"] == "eng" and a["ht"]["gols"] == [0, 0] and a["fonte"] == "theodds"
    m = a["ht"]["m"]
    assert m["Cards Over/Under · pinnacle"] == [["over", 1.5, 1.8], ["under", 1.5, 2.0]], m
    assert list(m)[0].endswith("pinnacle")  # a Pinnacle antes das outras casas
    assert b["m75"]["min"] == 76 and b["m75"]["gols"] == [1, 1] and all("Goals" in k for k in b["m75"]["m"])
    assert "e903" not in E["cap"]  # 2 × 0 aos 76': não está empatado, não gasta
    odds = [q for c, q in cli.pedidos if c.endswith("/odds")]
    assert sorted(q["markets"] for q in odds) == ["alternate_totals", "alternate_totals_cards,alternate_totals_corners,alternate_totals"]
    assert set(R.saida()) == {"v", "agora", "cap"}
    assert R.X["uso"][R.hoje] == 4 and R.X["resto"] == 396
    # o Observatório lê como antes: cartões e escanteios pela 1ª casa que bate, a betway fica fora (o "away" no nome)
    assert C._odd_int(m, C.RX_INT_CART, 1.5) == 1.8 and C._odd_int(m, C.RX_INT_ESC, 7.5) == 1.9
    assert C._odd_int(m, C.RX_INT_GOL, 0.5) == 1.4
    # a 2ª volta não pede odds de novo
    pedidos = len(cli.pedidos)
    R2 = I.RoboTOA(E, cli, AGORA + 5 * MIN, logs.append)
    assert R2.ao_vivo() == 0 and len(cli.pedidos) == pedidos
    # o freio do mês e o do dia
    E2 = {"toa": {"resto": I.FOLGA_TOA + 1}}
    cli2 = FalsaTOA(resto=I.FOLGA_TOA + 1)
    I.RoboTOA(E2, cli2, AGORA, logs.append).ao_vivo()
    assert [c for c, _ in cli2.pedidos if c.endswith("/odds")] == ["/sports/soccer_epl/events/ev2/odds"], cli2.pedidos  # só o de 1 crédito
    E3 = {"toa": {"uso": {I.dia(AGORA): I.LIMITE_TOA_DIA}}}
    cli3 = FalsaTOA()
    I.RoboTOA(E3, cli3, AGORA, logs.append).ao_vivo()
    assert not cli3.pedidos
    # o saldo do mês passado não vale neste: volta a pedir
    E4 = {"toa": {"resto": 3, "mes": "2026-10"}}
    I.RoboTOA(E4, FalsaTOA(), AGORA, logs.append).ao_vivo()
    assert len(E4["cap"]) == 2 and E4["toa"]["resto"] == 396
    E4["toa"].update(resto=3, tent={})
    E4["cap"].clear()
    I.RoboTOA(E4, FalsaTOA(), AGORA, logs.append).ao_vivo()
    assert not E4["cap"]
    # a limpeza
    I.RoboTOA(E, cli, AGORA + 40 * 24 * HORA, logs.append).limpar()
    assert not E["cap"]
    # a leitura da ESPN
    j = T.espn(PLACAR)
    assert j[0]["ht"] and j[1]["min"] == 76 and j[1]["periodo"] == 2 and j[2]["gols"] == [2, 0]


if __name__ == "__main__":
    teste_contas()
    teste_robo_theodds()
    print("ok")
