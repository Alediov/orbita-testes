"""Testes da antena de ideias (sem rede: feed, página do canal, yt-dlp e youtube-transcript-api de mentira).
Uso: python3 tools/ideias/teste_ideias.py"""
from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)

import ideias as I  # noqa: E402

CONFIG = {"canais": [
    {"chave": "a", "nome": "Canal A", "handle": "canala", "channel_id": "UC" + "a" * 22},
    {"chave": "b", "nome": "Canal B", "handle": "canalb", "channel_id": "UC" + "x" * 22},  # id velho: feed 404
]}
ID_B = "UC" + "b" * 22


def feed(ids, base="2026-11-0"):
    entradas = "".join(f"""
 <entry><id>yt:video:{v}</id><yt:videoId>{v}</yt:videoId><title>Vídeo {v} &amp; mais</title>
  <published>{base}{i + 1}T12:00:00+00:00</published>
  <media:group><media:title>Vídeo {v}</media:title><media:description>Link: https://exemplo.test/{v}</media:description></media:group>
 </entry>""" for i, v in enumerate(ids))
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/"
 xmlns="http://www.w3.org/2005/Atom"><title>Canal</title>{entradas}</feed>"""


VTT = """WEBVTT
Kind: captions
Language: pt

00:00:00.000 --> 00:00:02.000 align:start position:0%

olá<00:00:00.500><c> pessoal</c><00:00:01.000><c> hoje</c>

00:00:02.000 --> 00:00:02.010 align:start position:0%
olá pessoal hoje


00:00:02.010 --> 00:00:04.000 align:start position:0%
olá pessoal hoje
vamos<00:00:02.500><c> ver</c><00:00:03.000><c> a</c><00:00:03.500><c> faucet</c>

00:00:04.000 --> 00:00:06.000
[Música]
"""


class Rede:
    def __init__(self, feeds):
        self.feeds, self.pedidos = feeds, []

    def __call__(self, url, prazo=30):
        self.pedidos.append(url)
        if "feeds/videos.xml" in url:
            cid = url.split("channel_id=")[1]
            if cid not in self.feeds:
                raise RuntimeError("HTTP Error 404: Not Found")
            return self.feeds[cid]
        if url.endswith("/@canalb"):
            return '<html>..."externalId":"' + ID_B + '"...</html>'
        raise RuntimeError("URL inesperada " + url)


class YtFalso(I.YtDlp):
    """Responde como o yt-dlp: a lista dos envios e, na transcrição, grava .vtt e .info.json na pasta do -o."""

    def __init__(self, envios, sem_legenda=(), bloqueado=()):
        super().__init__(exe="yt-dlp", rodar=self.rodar_falso)
        self.envios, self.sem, self.bloq, self.chamadas = envios, set(sem_legenda), set(bloqueado), []

    def rodar_falso(self, args, prazo=180):
        self.chamadas.append(args)
        url = args[-1]
        if "--flat-playlist" in args:
            cid = "UC" + url.split("list=UU")[1]
            return 0, json.dumps({"entries": [{"id": v, "title": f"Antigo {v}", "duration": 61}
                                              for v in self.envios.get(cid, [])]}), ""
        vid = url.split("v=")[1]
        if vid in self.bloq:
            return 1, "", "ERROR: [youtube] " + vid + ": Sign in to confirm you're not a bot."
        pasta = os.path.dirname(args[args.index("-o") + 1])
        with open(os.path.join(pasta, f"{vid}.info.json"), "w") as fh:
            json.dump({"id": vid, "duration": 754, "upload_date": "20261020", "title": f"Título {vid}",
                       "description": "desc " + vid}, fh)
        if vid in self.sem:
            return 0, "", ""
        with open(os.path.join(pasta, f"{vid}.pt.vtt"), "w") as fh:
            fh.write(VTT)
        return 0, "", ""


def api_falsa(ok, so_ingles=()):
    """O youtube-transcript-api: imprime o JSON das falas ou o motivo."""
    def rodar(args, prazo=180):
        vid, codigos = args[1], args[args.index("--languages") + 1:]
        if vid in ok or (vid in so_ingles and "en" in codigos):
            return 0, json.dumps([[{"text": "texto"}, {"text": "pela &amp; API"}, {"text": "[Música]"}]]), ""
        return 0, SEM_LEGENDA.format(vid), ""
    return I.TranscriptApi(exe="youtube_transcript_api", rodar=rodar)


SEM_LEGENDA = """
Could not retrieve a transcript for the video https://www.youtube.com/watch?v={}! This is most likely caused by:

