"""Os canais acompanhados, com foto e números (pedido do Alediov, 10/12/2026: "ver quais são os canais do YouTube que
estão sendo acompanhados, com foto, nome e estatísticas de cada canal", na aba Ideias do Órbita 2.0).

Só páginas públicas, sem chave e sem conta (o mesmo caminho da antena):
- a página do canal (`/channel/UC…`): a foto (`channelMetadataRenderer.avatar`), a descrição e, no cabeçalho, os
  inscritos e o total de vídeos ("16,7 mil inscritos", "875 vídeos");
- o feed RSS (os 15 últimos vídeos): visualizações e curtidas de cada um (`media:statistics`, `media:starRating`),
  daí a média e a mediana recentes, o melhor vídeo e quantos por mês;
- o `indice.json` da antena (mesma pasta): quantos vídeos ela achou, quantos com transcrição, o último visto.

Guarda um histórico diário (inscritos e vídeos, até `DIAS_HISTORICO` dias) para mostrar o crescimento em 30 dias.
Roda dentro do ideias.yml, no máximo uma vez a cada `--cada` horas (padrão 20). O YouTube às vezes recusa os IPs do
Actions: o canal que falha fica com os números da vez anterior e o `erro`.

Saída: `canais.json` na pasta `--dados` (o ramo `ideias`): {versao, em, canais: [{chave, nome, handle, channel_id,
url, foto, descricao, foco, seguidoEm, sugerido, inscritos, videos, cresc30 {inscritos, videos, dias}, historico
[{dia, inscritos, videos}], recentes {n, viewsMedia, viewsMediana, curtidasMedia, porMes, ultimo, melhor {id, titulo,
views, url}}, antena {achados, comTranscricao, ultimoVisto}, atualizado, erro}]}.
Uso: python3 -I tools/ideias/perfis.py --dados dados [--config …] [--cada 20] [--falso pasta]
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import descobrir as D  # noqa: E402

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CONFIG = os.path.join(RAIZ, "config", "ideias-canais.json")
PAGINA = "https://www.youtube.com/channel/{}"
FEED = "https://www.youtube.com/feeds/videos.xml?channel_id={}"
NS = {"a": "http://www.w3.org/2005/Atom", "yt": "http://www.youtube.com/xml/schemas/2015",
      "media": "http://search.yahoo.com/mrss/"}
DIAS_HISTORICO = 400
VERSAO = 1


def agora_utc():
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0)


def iso(t):
    return t.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _quando(s):
    try:
        return dt.datetime.fromisoformat(str(s).replace("Z", "+00:00"))
    except (TypeError, ValueError):
        return None


def numero(txt):
    """'16,7 mil inscritos' → 16700; '1,2 mi de inscritos' → 1200000; '875 vídeos' → 875; '1.234 vídeos' → 1234."""
    return D.inscritos_num(txt)


def _textos(obj):
    """Todos os `content`/`simpleText` de um pedaço do JSON."""
    if isinstance(obj, dict):
        for k, v in obj.items():
            if k in ("content", "simpleText") and isinstance(v, str):
                yield v
            else:
                yield from _textos(v)
    elif isinstance(obj, list):
        for x in obj:
            yield from _textos(x)


def ler_pagina(pagina):
    """A página do canal → {nome, foto, descricao, handle, inscritos, videos} (o que achar)."""
    d = D.dados_iniciais(pagina) or {}
    meta = (d.get("metadata") or {}).get("channelMetadataRenderer") or {}
    out = {}
    if meta.get("title"):
        out["nome"] = meta["title"]
    fotos = ((meta.get("avatar") or {}).get("thumbnails") or [])
    if fotos:
        out["foto"] = re.sub(r"=s\d+-", "=s176-", fotos[-1].get("url", ""))
    if meta.get("description") is not None:
        out["descricao"] = meta["description"].strip()[:600]
    m = re.search(r"/@([^/?\"]+)", meta.get("vanityChannelUrl") or "")
    if m:
        out["handle"] = m.group(1)
    for t in _textos(d.get("header") or {}):
        b = D.dobrar(t)
        if "inscrit" in b or "subscriber" in b:
            out.setdefault("inscritos", numero(t))
        elif re.search(r"\bvideos?\b", b) and re.search(r"\d", b):
            out.setdefault("videos", numero(t))
        elif t.startswith("@") and "handle" not in out:
            out["handle"] = t[1:]
    if "foto" not in out:  # cabeçalho novo sem o metadata
        m = re.search(r'"(https://yt3\.(?:googleusercontent|ggpht)\.com/[^"]+)"', pagina)
        if m:
            out["foto"] = re.sub(r"=s\d+-", "=s176-", m.group(1))
    return out


def ler_feed(texto):
    """O feed do canal → [{id, titulo, publicado, views, curtidas}]."""
    raiz = D.xml_de(texto)
    out = []
    for e in raiz.findall("a:entry", NS):
        vid = e.findtext("yt:videoId", None, NS)
        if not vid:
            continue
        st = e.find("media:group/media:community/media:statistics", NS)
        es = e.find("media:group/media:community/media:starRating", NS)
        def inteiro(el, attr):
            try:
                return int(el.get(attr)) if el is not None and el.get(attr) is not None else None
            except ValueError:
                return None
        out.append({"id": vid, "titulo": (e.findtext("a:title", "", NS) or "").strip(),
                    "publicado": e.findtext("a:published", None, NS),
                    "views": inteiro(st, "views"), "curtidas": inteiro(es, "count")})
    return out


def recentes(videos, agora):
    """Os números dos últimos vídeos do feed."""
    if not videos:
        return None
    vs = [v["views"] for v in videos if v.get("views") is not None]
    cs = [v["curtidas"] for v in videos if v.get("curtidas") is not None]
    datas = sorted(q for q in (_quando(v.get("publicado")) for v in videos) if q)
    por_mes = None
    if datas:
        janela = [q for q in datas if (agora - q).days < 30]
        if len(datas) >= 15 and (agora - datas[0]).days < 30:
            # o feed só tem 15: todos no último mês = pelo menos isso; estima pelo intervalo
            dias = max(1.0, (agora - datas[0]).total_seconds() / 86400)
            por_mes = round(len(datas) / dias * 30, 1)
        else:
            por_mes = float(len(janela))
    melhor = max((v for v in videos if v.get("views") is not None), key=lambda v: v["views"], default=None)
    return {
        "n": len(videos),
        "viewsMedia": round(sum(vs) / len(vs)) if vs else None,
        "viewsMediana": round(statistics.median(vs)) if vs else None,
        "curtidasMedia": round(sum(cs) / len(cs)) if cs else None,
        "porMes": por_mes,
        "ultimo": iso(datas[-1]) if datas else None,
        "melhor": {"id": melhor["id"], "titulo": melhor["titulo"], "views": melhor["views"],
                   "url": f"https://www.youtube.com/watch?v={melhor['id']}"} if melhor else None,
    }


def antena(indice, chave):
    vs = [v for v in (indice.get("videos") or []) if v.get("canal") == chave]
    vistos = sorted((v.get("visto") or "") for v in vs if v.get("visto"))
    return {"achados": len(vs), "comTranscricao": sum(1 for v in vs if v.get("transcricao")),
            "ultimoVisto": vistos[-1] if vistos else None}


def crescimento(hist, agora, dias=30):
    """Diferença entre o registro de hoje e o mais perto de `dias` atrás (pelo menos 7 dias de distância)."""
    if len(hist) < 2:
        return None
    hoje = hist[-1]
    alvo = (agora - dt.timedelta(days=dias)).date().isoformat()
    antes = [h for h in hist[:-1] if h["dia"] <= alvo] or hist[:1]
    base = antes[-1]
    d = (dt.date.fromisoformat(hoje["dia"]) - dt.date.fromisoformat(base["dia"])).days
    if d < 7:
        return None
    sub = lambda k: (hoje[k] - base[k]) if hoje.get(k) is not None and base.get(k) is not None else None  # noqa: E731
    return {"inscritos": sub("inscritos"), "videos": sub("videos"), "dias": d}


def precisa(dados, cada, agora):
    ant = D.ler_json(os.path.join(dados, "canais.json"), {}) or {}
    q = _quando(ant.get("em"))
    return not q or (agora - q).total_seconds() >= cada * 3600


def rodada(dados, config, rede, log, agora=None):
    agora = agora or agora_utc()
    indice = D.ler_json(os.path.join(dados, "indice.json"), {}) or {}
    ant = {c.get("chave"): c for c in (D.ler_json(os.path.join(dados, "canais.json"), {}) or {}).get("canais", [])}
    hoje = agora.date().isoformat()
    saida = []
    for c in config.get("canais", []):
        chave = c["chave"]
        cid = c.get("channel_id") or (indice.get("canais", {}).get(chave) or {}).get("channel_id")
        velho = ant.get(chave) or {}
        p = {"chave": chave, "nome": c.get("nome") or chave, "handle": c.get("handle"), "channel_id": cid,
             "url": f"https://www.youtube.com/channel/{cid}" if cid else (f"https://www.youtube.com/@{c['handle']}" if c.get("handle") else None),
             "foco": c.get("foco"), "seguidoEm": c.get("seguidoEm"), "sugerido": bool(c.get("sugerido")),
             "foto": velho.get("foto"), "descricao": velho.get("descricao"),
             "inscritos": velho.get("inscritos"), "videos": velho.get("videos"),
             "historico": list(velho.get("historico") or []), "recentes": velho.get("recentes"),
             "atualizado": velho.get("atualizado"), "erro": None}
        erros = []
        if cid:
            try:
                pg = ler_pagina(rede.texto(PAGINA.format(cid)))
                for k in ("foto", "descricao", "inscritos", "videos"):
                    if pg.get(k) is not None:
                        p[k] = pg[k]
                if pg.get("handle") and not p["handle"]:
                    p["handle"] = pg["handle"]
                p["atualizado"] = iso(agora)
            except Exception as e:  # noqa: BLE001
                erros.append(f"página: {e}")
            try:
                p["recentes"] = recentes(ler_feed(rede.texto(FEED.format(cid))), agora)
            except Exception as e:  # noqa: BLE001
                erros.append(f"feed: {e}")
        else:
            erros.append("sem channel_id")
        if p["inscritos"] is not None or p["videos"] is not None:
            hist = [h for h in p["historico"] if h.get("dia") != hoje]
            hist.append({"dia": hoje, "inscritos": p["inscritos"], "videos": p["videos"]})
            corte = (agora - dt.timedelta(days=DIAS_HISTORICO)).date().isoformat()
            p["historico"] = [h for h in hist if h["dia"] >= corte]
        p["cresc30"] = crescimento(p["historico"], agora)
        p["antena"] = antena(indice, chave)
        p["erro"] = "; ".join(erros) or None
        diz = lambda x: "?" if x is None else x  # noqa: E731
        log(f"{chave}: {diz(p['inscritos'])} inscritos, {diz(p['videos'])} vídeos" + (f" ({p['erro']})" if p["erro"] else ""))
        saida.append(p)
    out = {"versao": VERSAO, "em": iso(agora),
           "sobre": "Canais que a antena de ideias acompanha, com foto e números públicos (tools/ideias/perfis.py).",
           "canais": saida}
    with open(os.path.join(dados, "canais.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
        f.write("\n")
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--dados", required=True)
    ap.add_argument("--config", default=CONFIG)
    ap.add_argument("--cada", type=float, default=20, help="horas entre duas buscas")
    ap.add_argument("--falso", help="pasta com páginas de mentira (teste)")
    a = ap.parse_args(argv)
    log = D.Log(quem="perfis")
    agora = agora_utc()
    if not precisa(a.dados, a.cada, agora):
        log("canais.json tem menos de", a.cada, "h: nada a fazer")
        return 0
    rede = D.RedeFalsa(a.falso, log) if a.falso else D.Rede(log)
    rodada(a.dados, D.ler_json(a.config), rede, log, agora)
    log.guardar(a.dados)
    return 0


if __name__ == "__main__":
    sys.exit(main())
