"""A fita de uma rodada: tudo o que uma forma recebeu de fora (estado, respostas da rede, relógio) e o que ela devolveu,
num arquivo só. É a prova da reescrita em Rust (docs/plano-rust.md): o Rust repete a MESMA rodada a partir da fita, sem
rede, e o programa `conferir` compara o resultado campo a campo com o do Python.

A fita só tem dado público de mercado, como o resto do repositório. Uma forma que recebe chave (as apostas) não pode ser
gravada enquanto a resposta não for limpa: por isso a lista fechada `FORMAS`.

Uso: python3 tools/papel/papel.py --dados dados --formas cofres --fita fitas   → fitas/cofres.json.gz
"""
from __future__ import annotations

import gzip
import importlib
import json
import os
import time

import rede

V = 1
# forma → (módulos dela que leem `time.monotonic`, o que mais ela lê de arquivos do repositório)
FORMAS = {
    "cofres": (("cofres_passado", "cofres_lider"), lambda mod: {"fixos": mod.ler_fixos()}),
    "funding": ((), lambda mod: {}),
    "robos": ((), lambda mod: {}),
    "evolucao": ((), lambda mod: {}),
    "looping": ((), lambda mod: {}),
    "opcoes": ((), lambda mod: {}),
    "pools": ((), lambda mod: {}),
    "mercado": (("mercado", "contrario", "passado"), lambda mod: {}),   # o copy trading (tools/mercado/mercado.py)
}


def _json(x):
    return json.dumps(x, ensure_ascii=False, separators=(",", ":"))


class _Relogio:
    """No lugar do módulo `time` dentro de uma forma: o mesmo relógio, anotando cada leitura."""

    def __init__(self, lidos):
        self._lidos = lidos

    def monotonic(self):
        v = time.monotonic()
        self._lidos.append(v)
        return v

    def __getattr__(self, nome):
        return getattr(time, nome)


class _Cliente:
    """O cliente da rodada, anotando cada pedido e a resposta (ou o erro). Um método que o cliente não tem continua não
    tendo (`rede.fonte_de` pergunta com hasattr)."""

    def __init__(self, cli, chamadas):
        self.__dict__.update(_cli=cli, _chamadas=chamadas)

    def __getattr__(self, nome):
        alvo = getattr(self._cli, nome)
        if not callable(alvo) or nome.startswith("_"):
            return alvo

        def pedir(*args, **kw):
            pedido = [nome, list(args) + [kw[k] for k in sorted(kw)]]
            try:
                r = alvo(*args, **kw)
            except Exception as e:
                self._chamadas.append(_json(pedido + [{"erro": str(e)}]))
                raise
            self._chamadas.append(_json(pedido + [{"ok": r}]))  # em texto já: a forma pode mudar a resposta depois
            return r
        return pedir

    def __setattr__(self, nome, valor):
        setattr(self._cli, nome, valor)


class Gravador:
    """Grava uma rodada de UMA forma. `with Gravador(...) as g:` troca o relógio dos módulos e o devolve no fim."""

    def __init__(self, pasta, nome, mod, ctx):
        self.caminho, self.nome, self.ctx = os.path.join(pasta, f"{nome}.json.gz"), nome, ctx
        modulos, extra = FORMAS[nome]
        self.modulos = [mod if m == nome else importlib.import_module(m) for m in modulos]
        self.chamadas, self.mono, self.restante, self.log = [], [], [], []
        self.antes = _json({"v": V, "forma": nome, "versao": mod.VERSAO, "agora": ctx.agora, "exemplo": bool(ctx.exemplo),
                            "ref": ctx.ref, "estado": ctx.est, "antigo": ctx.antigo, **extra(mod)})
        restante, log = ctx.restante, ctx.log

        def ler_restante():
            self.restante.append(restante())
            return self.restante[-1]

        def anotar_log(texto):
            self.log.append(texto)
            log(texto)
        # as fontes fora da corretora (rede.fonte_de) também passam pela fita
        ctx._rede = _Cliente(rede.Cliente(log=log), self.chamadas)
        self._ctx_de_antes = (ctx.cli, restante, log)
        ctx.cli, ctx.restante, ctx.log = _Cliente(ctx.cli, self.chamadas), ler_restante, anotar_log

    def __enter__(self):
        self._times = [m.time for m in self.modulos]
        for m in self.modulos:
            m.time = _Relogio(self.mono)
        return self

    def __exit__(self, *_):
        for m, t in zip(self.modulos, self._times):
            m.time = t
        self.ctx.cli, self.ctx.restante, self.ctx.log = self._ctx_de_antes
        return False

    def guardar(self, saida):
        """`saida`: o <forma>.json pronto (com as métricas). O estado de depois é o do ctx."""
        os.makedirs(os.path.dirname(self.caminho) or ".", exist_ok=True)
        fim = {"relogio": {"restante": self.restante, "mono": self.mono}, "log": self.log, "saida": saida,
               "estadoDepois": self.ctx.est}
        with gzip.open(self.caminho, "wt", encoding="utf-8", compresslevel=5) as f:
            f.write(self.antes[:-1] + ',"chamadas":[' + ",".join(self.chamadas) + "]," + _json(fim)[1:])
