"""O resumo que o Órbita 2.0 baixa (pedido do Alediov, 03/12/2026: "o servidor interpreta").

Lê o que as rodadas já gravam (o ramo `papel`: indice.json + <forma>.json; o ramo `mercado`: resumo.json) e escreve
`app.json`, pequeno e já classificado: cada versão ao vivo com o % ao mês e a faixa, o semáforo do CDI, o risco, as
condições do "Pronto para o real?", a situação (pronto · quase · teste · cemitério), a variação da semana e a série
diária para o gráfico; o Placar (a melhor versão de cada forma), as campeãs da Evolução e o CDI. A forma inteira continua
no <forma>.json, que o app só baixa quando ele abre a forma.

As contas são as MESMAS do app 1.0 (odonto-quest: app/js/financas/testes/calculo.js, pronto.js, formas.js, placar.js,
mistura.js e semana.js), portadas linha a linha; o teste `teste_app.py` confere contra a saída do próprio JS do 1.0.

Uso: python3 tools/papel/app.py --papel DIR --mercado DIR --saida app.json
"""
from __future__ import annotations

import argparse
import json
import math
import os
from datetime import date, datetime, timedelta, timezone

VERSAO = 1
DIA_MS = 864e5

# ------------------------------------------------------------------ datas (como o calculo.js: o dia em Brasília)


def dia_de(ms: float) -> str:
    return datetime.fromtimestamp((ms - 3 * 3600e3) / 1000, tz=timezone.utc).strftime("%Y-%m-%d")


def mais_dias(dia: str, n: int) -> str:
    return (date.fromisoformat(dia) + timedelta(days=n)).isoformat()


def dias_entre(a: str, b: str) -> int:
    return (date.fromisoformat(b) - date.fromisoformat(a)).days


def dia_semana_utc(dia: str) -> int:
    """0 = domingo … 6 = sábado (o getUTCDay do JS)."""
    return (date.fromisoformat(dia).isoweekday()) % 7


# ------------------------------------------------------------------ séries e trechos (calculo.js)
PISO_QUEDA = 0.05
MIN_OPS = 5
Z80 = 1.2816
CDI_RESERVA = 0.149
MIN_DIAS_MES, MIN_DIAS_ANO, MIN_DIAS_SHARPE, MIN_QUEDA_RPQ = 7, 30, 14, 0.005


def curva(a: dict) -> list:
    s = (a or {}).get("serie") or []
    if not s:
        return []
    d0 = mais_dias(s[0][0], -1)
    if a.get("inicio"):
        di = dia_de(a["inicio"])
        if di < s[0][0]:
            d0 = di
    return [[d0, 1000]] + [list(x) for x in s]


def trecho(a: dict | None, hoje: str | None = None) -> dict | None:
    """O trecho "desde o início" (o único que o resumo usa)."""
    if not a:
        return None
    c = curva(a)
    if not c:
        gm, pm = a.get("gm"), a.get("pm")
        return {"retorno": a.get("retorno") or 0, "queda": a.get("piorQueda") or 0, "pts": [], "de": None,
                "ops": a.get("ops") or 0, "acerto": a.get("acerto"), "gp": gm / pm if gm and pm else None,
                "diasPos": None, "nLiq": a.get("nLiq") or 0, "curto": True}
    v0 = c[0][1]
    norm = [[d, 1000 * v / v0] for d, v in c]
    pico = dd = 0.0
    sobe = mexe = 0
    for i, (_, v) in enumerate(norm):
        pico = max(pico, v)
        dd = max(dd, 1 - v / pico)
        if i:
            dv = v - norm[i - 1][1]
            if abs(dv) > 0.005:
                mexe += 1
                if dv > 0:
                    sobe += 1
    retorno = a["retorno"] if a.get("retorno") is not None else norm[-1][1] / 1000 - 1
    queda = max(a["piorQueda"], dd) if a.get("piorQueda") is not None else dd
    gm, pm = a.get("gm"), a.get("pm")
    return {"retorno": retorno, "queda": queda, "pts": norm, "de": norm[0][0], "ops": a.get("ops") or 0,
            "acerto": a.get("acerto"), "gp": gm / pm if gm and pm else None,
            "diasPos": sobe / mexe if mexe else None, "nLiq": a.get("nLiq") or 0, "curto": False}


def referencia(lista: list, de: str, ate: str | None = None) -> list:
    lst = lista or []
    antes = next((x for x in reversed(lst) if x[0] <= de), None)
    resto = [x for x in lst if x[0] > de and (not ate or x[0] <= ate)]
    pts = ([[de, antes[1]]] if antes else []) + [list(x) for x in resto]
    if not pts:
        return []
    b = pts[0][1]
    return [[d, 1000 * v / b] for d, v in pts]


def retorno_ref(lista, de, ate):
    p = referencia(lista, de, ate)
    return p[-1][1] / 1000 - 1 if len(p) > 1 else None


