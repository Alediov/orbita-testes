//! A Evolução das Previsões (docs/regras/previsao_evolucao.md): a espécie "colheita", comprar um lado perto do fim e
//! esperar a resolução, refeita pelo observatório de calibração (sem rede a mais).

use super::calibracao::Encerrado;
use super::leitura::do_lado;
use super::textos::{AVISOS_EVOLUCAO, FRASE_EVOLUCAO};
use crate::conta::{CAPITAL, Cdi, Resumo, cdi_ano_da_serie};
use crate::evolucao_series::{ContaRefeita, Dados, Definicao, Estado, Evolucao, Parametros};
use crate::fonte::numero;
use crate::genetica::{Especie, Genes};
use crate::num::{arred, arred_int, maior, menor};
use crate::tempo::{DIA, Dia, dia_num, ms_do_dia};
use indexmap::IndexMap;
use serde_json::{Value, json};

const VERSAO: i64 = 1;
/// 1 centavo, o mesmo do teste no passado da forma.
const DESLIZE: f64 = 0.01;
const PRECO_MAX: f64 = 0.999;
/// Menos que isto no observatório: sem a espécie ainda.
const MIN_MERCADOS: usize = 30;
const ESPECIE: &str = include_str!("especie.json");

struct Banco<'a>(Vec<(&'a str, &'a Encerrado)>);

/// Os genes de uma versão, lidos.
struct Regra<'a> {
    favorito: bool,
    de: f64,
    ate: f64,
    dias: i64,
    /// None = todas
    categoria: Option<&'a str>,
    volume: i64,
    aposta: i64,
    max: usize,
}

impl<'a> Regra<'a> {
    fn nova(g: &'a Genes) -> Self {
        let num = |k: &str| g.get(k).and_then(numero).unwrap_or(0.0);
        let texto = |k: &str| g.get(k).and_then(Value::as_str);
        let favorito = texto("lado") == Some("fav");
        let (de, ate) = match texto("faixa") {
            _ if favorito => (num("piso"), num("teto")),
            Some("5-15") => (0.05, 0.15),
            Some("10-25") => (0.10, 0.25),
            _ => (0.02, 0.10),
        };
        Regra {
            favorito,
            de,
            ate,
            dias: num("dias") as i64,
            categoria: texto("cat").filter(|c| *c != "todas"),
            volume: num("vol") as i64,
            aposta: num("aposta") as i64,
            max: num("max") as usize,
        }
    }

    /// (quando, o preço pago, o lado) do primeiro dia entre `t0` e `t1` em que a regra compra.
    fn entrada(&self, m: &Encerrado, t0: i64, t1: i64) -> Option<(i64, f64, usize)> {
        if m.vol < self.volume || self.categoria.is_some_and(|c| m.cat != c) {
            return None;
        }
        (1..=self.dias).rev().find_map(|k| {
            let t = m.fim - k * DIA;
            let p = m.preco(k).filter(|_| (t0..=t1).contains(&t))?;
            let lado = [0, 1].into_iter().find(|l| (self.de..=self.ate).contains(&do_lado(p, *l)))?;
            Some((t, menor(PRECO_MAX, do_lado(p, lado) + DESLIZE), lado))
        })
    }

    fn descrever(&self) -> String {
        let pc = |x: f64| format!("{}%", arred_int(x * 100.0));
        let lado = if self.favorito { "Favorito" } else { "Azarão" };
        let mut out = vec![format!("{lado} de {} a {}", pc(self.de), pc(self.ate))];
        out.push(if self.dias == 1 { "faltando 1 dia".into() } else { format!("faltando até {} dias", self.dias) });
        out.extend(self.categoria.map(Into::into));
        out.push(format!("US$ {} cada", self.aposta));
        out.join(" · ")
    }
}

struct Aberta<'a> {
    m: &'a Encerrado,
    lado: usize,
    cotas: f64,
    marca: f64,
}

