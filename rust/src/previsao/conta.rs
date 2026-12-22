//! A conta de uma versão: o caixa, as posições, a curva e a conta por dentro.

use super::leitura::{TAXA_PADRAO, taxa};
use crate::conta::{CAPITAL, Curva};
use crate::fonte::{lista, numero};
use crate::num::{arred, maior, media, menor, soma};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// US$ por posição.
pub const APOSTA: f64 = 20.0;
/// Quantos ganhos e quantas perdas ficam guardados.
const GUARDA: usize = 200;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Posicao {
    /// o id do mercado
    pub mid: String,
    pub lado: usize,
    pub nome: String,
    pub q: String,
    pub cat: String,
    pub fim: Option<i64>,
    pub tok: String,
    /// a carteira copiada, inteira e encurtada
    #[serde(skip_serializing_if = "Option::is_none")]
    pub de: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carteira: Option<String>,
    /// a outra casa e o preço dela
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outra: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outra_preco: Option<f64>,
    pub(super) k: String,
    pub sh: f64,
    pub ent: f64,
    pub(super) custo: f64,
    pub(super) tx: f64,
    /// a taxa do mercado (as posições de antes de 22/12/2026 não sabem a delas)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) taxa: Option<f64>,
    pub em: i64,
    pub(super) ult: Option<f64>,
}

impl Posicao {
    pub fn chave(mercado: &str, lado: usize) -> String {
        format!("{mercado}:{lado}")
    }

    /// Quanto vale uma cota, pela última marca.
    pub fn vale(&self) -> f64 {
        self.ult.unwrap_or(self.ent)
    }

    pub fn marcar(&mut self, valor: f64) {
        self.ult = Some(valor);
    }
}

/// O preço de uma compra andando pelo livro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preco {
    pub cotas: f64,
    pub medio: f64,
    /// a melhor oferta, antes de andar
    pub melhor: f64,
}

/// Anda pelas ofertas de venda, da mais barata para a mais cara, gastando `valor`. None se o livro não tem o bastante.
pub fn comprar_no_livro(ofertas: &Value, valor: f64) -> Option<Preco> {
    let uma = |o: &Value| {
        let campos = if o.is_array() { [&o[0], &o[1]] } else { [&o["price"], &o["size"]] };
        let [p, s] = campos.map(numero);
        p.zip(s).filter(|(p, s)| *s != 0.0 && *p > 0.0 && *p < 1.0)
    };
    let mut niveis: Vec<(f64, f64)> = lista(ofertas).iter().filter_map(uma).collect();
    niveis.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let (mut falta, mut cotas) = (valor, 0.0);
    for (p, s) in &niveis {
        let custo = p * s;
        if custo >= falta {
            cotas += falta / p;
            falta = 0.0;
            break;
        }
        cotas += s;
        falta -= custo;
    }
    (falta <= 1e-9 && cotas > 0.0).then(|| Preco { cotas, medio: valor / cotas, melhor: niveis[0].0 })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PorDentro {
    ganhos: f64,
    perdas: f64,
    taxas: f64,
    deslize: f64,
    entradas: f64,
    resolvidas: f64,
    ganhas: f64,
    apostado: f64,
    soma_preco: f64,
    vendidas: f64,
    anuladas: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conta {
    pub caixa: f64,
    #[serde(default)]
    pub pos: IndexMap<String, Posicao>,
    pub curva: Curva,
    #[serde(default)]
    ac: PorDentro,
    /// O resultado das últimas posições fechadas perdendo e ganhando.
    #[serde(default)]
    cauda: Vec<f64>,
    #[serde(default)]
    ganhos_lista: Vec<f64>,
    #[serde(default)]
    cat: IndexMap<String, i64>,
}

fn guardar(l: &mut Vec<f64>, v: f64) {
    l.push(arred(v, 4));
    l.drain(..l.len().saturating_sub(GUARDA));
}

/// Da categoria com mais para a com menos.
pub fn por_tamanho<'a>(contagem: impl IntoIterator<Item = (&'a str, i64)>) -> Value {
    let mut pares: Vec<_> = contagem.into_iter().collect();
    pares.sort_by_key(|x| -x.1);
    pares.into_iter().map(|(k, n)| (k.into(), n.into())).collect::<Map<_, _>>().into()
}

impl Conta {
    pub fn nova(inicio: i64) -> Self {
        Conta {
            caixa: CAPITAL,
            pos: IndexMap::new(),
            curva: Curva::nova(inicio),
            ac: PorDentro::default(),
            cauda: vec![],
            ganhos_lista: vec![],
            cat: IndexMap::new(),
        }
    }

    pub fn valor(&self) -> f64 {
        self.pos.values().fold(self.caixa, |v, p| v + p.sh * p.vale())
    }

    pub fn tem(&self, mercado: &str, lado: usize) -> bool {
        self.pos.contains_key(&Posicao::chave(mercado, lado))
    }

    /// Compra um lado; `p` diz o quê. False sem dinheiro para a aposta e a taxa.
    pub fn comprar(&mut self, p: Posicao, preco: Preco, t: i64, taxa_do_mercado: f64) -> bool {
        let tx = taxa(preco.medio, preco.cotas, taxa_do_mercado);
        let deslize = maior(0.0, (preco.medio - preco.melhor) * preco.cotas);
        if self.caixa < APOSTA + tx {
            return false;
        }
        self.caixa -= APOSTA + tx;
        self.ac.entradas += 1.0;
        self.ac.apostado += APOSTA;
        self.ac.taxas += tx;
        self.ac.deslize += deslize;
        self.ac.soma_preco += preco.medio;
        *self.cat.entry(p.cat.clone()).or_default() += 1;
        self.curva.operou(tx + deslize);
        let k = Posicao::chave(&p.mid, p.lado);
        let nova = Posicao {
            k: k.clone(),
            sh: arred(preco.cotas, 6),
            ent: arred(preco.medio, 5),
            custo: APOSTA,
            tx: arred(tx, 6),
            taxa: Some(taxa_do_mercado),
            em: t,
            ult: Some(arred(preco.medio, 5)),
            ..p
        };
        self.pos.insert(k, nova);
        true
    }