No transcripts were found for any of the requested language codes: ['pt']

If you are sure that the described cause is not responsible for this error, please create an issue at https://x.test/i"""


def teste_vtt():
    t = I.vtt_para_texto(VTT)
    assert t == "olá pessoal hoje vamos ver a faucet", t
    srt = "1\n00:00:01,000 --> 00:00:02,000\nUm <i>dois</i>\n\n2\n00:00:02,000 --> 00:00:03,000\ntrês\n"
    assert I.vtt_para_texto(srt) == "Um dois três"


def teste_erros():
    assert I.classificar_erro("Sign in to confirm you're not a bot") == "bloqueio do YouTube a este IP"
    assert I.classificar_erro("HTTP Error 429: Too Many Requests") == "bloqueio do YouTube a este IP"
    assert I.classificar_erro("NoTranscriptFound") == "sem legendas"
    assert I.classificar_erro("This live event will begin in 3 hours") == "estreia ou ao vivo ainda não aconteceu"
    assert I.classificar_erro("Private video").startswith("vídeo indisponível")


    assert I.classificar_erro(SEM_LEGENDA.format("x")) == "sem legendas"
    estranho = SEM_LEGENDA.replace("No transcripts were found for any", "YouTube changed the shape of any")
    assert I.classificar_erro(estranho).startswith("erro: YouTube changed the shape"), "o motivo, e não o pedido de ajuda"
    assert I.classificar_erro("ERROR: a\nERROR: b\n") == "erro: ERROR: b" and I.classificar_erro("") == "erro: ?"


def teste_api_por_idioma():
    api = api_falsa({"p"}, so_ingles={"e"})
    assert api.transcrever("p") == {"texto": "texto pela & API", "idioma": "pt", "info": {}}
    assert api.transcrever("e")["idioma"] == "en"
    try:
        api.transcrever("nada")
        raise AssertionError("tinha de falhar")
    except I.SemTranscricao as e:
        assert I.classificar_erro(str(e)) == "sem legendas"


def teste_bloqueios_no_meio():
    """Um sucesso no começo não pode deixar a rodada insistir 40 vezes com o IP bloqueado (22/12/2026)."""
    d = tempfile.mkdtemp()
    try:
        cid = CONFIG["canais"][0]["channel_id"]
        ids = [f"v{i}" for i in range(1, 10)]
        yt = YtFalso({}, bloqueado=set(ids) - {"v8"})  # do mais novo ao mais velho: v9 bloqueado, v8 ok, o resto não
        idx = I.rodada(d, {"canais": [CONFIG["canais"][0]]}, baixar_fn=Rede({cid: feed(ids)}), ytdlp=yt,
                       api=api_falsa(set()), pausa=0, log=I.Log(eco=False), inicio=0, agora="2026-11-20T10:00:00Z")
        assert len(yt.chamadas) == 7 and idx["comTranscricao"] == 1, len(yt.chamadas)
        assert sum(v["tentativas"] for v in idx["videos"]) == 7
    finally:
        shutil.rmtree(d)


def teste_datas():
    assert I.data_do_item("Tue, 10 Nov 2026 12:00:00 -0300") == "2026-11-10T15:00:00Z"
    assert I.data_do_item("2026-11-10T12:00:00+02:00") == "2026-11-10T10:00:00Z"
    assert I.data_do_item("Tue, 10 Nov 2026 12:00:00 GMT") == "2026-11-10T12:00:00Z"
    assert I.data_do_item("ontem") is None and I.data_do_item(None) is None


