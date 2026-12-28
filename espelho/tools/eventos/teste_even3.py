"""Testes do classificador do Even3 (sem rede): python3 tools/eventos/teste_even3.py"""
import datetime as dt
import os
import sys

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)

import classificar as C  # noqa: E402

falhas = 0


def ok(cond, msg):
    global falhas
    if not cond:
        falhas += 1
        print("FALHOU:", msg)


AGORA = dt.datetime(2026, 11, 3, 17, 0)
DIA = "2026-11-04"

# ---------- certificado: o participante recebe (sim) × certificação de outra coisa (não)
SIM = [
    ("Evento gratuito e com certificado.", None),
    ("Todos os inscritos receberão certificado de participação.", None),
    ("Certificado de 20 horas para quem assistir às duas noites.", 20),
    ("Haverá emissão de certificado digital com carga horária de 4h.", 4),
    ("Os certificados serão disponibilizados na área do participante.", None),
    ("Certificado: sim (2 horas)", 2),
    ("O evento vale como horas complementares, com certificado de 3h.", 3),
    ("Ao final, os participantes terão direito a certificado.", None),
]
NAO = [
    "Com a instrutora certificada internacionalmente em Yoga.",
    "Empresa com certificação ISO 9001.",
    "Aprenda a assinar documentos com certificado digital A1 e e-CPF.",
    "Este evento não emitirá certificado.",
    "Profissional certificado pela ABRAFIT.",
    "Palestra sobre o novo sistema da clínica.",
]
for t, h in SIM:
    r = C.certificado("Webinar\n" + t)
    ok(r is not None, f"certificado não visto em: {t}")
    ok(r is None or r["horas"] == h, f"horas {r and r['horas']} ≠ {h} em: {t}")
for t in NAO:
    ok(C.certificado("Webinar\n" + t) is None, f"certificado falso em: {t}")
ok(C.horas_certificado("Das 19h às 21h. Com certificado.") is None, "19h às 21h não é carga horária")
# frases das páginas reais (rodada de 03/11/2026)
for t, h in [("Os ouvintes receberão certificado de 30 (trinta) horas/atividades", 30),
             ("a participação como monitores e a obtenção de certificação com carga horária complementar.", None),
             ("Certificação condicionada ao cumprimento dos critérios de participação definidos pela organização.", None),
             ("Ao concluir a série, você poderá receber um certificado simbólico de conclusão.", None),
             ("🎓 Certificado de 12h", 12), ("Certificado: 3 horas", 3),
             ("De 04 a 06 de novembro de 2026 | 100% on-line | Inscrição gratuita | Certificação de 30 horas", 30)]:
    r = C.certificado("Evento\n" + t + "\nMinicursos de 40 h no 2º dia.")
    ok(r is not None and r["horas"] == h, f"página real: {t} → {r}")
ok(C.certificado("Evento\nOrientações sobre conhecimentos, habilidades e certificações.") is None, "certificações profissionais")
ok(C.certificado("Evento\n📃 Certificados e Materiais Didáticos") is None, "um título “Certificados e Materiais” não prova nada")
ok(C.certificado("Evento\nO certificado é emitido em até 7 dias.") is not None, "o certificado é emitido")
ok(C.horas_certificado("Carga horária: 8 horas. Com certificado.") == 8, "carga horária: 8 horas")

# ---------- Odontologia: o que é e o que só parece
od = C.odontologia("Webinar de Periodontia Clínica", "", "")
ok(od["sim"] and od["nivel"] == "forte" and "periodontia" in od["porque"], f"periodontia no título: {od}")
od = C.odontologia("Jornada Acadêmica", "Saúde bucal na atenção básica", "")
ok(od["sim"] and od["porque"] == "saúde bucal no resumo", f"saúde bucal no resumo: {od}")
od = C.odontologia("Simpósio de DTM e dor orofacial", "", "")
ok(od["sim"], "DTM no título")
od = C.odontologia("Curso de Harmonização Orofacial", "", "")
ok(od["sim"], "HOF no título")
od = C.odontologia("I Congresso de Cirurgia e Traumatologia Bucomaxilofacial", "", "")
ok(od["sim"], "CTBMF")
for titulo, texto in [
    ("Oficina de apresentação oral de trabalhos", "Como fazer uma boa comunicação oral."),
    ("Implantação de sistemas ERP", "A implantação do sistema na empresa."),
    ("Prevenção de acidentes de trabalho", "Acidente com dentes de serra."),
    ("Farmacologia: medicamentos por via oral", ""),
    ("História oral e memória", ""),
]:
    od = C.odontologia(titulo, "", texto)
    ok(not od["sim"], f"falso positivo: {titulo} → {od}")