def estimativa(t: dict | None) -> dict | None:
    if not t or not t.get("pts"):
        return None
    pts = t["pts"]
    dias = dias_entre(pts[0][0], pts[-1][0]) if len(pts) > 1 else 0
    r = t["retorno"] if t.get("retorno") is not None else pts[-1][1] / pts[0][1] - 1
    out = {"dias": dias, "periodo": r, "cedo": dias < 7, "extrapola": dias < 30}
    if out["cedo"] or r <= -1:
        return out
    lr = [math.log(pts[i][1] / pts[i - 1][1]) for i in range(1, len(pts)) if pts[i - 1][1] > 0 and pts[i][1] > 0]
    n = len(lr)
    mu = math.log(1 + r) / dias
    if n > 1:
        m = sum(lr) / n
        sd = math.sqrt(sum((x - m) ** 2 for x in lr) / (n - 1))
    else:
        sd = 0.0
    se = sd / math.sqrt(n) if n else 0.0

    def em(k, z):
        return math.exp(k * (mu + z * se)) - 1

    out.update(mes=em(30, 0), ano=em(365, 0), faixaMes=[em(30, -Z80), em(30, Z80)],
               faixaAno=[em(365, -Z80), em(365, Z80)])
    return out


def cdi_taxas(refs: dict) -> dict:
    r = (refs or {}).get("referencias") or {}
    lst = r.get("cdi") or []
    ano = None
    if r.get("cdiAno") is not None and r.get("cdiFonte") != "fixa":
        try:
            ano = float(r["cdiAno"])
        except (TypeError, ValueError):
            ano = None
    if ano is None and len(lst) >= 2:
        a = next((x for x in lst if dias_entre(x[0], lst[-1][0]) <= 60), lst[0])
        b = lst[-1]
        n = dias_entre(a[0], b[0])
        if n >= 20 and b[1] > a[1]:
            ano = (b[1] / a[1]) ** (365 / n) - 1
    if ano is None:
        ano = float(r["cdiAno"]) if r.get("cdiAno") is not None else CDI_RESERVA
    return {"ano": ano, "mes": (1 + ano) ** (1 / 12) - 1}


def calcular_metricas(a: dict, refs: dict | None) -> dict | None:
    s = (a or {}).get("serie") or []
    if not s:
        return None
    pontos = {x[0]: x[1] for x in s}
    ini = s[0][0]
    if a.get("inicio"):
        di = dia_de(a["inicio"])
        if di < ini:
            ini = di
    fim = max(x[0] for x in s)
    vals = []
    v = 1000
    dia = ini
    while dia <= fim and len(vals) < 4000:
        if dia in pontos:
            v = pontos[dia]
        vals.append([dia, v])
        dia = mais_dias(dia, 1)
    dias = dias_entre(ini, fim)
    retorno = vals[-1][1] / 1000 - 1
    idx = ((refs or {}).get("referencias") or {}).get("cdi") or []
    mapa = {x[0]: x[1] for x in idx}
    primeiro = idx[0][0] if idx else ""
    ultimo = idx[-1][0] if idx else ""
    diaria = (1 + cdi_taxas(refs)["ano"]) ** (1 / 252) - 1

    def cdi_do_dia(d):
        ant = mais_dias(d, -1)
        if d in mapa and ant in mapa and mapa[ant] > 0:
            return mapa[d] / mapa[ant] - 1
        sem = dia_semana_utc(d)
        return diaria if (d > ultimo or d < primeiro) and 1 <= sem <= 5 else 0

    rets, livres = [], []
    acc = 1.0
    for i in range(1, len(vals)):
        rf = cdi_do_dia(vals[i - 1][0])
        acc *= 1 + rf
        if vals[i - 1][1] > 0:
            rets.append(vals[i][1] / vals[i - 1][1] - 1)
            livres.append(rf)
    n = len(rets)
    media = sum(rets) / n if n else 0
    dp = math.sqrt(sum((r - media) ** 2 for r in rets) / (n - 1)) if n > 1 else 0
    base = max(0, 1 + retorno)
    ao_mes = base ** (30 / dias) - 1 if dias >= MIN_DIAS_MES else None
    ao_ano = base ** (365 / dias) - 1 if dias >= MIN_DIAS_ANO else None
    queda = float(a.get("piorQueda") or 0)
    sharpe = None
    if n >= 2 and dias >= MIN_DIAS_SHARPE and dp > 1e-9:
        ex = [r - livres[i] for i, r in enumerate(rets)]
        me = sum(ex) / n
        sharpe = max(-10, min(10, (me / dp) * math.sqrt(365)))
    return {"dias": dias, "retorno": retorno, "cdi": acc - 1, "excesso": (1 + retorno) / acc - 1,
            "venceCdi": 1 + retorno > acc, "aoMes": ao_mes, "aoAno": ao_ano,
            "volAno": dp * math.sqrt(365) if n >= 2 else None, "sharpe": sharpe,
            "retornoPorQueda": ao_ano / queda if ao_ano is not None and queda >= MIN_QUEDA_RPQ else None,
            "piorDia": min(rets) if n else None, "diasPositivos": sum(1 for x in rets if x > 0) / n if n else None,
            "calculado": True}