impl Dados for Banco<'_> {
    fn tem_dados(&self) -> bool {
        self.0.len() >= MIN_MERCADOS
    }

    fn primeiro(&self) -> Option<Dia> {
        self.0.first().map(|x| dia_num(x.1.fim - 30 * DIA))
    }

    fn simular(&self, genes: &Genes, inicio: Dia, hoje: Dia) -> ContaRefeita {
        let r = Regra::nova(genes);
        let (t0, t1) = (ms_do_dia(inicio), ms_do_dia(hoje) + DIA - 1);
        let no_periodo = self.0.iter().filter(|(_, m)| m.fim >= t0 && m.fim - 31 * DIA <= t1);
        let mut entradas: Vec<_> =
            no_periodo.filter_map(|(id, m)| r.entrada(m, t0, t1).map(|e| (e.0, *id, *m, e.1, e.2))).collect();
        entradas.sort_by_key(|e| (e.0, e.1));
        let mut entradas = entradas.into_iter().peekable();
        let aposta = r.aposta as f64;
        let (mut caixa, mut abertas, mut serie) = (CAPITAL, Vec::<Aberta>::new(), vec![]);
        let (mut ops, mut custos, mut acertos, mut resolvidas) = (0, 0.0, 0, 0);
        let (mut pico, mut queda) = (CAPITAL, 0.0);
        for dia in inicio..=hoje {
            let fim = ms_do_dia(dia) + DIA - 1;
            abertas.retain(|p| {
                let aberta = p.m.fim > fim;
                if !aberta {
                    let ganhou = (p.m.o == 1) == (p.lado == 0);
                    caixa += if ganhou { p.cotas } else { 0.0 };
                    acertos += i64::from(ganhou);
                    resolvidas += 1;
                }
                aberta
            });
            while let Some((t, _, m, preco, lado)) = entradas.next_if(|e| e.0 <= fim) {
                if abertas.len() >= r.max || caixa < aposta || m.fim <= t {
                    continue;
                }
                caixa -= aposta;
                let cotas = aposta / preco;
                abertas.push(Aberta { m, lado, cotas, marca: aposta / cotas });
                custos += cotas * DESLIZE;
                ops += 1;
            }
            let mut v = caixa;
            for p in &mut abertas {
                if let Some(preco) = p.m.preco(arred_int((p.m.fim - fim) as f64 / DIA as f64)) {
                    p.marca = do_lado(preco, p.lado);
                }
                v += p.cotas * p.marca;
            }
            serie.push((dia, arred(v, 2)));
            pico = maior(pico, v);
            queda = maior(queda, if pico > 0.0 { 1.0 - v / pico } else { 0.0 });
        }
        let quantas = |n: usize| format!("{n} {}", if n == 1 { "aberta" } else { "abertas" });
        let membros: Vec<String> = Some(abertas.len()).filter(|n| *n > 0).map(quantas).into_iter().collect();
        let extras = json!({"membros": membros, "custos": arred(custos, 2), "largadas": 0, "acertos": acertos,
                            "resolvidas": resolvidas});
        ContaRefeita {
            retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 5),
            pior_queda: arred(queda, 4),
            ops,
            montou: ops > 0,
            extras: extras.as_object().cloned().unwrap_or_default(),
            serie,
        }
    }
}

/// O laboratório e a liga pelo observatório desta rodada. Null enquanto ele não tem mercados que cheguem.
pub fn avancar(
    estado: &mut Option<Estado>,
    unicos: &IndexMap<&str, &Encerrado>,
    (agora, exemplo): (i64, bool),
    cdi: &Cdi,
    log: &mut Vec<String>,
) -> Value {
    let mut banco = Banco(unicos.iter().map(|(k, m)| (*k, *m)).collect());
    banco.0.sort_by_key(|x| x.1.fim);
    if !banco.tem_dados() {
        return Value::Null;
    }
    let genes_json: Value = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let esp: Especie = serde_json::from_str(ESPECIE).unwrap_or_else(|e| unreachable!("especie.json: {e}"));
    let df = Definicao {
        versao: VERSAO,
        especie: &esp,
        genes_json: &genes_json["genes"],
        nome_controle: "Favorito ≥ 90%",
        da_liga: "da colheita",
        rotulo: "previsão",
        controle: esp.com(&[]),
        sementes: vec![
            ("fav95", esp.com(&[("piso", json!(0.95))])),
            ("azarao", esp.com(&[("lado", json!("az")), ("faixa", json!("2-10")), ("dias", json!(30))])),
            ("fav90_3d", esp.com(&[("dias", json!(3))])),
            ("fav85", esp.com(&[("piso", json!(0.85))])),
        ],
        descrever: &|g| Regra::nova(g).descrever(),
    };
    let p = if exemplo { Parametros::de_exemplo() } else { Parametros::reais() };
    let ano = cdi_ano_da_serie(cdi, super::CDI_PADRAO);
    let mut ev = Evolucao::nova(estado.take(), &df, agora, p);
    ev.rodar(&banco, &mut |x| log.push(x));
    let metricas = |r: Resumo| r.com_metricas(cdi, ano);
    let mut out = ev.resumo(&banco, ("previsao", "Previsão"), FRASE_EVOLUCAO, &AVISOS_EVOLUCAO, &metricas);
    *estado = Some(ev.estado());
    out["regras"]["mercados"] = json!(banco.0.len());
    out
}

#[cfg(test)]
mod testes {
    use super::super::calibracao::testes::encerrado;
    use super::*;

    #[test]
    fn o_teto_de_abertas_e_o_azarao() {
        let esp: Especie = serde_json::from_str(ESPECIE).unwrap();
        let dia = 20_600;
        let meio_dia = |n: i64| ms_do_dia(dia + n) + DIA / 2;
        let muitos: Vec<Encerrado> = (0..12).map(|_| encerrado(meio_dia(20), 950, 1, "Cripto", 9000, "")).collect();
        let ids: Vec<String> = (0..12).map(|i| format!("m{i}")).collect();
        let banco = Banco(ids.iter().map(String::as_str).zip(&muitos).collect());
        let r = banco.simular(&esp.com(&[("max", json!(10))]), dia, dia + 25);
        assert_eq!((r.ops, r.extras["acertos"].clone(), r.serie.len()), (10, json!(10), 26));
        assert_eq!((r.serie[12].1, r.serie[25].1), (CAPITAL, arred(800.0 + 200.0 / 0.96, 2)));
        let r = banco.simular(&esp.com(&[("lado", json!("az")), ("max", json!(50))]), dia, dia + 25);
        assert_eq!((r.ops, r.retorno), (12, -0.24)); // o "Não" a 5% nunca vence
        assert_eq!(banco.simular(&esp.com(&[("vol", json!(20000))]), dia, dia + 25).ops, 0);
        let g = esp.com(&[("cat", json!("Cripto")), ("dias", json!(1))]);
        assert_eq!(Regra::nova(&g).descrever(), "Favorito de 90% a 99% · faltando 1 dia · Cripto · US$ 20 cada");
    }
}