od = C.odontologia("Congresso de Saúde da Família", "", "Público: médicos, enfermeiros, dentistas e fisioterapeutas.")
ok(not od["sim"] and od["nivel"] == "fraco", f"dentistas numa lista de profissões: {od}")
od = C.odontologia("Encontro de Saúde Coletiva", "", "Mesa sobre fluorose e saúde bucal. A cárie na infância e o acesso ao dentista.")
ok(od["sim"], f"vários termos no texto: {od}")

od = C.odontologia("Feira de Saúde", "", "Estandes de nutrição, vacinação e saúde bucal.")
ok(not od["sim"] and od["nivel"] == "fraco", f"uma menção só de saúde bucal no texto: {od}")
od = C.odontologia("Webinário - Triagem de risco na UBS", "", "Triagem de risco em saúde bucal. O cuidado em saúde bucal na escola. Indicadores de saúde bucal.")
ok(od["sim"], f"saúde bucal repetida no texto: {od}")
p = C.analisar({"titulo": "x", "url": "u"}, "LOGIN\nX\n 09/11/2026 – 12/11/2026 - 19:00 - 19:00 GMT-3\n Este é um evento online", "2026-11-09")
ok(p["inicio"] == "19:00" and p["fim"] == "", f"19:00 - 19:00: {p['inicio']} {p['fim']}")

# ---------- JSON-LD: data, modo e ofertas
HTML = '''<html><head><script type="application/ld+json">{"@context":"https://schema.org","@type":"Event",
"name":"Webinar de Periodontia","startDate":"2026-11-04T :00.000-03:00","endDate":"2026-11-04T00:00 :00.000-03:00",
"eventAttendanceMode":"https://schema.org/OnlineEventAttendanceMode","offers":[
{"@type":"Offer","price":"0.00","availability":"http://schema.org/InStock","name":"Estudante","availabilityStarts":"2026-10-01T00:00","availabilityEnds":"2026-11-04T18:00"},
{"@type":"Offer","price":"30.00","availability":"http://schema.org/SoldOut","name":"Profissional"},
{"@type":"Offer","price":"1500.5","availability":"http://schema.org/InStock","name":"Lote 2","availabilityStarts":"2026-11-10T00:00"}]}
</script></head></html>'''
ld = C.jsonld_evento(HTML)
rl = C.resumo_ld(ld)
ok(rl == {"d": "2026-11-04", "f": "2026-11-04", "m": "on", "nome": "Webinar de Periodontia", "hi": None, "hf": None}, f"resumo do JSON-LD: {rl}")
# as horas, quando o Even3 as escreve ("2026-11-04T00:0021:30:00.000-03:00" é o fim às 21h30)
rl2 = C.resumo_ld({"@type": "Event", "startDate": "2026-11-04T18:30:00.000-03:00", "endDate": "2026-11-04T00:0021:30:00.000-03:00"})
ok((rl2["hi"], rl2["hf"]) == ("18:30", "21:30"), f"horas do JSON-LD: {rl2}")
ofs = C.ofertas(ld, AGORA)
ok([o["situacao"] for o in ofs] == ["vigente", "não disponível", "em breve"], f"situações: {ofs}")
ok([o["valor"] for o in ofs] == ["Gratuito", "R$ 30,00", "R$ 1.500,50"], f"valores: {ofs}")
ok(C.ofertas(ld, dt.datetime(2026, 11, 4, 19, 0))[0]["situacao"] == "encerrado", "a janela do ingresso fechou")
ok(C.resumo_ld(C.jsonld_evento('<script type="application/ld+json">{"@type":"Event","startDate":"2026-11-04T19:00",'
                                '"eventAttendanceMode":"https://schema.org/MixedEventAttendanceMode"}</script>'))["m"] == "mix", "híbrido")