def metricas_de(a, refs):
    if not a:
        return None
    m = a.get("metricas")
    if isinstance(m, dict) and m.get("dias") is not None:
        return m
    return calcular_metricas(a, refs)


def com_metricas(e, m):
    if not e or not m or m.get("calculado"):
        return e
    out = dict(e)
    if m.get("aoMes") is not None and not e["cedo"]:
        out["mes"] = m["aoMes"]
    if m.get("aoAno") is not None and not e["cedo"]:
        out["ano"] = m["aoAno"]
    return out


def semaforo(est, cdi_mes, ops=0):
    if not est or est.get("cedo") or est["dias"] < 14 or ops < 10 or not est.get("faixaMes"):
        return "cedo"
    if est["faixaMes"][0] > cdi_mes:
        return "ganhando"
    if est["faixaMes"][1] < cdi_mes:
        return "perdendo"
    return "cedo"


def nivel_risco(queda=0, nliq=0, alav=1):
    if queda >= 0.3 or nliq >= 2 or alav >= 8:
        return "alto"
    if queda >= 0.12 or nliq >= 1 or alav >= 3:
        return "médio"
    return "baixo"


def sharpe_de(pts, cdi_ano=0.149):
    if not pts or len(pts) < 15:
        return None
    cd = (1 + (cdi_ano or 0)) ** (1 / 365) - 1
    r = [pts[i][1] / pts[i - 1][1] - 1 - cd for i in range(1, len(pts))]
    m = sum(r) / len(r)
    dp = math.sqrt(sum((x - m) ** 2 for x in r) / (len(r) - 1))
    return (m / dp) * math.sqrt(365) if dp > 1e-9 else None


def valor_ordem(e, t):
    if e and not e.get("cedo") and e.get("mes") is not None:
        return e["mes"]
    p = e.get("periodo") if e else None
    if p is None:
        p = t.get("retorno") if t else None
    return (p if p is not None else -9) - 100


# ------------------------------------------------------------------ Pronto para o real? (pronto.js)
CRITERIOS = {"dias": 60, "queda": 0.15, "janelas": 7}
EXAME = {"t": 2, "dias": 30, "apostas": 100}


def wilson_baixo(k, n, z=1.96):
    if not n:
        return None
    p = k / n
    den = 1 + z * z / n
    c = (p + z * z / (2 * n)) / den
    return max(0.0, c - (z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))) / den)


def js_round(x):
    """Math.round do JS (meio para cima)."""
    return math.floor(x + 0.5)


def exame(x: dict) -> dict:
    if x.get("apostas") is not None:
        n = x["apostas"] or 0
        if n < EXAME["apostas"]:
            return {"ok": False, "falta": EXAME["apostas"] - n, "txt": f"{n} apostas (faltam {EXAME['apostas'] - n})"}
        if x.get("acerto") is None or x.get("empate") is None:
            return {"ok": None, "txt": "Sem o acerto que empata"}
        lo = wilson_baixo(js_round(x["acerto"] * n), n)
        ok = lo > x["empate"]
        return {"ok": ok, "lo": lo, "txt": f"No pior provável acerta {lo * 100:.0f}%, {'acima' if ok else 'abaixo'} dos "
                                           f"{x['empate'] * 100:.0f}% que empatam"}
    if x.get("dias") is None:
        return {"ok": None, "txt": "Sem dias medidos"}
    if x["dias"] < EXAME["dias"]:
        return {"ok": False, "falta": EXAME["dias"] - x["dias"], "txt": f"{x['dias']} dias (faltam {EXAME['dias'] - x['dias']})"}
    if x.get("sharpe") is None:
        return {"ok": False, "txt": "O vaivém ainda não foi medido"}
    t = x["sharpe"] * math.sqrt(x["dias"] / 365)
    ok = t >= EXAME["t"]
    return {"ok": ok, "t": t, "txt": f"A vantagem sobre o CDI é {max(0, t):.1f} vez o vaivém (precisa de {EXAME['t']})".replace(".", ",")}


