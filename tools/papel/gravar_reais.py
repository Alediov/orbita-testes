"""Grava as fitas (fita.py) de rodadas com o mercado DE VERDADE, para conferir a reescrita em Rust (docs/plano-rust.md).
Trabalha numa CÓPIA dos dados do ramo `papel`: nada daqui volta para os testes. Só leitura das APIs públicas.

Variantes: `normal` (a rodada de agora), `semana` (como se fosse uma segunda-feira com o teste fora da amostra vencido:
a escolha, os testes no passado e o banco da Evolução são refeitos) e `zero` (sem estado nenhum).

As APIs com cota (a OddsPapi das apostas e a The Odds API do robô do intervalo) nunca são pedidas: elas recusam tudo, e
o resto (o estado de verdade, os palpites, as planilhas, a ESPN) segue. No `zero`, nem a chave de mentira existe.

As memecoins têm a variante delas (`memes`), porque cada rodada leva até 25 min: a 1ª como se fosse ontem, a 2ª agora,
que analisa a amostra da 1ª (os tokens têm minutos de vida em vez de 24 h: o formato das respostas é o mesmo).

Uso: python3 tools/papel/gravar_reais.py <dados> <fitas> <variante> [<dados do ramo intervalo>]
"""
from __future__ import annotations

import json
import os
import sys
import time
from types import SimpleNamespace

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import papel  # noqa: E402  (põe tools/mercado no caminho)
import fita  # noqa: E402
import hl  # noqa: E402
import intervalo  # noqa: E402
import odds  # noqa: E402

DIA = 86_400_000
# a Evolução tem as rodadas dela: o laboratório usa todo o tempo que sobrar (6 min do prazo ficam para a liga)
EVOLUCAO = ["evolucao"]
MEMES = ["memes"]
FORMAS = [f for f in papel.EM_RUST if f not in EVOLUCAO + MEMES]
# do zero, os pools leriam 28 dias de trocas de uma vez (milhões, que a fita guarda na memória): a `semana` recomeça dois
SEM_O_ZERO = ["pools"]
# no mínimo 2, para conferir a volta (conferir_volta.py); o teste fora da amostra dos Cofres termina em ~4
RODADAS = {"normal": 2, "semana": 4, "zero": 4}


class SemGastar(odds.Cliente):
    def oddspapi(self, caminho, **params):
        raise odds.Erro(f"HTTP 429 em OddsPapi {caminho}", 429)

    def theodds(self, caminho, **q):
        raise odds.Erro("HTTP 429: a conferência não gasta créditos")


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
        for f in ("funding", "robos", "opcoes", "apostas"):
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
        for e in [*(lp.get("evolucoes") or {}).values(), *(pl.get("evolucoes") or {}).values(), est["formas"]["opcoes"], est["formas"]["previsao"]]:
            if (e.get("evolucao") or {}).get("liga"):
                e["evolucao"]["liga"]["semana"] -= 1
        for e in est["formas"]["evolucao"]["esp"].values():
            if e.get("liga"):
                e["liga"]["semana"] -= 1
                for i in e["liga"]["pop"] + [e["liga"]["controle"]]:
                    i["marco"]["em"] -= 7 * DIA
        papel.gravar_json(arq, est)


def rodada(dados, formas, prazo, fita, agora=None):
    ind = papel.rodada(hl.Cliente(), dados, agora, formas=formas, prazo_min=prazo, fita=fita)
    ruins = [f for f in formas if not (ind["formas"].get(f) or {}).get("ok")]
    if ruins:
        sys.exit(f"a rodada falhou em {ruins}")


def voltas_do_intervalo(dados, fitas, n=2):
    """Voltas seguidas do robô do intervalo a partir do estado de verdade."""
    est = intervalo.ler(os.path.join(dados, "estado.json"), {})
    for k in range(n):
        ctx = SimpleNamespace(est=est, antigo=None, cli=SemGastar(), agora=int(time.time() * 1000), exemplo=False, ref={},
                              restante=lambda: 240.0, log=print)
        with fita.Gravador(f"{fitas}-{k}", "intervalo", intervalo, ctx) as g:
            saida = intervalo.rodar(ctx)
        g.guardar(saida)
        est = json.loads(json.dumps(ctx.est))


def main():
    dados, fitas, variante = sys.argv[1:4]
    if variante == "memes":
        for k, atras in enumerate((25 * 3_600_000, 0)):
            rodada(dados, MEMES, 25.0, os.path.join(fitas, f"memes-{k}"), int(time.time() * 1000) - atras)
        return
    odds.Cliente = SemGastar
    if variante != "zero":
        os.environ["ODDSPAPI_KEY"] = "nenhuma"
        voltas_do_intervalo(sys.argv[4], os.path.join(fitas, f"{variante}-intervalo"))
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
