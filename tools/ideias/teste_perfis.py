"""Teste dos canais acompanhados com foto e números (perfis.py), com páginas de mentira no formato real do YouTube
(cabeçalho pageHeaderViewModel de 12/2026): python3 tools/ideias/teste_perfis.py"""
from __future__ import annotations

import datetime as dt
import json
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import descobrir as D  # noqa: E402
import perfis as P  # noqa: E402

AGORA = dt.datetime(2026, 12, 10, 12, tzinfo=dt.timezone.utc)
CID = "UCgO3Yasdf1gbLwtbZ69o_6w"


def pagina(insc="16,7 mil inscritos", vids="875 vídeos"):
    d = {"header": {"pageHeaderRenderer": {"pageTitle": "Canal do Marinho", "content": {"pageHeaderViewModel": {
            "image": {"decoratedAvatarViewModel": {"avatar": {"avatarViewModel": {"image": {"sources": [
                {"url": "https://yt3.googleusercontent.com/abc=s72-c-k-c0x00ffffff-no-rj", "width": 72}]}}}}},
            "metadata": {"contentMetadataViewModel": {"metadataRows": [
                {"metadataParts": [{"text": {"content": "@NovoCanaldoMarinho"}}]},
                {"metadataParts": [{"text": {"content": insc}, "accessibilityLabel": insc}, {"text": {"content": vids}}]}]}}}}}},
         "metadata": {"channelMetadataRenderer": {"title": "Canal do Marinho", "description": "Jogos NFT e pools.\n",
            "avatar": {"thumbnails": [{"url": "https://yt3.googleusercontent.com/abc=s900-c-k-c0x00ffffff-no-rj"}]},
            "vanityChannelUrl": "http://www.youtube.com/@NovoCanaldoMarinho"}}}
    return "<html><script>var ytInitialData = " + json.dumps(d) + ";</script></html>"


def feed(dias_views):
    es = "".join(f"""<entry><yt:videoId>v{i}</yt:videoId><title>Vídeo {i}</title>
      <published>{(AGORA - dt.timedelta(days=d)).isoformat()}</published>
      <media:group><media:community><media:starRating count="{v // 20}" average="5.00"/>
      <media:statistics views="{v}"/></media:community></media:group></entry>""" for i, (d, v) in enumerate(dias_views))
    return ('<feed xmlns="http://www.w3.org/2005/Atom" xmlns:yt="http://www.youtube.com/xml/schemas/2015" '
            f'xmlns:media="http://search.yahoo.com/mrss/">{es}</feed>')


def escrever(pasta, url, texto):
    with open(os.path.join(pasta, D.RedeFalsa.nome(url)), "w", encoding="utf-8") as f:
        f.write(texto)


def main():
    ok = 0
    # números em português
    assert P.numero("16,7 mil inscritos") == 16700
    assert P.numero("1,2 mi de inscritos") == 1200000
    assert P.numero("875 vídeos") == 875
    assert P.numero("1.234 vídeos") == 1234
    ok += 1
    # a página
    pg = P.ler_pagina(pagina())
    assert pg["inscritos"] == 16700 and pg["videos"] == 875, pg
    assert pg["foto"].endswith("=s176-c-k-c0x00ffffff-no-rj"), pg["foto"]
    assert pg["handle"] == "NovoCanaldoMarinho" and pg["descricao"] == "Jogos NFT e pools.", pg
    ok += 1
    tmp = tempfile.mkdtemp()
    try:
        pags, dados = os.path.join(tmp, "p"), os.path.join(tmp, "d")
        os.makedirs(pags)
        os.makedirs(dados)
        escrever(pags, P.PAGINA.format(CID), pagina())
        escrever(pags, P.FEED.format(CID), feed([(1, 1000), (5, 3000), (12, 2000), (40, 9000)]))
        with open(os.path.join(dados, "indice.json"), "w") as f:
            json.dump({"canais": {"marinho": {"channel_id": CID}}, "videos": [
                {"id": "a", "canal": "marinho", "transcricao": True, "visto": "2026-12-09T00:00:00Z"},
                {"id": "b", "canal": "marinho", "transcricao": False, "visto": "2026-12-01T00:00:00Z"},
                {"id": "c", "canal": "outro", "transcricao": True}]}, f)
        # um histórico de 31 dias atrás para o crescimento
        with open(os.path.join(dados, "canais.json"), "w") as f:
            json.dump({"em": "2026-11-09T12:00:00Z", "canais": [{"chave": "marinho", "historico": [
                {"dia": "2026-11-09", "inscritos": 15000, "videos": 860}]}]}, f)
        cfg = {"canais": [{"chave": "marinho", "nome": "Canal do Marinho", "handle": "novocanaldomarinho",
                           "channel_id": CID, "foco": "pools"},
                          {"chave": "semid", "nome": "Sem id"}]}
        assert P.precisa(dados, 20, AGORA)
        out = P.rodada(dados, cfg, D.RedeFalsa(pags, lambda *a: None), lambda *a: None, AGORA)
        m = out["canais"][0]
        assert m["inscritos"] == 16700 and m["videos"] == 875 and m["foto"], m
        assert m["cresc30"] == {"inscritos": 1700, "videos": 15, "dias": 31}, m["cresc30"]
        r = m["recentes"]
        assert r["n"] == 4 and r["viewsMedia"] == 3750 and r["viewsMediana"] == 2500, r
        assert r["porMes"] == 3.0 and r["melhor"]["id"] == "v3" and r["curtidasMedia"] == 188, r
        assert m["antena"] == {"achados": 2, "comTranscricao": 1, "ultimoVisto": "2026-12-09T00:00:00Z"}, m["antena"]
        assert out["canais"][1]["erro"] == "sem channel_id"
        ok += 1
        # página fora do ar: fica com os números de antes
        os.remove(os.path.join(pags, D.RedeFalsa.nome(P.PAGINA.format(CID))))
        out2 = P.rodada(dados, cfg, D.RedeFalsa(pags, lambda *a: None), lambda *a: None, AGORA + dt.timedelta(days=1))
        m2 = out2["canais"][0]
        assert m2["inscritos"] == 16700 and m2["foto"] and "página" in m2["erro"], m2
        assert not P.precisa(dados, 20, AGORA + dt.timedelta(days=1, hours=2))
        ok += 1
    finally:
        shutil.rmtree(tmp)
    print(f"ok: {ok} blocos")


if __name__ == "__main__":
    main()
