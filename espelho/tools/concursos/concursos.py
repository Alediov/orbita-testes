"""Concursos de Cascavel (PR): busca diária dos que estão com a inscrição aberta (workflow "Concursos de Cascavel").

  python3 espelho/tools/concursos/concursos.py --dados dados [--hoje AAAA-MM-DD]

Fonte: o PCI Concursos (páginas abertas a robôs no robots.txt dele; os PDFs e os .php ficam de fora). Entram:
  - os da página de Cascavel ("sede": o órgão é daqui);
  - os do resto do Paraná e os nacionais cuja notícia cita Cascavel ("citado": pode ser vaga ou prova aqui).
De cada um, a notícia dá os cargos com a escolaridade, a taxa, as datas da prova e o texto. Os sites das bancas podem
recusar robôs (a FAFIPA recusa): aqui não se tenta passar por cima, e o edital fica para quem o lê no navegador.

De cada um saem também o `material`, para estudar: as provas passadas dos mesmos cargos no mesmo órgão (as páginas de provas
do PCI; aqui vai só o endereço, o arquivo original fica lá) e, quando alguém já leu o edital, as explicações simples de
materiais/*.json (um arquivo por concurso, achado pelo órgão e pela data da prova; formato no LEIA-ME de lá).

Grava em <dados>/ (o ramo órfão `concursos`, commit único; nenhum segredo e nada sobre quem lê):
  concursos/ultimo.json   (o que o app lê)
  concursos/indice.json   (link → a notícia já lida; relida a cada RELER_DIAS)
  log.txt
Se a fonte falhar ou mudar, sai `erro` e ficam os concursos de antes que ainda estão no prazo.
"""
from __future__ import annotations

import argparse
import datetime as dt
import html
import json
import os
import re
import time
import unicodedata
import urllib.error
import urllib.request

VERSAO = 1
BASE = "https://www.pciconcursos.com.br"
CASCAVEL = BASE + "/concursos/pr/cascavel"
OUTRAS = [(BASE + "/concursos/sul/", "PR"), (BASE + "/concursos/nacional/", "")]
PROVAS_PAG = 5      # páginas de provas de um órgão
MATERIAIS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "materiais")
RELER_DIAS = 3      # prorrogação e retificação mudam a notícia
LER_MAX = 150       # notícias lidas no máximo por rodada
PAUSA_S = 1.0
UA = "Mozilla/5.0 (compatible; busca-de-concursos/1.0)"
MESES = {m: i + 1 for i, m in enumerate(
    "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro".split())}
LOG: list[str] = []


def log(msg: str) -> None:
    LOG.append(msg)
    print(msg, flush=True)


def pegar(url: str) -> str:
    for tentativa in (1, 2, 3):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA, "Accept-Language": "pt-BR"})
            with urllib.request.urlopen(req, timeout=40) as r:
                return r.read().decode("utf-8", "replace")
        except Exception as e:
            if tentativa == 3 or getattr(e, "code", 0) == 404:
                raise
            log(f"{url}: {str(e)[:100]} (tento de novo)")
            time.sleep(5 * tentativa)
    return ""


def limpo(t: str) -> str:
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", t))).strip()


def _iso(d: str, m: str, a: str) -> str:
    try:
        return dt.date(int(a), int(m), int(d)).isoformat()
    except ValueError:
        return ""


def prazo(texto: str) -> tuple[str, str]:
    """"01 a 31/01/2027" → (2027-01-01, 2027-01-31); "12/01/2027" → ("", 2027-01-12)."""
    t = limpo(texto)
    cheias = re.findall(r"(\d{1,2})/(\d{1,2})/(\d{4})", t)
    if not cheias:
        return "", ""
    fim = _iso(*cheias[-1])
    if len(cheias) > 1:
        return _iso(*cheias[0]), fim
    m = re.match(r"(\d{1,2})(?:/(\d{1,2}))?\s*a\s", t)
    if not m or not fim:
        return "", fim
    mes = int(m[2] or cheias[-1][1])
    ano = int(cheias[-1][2]) - (1 if mes > int(cheias[-1][1]) else 0)
    return _iso(m[1], str(mes), str(ano)), fim


