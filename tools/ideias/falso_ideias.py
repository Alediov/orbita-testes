"""Um YouTube de mentira, sorteado por uma semente, para as fitas da reescrita em Rust (gravar_fita.py --falso): canais,
feeds, blogs, um site sem feed, páginas em formatos diferentes, legendas de vários jeitos e falhas de todo tipo."""
from __future__ import annotations

import datetime as dt
import html
import json
import os
import random
import re
import urllib.parse

ASSUNTOS = ("airdrop faucet testnet pontos rede Base carteira saque Pix grátis bônus pool liquidez staking renda extra "
            "aplicativo inteligência artificial automação robô café futebol notícia bitcoin ether solana jogo missão "
            "cartão cashback como ganhar dinheiro sem investir para iniciantes 2026 prática Órbita ação").split()
INGLES = "how to win best free money tools review price today market crash new bull run guide beginners".split()
FALHAS = ["HTTP Error 404: Not Found", "HTTP Error 429: Too Many Requests", "timed out", "<urlopen error x>"]
SAIDAS = ["ERROR: [youtube] x: Sign in to confirm you're not a bot.", "ERROR: Private video", "ERROR: linha um\n\nERROR: fim",
          "This live event will begin in 3 hours", "ERROR: unable to download: HTTP Error 429", ""]