def checklist(e=None, t=None, sem=None, janelas=None, fora=None, fora_existe=False, sorte=None) -> dict:
    dias = (e or {}).get("dias") or 0
    # o app 1.0 lia só `venceCdi` e dava NaN (= não passa) nas formas que comparam com outra régua (`contra` + `vence`,
    # o looping e as opções); aqui vale a régua certa de cada forma
    de10 = (lambda j: js_round(((j.get("venceCdi") if j.get("venceCdi") is not None else j.get("vence") or 0) / max(1, j["n"])) * 10))
    itens = [
        {"id": "dias", "ok": dias >= CRITERIOS["dias"], "txt": f"{dias} de {CRITERIOS['dias']} dias"},
        {"id": "cdi", "ok": sem == "ganhando",
         "txt": "Até o pior da faixa passa o CDI" if sem == "ganhando" else "A faixa toda está abaixo do CDI" if sem == "perdendo" else "A faixa ainda cruza o CDI (ou é cedo)"},
        {"id": "fora", "ok": None if not fora_existe else (fora["retorno"] > 0 if fora else False),
         "txt": "Esta forma não tem esse teste" if not fora_existe else (f"{fora['retorno'] * 100:+.1f}% escolhendo sem saber o futuro".replace(".", ",") if fora else "Ainda sem resultado")},
        {"id": "queda", "ok": (t.get("queda") or 0) < CRITERIOS["queda"] if t else False,
         "txt": f"A pior foi de {-(t.get('queda') or 0) * 100:.1f}%".replace(".", ",") if t else "Sem dias medidos"},
        {"id": "janelas", "ok": (de10(janelas) >= CRITERIOS["janelas"]) if janelas and janelas.get("n") else None,
         "txt": f"{de10(janelas)} de 10 janelas" if janelas and janelas.get("n") else "Sem janelas do teste no passado"},
        {"id": "sorte", "ok": sorte["ok"] if sorte else None, "txt": sorte["txt"] if sorte else "Sem dados para o exame"},
    ]
    vale = [i for i in itens if i["ok"] is not None]
    passam = sum(1 for i in vale if i["ok"])
    so_tempo = all(i["id"] == "dias" or (i["id"] == "sorte" and sorte and sorte.get("falta"))
                   or (i["id"] == "cdi" and sem != "perdendo" and dias < CRITERIOS["dias"])
                   for i in vale if not i["ok"])
    tolera = 2 + (1 if sorte and not sorte["ok"] and sorte.get("falta") else 0)
    if len(vale) >= 3 and passam == len(vale):
        selo = "pronto"
    elif len(vale) >= 3 and so_tempo and passam >= len(vale) - tolera:
        selo = "quase"
    else:
        selo = "ainda"
    return {"itens": itens, "passam": passam, "total": len(vale), "selo": selo}


# ------------------------------------------------------------------ cemitério (mistura.js)


def cemiterio(t: dict | None, nliq: int, cdi_ano: float) -> dict | None:
    """{tipo, motivo} se a versão está no cemitério (liquidada, quebrou, sempre atrás do CDI com 21+ dias)."""
    if not t or not t.get("pts"):
        return None
    cd = (1 + (cdi_ano or 0)) ** (1 / 365) - 1
    pts = t["pts"]
    v0 = pts[0][1]
    r = t["retorno"] if t.get("retorno") is not None else pts[-1][1] / v0 - 1
    dias = dias_entre(pts[0][0], pts[-1][0])
    pc = lambda v: f"{abs(v) * 100:.0f}%"
    if nliq > 0:
        return {"tipo": "liquidada", "r": r, "motivo": f"Liquidada {nliq} {'vez' if nliq == 1 else 'vezes'}"}
    if r <= -0.5:
        return {"tipo": "quebrou", "r": r, "motivo": f"Perdeu {pc(r)}"}
    if dias >= 21:
        for d, v in pts:
            k = dias_entre(pts[0][0], d)
            if k < 7:
                continue
            if v / v0 - 1 >= (1 + cd) ** k - 1:
                return None
        return {"tipo": "atras", "r": r, "motivo": f"Em {dias} dias, nunca passou do CDI"}
    return None


def variacao(pts, dias=7):
    if not pts or len(pts) < 2:
        return None
    fim = pts[-1]
    corte = mais_dias(fim[0], -dias)
    base = None
    for d, v in pts:
        if d <= corte:
            base = v
        else:
            break
    if base is None:
        base = pts[0][1]
    return fim[1] / base - 1 if base > 0 else None


# ------------------------------------------------------------------ formas (formas.js, placar.js)
REGUA = "Referência"
ORDEM_FORMAS = ["cofres", "funding", "robos", "looping", "opcoes", "pools", "memes", "apostas", "previsao"]
NOME_PADRAO = {"cofres": "Cofres", "funding": "Funding", "robos": "Robôs", "looping": "Looping", "opcoes": "Opções",
               "pools": "Pools", "memes": "Memecoins", "apostas": "Apostas", "previsao": "Previsão"}


def formas_presentes(p) -> list:
    fs = p.get("formas") or {}
    tem = lambda k: isinstance((fs.get(k) or {}).get("versoes"), list) and len(fs[k]["versoes"]) > 0
    fora = [k for k in ((p.get("indice") or {}).get("formas") or fs).keys() if k not in ORDEM_FORMAS]
    return [k for k in ORDEM_FORMAS + fora if tem(k)]