ok(C.jsonld_evento("<html>sem nada</html>") is None, "sem JSON-LD")

# ---------- inscrições pelo texto
TXT = "Ingressos\nEstudante\nGratuito\nProfissional\nR$ 30,00\nEsgotado\nREALIZAR INSCRIÇÃO"
i = C.inscricoes(TXT)
ok(i["abertas"] and len(i["ingressos"]) == 2, f"inscrições abertas: {i}")
i = C.inscricoes("Ingressos\nEstudante\nGratuito\nEncerrado\nREALIZAR INSCRIÇÃO")
ok(not i["abertas"] and "encerrado" in i["motivo"], f"só ingresso encerrado: {i}")
i = C.inscricoes("Ingressos\nEstudante\nGratuito\n")
ok(not i["abertas"] and "botão" in i["motivo"], f"sem o botão: {i}")
ok(C.preco(C.inscricoes(TXT)["ingressos"]) == {"texto": "Gratuito", "gratuito": True}, "preço: gratuito")

# ---------- data e horário pelo texto
p = C.periodo("Webinar\n04/11/2026 19:00 até 04/11/2026 21:00\nOnline", DIA)
ok(p["inicio"] == "19:00" and p["fim"] == "21:00" and p["comeca_no_dia"], f"período dd/mm: {p}")
p = C.periodo("Webinar\n4 de novembro de 2026, 19h30 às 21h\nOnline", DIA)
ok(p["inicio"] == "19:30" and p["fim"] == "21:00", f"período por extenso: {p}")
p = C.periodo("Curso\n02/11/2026 08:00 até 06/11/2026 18:00", DIA)
ok(not p["comeca_no_dia"] and p["inclui_dia"], f"começou antes: {p}")

# ---------- o cabeçalho das páginas do Even3
ok(C.cabecalho("LOGIN\nWebinar\n 04/11/2026 - 18:30 - 21:30 GMT-3\n Este é um evento online") ==
   {"dataInicio": "2026-11-04", "dataFim": "2026-11-04", "inicio": "18:30", "fim": "21:30"}, "cabeçalho de um dia")
ok(C.cabecalho("LOGIN\nCurso\n 04/11/2026 – 05/11/2026 - 18:00 - 21:30 GMT-3") ==
   {"dataInicio": "2026-11-04", "dataFim": "2026-11-05", "inicio": "18:00", "fim": "21:30"}, "cabeçalho de dois dias")
ok(C.cabecalho("LOGIN\nSimpósio\n 04/11/2026 – 06/11/2026\n Este é um evento online") ==
   {"dataInicio": "2026-11-04", "dataFim": "2026-11-06", "inicio": None, "fim": None}, "cabeçalho sem horas")
ok(C.formato("LOGIN\nX\n 04/11/2026\n Este é um evento online") == "online", "evento online pelo cabeçalho")
ok(C.inscricoes("Inscrições\nEstudantes\nGrátis\naté 04/11/2026\nREALIZAR INSCRIÇÃO")["ingressos"][0]["valor"] == "Gratuito", "Grátis")

# ---------- plataforma (os botões de compartilhar não contam)
ok(C.plataforma("Transmissão ao vivo pelo YouTube. Compartilhar no Facebook") == "YouTube", "YouTube sem o Facebook do compartilhar")
ok(C.plataforma("Organizado por\nSecretaria\n ENTRAR EM CONTATO  INSTAGRAM") is None, "o Instagram do rodapé não é plataforma")
ok(C.plataforma("Live no Instagram @evento às 19h") == "Instagram", "live no Instagram")
ok("Google Meet" in (C.plataforma("O link do Google Meet será enviado por e-mail.") or ""), "Meet")

