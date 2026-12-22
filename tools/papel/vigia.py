"""O vigia dos agendamentos (22/11/2026): o agendamento do GitHub pula rodadas (o copy trading, de 2 em 2 h, rodou 4
vezes em 40 h; o robô do intervalo, de 15 em 15 min, nenhuma em 5 h). O robô do intervalo agora roda sem parar (um
laço de ~5h40 que se dispara de novo no fim) e, a cada volta, este vigia dispara pela API o workflow que estiver
atrasado e sem rodada na fila. Usa o `gh` do executor com o GITHUB_TOKEN automático (só `actions: write`).
Com `--olhar`, só diz o que dispararia."""
from __future__ import annotations

import datetime as dt
import json
import os
import subprocess
import sys
import urllib.request

HORA = 3600
# workflow: (atraso máximo em segundos desde a última rodada criada, entradas do disparo)
LIMITES = {
    "mercado.yml": (2 * HORA + 45 * 60, {}),
    "memes.yml": (10 * HORA, {}),
    "ideias.yml": (14 * HORA, {}),
    "evolucao.yml": (30 * HORA, {}),
    "even3.yml": (26 * HORA, {}),
}
APOSTAS_MAX = 80 * 60        # o papel só com as apostas: a cada hora
PAPEL_MAX = 7 * HORA         # a rodada inteira do papel: a cada 6 h (pela hora das formas no índice do ramo papel)
PAPEL_DE_NOVO = 30 * 60      # a rodada inteira que falhou só é disparada de novo depois disso
OUTRO_RITMO = ("apostas", "memes", "evolucao")  # as formas que não dizem quando foi a última rodada inteira
# O resumo do app (10/12/2026): as rodadas que o próprio vigia dispara (as apostas de hora em hora) não acordam o
# `workflow_run` do app.yml, e o agendamento de 3 em 3 h dele quase não roda; o app.json ficava horas atrás do papel
# (em 10/12, das 10h às 12h47 UTC, nenhum resumo novo). Se o ramo papel ou o mercado mudou depois do último resumo
# (com essa folga, para não disparar no meio de uma rodada que ainda vai acordar o app.yml), o vigia dispara o app.yml.
APP_FOLGA = 10 * 60


def gh(*args):
    r = subprocess.run(["gh", *args], capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip()[:300])
    return r.stdout


def repo():
    return os.environ.get("GITHUB_REPOSITORY") or "Alediov/orbita-testes"


def ultimas(wf):
    """[(criada em segundos, status)] das últimas rodadas do workflow."""
    out = json.loads(gh("run", "list", "-R", repo(), "-w", wf, "-L", "5", "--json", "createdAt,status"))
    xs = []
    for x in out:
        t = dt.datetime.fromisoformat(x["createdAt"].replace("Z", "+00:00")).timestamp()
        xs.append((t, x["status"]))
    return xs


def disparar(wf, entradas, motivo, log, olhar=False):
    args = ["workflow", "run", wf, "-R", repo(), "--ref", "main"]
    for k, v in entradas.items():
        args += ["-f", f"{k}={v}"]
    if not olhar:
        gh(*args)
    com = f" com {entradas['formas']}" if entradas else ""
    log(f"vigia: disparou {wf}{com} ({motivo})")


def na_fila(xs):
    return any(s in ("queued", "in_progress", "waiting", "pending", "requested") for _t, s in xs)


def indice_do_papel():
    """O índice do ramo papel, pelo raw do GitHub; None se não der."""
    try:
        with urllib.request.urlopen(f"https://raw.githubusercontent.com/{repo()}/papel/indice.json", timeout=20) as r:
            return json.loads(r.read().decode("utf-8"))
    except Exception:  # noqa: BLE001
        return None


def rodada_inteira(indice):
    """Quando foi a última rodada inteira do papel (segundos): a forma mais nova das que só rodam nela. Uma forma que
    falha fica com a hora antiga; pela hora dos cofres, a rodada inteira era disparada sem parar enquanto eles falhassem."""
    xs = [f.get("agora") for k, f in ((indice or {}).get("formas") or {}).items() if k not in OUTRO_RITMO]
    return max((x / 1000 for x in xs if x), default=None)


def papel_atrasado(agora, xs, inteira):
    """O que o papel.yml deve rodar: (entradas, motivo) ou None. `xs` = as últimas rodadas dele."""
    if na_fila(xs):
        return None
    ult = max((t for t, _s in xs), default=0)
    if inteira is not None and agora - inteira > PAPEL_MAX and agora - ult > PAPEL_DE_NOVO:
        return {}, f"a última rodada inteira foi há {(agora - inteira) / HORA:.1f} h"
    if agora - ult > APOSTAS_MAX:
        return {"formas": "apostas"}, f"a última foi há {(agora - ult) / 60:.0f} min"
    return None


def data_do_ramo(ramo):
    """Quando o último commit do ramo foi feito (segundos)."""
    x = gh("api", f"repos/{repo()}/commits/{ramo}", "--jq", ".commit.committer.date").strip()
    return dt.datetime.fromisoformat(x.replace("Z", "+00:00")).timestamp()


def resumo_atrasado(agora, xs, ramos):
    """O app.yml deve rodar? `xs` = as últimas rodadas dele; `ramos` = [quando cada ramo de dados mudou]."""
    if na_fila(xs):
        return False
    ult = max((t for t, _s in xs), default=0)
    novo = max((t for t in ramos if t), default=0)
    return novo > ult and agora - novo > APP_FOLGA


def main(argv=()):
    def log(x):
        print(x)
    olhar = "--olhar" in argv
    agora = dt.datetime.now(dt.timezone.utc).timestamp()
    for wf, (limite, entradas) in LIMITES.items():
        try:
            xs = ultimas(wf)
            if na_fila(xs):
                continue
            ult = max((t for t, _s in xs), default=0)
            if agora - ult > limite:
                disparar(wf, entradas, f"a última foi há {(agora - ult) / HORA:.1f} h", log, olhar)
        except Exception as e:  # noqa: BLE001
            log(f"vigia: {wf}: {e}")
    try:
        falta = papel_atrasado(agora, ultimas("papel.yml"), rodada_inteira(indice_do_papel()))
        if falta:
            disparar("papel.yml", *falta, log, olhar)
    except Exception as e:  # noqa: BLE001
        log(f"vigia: papel.yml: {e}")
    try:
        xs = ultimas("app.yml")
        ramos = []
        for r in ("papel", "mercado"):
            try:
                ramos.append(data_do_ramo(r))
            except Exception as e:  # noqa: BLE001
                log(f"vigia: ramo {r}: {e}")
        if resumo_atrasado(agora, xs, ramos):
            disparar("app.yml", {}, "o papel mudou depois do último resumo", log, olhar)
    except Exception as e:  # noqa: BLE001
        log(f"vigia: app.yml: {e}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