def nome_forma(p, k):
    f = (p.get("formas") or {}).get(k) or {}
    i = ((p.get("indice") or {}).get("formas") or {}).get(k) or {}
    return f.get("nome") or i.get("nome") or NOME_PADRAO.get(k) or k


def refs_de(p):
    r = (p.get("indice") or {}).get("ref") or {}
    return {"referencias": {"btc": r.get("btc") or [], "cdi": r.get("cdi") or [], "cdiAno": r.get("cdiAno"),
                            "cdiFonte": r.get("cdiFonte")}}


def pools_de(f):
    return [x for x in (f.get("pools") or []) if isinstance(f.get("pools"), list) and x and x.get("id")]


NOME_MOEDA = {"WETH": "ether", "cbBTC": "bitcoin", "USDC": "dólar", "USDT": "tether", "EURC": "euro digital", "BRZ": "real digital"}


def nome_pool(pl):
    if not pl:
        return ""
    if pl.get("variavel"):
        return pl.get("nome") or "Arrojadas"
    par = str(pl.get("par") or pl.get("nome") or "").split("/")
    b = NOME_MOEDA.get(par[0], par[0]) if par and par[0] else ""
    c = NOME_MOEDA.get(par[1], par[1]) if len(par) > 1 and par[1] else ""
    nome = f"{b[:1].upper()}{b[1:]} × {c}" if c else b
    dex = pl.get("dex")
    return f"{nome} · {dex}" if dex else nome


def entra_no_placar(f, v):
    if not v or v.get("grupo") == REGUA or v.get("medida") in ("ether", "btc") or v.get("semDados"):
        return False
    pl = next((x for x in pools_de(f) if x["id"] == v.get("pool")), None) if v.get("pool") else None
    return not (pl and (pl.get("medida") in ("btc", "ether") or pl.get("observado")))


def nome_versao(f, v):
    pls = pools_de(f)
    pl = next((x for x in pls if x["id"] == v.get("pool")), None) if v.get("pool") and len(pls) > 1 else None
    return f"{v['nome']} · {nome_pool(pl)}" if pl else v["nome"]


def resumo_versao(p, f, v):
    a = v.get("aoVivo")
    t = trecho(a, dia_de(f.get("agora") or p.get("agora"))) if a else None
    if not t:
        return None
    refs = refs_de(p)
    m = metricas_de(a, refs)
    e = com_metricas(estimativa(t), m)
    cdi = cdi_taxas(refs)
    ate = t["pts"][-1][0] if t["pts"] else None
    cdi_periodo = m.get("cdi") if m and m.get("cdi") is not None else (
        retorno_ref(((p.get("indice") or {}).get("ref") or {}).get("cdi"), t["de"], ate) if t["de"] else None)
    frente = bool(m["venceCdi"]) if m and m.get("venceCdi") is not None else (cdi_periodo is not None and t["retorno"] > cdi_periodo)
    return {"t": t, "e": e, "m": m, "cdi": cdi, "sem": semaforo(e, cdi["mes"], math.inf),
            "risco": v.get("risco") or nivel_risco(t["queda"], t["nLiq"], v.get("alav") or 1), "frente": frente,
            "aproximado": bool(v.get("aproximado") or (a or {}).get("aproximado"))}


def exame_da_versao(k, v, r):
    x = (v.get("aoVivo") or {}).get("extra")
    if k == "apostas":
        return exame({"apostas": x.get("apostas") or 0, "acerto": x.get("acerto"), "empate": x.get("acertoEmpate")}) if x and not x.get("ganhoGratis") else None
    return exame({"dias": r["e"]["dias"], "sharpe": (r.get("m") or {}).get("sharpe")}) if r and r.get("e") else None


def fora_da_versao(k, f, vid):
    """(fora, fora_existe): o teste fora da amostra dos cofres e do funding."""
    if k == "cofres" and f.get("passado"):
        conta = (((f["passado"] or {}).get("resultado") or {}).get("contas") or {}).get(vid)
        t = trecho(conta, None) if conta and conta.get("serie") else None
        return ({"retorno": t["retorno"]} if t else None), True
    fa = f.get("foraDaAmostra") if k == "funding" else None
    if fa and isinstance(fa.get("regras"), list):
        rg = next((x for x in fa["regras"] if x.get("id") == vid), None)
        if rg:
            c = rg.get("conta")
            t = trecho(c, None) if c and c.get("serie") else None
            return ({"retorno": t["retorno"]} if t else None), True
    return None, False


# ------------------------------------------------------------------ copy trading (calculo.js, subabas.js)


def combos(d):
    cs = (d.get("config") or {}).get("combos")
    return list(cs) if isinstance(cs, list) and cs else []


