"""O robô do intervalo (pedido do Alediov, 22/11/2026): de 5 em 5 minutos (`intervalo.yml`), guarda as odds AO VIVO de
cartões, escanteios e gols quando um jogo dos campeonatos acompanhados chega ao intervalo (e de novo perto dos 75', para o
"gol no fim"). O placar, o intervalo e o minuto vêm da ESPN; as odds, da The Odds API (desde 26/11/2026, quando a
API-Football suspendeu a conta grátis). Só leitura: nenhuma aposta de verdade, nenhuma conta.

Saída no ramo órfão `intervalo`: `intervalo.json` {v, agora, cap {id: {ms, liga, c, f, ht {t, gols, m}, m75 {t, min,
gols, m}}}} (m = {mercado: [[texto, linha, odd]]}), `estado.json` e `log.txt`. Quem lê: o Observatório dos cartões (as
contas do intervalo).
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import sys
import time
from types import SimpleNamespace

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)

import odds  # noqa: E402
import theodds as T  # noqa: E402
from apostas import mesmo_time  # noqa: E402

VERSAO = 1

MIN = 60 * 1000
HORA = 60 * MIN
DIA = 24 * HORA
MIN_75 = (70, 86)            # o minuto do jogo que vale como "perto dos 75'"
GUARDA_CAP = 30 * DIA
LOG_LINHAS = 400
RX_CART = re.compile(r"card", re.I)
RX_ESC = re.compile(r"corner", re.I)
RX_GOL = re.compile(r"over/under line|match goals|over/under$|goals over/under", re.I)


def dia(ms):
    return dt.datetime.fromtimestamp(ms / 1000, dt.timezone.utc).date().isoformat()


def _placar(gols):
    return " × ".join("?" if g is None else str(g) for g in gols)


def _so_linhas(m):
    """Só os mais/menos com linha dos mercados de cartões, escanteios e gols (o resto não serve e pesa)."""
    out = {}
    for nome, vs in (m or {}).items():
        if not (RX_CART.search(nome) or RX_ESC.search(nome) or RX_GOL.search(nome)):
            continue
        xs = [[t, ln, o] for t, ln, o in vs if t in ("over", "under") and ln is not None]
        if xs:
            out[nome] = xs
    return out


# ------------------------------------------------------------------------------------ pela The Odds API (26/11/2026)
LIMITE_TOA_DIA = 14          # créditos por dia (500 por mês; sobra para a sonda e os imprevistos)
FOLGA_TOA = 25               # não pede se restarem menos créditos que isso no mês
AGENDA_CADA = 60 * MIN       # a agenda de cada campeonato (ESPN, grátis) quando nenhum jogo está rolando
JANELA_ESPN = (40, 125)      # minutos depois do início em que a ESPN é olhada a cada volta
TENT_TOA = 3


class Fonte:
    """As duas fontes do robô: os placares da ESPN e a The Odds API (a chave só existe dentro do cliente dela)."""

    def __init__(self, chave):
        self.json_url, self.theodds = odds.Cliente().json_url, T.Cliente(chave).theodds


class RoboTOA:
    """O robô do intervalo pela The Odds API: o placar, o intervalo e o minuto pela ESPN (grátis, a cada volta só dos
    campeonatos com jogo rolando) e, no intervalo e perto dos 75' (só empatado), as odds ao vivo do jogo (cartões,
    escanteios e gols) pelas odds do evento. Mesma saída (`cap`) que o Observatório já lê."""

    def __init__(self, E, cli, agora, log):
        self.E, self.cli, self.agora, self.log, self.gastos = E, cli, agora, log, 0
        E.setdefault("cap", {})
        for k in ("dias", "theo", "uso", "fech", "tent", "resto", "restoDia", "viuAoVivo"):  # sobras da API-Football
            E.pop(k, None)
        X = E.setdefault("toa", {})
        for k in ("agenda", "ev", "tent"):
            X.setdefault(k, {})
        self.hoje = dia(agora)
        X["uso"] = {self.hoje: int((X.get("uso") or {}).get(self.hoje, 0))}
        if X.get("mes") != self.hoje[:7]:   # os créditos voltam no dia 1º: o que restava no mês passado não vale mais
            X["resto"] = None if X.get("mes") else X.get("resto")
            X["mes"] = self.hoje[:7]
        self.X = X

    def creditos(self, n):
        X = self.X
        return X["uso"][self.hoje] + n <= LIMITE_TOA_DIA and (X.get("resto") is None or X["resto"] - n >= FOLGA_TOA)

    def pedir(self, caminho, **q):
        X = self.X
        try:
            r, resto, gastou = self.cli.theodds(caminho, **q)
        except Exception as e:  # noqa: BLE001
            self.log(f"The Odds API, erro em {caminho.split('/odds')[0]}: {e}")
            return None
        if gastou is None and resto is not None and X.get("resto") is not None:
            gastou = max(0, X["resto"] - resto)
        if resto is not None:
            X["resto"] = resto
        X["uso"][self.hoje] += gastou or 0
        self.gastos += gastou or 0
        return r

    def restam(self):
        return "não sei quantos" if self.X.get("resto") is None else self.X["resto"]

    def agenda(self, liga):
        """Os jogos de hoje e de ontem (UTC) do campeonato pela ESPN; refeita a cada volta se algum está rolando."""
        X = self.X
        cod = T.LIGAS[liga][1]
        a = X["agenda"].get(liga) or {}
        rolando = any(JANELA_ESPN[0] <= (self.agora - j["ms"]) / MIN <= JANELA_ESPN[1] for j in a.get("j") or [] if j.get("ms"))
        if a and not rolando and self.agora - int(a.get("em") or 0) < AGENDA_CADA:
            return a.get("j") or []
        js = {}
        for d in sorted({dia(self.agora - 6 * HORA), self.hoje}):
            try:
                for j in T.espn(self.cli.json_url(T.URL_ESPN.format(liga=cod, dia=d.replace("-", "")))):
                    if j.get("ms"):
                        js[j["id"]] = j
            except Exception as e:  # noqa: BLE001
                self.log(f"ESPN {cod} {d}: {str(e)[:120]}")
                return a.get("j") or []
        j = sorted(js.values(), key=lambda x: x["ms"])
        X["agenda"][liga] = {"em": self.agora, "j": j}
        return j

    def evento(self, liga, j):
        """O evento da The Odds API do jogo da ESPN (pela lista grátis de eventos), ou None."""
        X = self.X
        esporte = T.LIGAS[liga][0]
        ev = X["ev"].get(esporte) or {}

        def achar(lista):
            return next((e for e in lista if abs(e["ms"] - j["ms"]) <= 3 * HORA and mesmo_time(e["casa"], j["casa"])
                         and mesmo_time(e["fora"], j["fora"])), None)
        e = achar(ev.get("l") or [])
        if e or self.agora - int(ev.get("em") or 0) < 5 * MIN:
            return e
        r = self.pedir(f"/sports/{esporte}/events")
        if r is None:
            return None
        lista = T.eventos(r)
        X["ev"][esporte] = {"em": self.agora, "l": lista}
        e = achar(lista)
        if not e:
            self.log(f"sem o evento da The Odds API de {j['casa']} × {j['fora']} ({len(lista)} eventos em {esporte})")
        return e

    def odds(self, liga, e, mercados):
        r = self.pedir(f"/sports/{T.LIGAS[liga][0]}/events/{e['id']}/odds", regions="eu",
                       markets=",".join(mercados), oddsFormat="decimal")
        if r is None:
            return None
        m = T.linhas(r)
        if not self.X.get("viu"):
            casas = sorted({b.get("key") for b in (r or {}).get("bookmakers") or []}) if isinstance(r, dict) else []
            self.log(f"The Odds API ao vivo, 1ª resposta: casas {casas[:12]}, mercados {sorted(m)[:12]}")
            self.X["viu"] = True
        return m

    def ao_vivo(self):
        E, X = self.E, self.X
        n = 0
        vivos = set()
        for liga in T.LIGAS:
            for j in self.agenda(liga):
                mins = (self.agora - j["ms"]) / MIN
                if not (JANELA_ESPN[0] <= mins <= JANELA_ESPN[1]) or (j.get("st") != "in" and not j.get("ht")):
                    continue
                k = "e" + j["id"]
                vivos.add(k)
                c = E["cap"].get(k) or {}
                fase = None
                if j.get("ht") and "ht" not in c:
                    fase = "ht"
                elif (j.get("periodo") == 2 and j.get("min") and MIN_75[0] <= j["min"] <= MIN_75[1] and "m75" not in c
                      and None not in j["gols"] and j["gols"][0] == j["gols"][1]):
                    fase = "m75"
                if not fase or X["tent"].get(f"{k}:{fase}", 0) >= TENT_TOA:
                    continue
                mercados = (["alternate_totals_cards", "alternate_totals_corners"]
                            + (["alternate_totals"] if j["gols"] == [0, 0] else [])) if fase == "ht" else ["alternate_totals"]
                if not self.creditos(len(mercados)):
                    if X.get("avisou") != self.hoje:
                        self.log(f"sem créditos para {j['casa']} × {j['fora']} ({X['uso'][self.hoje]} hoje, restam {self.restam()})")
                        X["avisou"] = self.hoje
                    continue
                X["tent"][f"{k}:{fase}"] = X["tent"].get(f"{k}:{fase}", 0) + 1
                e = self.evento(liga, j)
                m = self.odds(liga, e, mercados) if e else None
                if not m:
                    continue
                c = E["cap"].setdefault(k, {"ms": j["ms"], "liga": liga, "c": j["casa"], "f": j["fora"], "fonte": "theodds"})
                if fase == "ht":
                    c["ht"] = {"t": self.agora, "gols": j["gols"], "m": _so_linhas(m)}
                    self.log(f"intervalo: {j['casa']} × {j['fora']} ({_placar(j['gols'])}), {len(c['ht']['m'])} mercados")
                else:
                    c["m75"] = {"t": self.agora, "min": j["min"], "gols": j["gols"],
                                "m": {k2: v for k2, v in _so_linhas(m).items() if RX_GOL.search(k2)}}
                    self.log(f"75': {j['casa']} × {j['fora']} ({_placar(j['gols'])}, {j['min']}')")
                n += 1
        X["tent"] = {k: v for k, v in X["tent"].items() if k.split(":")[0] in vivos}
        return n

    def limpar(self):
        E = self.E
        E["cap"] = {k: c for k, c in E["cap"].items() if c["ms"] >= self.agora - GUARDA_CAP}

    def saida(self):
        return {"v": 1, "agora": self.agora, "cap": self.E["cap"]}


def rodar(ctx):
    """Uma volta. `ctx`: est (o estado, mudado no lugar), cli (a `Fonte`), agora e log. Devolve o intervalo.json."""
    R = RoboTOA(ctx.est, ctx.cli, ctx.agora, ctx.log)
    n = R.ao_vivo()
    R.limpar()
    if n or R.gastos:
        ctx.log(f"rodada: {n} capturas, {R.X['uso'][R.hoje]} créditos hoje, restam {R.restam()} na The Odds API")
    return R.saida()


def ler(caminho, padrao):
    try:
        with open(caminho, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return padrao


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dados", required=True)
    ap.add_argument("--rust", help="o programa `forma`: a volta roda nele (docs/plano-rust.md)")
    a = ap.parse_args()
    chave = (os.environ.get("ODDSAPI_KEY") or "").strip()
    os.makedirs(a.dados, exist_ok=True)
    linhas = []
    agora = int(time.time() * 1000)

    def log(x):
        s = f"{dt.datetime.now(dt.timezone.utc):%Y-%m-%d %H:%M} {x}"
        print(s)
        linhas.append(s)
    E = ler(os.path.join(a.dados, "estado.json"), {})
    if not chave:
        log("sem a chave ODDSAPI_KEY")
        return 0
    ctx = SimpleNamespace(est=E, antigo=None, cli=Fonte(chave), agora=agora, exemplo=False, ref={"cdi": {}, "btc": {}},
                          restante=lambda: 240.0, log=log)
    if a.rust:
        import papel
        saida = papel.rodar_no_rust([a.rust, "rodar"], "intervalo", sys.modules[__name__], ctx)
    else:
        saida = rodar(ctx)
    with open(os.path.join(a.dados, "estado.json"), "w", encoding="utf-8") as f:
        json.dump(ctx.est, f, ensure_ascii=False, separators=(",", ":"))
    with open(os.path.join(a.dados, "intervalo.json"), "w", encoding="utf-8") as f:
        json.dump(saida, f, ensure_ascii=False, separators=(",", ":"))
    velho = []
    try:
        with open(os.path.join(a.dados, "log.txt"), encoding="utf-8") as f:
            velho = f.read().splitlines()
    except OSError:
        pass
    with open(os.path.join(a.dados, "log.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join((velho + linhas)[-LOG_LINHAS:]) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
