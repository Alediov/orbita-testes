"""Grava as fitas (fita.py) de rodadas com o mercado DE VERDADE, para conferir a reescrita em Rust (docs/plano-rust.md).
Trabalha numa CÓPIA dos dados do ramo `papel`: nada daqui volta para os testes. Só leitura das APIs públicas.

Variantes: `normal` (a rodada de agora), `semana` (como se fosse uma segunda-feira com o teste fora da amostra vencido:
a escolha, os testes no passado e o banco da Evolução são refeitos) e `zero` (sem estado nenhum).

Uso: python3 tools/papel/gravar_reais.py <dados> <fitas> <variante>
"""
from __future__ import annotations

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import papel  # noqa: E402  (põe tools/mercado no caminho)
import hl  # noqa: E402

DIA = 86_400_000
# a Evolução tem as rodadas dela: o laboratório usa todo o tempo que sobrar (6 min do prazo ficam para a liga)
EVOLUCAO = ["evolucao"]
FORMAS = [f for f in papel.EM_RUST if f not in EVOLUCAO]
# do zero, os pools leriam 28 dias de trocas de uma vez (milhões, que a fita guarda na memória): a `semana` recomeça dois
SEM_O_ZERO = ["pools"]
# no mínimo 2, para conferir a volta (conferir_volta.py); o teste fora da amostra dos Cofres termina em ~4
RODADAS = {"normal": 2, "semana": 4, "zero": 4}


def preparar(dados, variante):
    arq = os.path.join(dados, "estado.json")
    if variante == "zero":
        if os.path.exists(arq):
            os.remove(arq)
        return
    est = papel.ler_estado(arq)
    if variante == "semana":
        c = est["formas"]["cofres"]
        c["selecaoEm"] -= 8 * DIA
        c["hist"] = None
        (c.get("passado") or {})["criado"] = 0
        (c.get("bancoEv") or {})["ate"] = None
        for x in c["cofres"].values():
            x["histEm"] = 0
        for f in ("funding", "robos", "opcoes"):
            (est["formas"][f].get("hist") or {})["em"] = 0
        lp = est["formas"]["looping"]
        for g in [lp.get("hist"), lp.get("taxas"), lp.get("params"), lp.get("poolEth"), *(lp.get("dolar") or {}).values()]:
            (g or {})["em"] = 0
        pl = est["formas"]["pools"]
        for p in ("estavel", "brz"):   # escolhidos de novo, com os 28 dias
            pl["pools"].pop(p, None)
        for p in pl["pools"].values():
            p.update(conferido=1, pool=None)
        pl["arrojadas"]["dia"] = None
        for e in [*(lp.get("evolucoes") or {}).values(), *(pl.get("evolucoes") or {}).values(), est["formas"]["opcoes"]]:
            if (e.get("evolucao") or {}).get("liga"):
                e["evolucao"]["liga"]["semana"] -= 1
        for e in est["formas"]["evolucao"]["esp"].values():
            if e.get("liga"):
                e["liga"]["semana"] -= 1
                for i in e["liga"]["pop"] + [e["liga"]["controle"]]:
                    i["marco"]["em"] -= 7 * DIA
        papel.gravar_json(arq, est)


def rodada(dados, formas, prazo, fita):
    ind = papel.rodada(hl.Cliente(), dados, formas=formas, prazo_min=prazo, fita=fita)
    ruins = [f for f in formas if not (ind["formas"].get(f) or {}).get("ok")]
    if ruins:
        sys.exit(f"a rodada falhou em {ruins}")


def main():
    dados, fitas, variante = sys.argv[1:4]
    preparar(dados, variante)
    for k in range(2):
        rodada(dados, EVOLUCAO, 9.0, os.path.join(fitas, f"{variante}-evolucao-{k}"))
    formas = [f for f in FORMAS if variante != "zero" or f not in SEM_O_ZERO]
    for k in range(RODADAS[variante]):
        rodada(dados, formas, 18.0, os.path.join(fitas, f"{variante}-{k}"))
        if k and papel.ler_estado(os.path.join(dados, "estado.json"))["formas"]["cofres"]["passado"]["fase"] == "pronto":
            break


if __name__ == "__main__":
    main()