NOME_JEITO = {"": "Proporcional", "s": "Proporcional com saídas", "l": "Proporcional com ordem limite", "m": "Só moedas boas",
              "a2": "Dobro", "a3": "Triplo", "f": "Fixa US$ 50", "p20": "Para ao cair 20%", "p25": "Para ao cair 25%",
              "p30": "Para ao cair 30%"}


def partes(k):
    import re
    m = re.match(r"^(\d+)x(\d+)([a-z]\d*)?$", k or "")
    return {"lev": int(m[1]), "atraso": int(m[2]), "versao": m[3] or ""} if m else None


def nome_jeito(k):
    p = partes(k)
    return f"{NOME_JEITO.get(p['versao'], p['versao'])} {p['lev']}× · {p['atraso']} min" if p else "—"


def mediana(lst):
    v = sorted(x for x in lst if x is not None and math.isfinite(x))
    if not v:
        return None
    m = len(v) >> 1
    return v[m] if len(v) % 2 else (v[m - 1] + v[m]) / 2


def alav_da_copia(c, k):
    p = partes(k)
    ef = (((c or {}).get("perfil") or {}).get("parametros") or {}).get("alavEfetiva") or 1
    if not p:
        return ef
    if p["versao"] == "f":
        return min(p["lev"], p["lev"] * 0.05 * 4)
    amp = 2 if p["versao"] == "a2" else 3 if p["versao"] == "a3" else 1
    return min(p["lev"], ef * amp)


def carteira_na_combinacao(d, k):
    hoje = dia_de(d.get("agora") or 0)
    ps = []
    for c in d.get("carteiras") or []:
        t = trecho(((c.get("aoVivo") or {}).get(k)), hoje)
        if t and t["pts"]:
            ps.append(t)
    if not ps:
        return None
    cota = 1000 / len(ps)
    dias = sorted({p[0] for t in ps for p in t["pts"]})
    pts = []
    for dia in dias:
        soma = 0.0
        for t in ps:
            v = None
            for q in t["pts"]:
                if q[0] <= dia:
                    v = q[1]
                else:
                    break
            soma += cota * (1 if v is None else v / 1000)
        pts.append([dia, soma])
    r = pts[-1][1] / 1000 - 1
    pico = dd = 0.0
    for _, v in pts:
        pico = max(pico, v)
        dd = max(dd, 1 - v / pico)
    return {"pts": pts, "retorno": r, "queda": dd, "de": dias[0], "n": len(ps), "ops": sum(t["ops"] or 0 for t in ps),
            "nLiq": sum(t["nLiq"] or 0 for t in ps)}


def resumo_copia(d, k):
    cc = carteira_na_combinacao(d, k) if d.get("carteiras") else None
    if not cc:
        return None
    e = estimativa(cc)
    cdi = cdi_taxas(d)
    alav = mediana([alav_da_copia(x, k) for x in d.get("carteiras") or []]) or 1
    cdi_periodo = retorno_ref((d.get("referencias") or {}).get("cdi"), cc["de"], cc["pts"][-1][0])
    return {"t": cc, "e": e, "cdi": cdi, "k": k, "sem": semaforo(e, cdi["mes"], cc["ops"] or 0),
            "risco": nivel_risco(cc["queda"], cc["nLiq"], alav), "frente": cdi_periodo is not None and cc["retorno"] > cdi_periodo}


def checklist_da_copia(d, r, k):
    fa = d.get("passado") if isinstance(d.get("passado"), dict) else None
    res = (fa or {}).get("resultado") if isinstance((fa or {}).get("resultado"), dict) else None
    conta = ((res or {}).get("contas") or {}).get(k)
    fora_t = trecho(conta, None) if conta and conta.get("serie") else None
    sorte = exame({"dias": r["e"]["dias"], "sharpe": r["e"].get("sharpe") if r["e"].get("sharpe") is not None
                   else sharpe_de(r["t"]["pts"], cdi_taxas(d)["ano"])}) if r and r.get("e") else None
    return checklist(e=r and r["e"], t=r and r["t"], sem=r and r["sem"], janelas=None,
                     fora={"retorno": fora_t["retorno"]} if fora_t else None, fora_existe=bool(fa), sorte=sorte)


# ------------------------------------------------------------------ o resumo


def serie_curta(pts, n=120):
    """A série diária para o gráfico do app (no máximo os últimos `n` dias), com 2 casas."""
    return [[d, round(v, 2)] for d, v in pts[-n:]]


def arred(x, c=6):
    if x is None:
        return None
    if isinstance(x, list):
        return [arred(y, c) for y in x]
    return round(x, c) if isinstance(x, float) else x


