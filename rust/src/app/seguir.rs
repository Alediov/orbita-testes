//! Seguir o próprio Placar (docs/regras/seguir_placar.md): uma conta que toda segunda se divide entre as primeiras do
//! Placar daquele dia, ao lado de contas que sorteiam. Refeita inteira a cada resumo, pelas séries das versões.

use super::medidas::{Estimativa, Ponto, Referencias, cemiterio};
use super::{Linha, seis};
use crate::num::{arred, decrescente, mediana, primeiro_maior};
use crate::sorte::Sorte;
use crate::tempo::{Dia, iso, ordinal, segunda_feira};
use indexmap::IndexMap;
use serde_json::{Value, json};

/// Quantas versões cada conta segue, uma por forma.
const SEGUE: usize = 5;
const SORTEADAS: usize = 200;
/// Uma versão entra na escolha com uma semana de vida, quando ganha a estimativa ao mês.
const VIDA_MINIMA: i64 = 7;
const SEMANAS_NA_SAIDA: usize = 12;
const SEMENTE: u64 = 20_261_225;

/// Uma versão que pode ser seguida, com o valor do fim de cada dia.
struct Candidata<'a> {
    linha: &'a Linha,
    de: Dia,
    valores: Vec<f64>,
}

impl<'a> Candidata<'a> {
    fn nova(linha: &'a Linha) -> Option<Self> {
        let pts = &linha.pts;
        let (de, ate) = (ordinal(&pts.first()?.0), ordinal(&pts.last()?.0));
        let mut k = 0;
        let no_dia = |d: Dia| {
            while pts.get(k + 1).is_some_and(|p| ordinal(&p.0) <= d) {
                k += 1;
            }
            pts[k].1
        };
        Some(Candidata { linha, de, valores: (de..=ate).map(no_dia).collect() })
    }

    /// O último valor até o dia `d`; None antes de nascer.
    fn valor(&self, d: Dia) -> Option<f64> {
        let k = usize::try_from(d - self.de).ok()?;
        self.valores.get(k).or(self.valores.last()).copied()
    }

    /// Quanto rendeu entre dois dias; parada se já não vale nada.
    fn andou(&self, a: Dia, b: Dia) -> f64 {
        match (self.valor(a), self.valor(b)) {
            (Some(x), Some(y)) if x > 0.0 => y / x,
            _ => 1.0,
        }
    }

    /// O % ao mês que o Placar mostrava no dia `d`, só com o que se sabia. None: nova demais, ou já no cemitério.
    fn nota(&self, d: Dia, cdi_ano: f64) -> Option<f64> {
        if d - self.de < VIDA_MINIMA || self.valor(d)? <= 0.0 {
            return None;
        }
        let dia = iso(d);
        let pts: Vec<Ponto> = self.linha.pts.iter().take_while(|p| p.0 <= dia).cloned().collect();
        let retorno = pts.last()?.1 / pts.first()?.1 - 1.0;
        let nota = Estimativa::nova(&pts, retorno)?.projecao?.mes;
        cemiterio(&super::Trecho { pts, retorno, queda: 0.0, ops: 0, n_liq: 0 }, cdi_ano).is_none().then_some(nota)
    }
}

/// Uma conta: o valor no fim de cada dia, desde a véspera da 1ª segunda.
struct Seguidora {
    serie: Vec<f64>,
}

impl Seguidora {
    fn semana(&mut self, seguidas: &[&Candidata], a: Dia, b: Dia) {
        let v = self.serie[self.serie.len() - 1];
        let n = seguidas.len() as f64;
        // sem o que seguir, o dinheiro fica parado
        let vezes =
            |d: Dia| if seguidas.is_empty() { 1.0 } else { seguidas.iter().map(|c| c.andou(a, d)).sum::<f64>() / n };
        self.serie.extend((a + 1..=b).map(|d| v * vezes(d)));
    }

    fn retorno(&self) -> f64 {
        self.serie[self.serie.len() - 1] / 1000.0 - 1.0
    }
}