# ---------- tudo junto
TEXTO = """Webinar de Periodontia
04/11/2026 19:00 até 04/11/2026 21:00
Evento Online
Sobre o evento
Transmissão pelo YouTube. Os participantes receberão certificado de 2 horas.
REALIZAR INSCRIÇÃO"""
item = C.analisar({"titulo": "", "url": "https://www.even3.com.br/webinar-perio-805123/", "resumo": ""}, TEXTO, DIA, ld, AGORA)
ok(item["ok"], f"evento bom recusado: {item['motivo']}")
ok(item["id"] == "e3-805123" and item["nome"] == "Webinar de Periodontia", f"id e nome: {item['id']} {item['nome']}")
ok(item["inicio"] == "19:00" and item["fim"] == "21:00" and item["formato"] == "online", f"horário/formato: {item}")
ok(item["preco"].startswith("Gratuito") and item["plataforma"] == "YouTube" and item["certificado"]["horas"] == 2, f"campos: {item}")
ok(item["odonto"]["sim"], "Odontologia pelo nome do JSON-LD")
ld_off = dict(ld, eventAttendanceMode="https://schema.org/OfflineEventAttendanceMode")
ok(C.analisar({"titulo": "x", "url": "u"}, TEXTO, DIA, ld_off, AGORA)["motivo"] == "formato presencial", "presencial pelo JSON-LD")
sem_cert = TEXTO.replace(" Os participantes receberão certificado de 2 horas.", "")
ok(C.analisar({"titulo": "x", "url": "u"}, sem_cert, DIA, ld, AGORA)["motivo"] == "sem certificado para o participante", "sem certificado")
ld_esg = dict(ld, offers=[dict(o, availability="http://schema.org/SoldOut") for o in ld["offers"]])
ok(C.analisar({"titulo": "x", "url": "u"}, TEXTO, DIA, ld_esg, AGORA)["motivo"].startswith("inscrições fechadas"), "esgotado pelo JSON-LD")
ok(C.id_do_link("https://www.even3.com.br/ICONAFROEDU-764690/") == "e3-764690", "id pelo número")
ok(C.id_do_link("https://eventos.foar.unesp.br/jornada/") == "e3-jornada", "id sem número")

# ---------- o horário de outro fuso vem para Brasília (a página diz GMT1, e o JSON-LD, -03:00 em todos)
CORPO = "\nEste é um evento online\nOs participantes receberão certificado de 2 horas.\nREALIZAR INSCRIÇÃO"
def no_fuso(linha, ini, fim, dia="2026-11-04", dia_fim=None):
    l = dict(ld, startDate=f"{dia}T{ini}:00.000-03:00", endDate=f"{dia_fim or dia}T00:00{fim}:00.000-03:00")
    x = C.analisar({"titulo": "x", "url": "u"}, f"LOGIN\nAula\n {linha}" + CORPO, dia, l, AGORA)
    return x["ok"], x["data"], x["dataFim"], x["inicio"], x["fim"], x.get("fuso"), "Na página" in x["resumo"]
for args, certo in [
    (("04/11/2026 – 05/11/2026 - 18:00 - 21:00 GMT1", "18:00", "21:00", "2026-11-04", "2026-11-05"), (True, "2026-11-04", "2026-11-05", "14:00", "17:00", "GMT+1", True)),
    (("04/11/2026 - 19:00 - 21:00 GMT-4", "19:00", "21:00"), (True, "2026-11-04", None, "20:00", "22:00", "GMT-4", True)),
    (("04/11/2026 - 02:00 - 05:00 GMT1", "02:00", "05:00"), (True, "2026-11-03", None, "22:00", "01:00", "GMT+1", True)),
    (("04/11/2026 - 15:00 - 16:00 GMT0", "15:00", "16:00"), (True, "2026-11-04", None, "12:00", "13:00", "GMT+0", True)),
    (("04/11/2026 - 19:00 - 21:00 GMT-3", "19:00", "21:00"), (True, "2026-11-04", None, "19:00", "21:00", None, False)),
]:
    ok(no_fuso(*args) == certo, f"fuso: {no_fuso(*args)} era {certo}")