def linha_versao(forma, nome_f, vid, nome, grupo, r, ck, entra, cdi_ano, extra=None):
    t, e = r["t"], r["e"] or {}
    cem = cemiterio(t, t.get("nLiq") or 0, cdi_ano) if entra else None
    situacao = "cemiterio" if cem else ("pronto" if ck["selo"] == "pronto" else "quase" if ck["selo"] == "quase" else "teste")
    out = {
        "forma": forma, "nomeForma": nome_f, "id": vid, "nome": nome, "grupo": grupo,
        "situacao": situacao, "selo": ck["selo"], "passam": ck["passam"], "total": ck["total"],
        "condicoes": [{"id": i["id"], "ok": i["ok"], "txt": i["txt"]} for i in ck["itens"]],
        "dias": e.get("dias"), "cedo": e.get("cedo"), "periodo": arred(e.get("periodo")), "mes": arred(e.get("mes")),
        "faixaMes": arred(e.get("faixaMes")), "ano": arred(e.get("ano")), "retorno": arred(t["retorno"]),
        "queda": arred(t["queda"]), "nLiq": t.get("nLiq") or 0, "semaforo": r["sem"], "risco": r["risco"],
        "frente": r["frente"], "aproximado": r.get("aproximado", False), "placar": entra,
        "semana": arred(variacao(t["pts"], 7)), "ordem": arred(valor_ordem(r["e"], t)),
        "sharpe": arred(((r.get("m") or {}).get("sharpe")) if r.get("m") else sharpe_de(t["pts"], cdi_ano)),
        "serie": serie_curta(t["pts"]),
    }
    if cem:
        out["cemiterio"] = {"tipo": cem["tipo"], "motivo": cem["motivo"]}
    if extra:
        out.update(extra)
    return out


def montar(p: dict, d: dict | None) -> dict:
    refs = refs_de(p)
    cdi = cdi_taxas(refs)
    versoes = []
    formas = {}
    # copy trading: cada jeito de copiar é uma versão ("todas as carteiras, no mesmo jeito")
    if d and d.get("carteiras"):
        cdi_c = cdi_taxas(d)
        formas["copia"] = {"nome": "Copy trading", "arquivo": "resumo.json", "ramo": "mercado", "agora": d.get("agora")}
        for k in combos(d):
            r = resumo_copia(d, k)
            if not r:
                continue
            ck = checklist_da_copia(d, r, k)
            versoes.append(linha_versao("copia", "Copy trading", k, nome_jeito(k), None, r, ck, True, cdi_c["ano"],
                                        {"carteiras": r["t"]["n"]}))
    for k in formas_presentes(p):
        f = p["formas"][k]
        ind = ((p.get("indice") or {}).get("formas") or {}).get(k) or {}
        formas[k] = {"nome": nome_forma(p, k), "arquivo": ind.get("arquivo"), "ramo": "papel", "agora": f.get("agora"),
                     "ok": ind.get("ok", True), "frase": f.get("frase"), "padrao": f.get("padrao")}
        for v in f.get("versoes") or []:
            r = resumo_versao(p, f, v)
            if not r:
                continue
            fora, existe = fora_da_versao(k, f, v["id"])
            ck = checklist(e=r["e"], t=r["t"], sem=r["sem"], janelas=(v.get("historico") or {}).get("janelas"),
                           fora=fora, fora_existe=existe, sorte=exame_da_versao(k, v, r))
            extra = {"pool": v["pool"]} if v.get("pool") else None
            versoes.append(linha_versao(k, formas[k]["nome"], v["id"], nome_versao(f, v), v.get("grupo"), r, ck,
                                        entra_no_placar(f, v), cdi["ano"], extra))
    # o Placar: a melhor versão de cada forma (sem as réguas), do maior % ao mês para o menor
    melhor = {}
    for x in versoes:
        if not x["placar"]:
            continue
        m = melhor.get(x["forma"])
        if m is None or x["ordem"] > m["ordem"]:
            melhor[x["forma"]] = x
    placar = sorted(melhor.values(), key=lambda x: -x["ordem"])
    return {
        "v": VERSAO, "agora": int(p.get("agora") or 0), "agoraCopia": (d or {}).get("agora"),
        "cdi": {"ano": arred(cdi["ano"]), "mes": arred(cdi["mes"])},
        "formas": formas,
        "versoes": versoes,
        "placar": [{"forma": x["forma"], "id": x["id"]} for x in placar],
        "contagem": {s: sum(1 for x in versoes if x["placar"] and x["situacao"] == s) for s in ("pronto", "quase", "teste", "cemiterio")},
        "evolucao": campeas(p, d),
    }


# ------------------------------------------------------------------ Evolução: a campeã de cada espécie


