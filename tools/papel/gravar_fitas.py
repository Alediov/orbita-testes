"""Grava as fitas (fita.py) de muitas rodadas no mercado de mentira, para conferir a reescrita em Rust
(docs/plano-rust.md): rodadas seguidas, com cofres fixados e tirados, buracos de dias, falhas de rede sorteadas, preços
e taxas extremos, pouco tempo e a população inteira da Evolução. Sem rede.

Uso: python3 tools/papel/gravar_fitas.py <pasta> <forma> [cenário]…   → <pasta>/<cenário>/<nnn>/<forma>.json.gz
"""
from __future__ import annotations

import datetime as dt
import json
import os
import random
import shutil
import sys
import tempfile
import time
from types import SimpleNamespace

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import papel  # noqa: E402  (põe tools/mercado no caminho)
import cofres  # noqa: E402
import falso  # noqa: E402
import falso_apostas as FA  # noqa: E402
import falso_cofres as FC  # noqa: E402
import falso_intervalo  # noqa: E402
import fita as FITA  # noqa: E402
import hl  # noqa: E402
import intervalo  # noqa: E402
import odds  # noqa: E402
import pools as PL  # noqa: E402
import rede  # noqa: E402

HORA, DIA = falso.HORA, falso.DIA


def antes_do_mundo(moeda, ini, velas, passo):
    """As velas de `passo` em `passo` desde `ini` até a 1ª que existe: um passeio sorteado, de trás para a frente, com
    tombos."""
    sorte, preco, t, out = random.Random(moeda), float(velas[0]["o"]), int(velas[0]["t"]) - passo, []
    oscila, tomba = 0.035 * (passo / DIA) ** 0.5, 0.015 * passo / DIA
    while t >= ini:
        fecha, preco = preco, preco / (1 + sorte.gauss(0, oscila) - (0.2 if sorte.random() < tomba else 0))
        minima = min(preco, fecha) * (1 - abs(sorte.gauss(0, 0.02)))
        out.append({**velas[0], "t": t, "o": f"{preco:.6g}", "c": f"{fecha:.6g}", "l": f"{minima:.6g}",
                    "h": f"{max(preco, fecha) * 1.01:.6g}"})
        t -= passo
    return out[::-1] + velas


