"""Os MESMOS pedidos à corretora pelos dois clientes, o do Python (tools/mercado/hl.py) e o do Rust (rust/src/hl.rs): as
respostas têm de ser iguais. Roda no rust.yml, de onde se alcança a API. Só leitura de dado público.

Uso: python3 tools/papel/conferir_cliente.py rust/target/release/forma
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "mercado"))

import hl  # noqa: E402

DIA = 86_400_000
HLP = "0xdfc24b077bc1425ad1dea75bcb6f8158e10df303"
HLP_ESTRATEGIA = "0x010461c14e146ac35fe42271bdc1134ee31c703a"  # opera sem parar: enche as páginas


def fechado(cofre):
    """Só o que não muda entre um pedido e outro: a identidade e os pontos já passados do histórico inteiro."""
    tudo = dict(cofre["portfolio"])["allTime"]
    return {"nome": cofre["name"], "lider": cofre["leader"],
            **{k: tudo[k][:-1] for k in ("accountValueHistory", "pnlHistory")}}


def main():
    programa = sys.argv[1]
    cli = hl.Cliente()
    ate = int(time.time() * 1000) // DIA * DIA  # a janela já fechou: a resposta não muda mais
    pedidos = [
        ("velas", ["BTC", "1h", ate - 60 * DIA, ate - 1], None),
        ("velas", ["ETH", "1m", ate - 2 * DIA, ate - 1], None),
        ("financiamento", ["BTC", ate - 60 * DIA, ate - 1], None),
        ("execucoes_entre", [HLP_ESTRATEGIA, ate - DIA // 24, ate - 1, 4000], None),
        ("cofre", [HLP], fechado),
        ("cofres", [], lambda l: sorted(x["summary"]["vaultAddress"] for x in l if x["summary"]["createTimeMillis"] < ate)),
    ]
    diferentes = 0
    for metodo, args, limpar in pedidos:
        a = getattr(cli, metodo)(*args)
        r = subprocess.run([programa, "pedir", metodo, json.dumps(args)], stdout=subprocess.PIPE, check=True)
        b = json.loads(r.stdout)
        if limpar:
            a, b = limpar(a), limpar(b)
        diferentes += a != b
        print(f"{'IGUAL' if a == b else 'DIFERENTE'} {metodo} {args}: {len(a)} no Python, {len(b)} no Rust", flush=True)
        if not a:
            sys.exit(f"{metodo}: resposta vazia, não prova nada")
    if diferentes:
        sys.exit(f"{diferentes} pedido(s) diferente(s)")


if __name__ == "__main__":
    main()
