"""O papel.py com uma forma em Rust deixa os mesmos arquivos que ele sozinho. Precisa do programa compilado
(`cargo build --release` em rust/). Sem rede: o Python grava a fita da rodada e o Rust a repete.

Uso: python3 tools/papel/teste_rust.py
"""
from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)

import papel  # noqa: E402  (põe tools/mercado no caminho)
import falso  # noqa: E402

FORMA = os.path.join(AQUI, "..", "..", "rust", "target", "release", "forma")
H = 3_600_000


def rodar(pasta, horas=0, formas=("cofres",), **kw):
    cli = falso.ClientePapelFalso()
    cli.agora += horas * H
    return papel.rodada(cli, pasta, cli.agora, list(formas), exemplo=True, buscar_cdi=False, log=papel.Log(True), **kw)


def ler(pasta, nome):
    d = papel.ler_estado(os.path.join(pasta, nome))
    d.pop("rodada", None)  # os segundos da rodada
    return d


def sem_nulos(x):
    """O estado do Rust não guarda os campos vazios (`null`), que o Python lê do mesmo jeito que os ausentes."""
    if isinstance(x, dict):
        return {k: w for k, w in ((k, sem_nulos(v)) for k, v in x.items()) if w not in (None, {}, [])}
    return [sem_nulos(v) for v in x] if isinstance(x, list) else x


def teste_os_mesmos_arquivos(t, forma, outra):
    a, b, fitas = (os.path.join(t, n) for n in ("a", "b", "fitas"))
    rodar(a, formas=(forma, outra))
    shutil.copytree(a, b)
    rodar(a, 6, formas=(forma,), fita=fitas)
    ind = rodar(b, 6, formas=(forma,), rust=[FORMA, "fita", os.path.join(fitas, f"{forma}.json.gz")])
    assert ind["formas"][forma]["ok"], open(os.path.join(b, "log.txt")).read()
    assert ler(a, f"{forma}.json") == ler(b, f"{forma}.json")
    assert ler(a, "indice.json") == ler(b, "indice.json")
    ea, eb = ler(a, "estado.json"), ler(b, "estado.json")
    assert ea["formas"][outra] == eb["formas"][outra] and ea["ref"] == eb["ref"]  # as outras, intactas
    assert set(sem_nulos(ea["formas"][forma])) == set(sem_nulos(eb["formas"][forma]))
    # e o Python continua do estado do Rust, como se nunca tivesse saído
    rodar(a, 12, formas=(forma,))
    rodar(b, 12, formas=(forma,))
    assert ler(a, f"{forma}.json") == ler(b, f"{forma}.json")


def teste_o_copy_trading(t):
    import mercado
    a, b, fitas = (os.path.join(t, n) for n in ("a", "b", "fitas"))

    def uma(pasta, horas, **kw):
        cli = falso.ClientePapelFalso()
        cli.agora += horas * H
        mercado.rodada(cli, pasta, cli.agora, exemplo=True, buscar_cdi=False, log=mercado.Log(True), **kw)
    uma(a, 0)
    shutil.copytree(a, b)
    uma(a, 2, fita=fitas)
    uma(b, 2, rust=[FORMA, "fita", os.path.join(fitas, "mercado.json.gz")])
    assert ler(a, "resumo.json") == ler(b, "resumo.json")


def teste_se_o_rust_falha_nada_se_perde(t):
    rodar(t)
    antes, saida = ler(t, "estado.json")["formas"], ler(t, "cofres.json")
    ind = rodar(t, 6, rust=[FORMA, "fita", "não existe"])
    assert not ind["formas"]["cofres"]["ok"] and "Rust: " in ind["formas"]["cofres"]["erro"]
    assert ler(t, "estado.json")["formas"] == antes and ler(t, "cofres.json") == saida


if __name__ == "__main__":
    if not os.path.exists(FORMA):
        sys.exit("falta compilar: cargo build --release --manifest-path rust/Cargo.toml")
    for f, args in ((teste_os_mesmos_arquivos, ("cofres", "funding")), (teste_os_mesmos_arquivos, ("funding", "cofres")),
                    (teste_os_mesmos_arquivos, ("apostas", "cofres")), (teste_os_mesmos_arquivos, ("previsao", "cofres")),
                    (teste_os_mesmos_arquivos, ("memes", "cofres")),
                    (teste_o_copy_trading, ()), (teste_se_o_rust_falha_nada_se_perde, ())):
        with tempfile.TemporaryDirectory() as t:
            f(t, *args)
        print("ok", f.__name__, *args)