    /// O mercado acabou: cada cota paga `preco` (1, 0 ou 0,5), sem taxa. Devolve o resultado.
    pub fn resolver(&mut self, p: &Posicao, preco: f64) -> f64 {
        self.ac.resolvidas += 1.0;
        if (preco - 0.5).abs() < 1e-9 {
            self.ac.anuladas += 1.0;
        } else if preco > 0.5 {
            self.ac.ganhas += 1.0;
        }
        self.fechar(p, preco, 0.0)
    }

    /// Vende antes do fim. Devolve o resultado.
    pub fn vender(&mut self, p: &Posicao, preco: f64) -> f64 {
        let tx = taxa(preco, p.sh, p.taxa.unwrap_or(TAXA_PADRAO));
        self.ac.vendidas += 1.0;
        if tx != 0.0 {
            self.curva.operou(tx);
        }
        self.fechar(p, preco, tx)
    }

    fn fechar(&mut self, p: &Posicao, preco: f64, tx: f64) -> f64 {
        let recebe = p.sh * preco - tx;
        let resultado = recebe - p.custo - p.tx;
        self.caixa += recebe;
        self.ac.taxas += tx;
        if resultado >= 0.0 {
            self.ac.ganhos += resultado;
            guardar(&mut self.ganhos_lista, resultado);
        } else {
            self.ac.perdas += -resultado;
            guardar(&mut self.cauda, resultado);
        }
        self.curva.fechou(resultado);
        resultado
    }

    /// Os números próprios desta forma, para o app.
    pub fn extra(&self) -> Value {
        let a = &self.ac;
        let fechadas = a.resolvidas + a.vendidas;
        let aberto = soma(self.pos.values().map(|p| p.sh * p.vale() - p.custo - p.tx));
        let realizado = a.ganhos - a.perdas;
        let por = |x: f64, n: f64| (n != 0.0).then(|| arred(x / n, 4));
        let mut out = json!({
            "posicoes": a.entradas as i64, "abertas": self.pos.len(), "resolvidas": a.resolvidas as i64,
            "vendidas": a.vendidas as i64, "ganhas": a.ganhas as i64, "anuladas": a.anuladas as i64,
            "acerto": por(a.ganhas, a.resolvidas), "apostado": arred(a.apostado, 2),
            "roi": por(realizado, fechadas * APOSTA), "precoMedio": por(a.soma_preco, a.entradas),
            "porCategoria": por_tamanho(self.cat.iter().map(|(k, n)| (k.as_str(), *n))),
            "porDentro": {"ganhos": arred(a.ganhos, 2), "perdas": arred(a.perdas, 2), "taxas": arred(a.taxas, 2),
                          "deslize": arred(a.deslize, 2), "emAberto": arred(aberto, 2),
                          "realizado": arred(realizado, 2), "custos": arred(a.taxas + a.deslize, 2),
                          "resultado": arred(self.valor() - self.curva.capital, 2)},
        });
        let media_de = |l: &[f64]| (!l.is_empty()).then(|| media(l));
        let ganho = media_de(&self.ganhos_lista).filter(|g| *g != 0.0);
        let maior_perda = self.cauda.iter().copied().reduce(menor);
        if !self.cauda.is_empty() || !self.ganhos_lista.is_empty() {
            out["cauda"] = json!({
                "perdas": self.cauda.len(), "maiorPerda": maior_perda, "ganhoMedio": ganho.map(|g| arred(g, 4)),
                "perdaMedia": media_de(&self.cauda).map(|m| arred(m, 4)),
                "vitoriasPorPerda": maior_perda.zip(ganho).map(|(p, g)| arred(-p / g, 1)),
            });
        }
        out
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn anda_pelo_livro() {
        let livro =
            json!([{"price": "0.93", "size": "500"}, ["0.91", "10"], {"price": 0.92, "size": 5}, {"price": "x"}]);
        let p = comprar_no_livro(&livro, 20.0).unwrap();
        assert!(p.melhor == 0.91 && p.medio > 0.91 && p.medio < 0.93 && (p.cotas * p.medio - 20.0).abs() < 1e-9);
        assert_eq!(comprar_no_livro(&json!([["0.5", 10]]), 20.0), None);
        assert_eq!(comprar_no_livro(&Value::Null, 20.0), None);
    }

    #[test]
    fn quem_vende_paga_a_taxa() {
        let preco = Preco { cotas: 40.0, medio: 0.5, melhor: 0.5 };
        let mut c = Conta::nova(0);
        assert!(c.comprar(Posicao { mid: "a".into(), ..Default::default() }, preco, 0, 0.05));
        let p = c.pos.shift_remove("a:0").unwrap();
        assert_eq!((c.caixa, c.clone().resolver(&p, 0.5)), (979.5, -0.5));
        assert_eq!((c.vender(&p, 0.5), c.caixa, c.extra()["vendidas"].clone()), (-1.0, 999.0, json!(1)));
        c.caixa = 20.0;
        assert!(!c.comprar(p, preco, 0, 0.05));
    }
}
