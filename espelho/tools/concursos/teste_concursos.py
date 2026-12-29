"""Testes da busca de concursos (sem rede): python3 espelho/tools/concursos/teste_concursos.py"""
import json
import os
import sys
import tempfile
import unittest
import urllib.error

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import concursos as C  # noqa: E402


def cartao(slug, orgao, quando, niveis="Médio / Superior", uf="PR", vagas="10 vagas até R$ 2.500,10"):
    return (f'<div class="na" onclick="myClick(event)" data-url="x"><div class="ca"><a href="{C.BASE}/noticias/{slug}" '
            f'title="{orgao} abre &amp; chama" rel="bookmark" style="display:block;">{orgao}</a><div class="cb"></div>'
            f'<div class="cc">{uf}</div><div class="cd">{vagas}<br><span>Vários Cargos<br><span>{niveis}</span></span>\n'
            f'</div><div class="ce"><span>{quando}</span></div><div class="clear"></div></div>&nbsp;</div>')


def noticia(corpo):
    return ('<abbr class="published" title="2026-12-22T12:07:12-03:00">x</abbr><div itemprop="articleBody">'
            f'{corpo}</div></article><p>Cascavel no rodapé</p>')


DAQUI = noticia(
    "<p>Em Cascavel (PR), a prefeitura abriu concurso.</p><p>Segundo o edital, as oportunidades são para os cargos de:</p>"
    "<p>Nível fundamental</p><ul><li>Pedreiro (2 vagas e cadastro de reserva)</li></ul><p>Nível médio e técnico</p>"
    "<ul><li>Agente Funerário (cadastro de reserva)</li><li>Professor de Educação Infantil (cadastro de reserva)</li>"
    "<li>Técnico em Farmácia (cadastro de reserva)</li></ul><p>Nível superior</p><ul><li>Professor (cadastro de reserva)</li></ul>"
    "<p>A taxa é de R$ 60,00 para nível fundamental. O pagamento poderá ser feito até 1º de fevereiro de 2027.</p>"
    "<p>A seleção terá prova objetiva, prevista para 28 de fevereiro de 2027, em Cascavel (PR). Os horários e locais das "
    "provas escritas serão divulgados em 23 de fevereiro de 2027.</p>")
CRO = noticia("<p>Os cargos são:</p><p>Curitiba</p><ul><li>Contador (1 vaga)</li></ul><p>Cascavel</p>"
              "<ul><li>Fiscal (2 vagas)</li></ul><p>A prova objetiva será em 28/02/2027.</p>")