# ---------- o nome no padrão dele (os mesmos casos de regras/src/nomes.rs, no app)
for antes, depois in [
    ("JANEIRO ROXO - 2027", "Janeiro Roxo — 2027"),
    ("Ciclo de Palestras em Dermatologia: Janeiro Roxo - combate à Hanseníase", "Ciclo de Palestras em Dermatologia: Janeiro Roxo — Combate à Hanseníase"),
    ("Curso de Pós-graduação On-line Da Clínica-Escola (6ª edição)", "Curso de Pós-graduação On-line da Clínica-Escola (6ª Edição)"),
    ("Atenção À Saúde", "Atenção à Saúde"),
    ("A clínica com pessoas superdotadas/que têm hepatite A", "A Clínica com Pessoas Superdotadas/que Têm Hepatite A"),
    ("XV CONGRESSO DE ODONTOLOGIA DO CRTR", "XV Congresso de Odontologia do CRTR"),
    ("Imersão Online – Do Prompt ao Agente de IA", "Imersão Online — Do Prompt ao Agente de IA"),
    ("CRF TO Ensina + O Farmacêutico na Gestão", "CRF TO Ensina + O Farmacêutico na Gestão"),
    ("ODONTOLOGIA 360°", "Odontologia 360°"),
    ("Encontro 1: do neurônio ao cérebro", "Encontro 1: Do Neurônio ao Cérebro"),
    ("Os Sistemas Coloniais Na África (Séc. Xvi Ao Xx)", "Os Sistemas Coloniais na África (Séc. XVI ao XX)"),
    ("Endodontia ii: o que eu vi", "Endodontia II: O que Eu Vi"),
    ("IV COBPIT", "IV COBPIT"),
    ("IV MOSTRA", "IV Mostra"),
]:
    ok(C.padronizar_nome(antes) == depois and C.padronizar_nome(depois) == depois, f"nome: {C.padronizar_nome(antes)}")

# ---------- o que o organizador digitou torto e as siglas (vistos no celular em 28/12/2026)
for antes, depois in [("_ 8ª Jornada de Educação _ IFMS Campus Jardim", "8ª Jornada de Educação — IFMS Campus Jardim"),
                      ("Jogo de Pintar _ Turma 35", "Jogo de Pintar — Turma 35"), ("Palestra:Do Solo ao Silo", "Palestra: Do Solo ao Silo"),
                      ("Palestra-O Professor", "Palestra: O Professor"),
                      ("Transição Econômica, A Política, as Fronteiras E os Desafios", "Transição Econômica, a Política, as Fronteiras e os Desafios"),
                      ("Resistências E A Formação", "Resistências e a Formação"), ("Vitamina E na Saúde", "Vitamina E na Saúde"), ("Hepatite A e B", "Hepatite A e B"), ("Mesa-redonda às 19:30", "Mesa-redonda às 19:30"), ("Veja https://x.br", "Veja https://x.br")]:
    ok(C.arrumar_titulo(antes) == depois, f"arrumar: {C.arrumar_titulo(antes)}")
for nome, apoio, depois in [
    ("IV Cobpit", "O COBPIT — Congresso Brasileiro de Pesquisa chega à sua quarta edição.", "IV COBPIT"),
    ("Hemorragias no Aph", "Técnicas de Controle de Hemorragias — Dos Primeiros Socorros ao APH", "Hemorragias no APH"),
    ("CONTEAUNILOGOS2027", "A UniLogos®, em parceria, convida você para o CONTEA UNILOGOS 2027 – Congresso Internacional de Autismo.", "CONTEA UniLogos 2027"),
    ("Congresso de Ciência", "A CIÊNCIA CHEGA À ESCOLA. MAS A ESCOLA CHEGA À CIÊNCIA? A prática", "Congresso de Ciência"),
    ("Curso de Gestão", "O melhor CURSO para você. Este curso é online.", "Curso de Gestão"),
]:
    ok(C.siglas(nome, apoio, apoio + " unilogos.org") == depois, f"siglas: {C.siglas(nome, apoio, apoio)}")
