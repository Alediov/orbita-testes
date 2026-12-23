"""Os MESMOS pedidos pelos dois clientes, o do Python (tools/mercado/hl.py e rede.py) e o do Rust (rust/src/hl.rs): as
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

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import hl  # noqa: E402
import looping as LP  # noqa: E402
import pools as PL  # noqa: E402
import rede  # noqa: E402

DIA = 86_400_000
HLP = "0xdfc24b077bc1425ad1dea75bcb6f8158e10df303"
HLP_ESTRATEGIA = "0x010461c14e146ac35fe42271bdc1134ee31c703a"  # opera sem parar: enche as páginas


def fechado(cofre):
    """Só o que não muda entre um pedido e outro: a identidade e os pontos já passados do histórico inteiro."""
    tudo = dict(cofre["portfolio"])["allTime"]
    return {"nome": cofre["name"], "lider": cofre["leader"],
            **{k: tudo[k][:-1] for k in ("accountValueHistory", "pnlHistory")}}


def conferir_recusa(programa, fora, args):
    """O MESMO erro nos dois, com a palavra que o pools.py procura."""
    try:
        fora.rpc(*args)
        sys.exit("o nó da Base aceitou blocos de 60 dias atrás: conferir HIST_DIAS")
    except rede.Erro as e:
        a = str(e)
    r = subprocess.run([programa, "pedir", "rpc", json.dumps(args)], capture_output=True, text=True, encoding="utf-8")
    b = r.stderr.strip().splitlines()[-1]
    print(f"recusa: Python {a!r}, Rust {b!r}", flush=True)
    if a != b or not PL.eh_arquivo(a):
        sys.exit("a recusa dos blocos antigos saiu diferente")


def main():
    programa = sys.argv[1]
    cli, fora = hl.Cliente(), rede.Cliente()
    ate = int(time.time() * 1000) // DIA * DIA  # a janela já fechou: a resposta não muda mais
    # as 6 h mais novas em que a estratégia negociou (há tardes sem nenhuma execução, e a vazia não prova nada)
    execucoes = next(j for j in ([HLP_ESTRATEGIA, f - DIA // 4, f - 1, 4000] for f in range(ate, ate - 5 * DIA, -DIA // 4))
                     if cli.execucoes_entre(*j))
    pedidos = [
        ("velas", ["BTC", "1h", ate - 60 * DIA, ate - 1], None),
        ("velas", ["ETH", "1m", ate - 2 * DIA, ate - 1], None),
        ("financiamento", ["BTC", ate - 60 * DIA, ate - 1], None),
        ("execucoes_entre", execucoes, None),
        ("cofre", [HLP], fechado),
        ("cofres", [], lambda l: sorted(x["summary"]["vaultAddress"] for x in l if x["summary"]["createTimeMillis"] < ate)),
        # os números destes mudam a cada segundo: só os nomes
        ("meta_e_contextos", [], lambda r: [u["name"] for u in r[0]["universe"]]),
        ("spot_meta_e_contextos", [], lambda r: [[u["name"], u["tokens"]] for u in r[0]["universe"]]),
        ("ranking", [], lambda l: sorted(x["ethAddress"] for x in l)),
        ("meta", [], lambda r: [u["name"] for u in r["universe"]]),
        ("papel", [HLP], None),
        ("estado", [HLP], sorted),
        ("portfolio", [HLP], lambda p: dict(p)["allTime"]["pnlHistory"][:-1]),
        ("funding_previsto", [], lambda r: sorted([m, sorted(c[0] for c in cs)] for m, cs in r)),
        ("aave", [LP.Q_HIST % ("supplyAPYHistory", LP.POOL, LP.ENDERECOS["USDC"], LP.CHAIN)],
         lambda d: d["supplyAPYHistory"][2:-2]),
        ("morpho", [f"/v0/vaults-v1/{LP.CHAIN}:{next(iter(LP.MORPHO_COFRES))}/apy/history?lookback=one_year"],
         lambda r: [x["timestamp"] for x in r["data"][2:-2]]),
        ("llama", [f"/chart/{LP.LIDO_LLAMA}"], lambda r: r["data"][:-2]),
        ("deribit", ["get_volatility_index_data", {"currency": "BTC", "start_timestamp": ate - 5 * DIA,
                                                   "end_timestamp": ate - 1, "resolution": 3600}], lambda r: r["data"]),
        ("deribit", ["get_delivery_prices", {"index_name": "eth_usd", "count": 14}], lambda r: r["data"][1:-1]),
        ("deribit", ["get_book_summary_by_currency", {"currency": "BTC", "kind": "option"}],
         lambda l: sorted(x["instrument_name"] for x in l)),
        ("rpc", ["eth_call", [{"to": LP.POOL, "data": "0x35ea6a75" + LP.ENDERECOS["USDC"][2:].lower().rjust(64, "0")},
                              "latest"]], LP.config_reserva),
        ("gecko", [f"/networks/base/pools/{PL.POOL.lower()}/ohlcv/day?aggregate=1&limit=40&currency=usd&token=base"],
         lambda r: r["data"]["attributes"]["ohlcv_list"][2:]),
    ]
    topo = int(fora.rpc("eth_blockNumber", []), 16) - 1000
    trocas = {"address": PL.POOL, "topics": [PL.TOPICO_SWAP], "fromBlock": hex(topo - 500), "toBlock": hex(topo)}
    pedidos.append(("rpc", ["eth_getLogs", [trocas]], None))
    # o nó recusa os blocos antigos demais: a mensagem dele manda pular um dia
    antigos = {**trocas, "fromBlock": hex(topo - 60 * PL.BLOCOS_DIA), "toBlock": hex(topo - 60 * PL.BLOCOS_DIA + 10)}
    conferir_recusa(programa, fora, ["eth_getLogs", [antigos]])
    diferentes = 0
    for metodo, args, limpar in pedidos:
        for _ in range(2):   # a corretora pode atualizar a resposta entre um pedido e o outro
            pedir = getattr(cli if hasattr(cli, metodo) else fora, metodo)
            a = pedir(args[0], **args[1]) if metodo == "deribit" else pedir(*args)
            r = subprocess.run([programa, "pedir", metodo, json.dumps(args)], stdout=subprocess.PIPE, check=True)
            b = json.loads(r.stdout)
            if limpar:
                a, b = limpar(a), limpar(b)
            if a == b:
                break
        diferentes += a != b
        print(f"{'IGUAL' if a == b else 'DIFERENTE'} {metodo} {args}: {len(a)} no Python, {len(b)} no Rust", flush=True)
        if not a:
            sys.exit(f"{metodo}: resposta vazia, não prova nada")
    if diferentes:
        sys.exit(f"{diferentes} pedido(s) diferente(s)")


if __name__ == "__main__":
    main()
