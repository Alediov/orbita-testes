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


def teste_papel_atrasado():
    agora = 100 * H
    feita = [(99.5 * H - 1, "completed")]
    indice = {"formas": {"cofres": {"agora": 80 * H * 1000}, "robos": {"agora": 98 * H * 1000},
                         "apostas": {"agora": 99 * H * 1000}, "evolucao": {}}}
    # os cofres falham há 20 h, mas as outras formas rodaram há 2 h: nada de disparar sem parar
    assert vigia.rodada_inteira(indice) == 98 * H
    assert vigia.papel_atrasado(agora, feita, 98 * H) is None
    # a inteira passou de 7 h: dispara, mas espera meia hora depois de uma tentativa que falhou
    assert vigia.papel_atrasado(agora, feita, 92 * H) == ({}, "a última rodada inteira foi há 8.0 h")
    assert vigia.papel_atrasado(agora, [(99.8 * H, "completed")], 92 * H) is None
    # as apostas, a cada hora; com uma rodada na fila, nada
    assert vigia.papel_atrasado(agora, [(98 * H, "completed")], None)[0] == {"formas": "apostas"}
    assert vigia.papel_atrasado(agora, [(98 * H, "queued")], 80 * H) is None
    assert vigia.rodada_inteira(None) is None and vigia.rodada_inteira({"formas": {"apostas": {"agora": 1}}}) is None


if __name__ == "__main__":
    teste_papel_atrasado()
    teste_resumo_atrasado()
    print("teste_vigia: ok")