def teste_channel_id():
    assert I.channel_id_da_pagina('x "externalId":"' + ID_B + '" y') == ID_B
    assert I.channel_id_da_pagina('<link href="https://www.youtube.com/channel/' + ID_B + '">') == ID_B
    assert I.channel_id_da_pagina("nada") is None


def teste_rodada():
    d = tempfile.mkdtemp()
    try:
        ida = CONFIG["canais"][0]["channel_id"]
        rede = Rede({ida: feed(["a1", "a2"]), ID_B: feed(["b1"])})
        yt = YtFalso({ida: ["a1", "a2", "a3", "a4"], ID_B: ["b1", "b2"]}, sem_legenda={"a3"}, bloqueado={"b2"})
        api = api_falsa({"b2"})
        log = I.Log(eco=False)
        idx = I.rodada(d, CONFIG, baixar_fn=rede, ytdlp=yt, api=api, inicio=30, pausa=0, log=log,
                       agora="2026-11-09T10:00:00Z")
        assert idx["canais"]["b"]["channel_id"] == ID_B, idx["canais"]["b"]  # achou o id novo pelo handle
        assert idx["canais"]["b"]["feed"] is True
        ids = {v["id"] for v in idx["videos"]}
        assert ids == {"a1", "a2", "a3", "a4", "b1", "b2"}, ids
        v = json.load(open(os.path.join(d, "videos", "a1.json")))
        assert v["transcricao"] == "olá pessoal hoje vamos ver a faucet" and v["fonte"] == "yt-dlp", v
        assert v["titulo"] == "Vídeo a1 & mais" and v["descricao"] == "Link: https://exemplo.test/a1"
        assert v["publicado"].startswith("2026-11-01") and v["duracao"] == 754 and v["url"].endswith("v=a1")
        a3 = json.load(open(os.path.join(d, "videos", "a3.json")))
        assert a3["transcricao"] is None and "sem legendas" in a3["motivoSemTranscricao"], a3
        assert a3["publicado"].startswith("2026-10-20") and a3["tentativas"] == 1  # data pelo info.json
        b2 = json.load(open(os.path.join(d, "videos", "b2.json")))
        assert b2["fonte"] == "youtube-transcript-api" and b2["transcricao"] == "texto pela & API", b2
        assert idx["comTranscricao"] == 5 and idx["total"] == 6
        assert idx["rodadas"][-1]["metodos"]["yt-dlp"]["falhas"] == 2
        assert os.path.exists(os.path.join(d, "indice.json"))
        # índice sem o texto, mais novo primeiro (os sem data no fim)
        assert "transcricao" in idx["videos"][0] and idx["videos"][0]["transcricao"] is True
        assert idx["videos"][0]["id"] == "a2"

        # 2ª rodada: sem a 1ª lista (o canal já tem vídeos), só o feed novo; a3 é tentado de novo
        rede.feeds[ida] = feed(["a5", "a1", "a2"])
        yt.chamadas.clear()
        yt.sem.discard("a3")
        idx = I.rodada(d, CONFIG, baixar_fn=rede, ytdlp=yt, api=api, pausa=0, log=log, agora="2026-11-09T22:00:00Z")
        assert not any("--flat-playlist" in c for c in yt.chamadas)
        vistos = [c[-1].split("v=")[1] for c in yt.chamadas]
        assert vistos == ["a5", "a3"], vistos  # nunca tentado antes; só os sem transcrição
        assert idx["comTranscricao"] == 7 and idx["total"] == 7
        a5 = json.load(open(os.path.join(d, "videos", "a5.json")))
        assert a5["visto"] == "2026-11-09T22:00:00Z"
        a1 = json.load(open(os.path.join(d, "videos", "a1.json")))
        assert a1["visto"] == "2026-11-09T10:00:00Z"  # não muda
        assert len(idx["rodadas"]) == 2
    finally:
        shutil.rmtree(d)