longo = "A Liberalização Econômica, a Transição Política, as Fronteiras e os Desafios da Integração Regional na África Centro-Oeste (Séc. XX ao XXI)"
x = C.analisar({"titulo": longo[:120], "resumo": "", "url": "https://www.even3.com.br/x-1/"}, "", "2027-04-03", {"name": longo, "startDate": "2027-04-03T09:00:00-03:00"})
ok(x["nome"].endswith("Centro-Oeste (Séc. XX ao XXI)"), f"nome inteiro, não o cortado do índice: {x['nome']}")

# ---------- sem horário na página e evento de várias semanas
ld_longo = dict(ld, startDate="2026-11-04T :00.000-03:00", endDate="2026-12-16T :00.000-03:00")
x = C.analisar({"titulo": "x", "url": "u"}, "Webinar\nOs participantes receberão certificado de 2 horas.\nREALIZAR INSCRIÇÃO", DIA, ld_longo, AGORA)
ok(x["ok"] and x["inicio"] == "" and x["fim"] == "", f"sem horário é vazio, nunca nulo: {x['inicio']!r} {x['fim']!r} {x['motivo']}")
ok(x["dataFim"] is None and x["vaiAte"] == "2026-12-16", f"mais de uma semana: {x['dataFim']} {x['vaiAte']}")
x = C.analisar({"titulo": "x", "url": "u"}, TEXTO, DIA, dict(ld, endDate="2026-11-06T21:00:00"), AGORA)
ok(x["dataFim"] == "2026-11-06" and x["vaiAte"] is None, f"três dias seguidos: {x['dataFim']} {x['vaiAte']}")

# ---------- até quando vale o preço
of = [{"nome": "1º lote", "valor": "R$ 40,70", "situacao": "vigente", "ate": "2027-01-04"},
      {"nome": "2º lote", "valor": "R$ 51,70", "situacao": "em breve", "ate": "2027-01-10"}]
ok(C.preco_ate(of) == "2027-01-04", "o fim do lote vigente")
ok(C.preco_ate([dict(of[0], ate=None)]) is None, "sem o fim do lote na página")
ok(C.preco_ate([dict(of[0], ate=None, valor="Gratuito"), of[0]]) is None, "o mais barato não diz até quando")

# ---------- próximas semanas e novidades
import datetime as dt  # noqa: E402
import even3 as E  # noqa: E402
on = lambda d, **k: {"d": d, "m": "on", "a": 1, "n": "x", **k}
ind = {"u/dia-1000/": on("2026-12-28"), "u/longe-1001/": on("2027-01-20"), "u/perto-1002/": on("2026-12-29"),
       "u/fechado-1003/": on("2027-01-05", a=None), "u/presencial-1004/": on("2027-01-05", m="off"),
       "u/demais-1005/": on("2028-02-20"), "u/sem-data-1006/": {"m": "?", "a": 1}}
ps = E.separar_proximos(ind, dt.date(2026, 12, 28), dt.date(2026, 12, 27))
ok([p["url"] for p in ps] == ["u/perto-1002/", "u/longe-1001/"], f"próximos: {ps}")
evs = [{"id": "e3-1", "data": "2027-01-10"}]
v = E.marcar_novos(evs, None, "2026-12-27")
ok(evs[0]["novoEm"] == "", "na 1ª busca nada é novo")
evs = [{"id": "e3-1", "data": "2027-01-10"}, {"id": "e3-2", "data": "2026-12-29"}]
v = E.marcar_novos(evs, v, "2026-12-28")
ok([e["novoEm"] for e in evs] == ["", "2026-12-28"], f"novo no dia em que aparece: {evs}")
v = E.marcar_novos(evs, v, "2026-12-29")
ok(evs[1]["novoEm"] == "2026-12-28", "o dia da novidade não muda")
v = E.marcar_novos([], v, "2026-12-30")
ok(list(v) == ["e3-1"], f"o que já passou sai: {v}")