def niveis(texto: str) -> list[str]:
    t = texto.lower()
    achados = [n for n, r in (("fundamental", r"fundamental|alfabetizad"), ("medio", r"m[ée]dio"), ("tecnico", r"t[ée]cnic"),
                              ("magisterio", r"magist[ée]rio"), ("superior", r"superior|gradua[çc]")) if re.search(r, t)]
    return ["tecnico"] if achados == ["medio", "tecnico"] and re.search(r"m[ée]dio[- ]t[ée]cnico|m[ée]dio completo com", t) else achados


def ler_lista(pagina: str, uf: str = "") -> list[dict]:
    """Os cartões de uma página de lista do PCI."""
    saida = []
    for bloco in re.split(r'<div class="[a-z]a" onclick="myClick', pagina)[1:]:
        link = re.search(r'<div class="ca"><a href="([^"]+)" title="([^"]*)"[^>]*>(.*?)</a>', bloco, re.S)
        cd = re.search(r'<div class="cd">(.*?)</div>', bloco, re.S)
        ce = re.search(r'<div class="ce">(.*?)</div>', bloco, re.S)
        cc = re.search(r'<div class="cc">(.*?)</div>', bloco, re.S)
        if not (link and cd and ce) or not link[1].startswith(BASE + "/noticias/"):
            continue
        if uf and limpo(cc[1] if cc else "") != uf:
            continue
        partes = [limpo(x) for x in re.split(r"<br\s*/?>", cd[1])]
        de, ate = prazo(ce[1])
        sal = re.search(r"R\$\s*([\d.]+,\d{2})", partes[0])
        vagas = re.search(r"([\d.]+)\s+vagas?", partes[0])
        saida.append({
            "id": link[1].rsplit("/", 1)[-1], "link": link[1], "titulo": html.unescape(link[2]), "orgao": limpo(link[3]),
            "vagas": int(vagas[1].replace(".", "")) if vagas else None,
            "salarioAte": float(sal[1].replace(".", "").replace(",", ".")) if sal else None,
            "niveis": niveis(partes[-1]) if len(partes) > 1 else [], "inscricaoDe": de, "inscricaoAte": ate,
        })
    return saida


def nivel_do_cargo(nome: str, titulo: list[str]) -> str:
    """A escolaridade de um cargo: o que o nome diz vale mais que o título do grupo ("Nível médio e técnico")."""
    n = nome.lower()
    if "tecnico" in titulo and re.match(r"t[ée]cnic|auxiliar (em|de) sa[úu]de bucal", n):
        return "tecnico"
    if "magisterio" in titulo or (re.match(r"professor", n) and "superior" not in titulo and "medio" in titulo):
        return "magisterio"
    so = [x for x in titulo if x != "tecnico"] if len(titulo) > 1 else titulo
    return so[0] if len(so) == 1 else ""


def datas(texto: str) -> list[str]:
    fora = []
    for d, m, a in re.findall(r"(\d{1,2})º?\s+de\s+([a-zç]+)\s+de\s+(\d{4})", texto.lower()):
        if m in MESES:
            fora.append(_iso(d, str(MESES[m]), a))
    return fora + [_iso(*x) for x in re.findall(r"(\d{1,2})/(\d{1,2})/(\d{4})", texto)]


