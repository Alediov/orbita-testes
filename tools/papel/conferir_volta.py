"""A volta: o Python continua do estado que o RUST deixou, e a rodada seguinte dá o mesmo resultado. É o que permite
desligar o Rust a qualquer momento sem perder histórico (docs/plano-rust.md).

Para cada par de fitas seguidas da mesma forma: o Rust repete a 1ª, e o Python, com o estado dele no lugar do seu, repete
a 2ª (as respostas e o relógio da fita, sem rede).

Uso: python3 tools/papel/conferir_volta.py rust/target/release/forma <fitas em ordem>…
"""
from __future__ import annotations

import collections
import gzip
import importlib
import json
import os
import re
import subprocess
import sys
import time
from types import SimpleNamespace

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import papel  # noqa: E402  (põe tools/mercado no caminho)
import fita  # noqa: E402
import hl  # noqa: E402
import rede  # noqa: E402

COMUNS = ("v", "forma", "nome", "agora", "rodada", "exemplo")
# o que o mercado.py põe no estado do copy trading fora da rodada
DE_FORA = {"mercado": ("rodadas", "cdi")}


class Falha(hl.Erro, rede.Erro):
    """A fita não diz de qual cliente veio o erro: vale para quem espera um ou outro (e o código sai do texto)."""

    def __init__(self, texto):
        super().__init__(texto)
        codigo = re.match(r"HTTP (\d+) ", texto)
        self.status = int(codigo.group(1)) if codigo else None


class Toca:
    """O cliente e o relógio da fita."""

    def __init__(self, f):
        self.respostas = collections.defaultdict(collections.deque)
        for metodo, args, r in f["chamadas"]:
            self.respostas[json.dumps([metodo, args])].append(r)
        self.mono = collections.deque(f["relogio"]["mono"])
        self.restante = collections.deque(f["relogio"]["restante"])
        self.chave = "da fita" if "ODDSPAPI_KEY" in f.get("chaves", ()) else None
        self.bdm = lambda: f.get("bdm", [])

    def __getattr__(self, metodo):
        if metodo.startswith("_") or metodo in ("pedidos", "contagem"):
            raise AttributeError(metodo)

        def pedir(*args, **kw):
            fila = self.respostas[json.dumps([metodo, fita.argumentos(metodo, args, kw)])]
            if not fila:
                raise RuntimeError(f"pedido fora da fita: {metodo}{args}")
            r = fila.popleft()
            if "erro" in r:
                raise Falha(r["erro"])
            return r["ok"]
        return pedir


def abrir(caminho):
    with gzip.open(caminho, "rt", encoding="utf-8") as f:
        return json.load(f)


def sem_metricas(x):
    """As métricas são do papel.py, postas depois da forma."""
    if isinstance(x, dict):
        return {k: sem_metricas(v) for k, v in x.items() if k != "metricas"}
    return [sem_metricas(v) for v in x] if isinstance(x, list) else x


def diferenca(a, b, onde="saida"):
    """Onde está a 1ª diferença entre a saída esperada (`a`) e a que veio (`b`), ou None. Campo vazio (None) e campo que
    falta são o mesmo, como para o app."""
    if a == b:
        return None
    if isinstance(a, dict) and isinstance(b, dict):
        pares = [(f"{onde}.{k}", a.get(k), b.get(k)) for k in {**a, **b}]
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        pares = [(f"{onde}[{i}]", x, y) for i, (x, y) in enumerate(zip(a, b))]
    else:
        return f"{onde}: esperava {str(a)[:200]}, veio {str(b)[:200]}"
    return next((d for d in (diferenca(x, y, o) for o, x, y in pares) if d), None)


def rodar(f, estado):
    """A rodada da fita no Python, a partir de `estado`. Devolve a saída."""
    mod, toca = importlib.import_module(f["forma"]), Toca(f)
    ctx = SimpleNamespace(cli=toca, agora=f["agora"], est=estado, antigo=None, log=lambda _: None, exemplo=f["exemplo"],
                          ref=f["ref"], restante=toca.restante.popleft)
    modulos = [importlib.import_module(m) for m in fita.FORMAS[f["forma"]][0]]
    if "fixos" in f:
        mod.ler_fixos = lambda: f["fixos"]
    os.environ["FOOTBALLDATA_KEY"] = "da fita" if "FOOTBALLDATA_KEY" in f.get("chaves", ()) else ""
    for m in modulos:
        m.time = SimpleNamespace(monotonic=toca.mono.popleft, sleep=time.sleep)
    try:
        saida = mod.rodar(ctx)
    finally:
        for m in modulos:
            m.time = time
    if toca.mono or toca.restante or any(toca.respostas.values()):
        raise RuntimeError("sobraram pedidos ou leituras do relógio")
    return json.loads(json.dumps(saida))


def main():
    programa, caminhos = sys.argv[1], [c for c in sys.argv[2:] if not c.endswith(fita.DA_RODADA)]
    iguais = ruins = 0
    ultima = {}   # forma → (o caminho, a fita) da rodada anterior dela
    for caminho in caminhos:
        f = abrir(caminho)
        antes = ultima.get(f["forma"])
        de_fora = {k: f["estado"][k] for k in DE_FORA.get(f["forma"], ()) if f["estado"]}
        if antes and {**antes[1]["estadoDepois"], **de_fora} == f["estado"]:   # é a rodada seguinte
            r = subprocess.run([programa, "fita", antes[0]], stdout=subprocess.PIPE, check=True)
            try:
                saida = rodar(f, {**json.loads(r.stdout)["estado"], **de_fora})
                esperada = f["saida"]
                if "rodada" in esperada:   # uma forma do papel.py
                    erros = esperada["rodada"]["erros"]
                    esperada = {**{k: v for k, v in esperada.items() if k not in COMUNS}, "erros": erros}
                problema = diferenca(sem_metricas(esperada), sem_metricas(saida))
            except Exception as e:  # noqa: BLE001
                problema = f"{type(e).__name__}: {e}"
            iguais, ruins = iguais + (not problema), ruins + bool(problema)
            if problema:
                print(f"DIFERENTE {caminho}: {problema}")
        ultima[f["forma"]] = (caminho, f)
    print(f"a volta ao Python: {iguais} rodadas iguais, {ruins} diferentes")
    if not iguais + ruins:
        sys.exit("nenhum par de rodadas seguidas: não provou nada")
    sys.exit(bool(ruins))


if __name__ == "__main__":
    main()
