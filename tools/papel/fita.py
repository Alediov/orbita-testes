"""A fita de uma rodada: tudo o que uma forma recebeu de fora (estado, respostas da rede, relógio) e o que ela devolveu,
num arquivo só. É a prova da reescrita em Rust (docs/plano-rust.md): o Rust repete a MESMA rodada a partir da fita, sem
rede, e o programa `conferir` compara o resultado campo a campo com o do Python.

A fita só tem dado público de mercado, como o resto do repositório: as chaves gratuitas das apostas ficam fora dos pedidos
gravados (`SO_O_ENDERECO`; a da OddsPapi nem chega aqui, quem a põe é o odds.py).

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
DA_RODADA = "-rodada.json.gz"   # o fim do nome da fita do que cuida das formas


def das_apostas(mod, ctx):
    """Os palpites de config/bdm/ e os NOMES das chaves que a rodada tem (os valores nunca)."""
    fonte = mod.fonte_de(ctx)
    tem = {"ODDSPAPI_KEY": getattr(fonte, "chave", None), "FOOTBALLDATA_KEY": os.environ.get("FOOTBALLDATA_KEY")}
    return {"bdm": mod.arquivos_bdm(fonte, ctx.agora), "chaves": [k for k, v in tem.items() if v]}


# as chaves gratuitas que uma forma usa: só elas passam para o programa em Rust
CHAVES = {"apostas": ("ODDSPAPI_KEY", "FOOTBALLDATA_KEY"), "intervalo": ("ODDSAPI_KEY",)}
# os pedidos que levam mais do que o endereço (o tipo, para a contagem, e a chave): só o endereço vai para a fita
SO_O_ENDERECO = ("texto", "json_url", "json_chave")
# forma → (módulos dela que leem `time.monotonic`, o que mais ela lê de fora da rede)
FORMAS = {
    "cofres": (("cofres_passado", "cofres_lider"), lambda mod, ctx: {"fixos": mod.ler_fixos()}),
    "funding": ((), lambda mod, ctx: {}),
    "robos": ((), lambda mod, ctx: {}),
    "evolucao": ((), lambda mod, ctx: {}),
    "looping": ((), lambda mod, ctx: {}),
    "opcoes": ((), lambda mod, ctx: {}),
    "pools": ((), lambda mod, ctx: {}),
    "apostas": (("cartoes",), das_apostas),
    "previsao": (("previsao",), lambda mod, ctx: {}),
    "memes": (("memes",), lambda mod, ctx: {}),
    "intervalo": ((), lambda mod, ctx: {"chaves": ["ODDSAPI_KEY"]}),   # o robô do intervalo (intervalo.py)
    "mercado": (("mercado", "contrario", "passado"), lambda mod, ctx: {}),   # o copy trading (tools/mercado/mercado.py)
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


def argumentos(nome, args, kw):
    """Os argumentos de um pedido como vão na fita."""
    return list(args[:1]) if nome in SO_O_ENDERECO else list(args) + [kw[k] for k in sorted(kw)]


class _Cliente:
    """O cliente da rodada, anotando cada pedido e a resposta (ou o erro). Um método que o cliente não tem continua não
    tendo (`rede.fonte_de` pergunta com hasattr)."""

    def __init__(self, cli, chamadas):
        self.__dict__.update(_cli=cli, _chamadas=chamadas)

    def __getattr__(self, nome):
        alvo = getattr(self._cli, nome)
        if not callable(alvo) or nome.startswith("_") or nome == "bdm":
            return alvo

        def pedir(*args, **kw):
            pedido = [nome, argumentos(nome, args, kw)]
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
                            "ref": ctx.ref, "estado": ctx.est, "antigo": ctx.antigo, **extra(mod, ctx)})
        restante, log = ctx.restante, ctx.log

        def ler_restante():
            self.restante.append(restante())
            return self.restante[-1]

        def anotar_log(texto):
            self.log.append(texto)
            log(texto)
        # as fontes fora da corretora (rede.fonte_de) também passam pela fita
        ctx._rede = _Cliente(rede.Cliente(log=log), self.chamadas)
        if nome == "apostas":
            ctx._odds = _Cliente(mod.fonte_de(ctx), self.chamadas)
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


class DaRodada:
    """A fita do que cuida das formas (papel.py e mercado.py): os arquivos de antes e de depois, o bitcoin, o CDI e as
    formas que falharam. A de cada forma fica ao lado; `conferir` repete a rodada inteira com todas (rust/src/rodada)."""

    def __init__(self, pasta, tipo, dados, **entrada):
        self.caminho, self.dados = os.path.join(pasta, f"{tipo}{DA_RODADA}"), dados
        self.antes = self._arquivos()
        self.fita = {"v": V, "tipo": tipo, **entrada, "btc": None, "cdi": None, "formas": {}}

    def _arquivos(self):
        out = {}
        for nome in sorted(os.listdir(self.dados)) if os.path.isdir(self.dados) else ():
            if nome.endswith((".json", ".txt")):
                with open(os.path.join(self.dados, nome), encoding="utf-8") as f:
                    out[nome] = f.read()
        return out

    def pedir(self, nome, f, *args):
        """`f(*args)`, anotando os argumentos e o que ela devolveu (ou o erro)."""
        try:
            r = f(*args)
        except Exception as e:
            self.fita[nome] = {"args": args, "erro": str(e)}
            raise
        self.fita[nome] = {"args": args, "ok": json.loads(_json(r))}
        return r

    def forma(self, nome, pedidos, erro=None, log=()):
        """`log`: o que uma forma que falhou já tinha escrito (no Rust só fica o erro)."""
        self.fita["formas"][nome] = {"pedidos": pedidos, "erro": erro, "log": list(log)}

    def guardar(self):
        os.makedirs(os.path.dirname(self.caminho), exist_ok=True)
        depois = {n: t for n, t in self._arquivos().items() if self.antes.get(n) != t}
        with gzip.open(self.caminho, "wt", encoding="utf-8", compresslevel=5) as f:
            f.write(_json({**self.fita, "antes": self.antes, "depois": depois}))


class SemFita:
    """No lugar da `DaRodada` quando a rodada não é gravada."""

    def pedir(self, nome, f, *args):
        return f(*args)

    def forma(self, *_):
        pass

    def guardar(self):
        pass