pub fn seguir(linhas: &[Linha], referencias: &Referencias) -> Value {
    let candidatas: Vec<Candidata> = linhas.iter().filter(|x| x.placar).filter_map(Candidata::nova).collect();
    let nasceu = |c: &Candidata| c.de + VIDA_MINIMA;
    let fim = |c: &Candidata| c.de + c.valores.len() as i64 - 1;
    let (Some(primeira), Some(hoje)) = (candidatas.iter().map(nasceu).min(), candidatas.iter().map(fim).max()) else {
        return Value::Null;
    };
    let cdi_ano = referencias.cdi().ano;
    let mut do_placar = Seguidora { serie: vec![1000.0] };
    let mut sorteadas: Vec<Seguidora> = (0..SORTEADAS).map(|_| Seguidora { serie: vec![1000.0] }).collect();
    let mut semanas: Vec<Value> = vec![];
    let mut comecou = None;
    for segunda in (segunda_feira(primeira)..=hoje).step_by(7) {
        // escolhe e entra pelos números do fim de domingo
        let (a, b) = (segunda - 1, hoje.min(segunda + 6));
        let mut formas: IndexMap<&str, Vec<(&Candidata, f64)>> = IndexMap::new();
        for c in &candidatas {
            if c.valor(a).is_some_and(|v| v > 0.0) && a - c.de >= VIDA_MINIMA {
                let nota = c.nota(a, cdi_ano).unwrap_or(f64::NEG_INFINITY);
                formas.entry(&c.linha.forma).or_default().push((c, nota));
            }
        }
        let mut melhores: Vec<(&Candidata, f64)> = formas
            .values()
            .filter_map(|l| primeiro_maior(l.iter().copied(), |x| x.1))
            .filter(|x| x.1.is_finite())
            .collect();
        if melhores.len() < SEGUE {
            if comecou.is_some() {
                sorteadas.iter_mut().chain([&mut do_placar]).for_each(|c| c.semana(&[], a, b));
            }
            continue;
        }
        melhores.sort_by(|x, y| decrescente(x.1, y.1));
        let seguidas: Vec<&Candidata> = melhores[..SEGUE].iter().map(|x| x.0).collect();
        comecou.get_or_insert(a);
        do_placar.semana(&seguidas, a, b);
        let grupos: Vec<&Vec<(&Candidata, f64)>> = formas.values().collect();
        for (k, conta) in sorteadas.iter_mut().enumerate() {
            let mut s = Sorte::nova(SEMENTE ^ ((segunda as u64) << 16) ^ k as u64);
            let das_formas = s.amostra(&grupos, SEGUE);
            let do_sorteio: Vec<&Candidata> = das_formas.iter().map(|g| s.escolher(g).0).collect();
            conta.semana(&do_sorteio, a, b);
        }
        let andou = |c: &&Candidata| {
            json!({"forma": c.linha.forma, "id": c.linha.id, "nome": c.linha.nome, "nomeForma": c.linha.nome_forma,
                   "retorno": seis(c.andou(a, b) - 1.0)})
        };
        let retorno = seguidas.iter().map(|c| c.andou(a, b)).sum::<f64>() / SEGUE as f64 - 1.0;
        semanas.push(json!({"de": iso(segunda), "ate": iso(b), "retorno": seis(retorno),
                            "seguidas": seguidas.iter().map(andou).collect::<Vec<_>>()}));
    }
    let Some(comecou) = comecou else { return Value::Null };
    let mut finais: Vec<f64> = sorteadas.iter().map(Seguidora::retorno).collect();
    finais.sort_by(f64::total_cmp);
    let meu = do_placar.retorno();
    let do_meio = |k: usize| mediana(&sorteadas.iter().map(|s| s.serie[k]).collect::<Vec<_>>()).unwrap_or(0.0);
    let com_dia = |f: &dyn Fn(usize) -> f64| -> Vec<Ponto> {
        (0..do_placar.serie.len()).map(|k| (iso(comecou + k as i64), arred(f(k), 2))).collect()
    };
    let recentes = semanas.split_off(semanas.len().saturating_sub(SEMANAS_NA_SAIDA));
    json!({
        "de": iso(comecou + 1), "ate": iso(hoje), "semanas": semanas.len() + recentes.len(), "segue": SEGUE,
        "retorno": seis(meu), "serie": com_dia(&|k| do_placar.serie[k]),
        "sorteadas": {"n": SORTEADAS, "mediana": mediana(&finais).map(seis), "de": seis(finais[SORTEADAS / 10]),
                      "ate": seis(finais[SORTEADAS * 9 / 10]), "serie": com_dia(&do_meio)},
        "venceu": arred(finais.iter().filter(|x| **x < meu).count() as f64 / SORTEADAS as f64, 3),
        "cdi": referencias.cdi_entre(&iso(comecou), &iso(hoje)).map(seis),
        "ultimas": recentes,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Uma versão que rende `ao_dia` até o dia `vira`, e `depois` a partir dele.
    fn linha(forma: &str, id: &str, ao_dia: f64, vira: usize, depois: f64) -> Linha {
        let mut v = 1000.0;
        let serie = (0..40).map(|k| {
            v *= 1.0 + if k < vira { ao_dia } else { depois };
            (iso(ordinal("2026-11-02") + k as i64), v) // 02/11 é segunda
        });
        Linha::de_teste(forma, id, std::iter::once(("2026-11-01".to_string(), 1000.0)).chain(serie).collect())
    }

    fn referencias() -> Referencias {
        serde_json::from_value(json!({"cdiAno": 0.12, "cdi": [["2026-11-01", 1.0], ["2026-12-31", 1.02]]})).unwrap()
    }

    #[test]
    fn segue_as_primeiras_sem_saber_o_futuro() {
        let mut l: Vec<Linha> = "abcdef".chars().map(|f| linha(&f.to_string(), "boa", 0.01, 40, 0.0)).collect();
        // a melhor de todas até 15/11 (domingo), que desaba na segunda
        l.push(linha("g", "cai", 0.05, 14, -0.10));
        let x = seguir(&l, &referencias());
        assert_eq!((&x["de"], &x["semanas"]), (&json!("2026-11-09"), &json!(5)));
        let semana = |k: usize| -> Vec<&str> {
            x["ultimas"][k]["seguidas"].as_array().unwrap().iter().map(|s| s["forma"].as_str().unwrap()).collect()
        };
        // ela é escolhida para a semana em que cai, porque no domingo ninguém sabia
        assert_eq!(semana(1)[0], "g");
        assert!(x["ultimas"][1]["retorno"].as_f64().unwrap() < 0.0);
        assert!(!semana(4).contains(&"g"));
        // quatro ganham 1% ao dia e uma, 5%
        let esperado = (4.0 * 1.01f64.powi(7) + 1.05f64.powi(7)) / 5.0 - 1.0;
        assert!((x["ultimas"][0]["retorno"].as_f64().unwrap() - esperado).abs() < 1e-5);
        assert_eq!(x["serie"].as_array().unwrap().len(), 1 + (40 - 7));
    }

    #[test]
    fn as_sorteadas_ficam_iguais_a_cada_vez_e_poucas_formas_nao_bastam() {
        let mut l: Vec<Linha> = "abcde".chars().map(|f| linha(&f.to_string(), "boa", 0.01, 40, 0.0)).collect();
        assert_eq!(seguir(&l[..4], &referencias()), Value::Null);
        l.extend("abcde".chars().map(|f| linha(&f.to_string(), "ruim", -0.01, 40, 0.0)));
        let x = seguir(&l, &referencias());
        assert_eq!(x, seguir(&l, &referencias()));
        assert_eq!(x["venceu"], json!(1.0));
        assert!(x["sorteadas"]["mediana"].as_f64().unwrap() < x["retorno"].as_f64().unwrap());
    }
}