def teste_limites():
    d = tempfile.mkdtemp()
    try:
        ida = CONFIG["canais"][0]["channel_id"]
        cfg = {"canais": [CONFIG["canais"][0]]}
        rede = Rede({ida: feed(["v1", "v2", "v3", "v4", "v5", "v6", "v7"])})
        yt = YtFalso({}, bloqueado={f"v{i}" for i in range(1, 8)})
        log = I.Log(eco=False)
        idx = I.rodada(d, cfg, baixar_fn=rede, ytdlp=yt, api=api_falsa(set()), pausa=0,
                       log=log, inicio=0)
        assert len([c for c in yt.chamadas if "--flat-playlist" not in c]) == 5  # para depois de 5 bloqueios
        assert idx["total"] == 7 and idx["comTranscricao"] == 0
        v = json.load(open(os.path.join(d, "videos", "v7.json")))  # metadados guardados mesmo sem transcrição
        assert v["titulo"] and v["transcricao"] is None
        assert any("bloqueio" in l for l in log.linhas)
        # depois de MAX_TENTATIVAS, desiste
        for x in idx["videos"]:
            p = os.path.join(d, "videos", x["id"] + ".json")
            j = json.load(open(p))
            j["tentativas"] = I.MAX_TENTATIVAS
            json.dump(j, open(p, "w"))
        yt.chamadas.clear()
        I.rodada(d, cfg, baixar_fn=rede, ytdlp=yt, api=api_falsa(set()), pausa=0, log=log)
        assert not yt.chamadas
        # vídeo velho sai
        p = os.path.join(d, "videos", "v1.json")
        j = json.load(open(p))
        j["publicado"] = "2020-01-01T00:00:00Z"
        json.dump(j, open(p, "w"))
        rede.feeds[ida] = feed(["v2"])
        idx = I.rodada(d, cfg, baixar_fn=rede, ytdlp=yt, api=api_falsa(set()), pausa=0,
                       log=log)
        assert not os.path.exists(p) and idx["total"] == 6
    finally:
        shutil.rmtree(d)


def teste_sem_ferramentas():
    d = tempfile.mkdtemp()
    try:
        ida = CONFIG["canais"][0]["channel_id"]
        yt = I.YtDlp(exe=None)
        yt.exe = None
        api = I.TranscriptApi()
        api.exe = None
        idx = I.rodada(d, {"canais": [CONFIG["canais"][0]]}, baixar_fn=Rede({ida: feed(["z1"])}), ytdlp=yt, api=api,
                       pausa=0, log=I.Log(eco=False))
        v = json.load(open(os.path.join(d, "videos", "z1.json")))
        assert v["motivoSemTranscricao"] == "nenhum método disponível" and idx["total"] == 1
    finally:
        shutil.rmtree(d)


