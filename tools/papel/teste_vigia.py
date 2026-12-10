"""Teste do vigia: quando o resumo do app (app.yml) deve ser disparado (10/12/2026)."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vigia  # noqa: E402

H = 3600


def teste_resumo_atrasado():
    agora = 100 * H
    # o papel mudou 2 h depois do último resumo e já faz 30 min: dispara
    assert vigia.resumo_atrasado(agora, [(97 * H, "completed")], [99 * H + 30 * 60, None])
    # o papel mudou há 5 min: espera a folga (a rodada pode ainda acordar o app.yml)
    assert not vigia.resumo_atrasado(agora, [(97 * H, "completed")], [agora - 5 * 60])
    # o resumo já rodou depois da mudança: nada
    assert not vigia.resumo_atrasado(agora, [(99 * H, "completed")], [98 * H, 90 * H])
    # já há um resumo na fila: nada
    assert not vigia.resumo_atrasado(agora, [(97 * H, "queued")], [98 * H])
    # sem datas dos ramos: nada
    assert not vigia.resumo_atrasado(agora, [(97 * H, "completed")], [None, None])


if __name__ == "__main__":
    teste_resumo_atrasado()
    print("teste_vigia: ok")
