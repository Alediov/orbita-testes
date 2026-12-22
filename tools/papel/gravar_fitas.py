"""Grava as fitas (fita.py) de muitas rodadas no mercado de mentira, para conferir a reescrita em Rust
(docs/plano-rust.md): rodadas seguidas, com cofres fixados e tirados, buracos de dias, falhas de rede sorteadas, pouco
tempo e a população inteira da Evolução. Sem rede.

Uso: python3 tools/papel/gravar_fitas.py <pasta> [cenário]   → <pasta>/<cenário>/<nnn>/cofres.json.gz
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

HORA, DIA = falso.HORA, falso.DIA


class ComFalhas(falso.ClientePapelFalso):
    """O cliente de mentira em que uma parte dos pedidos falha, sempre os mesmos (sorteio com semente)."""
    chance, sorte = 0.0, random.Random(22)

    def _talvez(self, nome):
        if self.sorte.random() < self.chance:
            raise hl.Erro(f"{nome}: falha de mentira")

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
        return super().velas(*a, **k)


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


def gravar(pasta, nome):
    tempos, chance, prazo, exemplo, fixos = CENARIOS[nome]
    dados = tempfile.mkdtemp()
    arq = cofres.ARQ_FIXOS = os.path.join(dados, "fixos.json")
    papel.gravar_json(os.path.join(dados, "estado.json"), {"v": papel.V, "formas": {}, "ref": {"btc": {}, "cdi": cdi()}})
    cli, log = ComFalhas(), papel.Log(quieto=True)
    try:
        for k, t in enumerate(tempos):
            if k in fixos:
                papel.gravar_json(arq, {"fixos": [{"endereco": a} for a in fixos[k]]})
            cli.agora, cli.chance = FC.A0 + t, chance if k else 0.0
            papel.rodada(cli, dados, cli.agora, formas=["cofres"], prazo_min=prazo, exemplo=exemplo, buscar_cdi=False,
                         log=log, fita=os.path.join(pasta, nome, f"{k:03}"))
        with open(os.path.join(dados, "cofres.json")) as f:
            d = json.load(f)
        print(f"{nome}: {len(tempos)} rodadas; {len(d['itens'])} cofres e {len(d['eventos'])} eventos no fim")
    finally:
        shutil.rmtree(dados, ignore_errors=True)


if __name__ == "__main__":
    for cenario in sys.argv[2:] or CENARIOS:
        gravar(sys.argv[1], cenario)
