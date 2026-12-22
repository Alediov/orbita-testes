"""Grava a fita de uma rodada inteira das ideias (a antena, os canais parecidos e os perfis) para conferir a reescrita em
Rust (docs/plano-rust.md): o que havia na pasta, cada resposta de fora e o que ficou. O `conferir` repete sem rede.

Uso: python3 tools/ideias/gravar_fita.py <pasta/ideias.json.gz> --dados <cópia do ramo ideias> [--max 3] [--inicio 5]
     … --falso <semente>   (um YouTube de mentira, sorteado, no lugar da rede)
A pasta de --dados é alterada pela rodada: usar uma cópia.
"""
from __future__ import annotations

import argparse
import datetime as dt
import glob
import gzip
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import descobrir  # noqa: E402
import ideias  # noqa: E402
import perfis  # noqa: E402

DO_INFO = ("duration", "timestamp", "upload_date", "release_date", "description", "title")


class Gravador:
    """Anota cada pedido de um passo e a resposta (ou o erro)."""

    def __init__(self):
        self.chamadas = []

    def pedir(self, metodo, args, fazer):
        try:
            r = fazer()
        except Exception as e:
            self.chamadas.append([metodo, args, {"erro": str(e)}])
            raise
        self.chamadas.append([metodo, args, {"ok": r}])
        return r


class YtDlp(ideias.YtDlp):
    fita = None

    def playlist(self, channel_id, n):
        def fazer():
            cod, out, err = super(YtDlp, self).playlist(channel_id, n)
            if cod != 0:
                raise RuntimeError(err or f"yt-dlp saiu com {cod}")
            return out
        return 0, self.fita.pedir("envios", [channel_id, n], fazer), ""

    def legendas(self, vid):
        def fazer():
            codigo, erros, arquivos = super(YtDlp, self).legendas(vid)
            for nome in arquivos:
                if nome.endswith(".info.json"):   # só o que se usa: o resto são os endereços do vídeo
                    info = json.loads(arquivos[nome])
                    arquivos[nome] = json.dumps({k: info[k] for k in DO_INFO if k in info})
            return {"codigo": codigo, "erros": erros, "arquivos": arquivos}
        r = self.fita.pedir("legendas", [vid], fazer)
        return r["codigo"], r["erros"], r["arquivos"]


class TranscriptApi(ideias.TranscriptApi):
    fita = None

    def buscar(self, vid, codigos):
        return self.fita.pedir("falas", [vid, codigos], lambda: super(TranscriptApi, self).buscar(vid, codigos))


class Rede:
    """A rede do descobrir.py e do perfis.py, anotada."""

    def __init__(self, rede, fita):
        self.rede, self.fita = rede, fita

    def texto(self, url, prazo=30):
        return self.fita.pedir("pagina", [url], lambda: self.rede.texto(url, prazo))


class SemHora:
    """O log de um passo, sem as horas."""

    def __init__(self):
        self.linhas = []

    def __call__(self, *partes):
        self.linhas.append(" ".join(str(p) for p in partes))
        print(" ", self.linhas[-1], flush=True)


def ler_pasta(dados):
    ler = lambda nome: ideias.ler_json(os.path.join(dados, nome))  # noqa: E731
    videos = [ideias.ler_json(f) for f in sorted(glob.glob(os.path.join(dados, "videos", "*.json")))]
    return {"indice": ler("indice.json"), "sugestoes": ler("sugestoes.json"), "canais": ler("canais.json"),
            "videos": [v for v in videos if v and v.get("id")]}


def gravar(caminho, dados, config, agora, limites, baixar=ideias.baixar, rede=None, rodar=ideias.rodar, exe=None):
    """`baixar`, `rede` e `rodar`: o mundo de verdade ou o de mentira."""
    fita = {"v": 1, "agora": int(agora.timestamp() * 1000), "config": ideias.ler_json(config), "antes": ler_pasta(dados)}
    quando = agora.isoformat().replace("+00:00", "Z")

    g, log = Gravador(), SemHora()
    yt, api = YtDlp(exe, rodar), TranscriptApi(exe, rodar)
    yt.fita = api.fita = g
    ideias.rodada(dados, fita["config"], lambda url: g.pedir("pagina", [url], lambda: baixar(url)), yt, api, *limites,
                  pausa=0 if exe else ideias.PAUSA, agora=quando, log=log)
    depois = ler_pasta(dados)
    fita["antena"] = {"chamadas": g.chamadas, "log": log.linhas, "programas": [yt.disponivel(), api.disponivel()],
                      "limites": limites, "depois": {k: depois[k] for k in ("indice", "videos")}}

    rede = rede or descobrir.Rede(None)
    g, log = Gravador(), SemHora()
    descobrir.rodada(dados, config, Rede(rede, g), log, agora)
    fita["descobrir"] = {"chamadas": g.chamadas, "log": log.linhas, "depois": ler_pasta(dados)["sugestoes"]}
    g, log = Gravador(), SemHora()
    perfis.rodada(dados, fita["config"], Rede(rede, g), log, agora)
    fita["perfis"] = {"chamadas": g.chamadas, "log": log.linhas, "depois": ler_pasta(dados)["canais"]}

    os.makedirs(os.path.dirname(os.path.abspath(caminho)), exist_ok=True)
    with gzip.open(caminho, "wt", encoding="utf-8", compresslevel=3) as f:
        json.dump(fita, f, ensure_ascii=False, separators=(",", ":"))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("caminho")
    ap.add_argument("--dados", required=True)
    ap.add_argument("--config", default=ideias.CONFIG)
    ap.add_argument("--inicio", type=int, default=5)
    ap.add_argument("--max", type=int, default=3)
    ap.add_argument("--falso", type=int, help="a semente do YouTube de mentira")
    a = ap.parse_args()
    os.makedirs(os.path.join(a.dados, "videos"), exist_ok=True)
    agora = dt.datetime.now(dt.timezone.utc).replace(microsecond=0)
    mundo = {}
    if a.falso is not None:
        from falso_ideias import Mundo
        m = Mundo(a.falso, ler_pasta(a.dados)["videos"], agora)
        mundo = {"baixar": m.texto, "rede": m, "rodar": m.rodar, "exe": "mentira"}
        a.config = m.config(a.config, a.dados)
    gravar(a.caminho, a.dados, a.config, agora, (a.inicio, a.max), **mundo)


if __name__ == "__main__":
    main()