def ler_noticia(pagina: str) -> dict:
    i = pagina.find('itemprop="articleBody"')
    if i < 0:
        raise ValueError("a notícia mudou de formato")
    corpo = pagina[i:]
    corpo = corpo[:corpo.find("</article>")] if "</article>" in corpo else corpo
    cargos, grupo, local = [], [], ""
    for tipo, dentro in re.findall(r"<(p|ul|h[2-4])\b[^>]*>(.*?)</\1>", corpo, re.S):
        t = limpo(dentro)
        if tipo != "ul":
            # só um título curto muda o grupo; "...para os cargos de:" não diz a escolaridade e o zera
            if len(t) < 90 or t.endswith(":"):
                grupo, local = niveis(t), t.rstrip(":") if len(t) < 60 and not niveis(t) else ""
            else:
                grupo, local = [], ""
            continue
        for li in re.findall(r"<li[^>]*>(.*?)</li>", dentro, re.S):
            nome = limpo(li).rstrip(";.")
            v = re.search(r"\((\d+)\s+vagas?", nome)
            proprio = niveis(nome) if re.search(r"n[íi]vel|ensino", nome.lower()) else []
            cargos.append({"nome": re.sub(r"\s*\((\d+ vagas?|cadastro)[^)]*\)", "", nome)[:160],
                           "nivel": nivel_do_cargo(nome, proprio or grupo), "vagas": int(v[1]) if v else None,
                           "reserva": "reserva" in nome.lower(), "local": local})
    paragrafos = [limpo(x) for x in re.findall(r"<p\b[^>]*>(.*?)</p>", corpo, re.S)]
    texto = " ".join(paragrafos)
    frases = re.split(r"(?<=[.;])\s+(?=[A-ZÀ-Ú])", texto)
    # "os locais das provas serão divulgados em 23 de fevereiro" não é a data da prova
    prova = sorted({d for f in frases if re.search(r"prova (escrita|objetiva)|provas (escritas|objetivas)", f, re.I)
                    and not re.search(r"divulgad|publicad|gabarito|pagamento|inscri[çc][õo]es", f, re.I)
                    for d in datas(f) if d})
    taxa = [f for f in frases if re.search(r"\btaxas?\b", f, re.I) and "R$" in f]
    pub = re.search(r'class="published" title="(\d{4}-\d{2}-\d{2})', pagina)
    cita = [f for f in frases + [c["nome"] for c in cargos] if re.search(r"\bcascavel\b(?!\s*[-(/]\s*CE)", f, re.I)]
    return {"cargos": cargos, "prova": prova[0] if prova else "", "taxa": taxa[0][:400] if taxa else "",
            "publicadoEm": pub[1] if pub else "", "citaCascavel": [c[:300] for c in cita[:3]]}


def sigla(t: str) -> str:
    """"Prefeitura de Cascavel" → "prefeitura-de-cascavel"."""
    t = unicodedata.normalize("NFD", t.lower()).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "-", t).strip("-")


def paginas_de_provas(orgao: str, uf: str = "pr") -> list[str]:
    """Os endereços possíveis do órgão nas provas do PCI: prefeitura vira "pref-cascavel-pr"; os outros, a sigla."""
    m = re.match(r"prefeitura (?:municipal )?d[eo] (.+)", orgao, re.I)
    if m:
        return [f"pref-{sigla(m[1])}-{uf}"]
    curto = sigla(re.split(r"\s+[-–]\s+", orgao)[0])
    return [curto] if curto.endswith(f"-{uf}") else [curto, f"{curto}-{uf}"]


def chave_do_cargo(s: str) -> str:
    """Só as palavras que contam: "agente-de-combate-a-endemias" e "Agente de Combate às Endemias" são o mesmo."""
    return "-".join(p for p in sigla(s).split("-") if p not in ("a", "as", "o", "os", "e", "de", "da", "do", "das", "dos", "em"))


def provas_do_orgao(orgao: str, buscar, pausa: float) -> list[str]:
    """Os nomes das páginas de prova do órgão ("agente-funerario-prefeitura-cascavel-pr-consulplan-2014")."""
    for pagina in paginas_de_provas(orgao):
        achadas: list[str] = []
        for n in range(1, PROVAS_PAG + 1):
            try:
                novas = re.findall(r'/provas/download/([a-z0-9-]+-\d{4})"', buscar(f"{BASE}/provas/{pagina}" + (f"/{n}" if n > 1 else "")))
            except urllib.error.HTTPError as e:
                if e.code != 404:
                    raise
                novas = []
            time.sleep(pausa)
            novas = [x for x in dict.fromkeys(novas) if x not in achadas]
            achadas += novas
            if not novas:
                break
        if achadas:
            return achadas
    return []


def provas_dos_cargos(orgao: str, cargos: list[dict], nomes: list[str]) -> list[dict]:
    """As provas dos mesmos cargos, as mais novas primeiro."""
    meio = [re.sub(r"^pref-", "prefeitura-", p) for p in paginas_de_provas(orgao)]
    quero = {chave_do_cargo(c["nome"].split(",")[0]): c["nome"].split(",")[0].strip() for c in cargos}
    saida = []
    for nome in nomes:
        m = re.match(rf"(.+?)-(?:{'|'.join(map(re.escape, meio))})-(.+)-(\d{{4}})$", nome)
        cargo = quero.get(chave_do_cargo(m[1])) if m else None
        if cargo:
            saida.append({"tipo": "prova", "cargo": cargo, "ano": int(m[3]), "nome": f"{cargo} · {m[3]} · Prova e gabarito",
                          "url": f"{BASE}/provas/download/{nome}"})
    return sorted(saida, key=lambda p: (-p["ano"], p["cargo"]))


