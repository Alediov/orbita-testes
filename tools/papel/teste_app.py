#!/usr/bin/env python3
"""Teste do resumo pronto para o app (python3 tools/papel/teste_app.py).

`teste_app/entrada/` é um recorte dos exemplos de mentira (robôs, looping, cofres, a Evolução e 4 carteiras do copy
trading); `teste_app/esperado.json` é o que o app 1.0 (odonto-quest, app/js/financas/testes: formas.js, pronto.js,
placar.js, semana.js) calculou com essa mesma entrada. O app.py tem de bater com ele, menos a correção das janelas
(o 1.0 lia só `venceCdi` e não contava as janelas das formas que comparam com outra régua, como o looping).
"""
import json
import os
import subprocess
import sys
import tempfile

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)
import app  # noqa: E402

ENT = os.path.join(AQUI, "teste_app", "entrada")
ESP = json.load(open(os.path.join(AQUI, "teste_app", "esperado.json"), encoding="utf-8"))
# as versões em que o app.py, de propósito, difere do 1.0: as janelas pela régua certa (`vence` contra o Só wstETH)
JANELAS_CORRIGIDAS = {"looping:wst1", "looping:wst3", "looping:wst6"}
# e a conta que perdeu tudo (o 1.0 dizia "cedo")
PERDEU_TUDO = {"robos:gsol1"}


def perto(a, b, tol=1e-4):
    if a is None or b is None:
        return a == b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        return abs(a - b) <= tol * max(1, abs(b))
    return a == b


def montar():
    p = app.carregar_papel(os.path.join(ENT, "papel"))
    d = app.ler(os.path.join(ENT, "resumo.json"))
    return app.montar(p, d)


def teste_bate_com_o_app_antigo(out):
    vs = {f"{v['forma']}:{v['id']}": v for v in out["versoes"] if v["forma"] != "copia"}
    assert set(vs) == set(ESP["versoes"]), (set(vs) ^ set(ESP["versoes"]))
    campos = [("selo", "selo"), ("passam", "passam"), ("total", "total"), ("mes", "mes"), ("dias", "dias"),
              ("cedo", "cedo"), ("risco", "risco"), ("frente", "frente"), ("aproximado", "aproximado"),
              ("semana", "semana"), ("retorno", "retorno"), ("queda", "queda"), ("ordem", "ordem"), ("semaforo", "sem")]
    for k, e in ESP["versoes"].items():
        v = vs[k]
        itens = [[c["id"], c["ok"]] for c in v["condicoes"]]
        if k in JANELAS_CORRIGIDAS:
            assert dict(itens)["janelas"] is True and dict(e["itens"])["janelas"] is False, k
            assert v["passam"] == e["passam"] + 1, k
            continue
        if k in PERDEU_TUDO:
            assert v["mes"] == -1 and v["semaforo"] == "perdendo", k
            e = {**e, "sem": "perdendo"}
        for a, b in campos:
            assert perto(v.get(a), e.get(b)), (k, a, v.get(a), e.get(b))
        assert itens == e["itens"], (k, itens, e["itens"])


def teste_placar_e_cemiterio(out):
    assert [[x["forma"], x["id"]] for x in out["placar"]] == ESP["placar"]
    cem = sorted([v["forma"], v["id"], v["cemiterio"]["tipo"]] for v in out["versoes"] if v.get("cemiterio"))
    assert cem == sorted(ESP["cemiterio"])
    # quem está no cemitério tem a situação certa, e a contagem só conta quem entra no placar
    assert all(v["situacao"] == "cemiterio" for v in out["versoes"] if v.get("cemiterio"))
    for s, n in out["contagem"].items():
        assert n == sum(1 for v in out["versoes"] if v["placar"] and v["situacao"] == s), s


def teste_evolucao(out):
    ev = out["evolucao"]
    assert ev, "as espécies da Evolução e a do copy trading"
    assert any(x["forma"] == "copy" or x["ramo"] == "mercado" for x in ev), "o copy trading vem do resumo"
    # campeãs primeiro, depois quem venceu o controle mais semanas seguidas
    chaves = [(not x["campea"], -x["seguidas"]) for x in ev]
    assert chaves == sorted(chaves)
    for x in ev:
        if x["comecando"]:
            continue
        assert x["serie"] and x["serie"][0][0] == x["desde"]
        if x["serieControle"]:
            assert x["serieControle"][0][1] == 1000.0, "o controle recomeça em 1.000 no dia em que a versão entrou"
        assert 0 <= x["seguidas"]


def teste_funcoes_soltas():
    # seguidas: conta de trás para frente enquanto a nota passa a do controle
    v = {"notas": [[1, 0.5], [2, 0.1], [3, 0.4], [4, 0.6]]}
    c = {"notas": [[1, 0.2], [2, 0.3], [3, 0.2], [4, 0.5]]}
    assert app.seguidas(v, c) == 2
    assert app.seguidas(v, {"notas": []}) == 0
    assert app.rebase([["2026-11-01", 500], ["2026-11-02", 550]], "2026-11-02") == [["2026-11-02", 1000.0]]
    # a liga sem campeã: a 1ª com nota
    pop = [{"id": "a", "media": None}, {"id": "b", "media": 0.3}]
    assert app.alvo_de({"pop": pop})[0]["id"] == "b"
    assert app.alvo_de({"pop": pop, "campea": {"id": "a"}}) == (pop[0], True)


def teste_linha_de_comando(out):
    with tempfile.TemporaryDirectory() as t:
        saida = os.path.join(t, "app.json")
        subprocess.run([sys.executable, "-I", os.path.join(AQUI, "app.py"), "--papel", os.path.join(ENT, "papel"),
                        "--mercado", ENT, "--saida", saida], check=True, capture_output=True)
        lido = json.load(open(saida, encoding="utf-8"))
    assert lido["v"] == out["v"] and len(lido["versoes"]) == len(out["versoes"])
    # sem o copy trading (o ramo mercado fora do ar) o resumo sai do mesmo jeito
    sem = app.montar(app.carregar_papel(os.path.join(ENT, "papel")), None)
    assert sem["versoes"] and all(v["forma"] != "copia" for v in sem["versoes"])


if __name__ == "__main__":
    o = montar()
    teste_bate_com_o_app_antigo(o)
    teste_placar_e_cemiterio(o)
    teste_evolucao(o)
    teste_funcoes_soltas()
    teste_linha_de_comando(o)
    print("teste_app.py: ok")