# ---------- os que saíram da lista e ainda vão acontecer continuam acompanhados
ind = {f"https://www.even3.com.br/x-{n}/": {"d": d, "m": "on", "n": f"E{n}"} for n, d in
       [(1, "2027-01-10"), (2, "2027-01-12"), (3, "2026-12-20"), (4, "2027-04-01"), (5, "2027-01-11")]}
vis = {C.id_do_link(u): {"em": "", "d": "2027-01-05" if e["n"] != "E3" else "2026-12-20"} for u, e in ind.items() if e["n"] != "E5"}
ids = {e["n"]: C.id_do_link(u) for u, e in ind.items()}
ac = E.separar_acompanhados(ind, vis, {ids["E1"]}, "2026-12-28")
ok([c["titulo"] for c in ac] == ["E2", "E4"], f"na lista, passado e nunca visto ficam fora; adiado para longe entra: {[c['titulo'] for c in ac]}")
ok(ac[1]["d"] == "2027-04-01", "a data é a do índice")

# ---------- a programação de cada dia, do código da página
PAG = ('x={programacaoAtividade:[{data:"quarta, 06/01",atividades:[{titulo:"WEBNÁRIO DE ABERTURA",descricao:"a ] \\"b\\"",palestrantes:[{nome:"X"}],'
       'diasHorario:[{data:"2027-01-06T00:00:00",horaInicio:"10:00",horaFim:"11:30"}]}]},{data:"quarta, 13/01",atividades:[{titulo:"O diagnóstico - parte 1",'
       'descricao:null,diasHorario:[{data:"2027-01-13T00:00:00",horaInicio:"15:00",horaFim:"16:30"},{data:"2027-01-20T00:00:00",horaInicio:null,horaFim:null}]}]}]};'
       'y={programacaoAtividade:[{titulo:"OUTRA CÓPIA",descricao:"",diasHorario:[{data:"2027-02-01T00:00:00",horaInicio:"10:00",horaFim:"11:00"}]}]}')
pr = C.programacao(C.trecho_programacao(PAG))
ok([(a["data"], a["inicio"], a["fim"], a["titulo"]) for a in pr] == [
    ("2027-01-06", "10:00", "11:30", "Webnário de Abertura"), ("2027-01-13", "15:00", "16:30", "O Diagnóstico — Parte 1"),
    ("2027-01-20", "", "", "O Diagnóstico — Parte 1")], f"programação: {pr}")
an = C.analisar({"id": "e3-1", "nome": "x", "url": "u"}, "", "2027-01-06", {"startDate": "2027-01-06T10:00:00-03:00", "endDate": "2027-01-13T17:00:00-03:00"}, programa=C.trecho_programacao(PAG))
ok([a["data"] for a in an["programacao"]] == ["2027-01-06", "2027-01-13"], f"atividade fora dos dias do evento sai: {an['programacao']}")
ok(C.programacao(C.trecho_programacao("sem nada")) == [], "página sem programação")
it = {"data": "2027-01-06", "dataFim": None, "vaiAte": None, "inicio": "", "fim": "", "resumo": "", "programacao": pr[:1]}
C.em_brasilia(it, 60)
ok((it["programacao"][0]["inicio"], it["programacao"][0]["fim"]) == ("06:00", "07:30"), f"a programação também muda de fuso: {it}")

# ---------- os que já passaram
velho = {"eventos": [{"id": "a", "nome": "A", "data": "2026-12-27", "odonto": {"sim": True}}], "proximos": [{"id": "b", "data": "2027-01-04"}],
         "passados": [{"id": "c", "data": "2026-12-01"}, {"id": "d", "data": "2026-10-01"}]}
ps = E.juntar_passados(velho, "2026-12-28", "2026-10-29")
ok([e["id"] for e in ps] == ["a", "c"] and ps[0]["odonto"]["sim"], f"passados: {ps}")

print("ok" if not falhas else f"{falhas} falha(s)")
sys.exit(1 if falhas else 0)