def defeito(m) -> str:
    """O que há de errado num material ("" = nada): vale para os daqui e para os que chegam pelo ramo cue-concursos."""
    data = lambda x: isinstance(x, str) and bool(re.fullmatch(r"\d{4}-\d\d-\d\d", x))  # noqa: E731
    frase = lambda x, n=400: isinstance(x, str) and 0 < len(x) <= n  # noqa: E731
    lista = lambda d, k: d.get(k, []) if isinstance(d.get(k, []), list) else [None]  # noqa: E731
    if not isinstance(m, dict) or not frase(m.get("orgao")) or not data(m.get("prova")):
        return "falta orgao ou prova"
    if not lista(m, "resumo") or not all(frase(x) for x in lista(m, "resumo")):
        return "resumo"
    for p in lista(m, "prazos"):
        if not isinstance(p, dict) or not frase(p.get("nome")) or not data(p.get("ate")) or (p.get("de") and not data(p["de"])):
            return "prazos"
    for c in lista(m, "cargos"):
        if not isinstance(c, dict) or not frase(c.get("nome")) or c.get("nivel", "") not in ("", "fundamental", "medio", "tecnico", "magisterio", "superior"):
            return "cargos"
        if not all(frase(x, 80) for x in lista(c, "exige")):
            return f"exige de {c['nome']}"
        for x in lista(c, "materias"):
            if not isinstance(x, dict) or not frase(x.get("nome")) or type(x.get("questoes")) is not int or x["questoes"] < 1 or not frase(x.get("texto", " ")):
                return f"materias de {c['nome']}"
    for a in lista(m, "arquivos"):
        if not isinstance(a, dict) or a.get("tipo") not in ("edital", "prova", "gabarito", "conteudo") or not frase(a.get("nome")) \
                or not re.match(r"https://[^\s]+$", str(a.get("url"))):
            return "arquivos"
    return ""


def explicado(c: dict, pastas: list[str]) -> dict:
    """O edital já lido deste concurso: o mesmo órgão e a mesma data da prova."""
    for pasta in pastas:
        for nome in sorted(os.listdir(pasta)) if os.path.isdir(pasta) else []:
            if not nome.endswith(".json"):
                continue
            m = ler_json(os.path.join(pasta, nome), {})
            if defeito(m):
                log(f"material {nome} recusado: {defeito(m)}")
            elif m["orgao"] == c["orgao"] and m["prova"] == c.get("prova"):
                return {k: v for k, v in m.items() if k in ("resumo", "prazos", "cargos", "arquivos", "conferidoEm")}
    return {}


def mesmo_de_antes(c: dict, velhos: dict, cands: set) -> str:
    """Notícia nova de um concurso conhecido (prorrogou, retificou) muda o endereço; o id continua o de antes, para as
    escolhas feitas no app não se perderem."""
    if c["id"] in velhos or not c.get("prova"):
        return c["id"]
    iguais = [k for k, v in velhos.items() if k not in cands and v["orgao"] == c["orgao"] and v.get("prova") == c["prova"]]
    return iguais[0] if len(iguais) == 1 else c["id"]


