"""Grava as fitas (tools/papel/fita.py) de rodadas do copy trading com o mercado DE VERDADE, para conferir a reescrita em
Rust (docs/plano-rust.md). Trabalha numa CÓPIA dos dados do ramo `mercado`: nada daqui volta para os testes. Só leitura
das APIs públicas.

Variantes: `normal` (a rodada de agora), `semana` (como numa virada de semana: as escolhas, o laboratório, a virada da
liga e o teste no passado são refeitos) e `zero` (sem estado nenhum).

Uso: python3 tools/mercado/gravar_reais.py <dados> <fitas> <variante>
"""
from __future__ import annotations

import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import carteiras as K  # noqa: E402
import hl  # noqa: E402
import mercado  # noqa: E402
import passado  # noqa: E402

DIA = 86_400_000
# no mínimo 2, para conferir a volta (tools/papel/conferir_volta.py)
RODADAS = {"normal": 2, "semana": 3, "zero": 2}
# o teste no passado inteiro leva dias de rodadas: aqui, uma amostra pequena, com as que hoje passam no 1º filtro na
# frente para chegar até a cópia
PASSADO = {"passam": 60, "sorteadas": 40}


def passado_curto(est):
    cli, agora = hl.Cliente(), int(time.time() * 1000)
    passado.novo(cli, est, agora, print)
    p = est["passado"]
    passam = [l["endereco"] for l, m in K.pre_filtro([K.linha_ranking(r) for r in cli.ranking()]) if not m]
    fila = passam[:PASSADO["passam"]]
    fila += [e for e in p["fila"] if e not in fila][:PASSADO["sorteadas"]]
    p.update(fila=fila, amostra=len(fila), nomes={e: n for e, n in p["nomes"].items() if e in fila})


def preparar(dados, variante):
    arq = os.path.join(dados, "estado.json")
    if variante == "zero":
        if os.path.exists(arq):
            os.remove(arq)
        return
    est = mercado.carregar(dados)
    if not est["carteiras"]:
        sys.exit("o estado veio sem carteiras")
    if variante == "semana":
        est["ultimaEscolha"] = est["tentouEscolha"] = None
        est["contrario"]["ultimaEscolha"] = est["contrario"]["tentou"] = None
        ev = est["evolucao"]
        (ev["lab"] or {})["dia"] = ""
        if ev["liga"]:
            ev["liga"]["semana"] -= 1
            for i in ev["liga"]["pop"] + [ev["liga"]["controle"]]:
                i["marco"]["em"] -= 7 * DIA
        passado_curto(est)
        mercado.gravar_json(arq, est)


def main():
    dados, fitas, variante = sys.argv[1:4]
    preparar(dados, variante)
    for k in range(RODADAS[variante]):
        r, _ = mercado.rodada(hl.Cliente(), dados, fita=os.path.join(fitas, f"{variante}-{k}"), prazo_min=14.0)
        if not r["carteiras"]:
            sys.exit("a rodada terminou sem carteiras: não prova nada")


if __name__ == "__main__":
    main()