class ComFalhas(falso.ClientePapelFalso):
    """O cliente de mentira em que uma parte dos pedidos falha, sempre os mesmos (sorteio com semente)."""
    chance, sorte = 0.0, random.Random(22)
    gasto = 0   # segundos que os pedidos das memecoins teriam demorado
    extremos, longo = False, None   # `longo`: o tamanho das velas que existem também antes do mundo de mentira

    def _talvez(self, nome, erro=hl.Erro):
        if self.sorte.random() < self.chance:
            raise erro(f"{nome}: falha de mentira")

    def cofre(self, *a, **k):
        self._talvez("cofre")
        return super().cofre(*a, **k)

    def cofres(self):
        self._talvez("cofres")
        return super().cofres()

    def execucoes_entre(self, *a, **k):
        self._talvez("execuções")
        return super().execucoes_entre(*a, **k)

    def velas(self, *a, **k):
        self._talvez("velas")
        out = super().velas(*a, **k)
        if self.longo == a[1] and out:
            out = antes_do_mundo(a[0], a[2], out, DIA if a[1] == "1d" else HORA)
        if not self.extremos:
            return out
        if a[0] == "@107" and self.agora // DIA % 3 == 0:
            return []
        for c in out:   # disparadas e tombos que liquidam o vendido e o comprado (de 1× e de 3×) e voltam na mesma vela
            h = int(c["t"]) // HORA
            c["h"] = f"{float(c['h']) * (2.2 if h % 397 == 0 else 1.45 if h % 151 == 0 else 1):.6g}"
            c["l"] = f"{float(c['l']) * (0.4 if h % 499 == 0 else 0.7 if h % 211 == 0 else 1):.6g}"
        return [c for c in out if int(c["t"]) // HORA % 50 not in (3, 4)]

    def financiamento(self, *a, **k):
        self._talvez("financiamento")
        out = super().financiamento(*a, **k)
        for x in out if self.extremos else ():   # 8 de cada 20 dias pagando muito (o vendido perde)
            if int(x["time"]) // DIA % 20 < 8:
                x["fundingRate"] = f"{float(x['fundingRate']) - 0.00006:.8f}"
        return out

    def meta_e_contextos(self):
        self._talvez("contextos")
        return super().meta_e_contextos()

    def spot_meta_e_contextos(self):
        self._talvez("pares")
        return super().spot_meta_e_contextos()

    def funding_previsto(self):
        self._talvez("previsto")
        return super().funding_previsto()

    def aave(self, consulta):
        self._talvez("aave")
        r = super().aave(consulta)
        for x in r.get("borrowAPYHistory", ()) if self.extremos else ():   # o juro dispara por semanas (liquida o laço)
            if dt.date.fromisoformat(x["date"][:10]).toordinal() % 60 < 25:
                x["avgRate"]["value"] = f"{min(1.4, float(x['avgRate']['value']) * 40):.24f}"
        return r

    def deribit(self, metodo, **k):
        self._talvez("deribit")
        r = super().deribit(metodo, **k)
        if not self.extremos:
            return r
        semana = self.agora // (7 * DIA)
        if metodo == "get_book_summary_by_currency":   # uma cadeia com buracos e nomes que não são opções
            r = [x for i, x in enumerate(r) if (i + semana) % 5]
            r.append({"instrument_name": f"{k['currency']}-31FEB26-1000-P", "mark_price": 0.1})
            for i, x in enumerate(r):
                for j, campo in enumerate(("estimated_delivery_price", "mark_iv", "ask_price", "mark_price",
                                           "underlying_price", "bid_price")):
                    if (i * 7 + j * 3 + semana) % 23 == 0:
                        x[campo] = None
        elif metodo == "get_volatility_index_data":   # sem o DVOL, muito caro ou muito barato
            fator = (0, 1, 1.9, 0.4)[semana % 4]
            r["data"] = [[x[0]] + [v * fator for v in x[1:]] for x in r["data"]] if fator else []
        elif metodo == "get_delivery_prices" and semana % 2:
            r["data"] = r["data"][3:]
        elif metodo == "get_index_price" and semana % 3 == 0:
            r["index_price"] = None
        return r

    def morpho(self, *a):
        self._talvez("morpho")
        return super().morpho(*a)

    def llama(self, *a):
        self._talvez("llama")
        return super().llama(*a)

    def rpc(self, *a, **k):
        self._talvez("rpc")
        if not self.extremos:
            return super().rpc(*a, **k)
        metodo, params = a
        semana, dados = self.agora // (7 * DIA), (params or [{}])[0]
        topo = self._bloco_de(self.agora)
        if metodo == "eth_getLogs" and int(dados["fromBlock"], 16) < topo - 27 * PL.BLOCOS_DIA:
            raise rede.Erro("RPC eth_getLogs: Archive requests require a personal token", 403, -32000)
        if metodo == "eth_call" and dados["data"][:10] == PL.SEL_FIM and semana % 2:   # a emissão do gauge acabou
            return hex(int(self.agora / 1000) - 5 * 86400)
        if metodo == "eth_call" and dados["data"][:10] in (PL.SEL_STAKED, PL.SEL_UNSTAKED) and semana % 3 == 0:
            raise rede.Erro("RPC eth_call: execution reverted", codigo=3)
        return super().rpc(*a, **k)

    def _usd(self, sim, b):
        """Nos extremos, o ether e o bitcoin despencam e disparam por dias (saem até das faixas largas)."""
        p, dia = super()._usd(sim, b), self._t_de(b) // DIA
        if not self.extremos or sim not in ("WETH", "cbBTC"):
            return p
        return p * ((1, 1, 0.82, 0.8, 0.8, 0.78, 1.1, 1.25)[dia % 8] if sim == "WETH" else (1, 0.93, 1.12)[dia % 3])

    def gecko(self, caminho):
        self.gasto += 9
        self._talvez("gecko", rede.Erro)
        dia = self.agora // DIA
        if self.extremos and "/networks/base/" in caminho and "/ohlcv/" in caminho:   # um pool que some, outro que despenca e volume que seca
            if dia % 9 == 4 and "a1a1" in caminho:
                raise rede.Erro("HTTP 404 em GeckoTerminal", 404)
            r = super().gecko(caminho)
            for v in r["data"]["attributes"]["ohlcv_list"]:
                d = v[0] // 86400
                v[4] *= 0.03 if d % 17 == 0 and "a6a6" in caminho else 1
            r["data"]["attributes"]["ohlcv_list"] = [
                v for v in r["data"]["attributes"]["ohlcv_list"] if (v[0] // 86400 + len(caminho)) % 11]
            return r
        r = super().gecko(caminho)
        if self.extremos and caminho.endswith("/info") and dia % 2:
            r["data"]["attributes"]["holders"] = None
        if self.extremos and caminho.endswith(PL.TOKENS["AERO"][0].lower()) and dia % 3:
            r["data"]["attributes"]["price_usd"] = None
        return r


    def texto(self, url, tipo="csv"):
        self._talvez(url, odds.Erro)
        out = super().texto(url, tipo)
        if not self.extremos or "/mmz4281/" not in url or "/E" not in url:
            return out
        linhas = out.splitlines()   # as inglesas com o árbitro e os cartões, e linhas com buracos
        linhas[0] += ",Referee,HY,AY,HR,AR"
        for i, x in enumerate(linhas[1:], 1):
            campos = x.split(",")
            if i % 31 == 0:
                campos[5 + i % 40] = ""
            linhas[i] = ",".join(campos) + ("" if i % 17 == 0 else f",{ARBITROS[i * i % 11]},{i % 4},{i % 5},{i % 7 == 0:d},0")
        return "\n".join(linhas) + "\n"

    def json_url(self, url, tipo="espn"):
        self._talvez("HTTP 503 em ESPN", odds.Erro)
        if not self.extremos:
            return super().json_url(url, tipo)
        if "sports.core.api.espn.com" in url:   # dois campeonatos sem ninguém, os outros com os endereços ou os nomes
            k = FA.semente(url) % 11
            if "/officials/" in url:
                return {"fullName": ARBITROS[k], "position": {"name": "Referee"}, "order": 1}
            if "bra.1" in url or "eng.1" in url:
                return {"count": 0, "items": []}
            if k % 2:
                return {"items": [{"displayName": ARBITROS[k], "position": {"name": "Referee"}}]}
            return {"items": [{"$ref": url.replace("https://", "http://") + "/1"}, {"$ref": url + "/2"}]}
        r = super().json_url(url, tipo)
        if "/summary" in url and FA.semente(url) % 5:   # como a ESPN de verdade: sem a arbitragem
            r.pop("gameInfo", None)
        for e in r.get("events", ()) if "/scoreboard" in url else ():   # prorrogação, pênaltis, adiados
            k, lados = FA.semente(e["id"]) % 13, e["competitions"][0]["competitors"]
            if k < 3 and e["status"]["type"]["completed"]:
                e["status"]["type"]["name"] = ("STATUS_FINAL_AET", "STATUS_FINAL_PEN", "STATUS_FULL_TIME")[k]
                for c in lados if k else ():
                    c["linescores"] = [{"value": 0.0}, {"displayValue": c["score"]}, {"value": 1.0}]
                    c["score"] = str(int(c["score"]) + 1)
            if k == 3:
                e["status"]["type"].update(completed=False, state="pre", name="STATUS_POSTPONED")
        return r

    def json_chave(self, url, tipo, cabecalho, chave):
        self._talvez("HTTP 503 em football-data.org", odds.Erro)
        dia = self.agora // DIA
        if self.extremos and dia % 13 == 5:
            raise odds.Erro("HTTP 403 em https://api.football-data.org/v4/matches", 403)
        ini, fim = (FA._data_param(url.split(k)[1][:10]) for k in ("dateFrom=", "dateTo="))
        jogos = [j for liga in ("bra", "eng", "esp", "ita", "ger", "fra") for j in self.futebol.entre(liga, ini, fim + DIA)]
        return {"matches": [{"utcDate": FA._iso(j["inicio"]), "homeTeam": {"name": j["casa"] + " FC"},
                             "awayTeam": {"shortName": j["fora"]}, "referees": [
                                 {"name": "Fulano", "type": "ASSISTANT_REFEREE_N1"},
                                 {"name": ARBITROS[FA.semente(j["id"]) % 11], "type": "REFEREE"}][:FA.semente(j["id"]) % 3]}
                            for j in jogos if j["inicio"] < self.agora]}

    def oddspapi(self, caminho, **params):
        self._talvez("HTTP 500 em OddsPapi", odds.Erro)
        r = super().oddspapi(caminho, **params)
        if not self.extremos or caminho != "/historical-odds":
            return r
        casas, k = r["bookmakers"], FA.semente(params["fixtureId"]) % 4
        if k == 1:   # a casa comum paga muito mais a partir do 2º preço: os gatilhos do Theo e as apostas de valor
            for casa, x in casas.items():
                for m in x.get("markets", {}).values() if casa != "pinnacle" else ():
                    for o in m["outcomes"].values():
                        for preco in o["players"]["0"][1:]:
                            preco["price"] = round(preco["price"] * 1.3, 2)
        if k == 0:   # sem uma das casas, ou com um mercado pela metade
            if self.agora // DIA % 2:
                casas.pop(next(iter(casas)))
            else:
                for c in casas.values():
                    c.get("markets", {}).get("101", {"outcomes": {}})["outcomes"].pop("102", None)
        return r


    # ------------------------------------------------------------------ os mercados de previsão
    def gamma(self, caminho):
        self._talvez("HTTP 503 em Gamma", rede.Erro)
        r = super().gamma(caminho)
        for m in r if self.extremos else ():   # o que a lista de verdade tem de estranho
            k, dia = int(m["id"]) % 23, self.agora // DIA
            if k == 1:   # ao contrário, em lista e com nomes de times
                for c in ("outcomes", "outcomePrices", "clobTokenIds"):
                    m[c] = json.loads(m[c])[::-1]
            elif k == 2:
                m.update(outcomes='["Time A", "Time B"]', events=[], groupItemTitle="Jogo", question=f"Alfa vs. Beta {m['id']}")
            elif k == 3 and m["closed"]:   # ainda em disputa, ou anulado
                m.update(umaResolutionStatus="disputed") if dia % 3 else m.update(outcomePrices='["0.5", "0.5"]')
            elif k == 4:
                m.update(outcomePrices=None, bestBid=None, endDate=None if dia % 2 else m["endDate"])
            elif k == 5:
                m.update(id=int(m["id"]), volumeNum=None, volume=str(m["volumeNum"]), tags=[{"label": "NBA"}, "Sports"],
                         category=None, question="Quem  vence?\n" + m["question"] * 3)
            elif k == 6:
                m.update(outcomes='["A", "B", "C"]')
            elif k == 7:
                m.update(events=[{"slug": "um-evento", "tags": [{"slug": "elections"}], "category": ""}], enableOrderBook=dia % 2 > 0)
            elif k == 8 and m["closed"]:   # muitos acabando no mesmo instante
                m["endDate"] = m["closedTime"] = m["endDate"][:10]
        return {"data": r} if self.extremos and self.agora // DIA % 5 == 0 else r

    def clob(self, caminho):
        self._talvez("HTTP 404 em CLOB", rede.Erro)
        r = super().clob(caminho)
        if self.extremos:   # livros em listas, vazios ou rasos
            k = int(r["asset_id"]) % 7
            r["asks"] = [[x["price"], x["size"]] for x in r["asks"]] if k < 3 else r["asks"][-1:] if k == 3 else r["asks"]
            if k == 4:
                del r["asks"]
        return r

    def pmdata(self, caminho):
        self._talvez("HTTP 500 em Data API", rede.Erro)
        semana = self.agora // (7 * DIA)
        self.pv_so_intervalo, self.pv_v2_chave = self.extremos and semana % 3 == 1, self.extremos and self.agora // DIA % 10 == 9
        if self.extremos and "prices-history" in caminho and FA.semente(caminho.split("&")[0]) % 29 == 0:
            raise rede.Erro("HTTP 422 em Data API de mentira")
        r = super().pmdata(caminho)
        if self.extremos and "/trades" in caminho and self.agora // DIA % 2:   # os nomes da v1
            nomes = {"proxy_wallet": "proxyWallet", "token_id": "asset", "condition_id": "conditionId", "outcome_index": "outcomeIndex"}
            r = [{nomes.get(k, k): v for k, v in x.items()} for x in (r if isinstance(r, list) else r["data"])]
        return r

    def kalshi(self, caminho):
        self._talvez("HTTP 503 em Kalshi", rede.Erro)
        r = super().kalshi(caminho)
        if self.extremos:   # em dólares, com o subtítulo, em duas páginas
            for i, m in enumerate(r["markets"]):
                m.update(yes_bid_dollars=f"{m.pop('yes_bid') / 100:.4f}", yes_ask_dollars=f"{m.pop('yes_ask') / 100:.4f}")
                m.update(yes_sub_title=("", "Yes", m["title"][:8].upper())[i % 3], subtitle="Sim")
            meio = len(r["markets"]) // 2
            return {"markets": r["markets"][meio:]} if "cursor=" in caminho else {"markets": r["markets"][:meio], "cursor": "a/b=="}
        return r

    def manifold(self, caminho):
        self._talvez("HTTP 500 em Manifold", rede.Erro)
        return super().manifold(caminho)

    # ------------------------------------------------------------------ as memecoins
    def pumpportal_ouvir(self, *a):
        self._talvez("PumpPortal", rede.Erro)
        r = super().pumpportal_ouvir(*a)
        for i, m in enumerate(r[1:] if self.extremos else ()):   # mensagens com buracos e a hora em segundos
            if i % 9 == 2:
                m["timestamp"] = m["_t"] / 1000
            elif i % 9 == 4:
                m.update(m.get("txType") and {"traderPublicKey": None}, uri=None)
            elif i % 9 == 6:
                del m["pool"], m["bondingCurveKey"]
            elif i % 9 == 8:
                m.update(vSolInBondingCurve=0) if i % 2 else m.update(uri="ipfs://" + m["uri"][-46:])
        if self.extremos:   # três já se formaram enquanto ouvíamos
            r += [{"txType": "migrate", "mint": m["mint"], "_t": m["_t"] + 60_000} for m in r[1:20:7]]
        return r

    def dexscreener(self, caminho):
        self._talvez("HTTP 429 em DexScreener", rede.Erro)
        r = super().dexscreener(caminho)
        if self.extremos:
            for i, p in enumerate(r):
                k = i % 13
                if k == 3:   # um pool da PumpSwap que não é o da graduação, e um em outra moeda
                    p.update(dexId="pumpswap", pairCreatedAt=None if i % 2 else p["pairCreatedAt"])
                elif k == 5:
                    p.update(priceNative=None, liquidity=None)
                elif k == 7:
                    p["priceNative"] = str(float(p["priceNative"]) * 3000)
            return {"pairs": r + r[:3] + [None]}
        return r

    def _gecko_memes(self, caminho):
        r = super()._gecko_memes(caminho)
        if self.extremos and "/ohlcv/" in caminho:
            lst, k = r["data"]["attributes"]["ohlcv_list"], FA.semente(caminho.split("/")[4]) % 11
            if k == 1:   # em outra unidade
                r["data"]["attributes"]["ohlcv_list"] = [x[:1] + [v * 1e6 for v in x[1:5]] for x in lst]
            elif k == 2:   # com buracos, repetidas e valores que faltam
                r["data"]["attributes"]["ohlcv_list"] = lst[::3] + lst[:4] + [[1, None, 1, 1, 1, 1], [2, 1]]
            elif k == 3:   # dispara (sai no alvo e passa dos 60 SOL)
                r["data"]["attributes"]["ohlcv_list"] = [x[:2] + [x[2] * 30, x[3]] + x[4:] if x[0] % 420 == 0 else x for x in lst]
        return r

    def rugcheck(self, mint):
        self._talvez("HTTP 429 em RugCheck", rede.Erro)
        r = super().rugcheck(mint)
        return r if not self.extremos else [r, {"risks": None}, {"risks": [None, {"level": "DANGER"}]}][FA.semente(mint) % 3]

    def jito(self):
        self._talvez("rede em Jito (gorjetas): timed out", rede.Erro)
        r = super().jito()
        return r if not self.extremos else (r[0], [], [{"landed_tips_50th_percentile": 0.002}])[self.agora // DIA % 3]

    def metadados(self, url):
        self._talvez("HTTP 504 em metadados (IPFS)", rede.Erro)
        if "pinata" in url and self.extremos and FA.semente(url) % 3:
            raise rede.Erro("HTTP 429 em metadados (IPFS)", 429)
        r = super().metadados(url)
        if self.extremos and FA.semente(url) % 5 == 0:
            return [r] if FA.semente(url) % 2 else {"name": "x", "extensions": {"telegram": "https://t.me/x"}}
        return r

    def solana(self, metodo, params):
        self.gasto += 1
        self._talvez("RPC " + metodo, rede.Erro)
        dia = self.agora // DIA
        if self.extremos and dia % 7 == 3 and metodo in rede.SOLANA_COM_INDICE:
            raise rede.Erro(f"RPC {metodo}: Indexed requests require a personal token", 403)
        r = super().solana(metodo, params)
        if not self.extremos or not r:
            return r
        k = FA.semente(json.dumps(params)) % 7
        if metodo == "getSignaturesForAddress":
            for i, x in enumerate(r):
                x["err"] = {"InstructionError": [2, "x"]} if i % 5 == 1 else None
            if k == 1:
                r[-1]["blockTime"] = None
        elif metodo == "getTransaction":
            if k == 2:
                r["transaction"]["message"]["accountKeys"] = [{"pubkey": x} for x in r["transaction"]["message"]["accountKeys"]]
            elif k == 3:
                r["meta"]["err"] = {"x": 1}
            elif k == 4:
                r["meta"].update(preTokenBalances=r["meta"]["postTokenBalances"], preBalances=None)
        elif metodo == "getTokenLargestAccounts" and k == 5:
            return {"value": []}
        elif metodo == "getRecentPrioritizationFees" and dia % 2:
            return []
        return r


ARBITROS = ["A Taylor", "M Oliver", "Anthony Taylor", "R. Claus", "Wilton Pereira Sampaio", "José María Sánchez",
            "S Attwell", "Çakır C.", "Raphael Claus Junior", "D O'Brien", "K Friend"]


def seguidas(n, passo=6 * HORA, de=0):
    return [de + k * passo for k in range(n)]


FIXOS = [FC.endereco(x) for x in ("Líder Tímido", "Montanha-russa", "Fantasma", "Vai Fechar")]
# cenário → (tempos desde A0, chance de falha, prazo em minutos, mercado de mentira, {rodada: os fixados desde ela})
CENARIOS = {
    "seguidas": (seguidas(110), 0.0, 20.0, True, {}),
    "fixados": (seguidas(60, 9 * HORA), 0.0, 20.0, True, {0: FIXOS[:2], 6: FIXOS, 20: FIXOS[1:3], 35: []}),
    "buracos": ([0, 6 * HORA, 5 * DIA, 5 * DIA + HORA, 14 * DIA, 15 * DIA, 26 * DIA, 27 * DIA], 0.0, 20.0, True, {}),
    "falhas": (seguidas(70, 9 * HORA), 0.12, 20.0, True, {3: FIXOS[:1]}),
    "pouco-tempo": (seguidas(30, 20 * HORA), 0.0, 4.0, True, {}),
    "extremos": (seguidas(60, 11 * HORA), 0.0, 20.0, True, {}),
    "sumico": ([0, 6 * HORA, 35 * DIA, 35 * DIA + 6 * HORA], 0.0, 20.0, True, {}),
    "sem-tempo": (seguidas(20, 20 * HORA), 0.0, 1.0, True, {}),
    "inteira": (seguidas(27, 24 * HORA), 0.0, 20.0, False, {}),
}
# o robô do intervalo: cenário → (dias, chance de falha, créditos no começo, a resposta diz quanto gastou?)
DO_INTERVALO = {"seguidas": (6, 0.0, 500, True), "falhas": (6, 0.15, 500, True), "sem-creditos": (12, 0.0, 60, False)}


def cdi():
    """Uma série de dias úteis até o meio do mundo de mentira (depois dela, vale a taxa ao ano)."""
    d, out = dt.date(2025, 9, 1), {}
    while d < dt.date(2026, 11, 5):
        if d.weekday() < 5:
            out[d.isoformat()] = 0.000551
        d += dt.timedelta(days=1)
    return out


def gravar(pasta, nome, forma):
    tempos, chance, prazo, exemplo, fixos = CENARIOS[nome]
    dados = tempfile.mkdtemp()
    arq = cofres.ARQ_FIXOS = os.path.join(dados, "fixos.json")
    papel.gravar_json(os.path.join(dados, "estado.json"), {"v": papel.V, "formas": {}, "ref": {"btc": {}, "cdi": cdi()}})
    cli, log = ComFalhas(), papel.Log(quieto=True)
    cli.extremos = nome == "extremos"
    relogio = papel.time
    if nome == "pouco-tempo" and forma == "memes":   # os pedidos demoram: as amostras são vistas aos pedaços
        prazo, papel.time = 20.0, SimpleNamespace(time=time.time, monotonic=lambda: time.monotonic() + cli.gasto)
    if nome == "pouco-tempo":   # as apostas sem a chave das odds: só o passado, os cartões e o ranking
        cli.chave = None
    os.environ["FOOTBALLDATA_KEY"] = "de mentira" if nome in ("extremos", "falhas", "fixados") else ""
    if nome in ("extremos", "falhas", "inteira"):   # a história que o mundo de mentira não tem
        cli.longo = {"looping": "1d", "opcoes": "1h"}.get(forma)
    try:
        for k, t in enumerate(tempos):
            if k in fixos:
                papel.gravar_json(arq, {"fixos": [{"endereco": a} for a in fixos[k]]})
            if forma == "pools" and nome == "extremos" and k == 20:   # as contas do relógio errado recomeçam
                est = papel.ler_estado(os.path.join(dados, "estado.json"))
                del est["formas"]["pools"]["blocoMs"]
                papel.gravar_json(os.path.join(dados, "estado.json"), est)
            cli.agora, cli.chance = FC.A0 + t, chance if k else 0.0
            papel.rodada(cli, dados, cli.agora, formas=[forma], prazo_min=prazo, exemplo=exemplo, buscar_cdi=False,
                         log=log, fita=os.path.join(pasta, nome, f"{k:03}"))
        with open(os.path.join(dados, f"{forma}.json")) as f:
            d = json.load(f)
        print(f"{forma} {nome}: {len(tempos)} rodadas; {len(d.get('itens') or [])} itens e {len(d['eventos'])} eventos no fim")
    finally:
        papel.time = relogio
        shutil.rmtree(dados, ignore_errors=True)


def gravar_intervalo(pasta, nome):
    dias, chance, resto, diz = DO_INTERVALO[nome]
    fonte, est, n = falso_intervalo.Fonte(chance, resto, diz), {}, 0
    t, fim = FC.A0, FC.A0 + dias * DIA
    while t < fim:
        fonte.agora, t = t, t + (7 * HORA // 60 if (t // HORA) % 24 > 10 else HORA)   # de noite não há jogo
        ctx = SimpleNamespace(est=est, antigo=None, cli=fonte, agora=fonte.agora, exemplo=True, ref={},
                              restante=lambda: 240.0, log=lambda _: None)
        with FITA.Gravador(os.path.join(pasta, nome, f"{n:04}"), "intervalo", intervalo, ctx) as g:
            saida = intervalo.rodar(ctx)
        g.guardar(saida)
        est, n = json.loads(json.dumps(ctx.est)), n + 1
    print(f"intervalo {nome}: {n} voltas, {len(est['cap'])} jogos guardados, {fonte.resto} créditos no fim")


if __name__ == "__main__":
    pasta, forma = sys.argv[1:3]
    if forma == "intervalo":
        for cenario in sys.argv[3:] or DO_INTERVALO:
            gravar_intervalo(pasta, cenario)
        sys.exit()
    for cenario in sys.argv[3:] or CENARIOS:
        gravar(pasta, cenario, forma)
