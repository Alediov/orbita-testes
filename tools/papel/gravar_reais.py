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
FORMAS = papel.EM_RUST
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
        for f in ("funding", "robos"):
            (est["formas"][f].get("hist") or {})["em"] = 0
        papel.gravar_json(arq, est)


def main():
    dados, fitas, variante = sys.argv[1:4]
    preparar(dados, variante)
    for k in range(RODADAS[variante]):
        ind = papel.rodada(hl.Cliente(), dados, formas=FORMAS, prazo_min=18.0, fita=os.path.join(fitas, f"{variante}-{k}"))
        ruins = [f for f in FORMAS if not (ind["formas"].get(f) or {}).get("ok")]
        if ruins:
            sys.exit(f"a rodada falhou em {ruins}")
        if k and papel.ler_estado(os.path.join(dados, "estado.json"))["formas"]["cofres"]["passado"]["fase"] == "pronto":
            break


if __name__ == "__main__":
    main()
