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

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import papel  # noqa: E402  (põe tools/mercado no caminho)
import cofres  # noqa: E402
import falso  # noqa: E402
import falso_cofres as FC  # noqa: E402
import hl  # noqa: E402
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
        self._talvez("gecko", rede.Erro)
        dia = self.agora // DIA
        if self.extremos and "/ohlcv/" in caminho:   # um pool que some, outro que despenca e volume que seca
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
        shutil.rmtree(dados, ignore_errors=True)


if __name__ == "__main__":
    pasta, forma = sys.argv[1:3]
    for cenario in sys.argv[3:] or CENARIOS:
        gravar(pasta, cenario, forma)