class Mundo:
    def __init__(self, semente, videos, agora):
        self.r = random.Random(semente)
        self.agora = agora
        self.reais = self.r.sample(videos, min(len(videos), 60))
        self.falha = self.r.choice([0, 0.05, 0.3])
        self.bloqueado = self.r.random() < 0.2
        self.canais = [self.canal(k) for k in range(40)]

    def id(self, n):
        return "".join(self.r.choices("abcdefghijkXYZ0123456789_-", k=n))

    def frase(self, n=None):
        return " ".join(self.r.choices(self.r.choice([ASSUNTOS, ASSUNTOS, ASSUNTOS, INGLES]), k=n or self.r.randint(3, 9)))

    def canal(self, k):
        r = self.r
        fala = INGLES if r.random() < 0.15 else r.sample(ASSUNTOS, 14)
        return {"id": "UC" + self.id(22), "nome": self.frase(2).title() + r.choice(["", " & Cia", " 日本", " <3"]),
                "handle": r.choice(["", f"canal{k}", f"Canal.{k}-x", f"canal_ção{k}"]), "fala": fala,
                "ultimo": r.choice([0, 1, 5, 20, 70]), "passo": r.choice([0.3, 1, 2, 6]), "n": r.choice([0, 1, 8, 15, 15, 15])}

    def data(self, dias, rss=False):
        t = self.agora - dt.timedelta(days=dias, seconds=self.r.randint(0, 9999))
        if rss:
            fuso = self.r.choice(["+0000", "GMT", "-0300", "EST", "+0530"])
            return t.strftime("%a, %d %b %Y %H:%M:%S ") + fuso
        return t.strftime("%Y-%m-%dT%H:%M:%S") + self.r.choice(["+00:00", "Z", "-03:00", ".123Z"])

    def config(self, base, dados):
        """A config de verdade com canais de mentira, em vários estados."""
        with open(base, encoding="utf-8") as f:
            c = json.load(f)
        r = self.r
        for k, x in enumerate(self.canais[:5]):
            c["canais"].append({"chave": f"m{k}", "nome": x["nome"], "handle": x["handle"] or None,
                                "channel_id": r.choice([x["id"], "UC" + "v" * 22, None]),
                                "foco": r.choice([None, "", "airdrops (só os de graça); e mais", self.frase()]),
                                "sugerido": r.random() < 0.3, "seguidoEm": "2026-12-01"})
            if r.random() < 0.5:
                c["canais"][-1]["buscas"] = [self.frase(2) for _ in range(r.randint(0, 4))]
        c["dispensados"] = [{"channel_id": x["id"], "handle": r.choice(["", x["handle"].upper()])} for x in self.canais[5:8]]
        c["idiomas"] = r.choice([["pt"], ["pt", "en"], None, []])
        c["feeds"].append({"chave": "podcast", "url": "https://pod.test/feed", "tipo": "podcast"})
        c["feeds"].append({"chave": "parado", "url": "https://parado.test/feed", "ativo": False})
        c["sites"].append({"chave": "site", "url": "https://www.site.test/blog/", "padrao": "^/blog/[a-z]", "max": 3})
        caminho = os.path.join(dados, "..", f"config-{os.path.basename(os.path.abspath(dados))}.json")
        with open(caminho, "w", encoding="utf-8") as f:
            json.dump(c, f, ensure_ascii=False)
        return caminho

    # ---------------------------------------------------------------------------------------------- páginas
    def texto(self, url, prazo=30):
        r = self.r
        if r.random() < self.falha:
            raise OSError(r.choice(FALHAS))
        if r.random() < 0.03:
            return r.choice(["", "<html>nada</html>", "<a><b></a>", "var ytInitialData = {quebrado"])
        u = urllib.parse.urlsplit(url)
        if u.path == "/feeds/videos.xml":
            return self.feed(u.query.split("=")[1])
        if u.path == "/results":
            return self.pagina({"r": [self.no_json(x) for x in r.sample(self.canais, r.randint(0, 16))]})
        if u.netloc == "www.youtube.com":
            return self.do_canal(u.path)
        if u.path.endswith(("/feed", "/feed/", "/rss")):
            return self.blog()
        return self.do_site(url)

    def pagina(self, dados):
        inicio = self.r.choice(["var ytInitialData = ", 'window["ytInitialData"] = '])
        return f"<html><script>{inicio}{json.dumps(dados, ensure_ascii=self.r.random() < 0.5)};</script></html>"

    def no_json(self, x):
        """Um canal numa lista, nas formas que o YouTube já usou."""
        r = self.r
        t = lambda s: r.choice([{"simpleText": s}, {"runs": [{"text": s[:3]}, {"text": s[3:]}]}, {"content": s}])  # noqa: E731
        insc = r.choice(["12,5 mil inscritos", "1,2 mi de inscritos", "987 inscritos", "3.4K subscribers", "45 vídeos", ""])
        o = {"channelId": x["id"], "title": t(html.escape(x["nome"]))}
        if r.random() < 0.5 and x["handle"]:
            o["navigationEndpoint"] = {"browseEndpoint": {"canonicalBaseUrl": "/@" + x["handle"]}}
        trocado = r.random() < 0.5
        o["videoCountText" if trocado else "subscriberCountText"] = t(insc)
        o["subscriberCountText" if trocado else "videoCountText"] = t(r.choice(["@" + x["handle"], "12 vídeos"]))
        return r.choice([{"channelRenderer": o}, {"a": [{"b": o}, o]}])

    def do_canal(self, caminho):
        r = self.r
        if caminho.endswith("/channels") and r.random() < 0.5:
            return self.pagina({"tabs": []})
        x = r.choice(self.canais)
        cab = [{"content": r.choice(["16,7 mil inscritos", "1.234 inscritos", "2 mi subscribers"])},
               {"simpleText": r.choice(["875 vídeos", "1 vídeo", "vídeos"])}, {"content": "@" + x["handle"]}]
        meta = {"title": x["nome"], "description": " " + self.frase(120), "avatar": {"thumbnails": [
            {"url": "https://yt3.ggpht.com/a=s48-c"}, {"url": "https://yt3.ggpht.com/b=s900-c-k"}]},
                "vanityChannelUrl": r.choice(["", "http://www.youtube.com/@" + x["handle"]])}
        dados = {"header": {"p": {"linhas": cab}}, "metadata": {"channelMetadataRenderer": meta},
                 "destaque": [self.no_json(y) for y in r.sample(self.canais, r.randint(0, 5))]}
        if r.random() < 0.3:
            del dados["metadata"]
        solto = r.choice(["", f'"externalId":"{x["id"]}"', f'<a href="/channel/{x["id"]}">',
                          f'"channelId":"{self.canais[9]["id"]}" "externalId":"{x["id"]}"',
                          '"https://yt3.googleusercontent.com/c=s88-c"'])
        return self.pagina(dados) + solto

    def feed(self, cid):
        r = self.r
        if cid == "UC" + "v" * 22:
            raise OSError("HTTP Error 404: Not Found")
        x = next((x for x in self.canais if x["id"] == cid), None) or r.choice(self.canais)
        itens = []
        for k in range(x["n"]):
            v = r.choice(self.reais) if self.reais and r.random() < 0.2 else {}
            desc = v.get("descricao") or f"{self.frase()} @{r.choice(self.canais)['handle']} eu@site.test\nhttps://x.test"
            if r.random() < 0.2:
                desc += f" https://www.youtube.com/channel/{r.choice(self.canais)['id']}"
            num = (f'<media:community><media:starRating count="{r.randint(0, 999)}"/><media:statistics views='
                   f'"{r.randint(0, 99999)}"/></media:community>') if r.random() < 0.9 else ""
            titulo = " ".join(r.choices(x["fala"], k=6))
            itens.append(f"""<entry><id>x</id><yt:videoId>{v.get('id') or self.id(11)}</yt:videoId>
                <title> {html.escape(v.get('titulo') or titulo)}</title>
                <published>{self.data(x['ultimo'] + k * x['passo'])}</published>
                <media:group><media:description>{html.escape(desc)}</media:description>{num}</media:group></entry>""")
        return f"""<?xml version="1.0" encoding="UTF-8"?><feed xmlns:yt="http://www.youtube.com/xml/schemas/2015"
            xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
            <title>{html.escape(x['nome'])}</title>{''.join(itens)}</feed>"""

    def html(self):
        ps = "".join(f"<p class='a'>{html.escape(self.frase(40))}&nbsp;&eacute;<br/>{self.frase()}</p>\n\n"
                     for _ in range(self.r.choice([1, 1, 3, 90])))
        return f"<style>p {{}}</style><h2>{self.frase(3)}</h2>{ps}<script async>var x = '<p>';</script>"

    def blog(self):
        r, atom = self.r, self.r.random() < 0.3
        itens = []
        for k in range(r.randint(0, 9)):
            t, link = html.escape(self.frase()) + r.choice(["", " &amp;#8211; fim"]), f"https://b.test/{r.randint(0, 40)}"
            if atom:
                corpo = r.choice([f"<content type='html'>{html.escape(self.html())}</content>", ""])
                quando = r.choice(["published", "updated"])
                itens.append(f"<entry><title>{t}</title><link rel='self' href='x'/><link href='{link}'/>"
                             f"<{quando}>{self.data(k)}</{quando}><summary>{html.escape(self.html())[:900]}</summary>{corpo}</entry>")
            else:
                onde = r.choice([f"<link>{link}</link>", f"<link> {link}\n</link>", f"<enclosure url='{link}.mp3'/>", ""])
                quando = r.choice([f"<pubDate>{self.data(k, True)}</pubDate>", "<pubDate>ontem</pubDate>", ""])
                resumo = r.choice([f"<description><![CDATA[{self.html()}]]></description>", "<description/>",
                                   f"<itunes:summary>{html.escape(self.html())}</itunes:summary>"])
                corpo = r.choice([f"<content:encoded><![CDATA[{self.html()}]]></content:encoded>", ""])
                itens.append(f"<item><title>{t}</title>{onde}{quando}{resumo}{corpo}</item>")
        if atom:
            return f"<feed xmlns='http://www.w3.org/2005/Atom'>{''.join(itens)}</feed>"
        return ("<rss xmlns:content='http://purl.org/rss/1.0/modules/content/' "
                f"xmlns:itunes='http://www.itunes.com/dtds/podcast-1.0.dtd'><channel>{''.join(itens)}</channel></rss>")

    def do_site(self, url):
        r = self.r
        if re.fullmatch(r"https://[^/]+/(blog/)?", url):
            links = [f"/{r.choice(['', 'blog/'])}Artigo-{r.randint(0, 30)}{r.choice(['', '/', '#x', '?p=1'])}" for _ in range(12)]
            links += ["contato", "https://fora.test/x", "mailto:a@b", "logo.png", "../sobe", "solto", "//www.site.test/blog/y"]
            r.shuffle(links)
            return "".join(f"<li><a class='x' href={q}{x}{q}>i</a>" for x in links for q in [r.choice("'\"")])
        video = r.choice([v["id"] for v in self.reais] + [self.id(11)])
        quando = self.data(r.randint(0, 50))
        cabeca = r.choice([f'<meta property="og:title" content="{html.escape(self.frase())}">',
                           f'<meta content="{self.frase()}" name="og:title"/>', f"<title>{self.frase()} &amp; x</title>",
                           f"<h1 id=a>{self.frase()} <b>x</b></h1>"])
        data = r.choice([f'<meta property="article:published_time" content="{quando}">', f'{{"datePublished": "{quando}"}}', ""])
        marca = r.choice(["article", "main", "div"])
        embutido = r.choice([f'<iframe src="https://www.youtube-nocookie.com/embed/{video}?x"></iframe>', f"https://youtu.be/{video}", ""])
        return (f"<html><head>{cabeca}<meta name=description content='{self.frase(80)}'>{data}</head><body><{marca} a=1>"
                f"<nav>menu</nav>{self.html()}{embutido}<footer>fim</footer></{marca}></body></html>")

    # ---------------------------------------------------------------------------------------------- programas
    def vtt(self):
        r, out = self.r, ["WEBVTT", "Kind: captions", "Language: pt", ""]
        antes = ""
        for k in range(r.choice([0, 3, 60])):
            linha = r.choice([self.frase(), "[Música]", self.frase() + " &amp; mais"])
            out += [f"00:0{k % 6}:{k % 60:02}.000 --> 00:0{k % 6}:{k % 60:02}.990 align:start", antes,
                    linha.replace(" ", "<00:00:01.000><c> ", 1) + "</c>", ""]
            antes = linha
        return "\n".join(out)

    def rodar(self, args, prazo=180):
        r = self.r
        if "--format" in args:   # o youtube-transcript-api
            sem = ("\nCould not retrieve a transcript for the video! This is most likely caused by:\n\n{}\n\nIf you are sure, "
                   "please create an issue at https://x.test")
            causa = r.choice(["No transcripts were found for any of the requested language codes", "Subtitles are disabled for this video",
                              "A página mudou de forma", "YouTube is blocking requests from your IP"])
            if self.bloqueado or r.random() < 0.6:
                return 0, sem.format("blocked" if self.bloqueado else causa), ""
            return 0, json.dumps([[{"text": t} for t in ("[Música]", self.frase() + " &#39;x", self.frase())]]), ""
        if "--flat-playlist" in args:
            n = int(args[args.index("--playlist-end") + 1])
            itens = [{"id": self.id(11), "title": self.frase(), "duration": r.choice([None, 61, 754.0])} for _ in range(n)]
            return r.choice([(0, json.dumps({"entries": itens + [{"id": None}]}), "")] * 4 + [(1, "", SAIDAS[0]), (1, "", "")])
        if self.bloqueado:
            return 1, "", SAIDAS[0]
        pasta, vid = os.path.dirname(args[args.index("-o") + 1]), args[-1].split("v=")[1]
        gravar = lambda nome, t: open(os.path.join(pasta, f"{vid}.{nome}"), "w", encoding="utf-8").write(t)  # noqa: E731
        if r.random() < 0.8:
            info = {"duration": r.choice([0, 61, 3000]), "title": self.frase(), "description": self.frase(), "formats": [1]}
            info |= r.choice([{"timestamp": 1790000000}, {"upload_date": "20261120"}, {"release_date": "20260101"}, {}])
            gravar("info.json", json.dumps(info))
        for idioma in r.choice([[], ["pt"], ["en", "pt-orig"], ["en-US", "es"], ["es"]]):
            gravar(f"{idioma}.vtt", self.vtt())
        cod = r.choice([0, 0, 1])
        return cod, "", r.choice(SAIDAS) if cod else ""