def teste_feeds_de_fora():
    """Blogs, newsletters e podcasts (11/11/2026): RSS e Atom, palavras, máximo por rodada, sem yt-dlp."""
    longo = "<p>" + "Um app novo que paga no Pix por tarefas simples. " * 12 + "</p>"
    rss = f"""<?xml version="1.0"?><rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><title>Blog</title>
      <item><title>Airdrop novo da semana</title><link>https://blog.test/1</link><pubDate>Tue, 10 Nov 2026 12:00:00 -0300</pubDate>
        <description>Resumo curto</description><content:encoded><![CDATA[{longo}]]></content:encoded></item>
      <item><title>Política hoje</title><link>https://blog.test/2</link><pubDate>Tue, 10 Nov 2026 13:00:00 -0300</pubDate><description>nada</description></item>
      <item><title>App que paga airdrop curto</title><link>https://blog.test/3</link><pubDate>Mon, 09 Nov 2026 12:00:00 -0300</pubDate><description>só isso</description></item>
    </channel></rss>"""
    pod = """<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom"><entry><title>Ep. 12: renda passiva</title>
      <link href="https://pod.test/12"/><published>2026-11-08T10:00:00Z</published><summary>Notas do episódio</summary></entry></feed>"""
    rede = Rede({})
    rede.feeds = {}
    base = rede.__call__
    def chamar(url, prazo=30):
        if url == "https://blog.test/feed":
            return rss
        if url == "https://pod.test/feed":
            return pod
        if url == "https://quebrado.test/feed":
            raise RuntimeError("HTTP Error 500")
        return base(url)
    cfg = {"canais": [], "feeds": [
        {"chave": "blog", "nome": "Blog", "url": "https://blog.test/feed", "tipo": "blog", "palavras": ["airdrop", "app"], "max": 5},
        {"chave": "pod", "nome": "Pod", "url": "https://pod.test/feed", "tipo": "podcast"},
        {"chave": "quebrado", "nome": "Quebrado", "url": "https://quebrado.test/feed"},
        {"chave": "off", "nome": "Off", "url": "https://off.test/feed", "ativo": False},
    ]}
    d = tempfile.mkdtemp()
    try:
        yt = YtFalso({})
        idx = I.rodada(d, cfg, baixar_fn=chamar, ytdlp=yt, api=api_falsa(set()), pausa=0, log=I.Log(eco=False))
        ids = {v["id"]: v for v in idx["videos"]}
        assert len(ids) == 3, ids   # a de política fica de fora pelas palavras
        assert not yt.chamadas, "nada de yt-dlp para os feeds"
        v1 = json.load(open(os.path.join(d, "videos", I.id_do_item("https://blog.test/1") + ".json")))
        assert v1["tipo"] == "blog" and v1["fonte"] == "feed" and "Pix" in v1["transcricao"] and v1["url"] == "https://blog.test/1"
        v3 = ids[I.id_do_item("https://blog.test/3")]
        assert v3["transcricao"] is False and v3["motivoSemTranscricao"] == "só o resumo do feed"
        assert ids[I.id_do_item("https://pod.test/12")]["tipo"] == "podcast"
        assert idx["canais"]["quebrado"]["feed"] is False and "off" not in idx["canais"] and idx["canais"]["blog"]["fora"]
        # a 2ª rodada não repete
        idx2 = I.rodada(d, cfg, baixar_fn=chamar, ytdlp=yt, api=api_falsa(set()), pausa=0, log=I.Log(eco=False))
        assert idx2["rodadas"][-1]["novos"] == 0 and idx2["total"] == 3
    finally:
        shutil.rmtree(d)


