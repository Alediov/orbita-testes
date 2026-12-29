"""Testes da busca de concursos (sem rede): python3 espelho/tools/concursos/teste_concursos.py"""
import os
import sys
import tempfile
import unittest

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
            return paginas[url]
        return C.rodar(hoje, pasta, buscar, 0)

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
