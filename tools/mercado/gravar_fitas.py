"""Grava as fitas (tools/papel/fita.py) de muitas rodadas do copy trading no mercado de mentira, para conferir a
reescrita em Rust (docs/plano-rust.md): semanas seguidas, falhas de rede sorteadas, preços extremos, pouco tempo,
carteiras que saem do ranking e voltam, e contas de versões novas em carteiras antigas. Sem rede.

O relógio também é de mentira: anda com o peso dos pedidos, como na API de verdade.

Uso: python3 tools/mercado/gravar_fitas.py <pasta> [cenário]…   → <pasta>/<cenário>/<nnn>/mercado.json.gz
"""
from __future__ import annotations

import json
import os
import random
import shutil
import sys
import tempfile
import time
from types import SimpleNamespace

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)

import falso  # noqa: E402
import hl  # noqa: E402
import mercado  # noqa: E402  (põe tools/papel no fim do caminho)
import fita  # noqa: E402

HORA, DIA = falso.HORA, falso.DIA
falso.DIAS = 125                     # 60 dias de histórico antes da 1ª rodada, 30 + 30 para o teste fora da amostra
A0 = falso.T0 + 66 * DIA
PESO_POR_SEGUNDO = 1100 / 60


class ClienteRuim(falso.ClienteFalso):
    """Uma parte dos pedidos falha (sorteio com semente) e, com `extremos`, os preços disparam e tombam."""
    chance, extremos = 0.0, False

    def __init__(self, mundo):
        super().__init__(mundo, A0)
        self.sorte = random.Random(22)

    def _contar(self, tipo, peso=20):
        if self.sorte.random() < self.chance:
            raise hl.Erro(f"{tipo}: falha de mentira")
        super()._contar(tipo, peso)

    def velas(self, *a, **k):
        out = super().velas(*a, **k)
        if self.extremos:
            for c in out:   # voltam na mesma vela: liquidam e disparam os stops
                h = int(c["t"]) // HORA
                c["h"] = f"{float(c['h']) * (1.9 if h % 397 == 0 else 1.12 if h % 71 == 0 else 1):.6g}"
                c["l"] = f"{float(c['l']) * (0.4 if h % 499 == 0 else 0.9 if h % 83 == 0 else 1):.6g}"
        return out

    def financiamento(self, *a, **k):
        out = super().financiamento(*a, **k)
        if self.extremos:
            for x in out:
                x["fundingRate"] = f"{float(x['fundingRate']) * 60:.8f}"
        return out


def sair_e_voltar(cli, k):
    """Duas carteiras somem do ranking depois de 4 semanas (saem do teste) e voltam 2 semanas depois."""
    cli.sumidas = {falso.endereco(1), falso.endereco(12), falso.endereco(16)} if 70 <= k < 95 else set()


def contas_antigas(cli, k, pasta):
    """Carteiras de antes das versões: sem parte das contas, as moedas boas, o risco e o perfil."""
    if k not in (3, 9):
        return
    arq = os.path.join(pasta, "estado.json")
    with open(arq) as f:
        e = json.load(f)
    for i, c in enumerate(e["carteiras"].values()):
        if i % 3 == 0:
            c["contas"] = {x: v for x, v in c["contas"].items() if x[-1].isdigit() and "p" not in x and "a" not in x}
            c["contas"]["10x1"] = c["contas"]["3x1"]
            c["historico"] = {x: v for x, v in (c["historico"] or {}).items() if x in ("1x1", "3x1")}
            c["histVersao"], c["risco"], c["nota"] = 2, None, None
            c.pop("perfil"), c.pop("perfilEm")
        if i % 6 == 0:
            c.pop("moedasBoas")
    mercado.gravar_json(arq, e)


# cenário → (rodadas, de quantas em quantas horas, chance de falha, prazo em minutos, cópias das carteiras, exemplo,
#            preços extremos, o que muda antes de cada rodada)
CENARIOS = {
    "seguidas": (60, 2, 0.0, 14.0, 4, True, False, None),
    "semanas": (56, 24, 0.0, 14.0, 4, True, False, None),
    "falhas": (90, 9, 0.1, 14.0, 4, True, False, None),
    "extremos": (70, 13, 0.0, 14.0, 4, True, True, None),
    "pouco-tempo": (60, 20, 0.0, 6.0, 4, True, False, None),
    "sem-tempo": (30, 20, 0.02, 1.2, 4, True, False, None),
    "volta": (110, 12, 0.0, 14.0, 2, True, False, sair_e_voltar),
    "antigas": (16, 7, 0.0, 14.0, 4, True, False, contas_antigas),
    "inteira": (40, 24, 0.0, 14.0, 4, False, False, None),
}


def cdi():
    """Dias úteis até o meio do mundo de mentira (depois deles, vale a taxa ao ano)."""
    out = {}
    for n in range(100):
        d = falso.dt.date(2026, 9, 1) + falso.dt.timedelta(days=n)
        if d.weekday() < 5:
            out[d.isoformat()] = 0.000551
    return out


def gravar(pasta, nome):
    rodadas, horas, chance, prazo, copias, exemplo, extremos, antes = CENARIOS[nome]
    cli = ClienteRuim(falso.Mundo(copias=copias))
    cli.extremos = extremos
    relogio = SimpleNamespace(monotonic=lambda: cli.peso / PESO_POR_SEGUNDO, time=time.time, sleep=lambda s: None)
    fita.time = mercado.time = relogio
    dados = tempfile.mkdtemp()
    mercado.gravar_json(os.path.join(dados, "estado.json"), {**mercado.estado_novo(), "cdi": cdi()})
    try:
        for k in range(rodadas):
            cli.agora, cli.chance = A0 + k * horas * HORA, chance if k else 0.0
            if antes is sair_e_voltar:
                antes(cli, k)
            elif antes:
                antes(cli, k, dados)
            r, e = mercado.rodada(cli, dados, cli.agora, exemplo=exemplo, prazo_min=prazo, buscar_cdi=False,
                                  log=mercado.Log(quieto=True), fita=os.path.join(pasta, nome, f"{k:03}"))
        print(f"{nome}: {rodadas} rodadas; {len(r['carteiras'])} carteiras, {len(r['encerradas'])} encerradas, "
              f"{len((r['contrario'] or {}).get('carteiras', []))} ao contrário, passado {e['passado'] and e['passado']['fase']}, "
              f"laboratório {(r['evolucao']['formas'][0]['especies'][0].get('lab') or {}).get('g')}", flush=True)
    finally:
        shutil.copy(os.path.join(dados, "log.txt"), os.path.join(pasta, nome, "log.txt"))
        shutil.rmtree(dados, ignore_errors=True)


if __name__ == "__main__":
    for cenario in sys.argv[2:] or CENARIOS:
        gravar(sys.argv[1], cenario)