def teste_sites_sem_feed():
    """Sites sem RSS (14/12/2026): links da página inicial, artigo com vídeo completa o vídeo, sem vídeo vira registro."""
    corpo = "<p>" + "Testei o app na prática, a missão diária paga em token e o saque mínimo é baixo. " * 8 + "</p>"
    inicio = """<html><body><nav><a href="/">Início</a><a href="/Politica">Política</a><a href="/contato">Contato</a>
      <a href="/Sobre-Nos">Sobre</a></nav>
      <a href="https://site.test/FlowDrap">SAIBA MAIS</a><a href="/sem-video">SAIBA MAIS</a>
      <a href="/velho">SAIBA MAIS</a><a href="/?native_url=1&page=2">2</a><a href="/search">Ver todos</a>
      <a href="https://www.youtube.com/channel/UCx">Inscreva-se</a><a href="https://chat.whatsapp.com/x">Grupo</a>
      <a href="/img/logo.png">logo</a><a href="/FlowDrap">de novo</a></body></html>"""
    art1 = f"""<html><head><meta property="og:title" content="Testei o FlowDrap na Pr&aacute;tica">
      <meta property="og:description" content="Neste vídeo, apresento o FlowDrap"></head><body><nav>menu</nav><article>
      <h1>FlowDrap</h1>{corpo}<iframe src="https://www.youtube.com/embed/a1"></iframe></article><footer>rodapé</footer></body></html>"""
    art1 = art1.replace("embed/a1", "embed/aaaaaaaaa01")
    art2 = f"""<html><head><title>Sem vídeo | Site</title><meta property="article:published_time" content="2026-12-13T10:00:00Z">
      </head><body><main>{corpo}</main></body></html>"""
    art3 = "<html><head><meta property='og:title' content='Velho'></head><body><article>curto <a href='https://youtu.be/bbbbbbbbb02'>v</a></article></body></html>"
    paginas = {"https://site.test/": inicio, "https://site.test/FlowDrap": art1, "https://site.test/sem-video": art2,
               "https://site.test/velho": art3}
    pedidos = []
    def chamar(url, prazo=30):
        pedidos.append(url)
        if url in paginas:
            return paginas[url]
        if url == "https://quebrado.test/":
            raise RuntimeError("HTTP Error 503")
        raise RuntimeError("HTTP Error 404: " + url)
    links = I.links_do_site(inicio, "https://site.test/")
    assert links == ["https://site.test/FlowDrap", "https://site.test/sem-video", "https://site.test/velho"], links
    cfg = {"canais": [], "sites": [
        {"chave": "sitecb", "nome": "Site", "url": "https://site.test/", "canal": "criptobr", "max": 2},
        {"chave": "quebrado", "nome": "Quebrado", "url": "https://quebrado.test/"},
        {"chave": "off", "nome": "Off", "url": "https://off.test/", "ativo": False}]}
    d = tempfile.mkdtemp()
    try:
        yt = YtFalso({})
        api = api_falsa(set())
        idx = I.rodada(d, cfg, baixar_fn=chamar, ytdlp=yt, api=api, pausa=0, agora="2026-12-14T21:00:00Z", log=I.Log(eco=False))
        ids = {v["id"]: v for v in idx["videos"]}
        assert set(ids) == {"aaaaaaaaa01", I.id_do_site("https://site.test/sem-video")}, ids   # max 2: o velho fica
        v1 = json.load(open(os.path.join(d, "videos", "aaaaaaaaa01.json")))
        assert v1["canal"] == "criptobr" and v1["fonte"] == "site" and v1["site"] == "https://site.test/FlowDrap"
        assert v1["titulo"] == "Testei o FlowDrap na Prática" and "missão diária" in v1["transcricao"]
        assert "rodapé" not in v1["transcricao"] and "menu" not in v1["transcricao"] and "tipo" not in v1
        assert v1["url"] == "https://www.youtube.com/watch?v=aaaaaaaaa01" and v1["publicadoAprox"] is True
        assert not yt.chamadas, "o texto do site dispensa a transcrição"
        v2 = ids[I.id_do_site("https://site.test/sem-video")]
        assert v2["tipo"] == "site" and v2["fonte"] == "site" and v2["publicado"].startswith("2026-12-13") and v2["canal"] == "sitecb"
        assert idx["canais"]["sitecb"]["feed"] is True and idx["canais"]["sitecb"]["achados"] == 3
        assert idx["canais"]["quebrado"]["feed"] is False and "off" not in idx["canais"]
        # 2ª rodada: só o velho (artigo curto: o vídeo dele fica para transcrever); os outros não são abertos de novo
        pedidos.clear()
        idx2 = I.rodada(d, cfg, baixar_fn=chamar, ytdlp=yt, api=api, pausa=0, agora="2026-12-15T09:00:00Z", log=I.Log(eco=False))
        assert "https://site.test/FlowDrap" not in pedidos and "https://site.test/velho" in pedidos
        v3 = json.load(open(os.path.join(d, "videos", "bbbbbbbbb02.json")))
        assert v3["site"] == "https://site.test/velho" and v3["fonte"] != "site"
        assert idx2["total"] == 3
        idx3 = I.rodada(d, cfg, baixar_fn=chamar, ytdlp=yt, api=api, pausa=0, log=I.Log(eco=False))
        assert idx3["rodadas"][-1]["novos"] == 0
    finally:
        shutil.rmtree(d)


if __name__ == "__main__":
    for nome, f in list(globals().items()):
        if nome.startswith("teste_") and callable(f):
            f()
            print("ok", nome)
    print("tudo certo")