class Busca(unittest.TestCase):
    def test_prazo(self):
        self.assertEqual(C.prazo("01 a<br>31/01/2027"), ("2027-01-01", "2027-01-31"))
        self.assertEqual(C.prazo("30/12 a 01/02/2027"), ("2026-12-30", "2027-02-01"))
        self.assertEqual(C.prazo("30/12/2026 a 01/02/2027"), ("2026-12-30", "2027-02-01"))
        self.assertEqual(C.prazo("Prorrogado até 14/01/2027"), ("", "2027-01-14"))
        self.assertEqual(C.prazo("Suspenso"), ("", ""))

    def test_lista(self):
        c, = C.ler_lista(cartao("a", "Órgão", "12/01/2027") + cartao("b", "Outro", "12/01/2027", uf="SC"), "PR")
        self.assertEqual((c["id"], c["titulo"], c["vagas"], c["salarioAte"], c["niveis"]),
                         ("a", "Órgão abre & chama", 10, 2500.10, ["medio", "superior"]))

    def test_noticia(self):
        n = C.ler_noticia(DAQUI)
        self.assertEqual({c["nome"]: c["nivel"] for c in n["cargos"]}, {
            "Pedreiro": "fundamental", "Agente Funerário": "medio", "Professor de Educação Infantil": "magisterio",
            "Técnico em Farmácia": "tecnico", "Professor": "superior"})
        self.assertEqual((n["cargos"][0]["vagas"], n["cargos"][0]["reserva"]), (2, True))
        self.assertEqual((n["prova"], n["publicadoEm"]), ("2027-02-28", "2026-12-22"))
        self.assertIn("R$ 60,00", n["taxa"])

    def test_cidade_do_cargo(self):
        n = C.ler_noticia(CRO)
        self.assertEqual([(c["nome"], c["local"], c["nivel"]) for c in n["cargos"]],
                         [("Contador", "Curitiba", ""), ("Fiscal", "Cascavel", "")])
        self.assertTrue(n["citaCascavel"])
        self.assertFalse(C.ler_noticia(noticia("<p>Prova em Cascavel - CE.</p>"))["citaCascavel"])

    def rodada(self, pasta, hoje, prazo="31/01/2027", cair=()):
        paginas = {C.CASCAVEL: cartao("daqui", "Prefeitura de Cascavel", prazo) + cartao("velho", "X", "10/10/2020"),
                   C.OUTRAS[0][0]: cartao("cro", "CRO", "14/01/2027") + cartao("longe", "Y", "14/01/2027"),
                   C.OUTRAS[1][0]: "", f"{C.BASE}/noticias/daqui": DAQUI, f"{C.BASE}/noticias/cro": CRO,
                   f"{C.BASE}/noticias/longe": noticia("<p>Em Londrina.</p>")}

        def buscar(url):
            if url in cair:
                raise OSError("fora do ar")
            if "/provas/" in url and url not in paginas:
                raise urllib.error.HTTPError(url, 404, "não existe", {}, None)
            return paginas[url]
        return C.rodar(hoje, pasta, buscar, 0)

    def test_provas_passadas(self):
        self.assertEqual(C.paginas_de_provas("Prefeitura de Cascavel"), ["pref-cascavel-pr"])
        self.assertEqual(C.paginas_de_provas("CRO/PR - Conselho Regional de Odontologia do Paraná"), ["cro-pr"])
        paginas = {f"{C.BASE}/provas/pref-cascavel-pr": '<a href="/provas/download/agente-de-combate-a-endemias-prefeitura-cascavel-pr-consulplan-2014">x</a>'
                   '<a href="/provas/download/medico-prefeitura-cascavel-pr-consulplan-2016">x</a>',
                   f"{C.BASE}/provas/pref-cascavel-pr/2": '<a href="/provas/download/agente-comunitario-de-saude-prefeitura-cascavel-pr-objetiva-concursos-2020">x</a>',
                   f"{C.BASE}/provas/pref-cascavel-pr/3": ""}
        nomes = C.provas_do_orgao("Prefeitura de Cascavel", paginas.__getitem__, 0)
        self.assertEqual(len(nomes), 3)
        cargos = [{"nome": "Agente Comunitário de Saúde, área Palmeiras"}, {"nome": "Agente de Combate às Endemias"}]
        p = C.provas_dos_cargos("Prefeitura de Cascavel", cargos, nomes)
        self.assertEqual([(x["cargo"], x["ano"]) for x in p], [("Agente Comunitário de Saúde", 2020), ("Agente de Combate às Endemias", 2014)])
        self.assertTrue(p[0]["url"].endswith("objetiva-concursos-2020"))

    def test_noticia_nova_do_mesmo_concurso_guarda_o_id(self):
        c = {"id": "b", "orgao": "CRO", "prova": "2027-02-28"}
        self.assertEqual(C.mesmo_de_antes(c, {"a": {**c, "id": "a"}}, {"b"}), "a")
        self.assertEqual(C.mesmo_de_antes(c, {"a": {**c, "id": "a"}}, {"a", "b"}), "b")
        self.assertEqual(C.mesmo_de_antes(c, {"a": {**c, "prova": "2027-03-01"}}, {"b"}), "b")

    def test_materiais(self):
        for nome in os.listdir(C.MATERIAIS):
            if not nome.endswith(".json"):
                continue
            with open(os.path.join(C.MATERIAIS, nome), encoding="utf-8") as f:
                m = json.load(f)
            self.assertEqual(C.defeito(m), "", nome)
            self.assertEqual(C.explicado(m, [C.MATERIAIS])["resumo"], m["resumo"])

    def test_material_torto_fica_de_fora(self):
        bom = {"orgao": "X", "prova": "2027-02-28", "resumo": ["Oi."], "arquivos": [{"tipo": "edital", "nome": "E", "url": "https://x/e"}]}
        self.assertEqual(C.defeito(bom), "")
        for torto in ([], {}, {**bom, "prova": "28/02"}, {**bom, "resumo": []}, {**bom, "resumo": "Oi"}, {**bom, "cargos": [{"nome": "A", "materias": [{"nome": "P", "questoes": "5"}]}]},
                      {**bom, "arquivos": [{"tipo": "edital", "nome": "E", "url": "http://x"}]}, {**bom, "prazos": [{"nome": "P", "ate": "amanhã"}]}):
            self.assertTrue(C.defeito(torto), torto)
        with tempfile.TemporaryDirectory() as p:
            for nome, m in (("a.json", {**bom, "resumo": []}), ("b.json", {**bom, "outra": 1})):
                with open(os.path.join(p, nome), "w", encoding="utf-8") as f:
                    json.dump(m, f)
            self.assertEqual(set(C.explicado(bom, [p])), {"resumo", "arquivos"})

    def test_rodadas(self):
        with tempfile.TemporaryDirectory() as p:
            um = self.rodada(p, "2026-12-29")
            self.assertEqual([(c["id"], c["onde"], c["novoEm"]) for c in um["concursos"]],
                             [("daqui", "sede", ""), ("cro", "citado", "")])
            dois = self.rodada(p, "2026-12-30", "10/02/2027")
            self.assertEqual(dois["concursos"][0]["prorrogadoDe"], "2027-01-31")
            caiu = self.rodada(p, "2026-12-31", cair=(C.CASCAVEL, C.OUTRAS[0][0]))
            self.assertTrue(caiu["erro"])
            self.assertEqual(len(caiu["concursos"]), 2)
            fim = self.rodada(p, "2027-01-20", cair=(C.CASCAVEL,))
            self.assertEqual([c["id"] for c in fim["concursos"]], ["daqui"])


if __name__ == "__main__":
    unittest.main()