def campeas(p, d) -> list:
    """A Evolução "as campeãs primeiro": uma linha por espécie com a campeã (ou a melhor da liga), o ao vivo dela e do
    controle no mesmo período e as semanas seguidas vencendo o controle (evolucao.js `parteCampea` do app 1.0). A
    liga inteira e o laboratório ficam no arquivo da forma, baixado só quando a espécie é aberta (`arquivo`)."""
    fs = p.get("formas") or {}
    fontes = [("evolucao.json", fs.get("evolucao"), "papel"), ("resumo.json", (d or {}).get("evolucao"), "mercado")]
    fontes += [(f"{k}.json", (fs.get(k) or {}).get("evolucao"), "papel")
               for k in ("cofres", "funding", "opcoes", "previsao", "apostas", "looping", "pools", "memes")]
    out = []
    for arq, ev, ramo in fontes:
        if not isinstance(ev, dict):
            continue
        k = (ev.get("regras") or {}).get("semanasCoroa") or 4
        for f in ev.get("formas") or []:
            for e in f.get("especies") or []:
                linha = linha_especie(e, k)
                if linha:
                    out.append({"forma": f.get("id"), "nomeForma": f.get("nome"), "arquivo": arq, "ramo": ramo, **linha})
    out.sort(key=lambda x: (not x["campea"], -x["seguidas"], -((x["retorno"] or 0) - (x["controle"]["retorno"] or 0))))
    return out


def alvo_de(L):
    pop = (L or {}).get("pop") or []
    if not pop:
        return None, False
    c = L.get("campea")
    if c:
        v = next((x for x in pop if x.get("id") == c.get("id")), None)
        if v:
            return v, True
    com_nota = [x for x in pop if x.get("media") is not None]
    return (com_nota[0] if com_nota else pop[0]), False


def seguidas(v, ctrl):
    nc = {x[0]: x[1] for x in (ctrl or {}).get("notas") or []}
    n = 0
    for w, nota, *_ in sorted((v or {}).get("notas") or [], key=lambda x: x[0], reverse=True):
        c = nc.get(w)
        if c is None or not (nota > c):
            break
        n += 1
    return n


def rebase(pts, desde):
    r = [x for x in pts or [] if not desde or x[0] >= desde]
    if not r or not (r[0][1] > 0):
        return []
    k = 1000 / r[0][1]
    return [[dd, round(v * k, 2)] for dd, v in r]


def linha_especie(e, k):
    L = e.get("liga") or {}
    v, campea = alvo_de(L)
    top = ((e.get("lab") or {}).get("pop") or [None])[0]
    base = {"especie": e.get("id"), "nome": e.get("nome"), "icone": e.get("icone"), "k": k,
            "geracao": (e.get("lab") or {}).get("g"), "semanas": len(L.get("semanas") or [])}
    if not v:
        # a liga ainda não começou: só a melhor do laboratório
        return {**base, "campea": False, "comecando": True, "seguidas": 0, "retorno": None, "desde": None,
                "versao": {"id": top.get("id"), "nome": top.get("nome"), "descricao": top.get("descricao")} if top else None,
                "controle": {"nome": (e.get("controle") or {}).get("nome"), "retorno": None}, "serie": [], "serieControle": []}
    ctrl = L.get("controle") or {}
    vivo = v.get("aoVivo") or {}
    serie = vivo.get("serie") or []
    desde = serie[0][0] if serie else None
    sc = rebase((ctrl.get("aoVivo") or {}).get("serie"), desde)
    return {**base, "campea": campea, "comecando": False, "seguidas": seguidas(v, ctrl), "desde": desde,
            "retorno": arred(vivo.get("retorno")), "media": arred(v.get("media")),
            "versao": {"id": v.get("id"), "nome": v.get("nome"), "descricao": v.get("descricao"), "tipo": v.get("tipo")},
            "controle": {"nome": (e.get("controle") or {}).get("nome"), "media": arred(ctrl.get("media")),
                         "retorno": arred(sc[-1][1] / 1000 - 1) if sc else None},
            "serie": serie_curta(serie), "serieControle": serie_curta(sc)}


def ler(caminho):
    with open(caminho, encoding="utf-8") as f:
        return json.load(f)


def carregar_papel(pasta: str) -> dict:
    indice = ler(os.path.join(pasta, "indice.json"))
    formas = {}
    for k, f in (indice.get("formas") or {}).items():
        a = (f or {}).get("arquivo")
        if a and os.path.exists(os.path.join(pasta, a)):
            formas[k] = ler(os.path.join(pasta, a))
    return {"agora": indice.get("agora"), "indice": indice, "formas": formas}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--papel", required=True)
    ap.add_argument("--mercado")
    ap.add_argument("--saida", required=True)
    a = ap.parse_args()
    p = carregar_papel(a.papel)
    d = ler(os.path.join(a.mercado, "resumo.json")) if a.mercado and os.path.exists(os.path.join(a.mercado, "resumo.json")) else None
    out = montar(p, d)
    with open(a.saida, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, separators=(",", ":"))
    print(f"app.json: {len(out['versoes'])} versões, {os.path.getsize(a.saida) / 1e3:.0f} KB")


if __name__ == "__main__":
    main()