def ler_json(caminho: str, padrao):
    try:
        with open(caminho, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return padrao


def rodar(hoje: str, dados: str, buscar=pegar, pausa: float = PAUSA_S, extras: tuple = ()) -> dict:
    pasta = os.path.join(dados, "concursos")
    antes = ler_json(os.path.join(pasta, "ultimo.json"), {})
    indice = ler_json(os.path.join(pasta, "indice.json"), {})
    velhos = {c["id"]: c for c in antes.get("concursos", [])}
    erros, daqui, outros = [], [], []
    try:
        daqui = ler_lista(buscar(CASCAVEL))
        if not daqui:
            erros.append("a página de Cascavel veio sem nenhum concurso")
    except Exception as e:
        erros.append(f"página de Cascavel: {str(e)[:150]}")
    for url, uf in OUTRAS:
        try:
            outros += ler_lista(buscar(url), uf)
        except Exception as e:
            erros.append(f"{url}: {str(e)[:150]}")
    aberto = lambda c: c["inscricaoAte"] >= hoje  # noqa: E731
    cands, vistos = [], set()
    for onde, lista in (("sede", daqui), ("citado", outros)):
        for c in lista:
            if aberto(c) and c["id"] not in vistos:
                vistos.add(c["id"])
                cands.append({**c, "onde": onde})
    log(f"{len(daqui)} na página de Cascavel, {len(outros)} no Paraná e nacionais; {len(cands)} no prazo")
    limite = (dt.date.fromisoformat(hoje) - dt.timedelta(days=RELER_DIAS)).isoformat()
    lidas, saida = 0, []
    for c in cands:
        guardada = indice.get(c["link"])
        if not guardada or guardada["lidaEm"] <= limite or guardada.get("ate") != c["inscricaoAte"]:
            if lidas < LER_MAX:
                lidas += 1
                try:
                    guardada = {**ler_noticia(buscar(c["link"])), "lidaEm": hoje, "ate": c["inscricaoAte"]}
                    indice[c["link"]] = guardada
                except Exception as e:
                    erros.append(f"{c['id']}: {str(e)[:120]}")
                time.sleep(pausa)
        n = {k: v for k, v in (guardada or {}).items() if k not in ("lidaEm", "ate")}
        if c["onde"] == "citado" and not n.get("citaCascavel"):
            continue
        c = {**c, "id": mesmo_de_antes({**c, **n}, velhos, vistos)}
        velho = velhos.get(c["id"], {})
        novo = {**c, **n, "novoEm": velho.get("novoEm", hoje if antes else "")}
        if velho.get("prorrogadoDe") or (velho and velho["inscricaoAte"] != c["inscricaoAte"]):
            mudou = velho["inscricaoAte"] != c["inscricaoAte"]
            novo["prorrogadoDe"] = velho["inscricaoAte"] if mudou else velho["prorrogadoDe"]
        chave = f"provas:{c['orgao']}"
        guardadas = indice.get(chave)
        if not guardadas or guardadas["lidaEm"] <= limite:
            try:
                guardadas = indice[chave] = {"lidaEm": hoje, "provas": provas_do_orgao(c["orgao"], buscar, pausa)}
                log(f"{c['orgao']}: {len(guardadas['provas'])} provas passadas")
            except Exception as e:  # sem elas, o concurso vai do mesmo jeito
                log(f"provas de {c['orgao']}: {str(e)[:120]}")
        material = explicado(novo, [MATERIAIS, *extras])
        arquivos = material.get("arquivos", []) + provas_dos_cargos(c["orgao"], n.get("cargos", []), (guardadas or {}).get("provas", []))
        if material or arquivos:
            novo["material"] = {**material, "arquivos": arquivos}
        saida.append(novo)
    if erros:  # o que a falha escondeu continua até o prazo acabar
        saida += [v for k, v in velhos.items() if v["inscricaoAte"] >= hoje and k not in {c["id"] for c in saida}]
    saida.sort(key=lambda c: (c["onde"] != "sede", c["inscricaoAte"], c["id"]))
    links = {c["link"] for c in cands} | {c["link"] for c in saida} | {f"provas:{c['orgao']}" for c in saida}
    indice = {k: v for k, v in indice.items() if k in links}
    log(f"{lidas} notícias lidas; {len(saida)} concursos; {len(erros)} erros" + "".join(f"\n  {e}" for e in erros))
    fim = {"versao": VERSAO, "data": hoje, "geradoEm": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
           "fonte": "PCI Concursos", "erro": "; ".join(erros)[:600], "concursos": saida}
    os.makedirs(pasta, exist_ok=True)
    for nome, valor in (("ultimo.json", fim), ("indice.json", indice)):
        with open(os.path.join(pasta, nome), "w", encoding="utf-8") as f:
            json.dump(valor, f, ensure_ascii=False, indent=1)
    return fim


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("--dados", required=True)
    p.add_argument("--hoje", default="")
    p.add_argument("--materiais", default="", help="outra pasta de editais explicados (a do ramo cue-concursos)")
    a = p.parse_args()
    hoje = a.hoje or (dt.datetime.now(dt.timezone.utc) - dt.timedelta(hours=3)).date().isoformat()
    rodar(hoje, a.dados, extras=(a.materiais,) if a.materiais else ())
    caminho = os.path.join(a.dados, "log.txt")
    velho = open(caminho, encoding="utf-8").read().splitlines() if os.path.exists(caminho) else []
    with open(caminho, "w", encoding="utf-8") as f:
        f.write("\n".join([f"== {hoje}"] + LOG + velho[:400]) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
