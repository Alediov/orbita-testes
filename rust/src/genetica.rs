//! A genética das versões que evoluem (docs/regras/genetica.md). Uma espécie é uma lista de genes; uma versão é um valor
//! para cada gene. Pura: sem rede e sem as formas.
//!
//! A regra própria da espécie das Pools (a faixa cheia) entra no bloco delas.

use crate::num::{limitar, pot};
use crate::sorte::Sorte;
use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::Value;

pub type Genes = IndexMap<String, Value>;
/// gene → de onde veio ("pai", "mae", "mut", "base", "novo")
pub type Origem = IndexMap<String, String>;

/// A chance de um gene mudar numa filha.
pub const MUT_FILHA: f64 = 0.15;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum Tipo {
    Num { min: f64, max: f64, passo: f64 },
    Int { min: f64, max: f64, passo: f64 },
    Bool,
    Op { opcoes: Vec<Value> },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Gene {
    pub k: String,
    #[serde(flatten)]
    pub tipo: Tipo,
    pub neutro: Value,
    /// O gene só vale quando os outros têm estes valores.
    #[serde(default)]
    pub so: IndexMap<String, Value>,
    #[serde(default)]
    pub rotulos: IndexMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Especie {
    pub id: String,
    pub nome: String,
    pub icone: String,
    pub prefixo: String,
    pub controle: String,
    pub frase: String,
    pub genes: Vec<Gene>,
}

/// O igual do Python: 0 e 0.0 são o mesmo valor.
fn igual(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

impl Gene {
    pub fn ativo(&self, genes: &Genes) -> bool {
        self.so.iter().all(|(k, v)| {
            let meu = genes.get(k).unwrap_or(&Value::Null);
            v.as_array().map_or_else(|| igual(v, meu), |l| l.iter().any(|x| igual(x, meu)))
        })
    }

    /// O valor mais perto na grade do gene.
    fn encaixar(&self, x: f64) -> Value {
        let (Tipo::Num { min, max, passo } | Tipo::Int { min, max, passo }) = self.tipo else {
            unreachable!("só os genes de número têm grade")
        };
        let x = limitar(x, min, max);
        let x = limitar(min + ((x - min) / passo).round_ties_even() * passo, min, max);
        if matches!(self.tipo, Tipo::Int { .. }) {
            Value::from(x.round_ties_even() as i64)
        } else {
            Value::from(crate::num::arred(x, 6))
        }
    }

    fn reparar(&self, v: Option<&Value>) -> Value {
        let v = v.unwrap_or(&self.neutro);
        match &self.tipo {
            Tipo::Num { .. } | Tipo::Int { .. } => self.encaixar(v.as_f64().or(self.neutro.as_f64()).unwrap_or(0.0)),
            Tipo::Bool => Value::from(v.as_bool().unwrap_or(false)),
            Tipo::Op { opcoes } => if opcoes.iter().any(|o| igual(o, v)) { v } else { &self.neutro }.clone(),
        }
    }

    fn sortear(&self, r: &mut Sorte) -> Value {
        match &self.tipo {
            Tipo::Num { min, max, .. } | Tipo::Int { min, max, .. } => self.encaixar(r.entre(*min, *max)),
            Tipo::Bool => Value::from(r.real() < 0.5),
            Tipo::Op { opcoes } => r.escolher(opcoes).clone(),
        }
    }

    fn mudar(&self, r: &mut Sorte, v: &Value) -> Value {
        match &self.tipo {
            Tipo::Num { min, max, passo } | Tipo::Int { min, max, passo } => {
                let n = v.as_f64().unwrap_or(*min);
                let x = self.encaixar(n + r.normal(0.2 * (max - min)));
                if !igual(&x, v) {
                    return x;
                }
                // caiu no mesmo degrau: um passo para um lado (ou para o outro, na borda)
                let d = r.escolher(&[-1.0, 1.0]) * passo;
                let x = self.encaixar(n + d);
                if igual(&x, v) { self.encaixar(n - d) } else { x }
            }
            Tipo::Bool => Value::from(!v.as_bool().unwrap_or(false)),
            Tipo::Op { opcoes } => {
                let outras: Vec<&Value> = opcoes.iter().filter(|o| !igual(o, v)).collect();
                if outras.is_empty() { v.clone() } else { (*r.escolher(&outras)).clone() }
            }
        }
    }
}

impl Especie {
    /// Põe cada gene no domínio dele e os que não valem no neutro (duas versões iguais têm a mesma chave).
    pub fn reparar(&self, genes: &Genes) -> Genes {
        let mut out: Genes = self.genes.iter().map(|g| (g.k.clone(), g.reparar(genes.get(&g.k)))).collect();
        if self.id == "faixa" && out["largura"].as_f64() == Some(0.0) {
            out.insert("regra".into(), "nunca".into()); // a faixa cheia nunca sai: não há o que remontar
        }
        for g in &self.genes {
            if !g.ativo(&out) {
                out.insert(g.k.clone(), g.neutro.clone());
            }
        }
        match self.id.as_str() {
            "tendencia" => self.afastar_a_lenta(&mut out),
            "indicadores" if out["regra"] == "mmalvo" => self.medias_com_alvo(&mut out),
            "valor" => self.abrir_a_faixa(&mut out),
            _ => {}
        }
        out
    }

    fn gene(&self, k: &str) -> &Gene {
        self.genes.iter().find(|g| g.k == k).unwrap_or_else(|| unreachable!("a espécie {} tem o gene {k}", self.id))
    }

    /// A média lenta sobe até o 1º valor da grade com pelo menos o dobro da rápida.
    fn afastar_a_lenta(&self, genes: &mut Genes) {
        let Tipo::Int { min, max, passo } = self.gene("lenta").tipo else { return };
        let dobro = 2.0 * genes["rapida"].as_f64().unwrap_or(0.0);
        if genes["lenta"].as_f64() < Some(dobro) {
            let x = min + ((dobro - min) / passo).ceil() * passo;
            genes.insert("lenta".into(), Value::from(crate::num::menor(max, x) as i64));
        }
    }

    /// A média lenta fica pelo menos 4 h acima da rápida, e a média com alvo sempre tem stop.
    fn medias_com_alvo(&self, genes: &mut Genes) {
        let minimo = genes["rapida"].as_f64().unwrap_or(0.0) + 4.0;
        if genes["lenta"].as_f64() < Some(minimo) {
            genes.insert("lenta".into(), self.gene("lenta").encaixar(minimo));
        }
        if genes["stop"].as_f64() == Some(0.0) {
            genes.insert("stop".into(), Value::from(0.01));
        }
    }

    /// O fim da faixa de odd sobe até passar do começo (senão a versão nunca aposta).
    fn abrir_a_faixa(&self, genes: &mut Genes) {
        let de = genes["de"].as_f64();
        let Tipo::Op { opcoes } = &self.gene("ate").tipo else { return };
        if genes["ate"].as_f64() <= de
            && let Some(ate) = opcoes.iter().find(|x| x.as_f64() > de)
        {
            genes.insert("ate".into(), ate.clone());
        }
    }

    /// Os genes neutros com as `mudancas` por cima.
    pub fn com(&self, mudancas: &[(&str, Value)]) -> Genes {
        let mut g: Genes = self.genes.iter().map(|g| (g.k.clone(), g.neutro.clone())).collect();
        for (k, v) in mudancas {
            g.insert((*k).into(), v.clone());
        }
        self.reparar(&g)
    }

    pub fn sortear(&self, r: &mut Sorte) -> Genes {
        self.reparar(&self.genes.iter().map(|g| (g.k.clone(), g.sortear(r))).collect())
    }

    /// Muda `n` genes que valem (sorteados).
    pub fn mutar(&self, r: &mut Sorte, genes: &Genes, origem: &Origem, n: usize) -> (Genes, Origem) {
        let (antes, mut genes, mut origem) = (genes, genes.clone(), origem.clone());
        let mut mudados: Vec<&str> = vec![];
        for _ in 0..n {
            let ativos: Vec<&Gene> =
                self.genes.iter().filter(|g| g.ativo(&genes) && !mudados.contains(&g.k.as_str())).collect();
            if ativos.is_empty() {
                break;
            }
            let g = *r.escolher(&ativos);
            let novo = g.mudar(r, &genes[&g.k]);
            genes.insert(g.k.clone(), novo);
            origem.insert(g.k.clone(), "mut".into());
            mudados.push(&g.k);
        }
        let novos = self.reparar(&genes);
        for g in &self.genes {
            // mudou pela regra da espécie, ou passou a valer porque o gene de que depende mudou
            let de_carona = !igual(&novos[&g.k], &genes[&g.k]) || (g.ativo(&novos) && !g.ativo(antes));
            if de_carona && !mudados.contains(&g.k.as_str()) {
                origem.insert(g.k.clone(), "mut".into());
            }
        }
        (novos, origem)
    }

    /// Cada gene vem do pai ou da mãe. Às vezes um muda; a filha igual a um dos dois sempre muda um.
    pub fn cruzar(&self, r: &mut Sorte, pai: &Genes, mae: &Genes) -> (Genes, Origem) {
        let (mut bruto, mut origem) = (Genes::new(), Origem::new());
        for g in &self.genes {
            let do_pai = r.real() < 0.5;
            bruto.insert(g.k.clone(), if do_pai { pai } else { mae }[&g.k].clone());
            origem.insert(g.k.clone(), if do_pai { "pai" } else { "mae" }.into());
        }
        let genes = self.reparar(&bruto);
        for g in &self.genes {
            if !igual(&genes[&g.k], &bruto[&g.k]) && g.ativo(&genes) {
                origem.insert(g.k.clone(), "mut".into());
            }
        }
        let k = chave(&genes);
        if r.real() < MUT_FILHA || k == chave(pai) || k == chave(mae) {
            return self.mutar(r, &genes, &origem, 1);
        }
        (genes, origem)
    }
}

/// O texto que identifica uma versão pelos genes (3 e 3.0 são o mesmo valor).
pub fn chave(genes: &Genes) -> String {
    let texto = |v: &Value| match v {
        Value::String(s) => s.clone(),
        _ => v.as_f64().map_or_else(|| v.to_string(), |x| x.to_string()),
    };
    let mut ks: Vec<_> = genes.iter().map(|(k, v)| format!("{k}={}", texto(v))).collect();
    ks.sort();
    ks.join("|")
}

/// 2 → "II", 14 → "XIV"
pub fn romano(mut n: usize) -> String {
    const R: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (v, r) in R {
        while n >= v {
            out.push_str(r);
            n -= v;
        }
    }
    out
}

/// (1 + r) elevado a `dias` por período, menos 1; −100% se perdeu tudo.
pub fn por_periodo(razao: f64, expoente: f64) -> f64 {
    if razao > 0.0 { pot(razao, expoente) - 1.0 } else { -1.0 }
}

/// Os prenomes das versões, separados por espaço.
pub const NOMES: &str = "\
    Ana Bento Clara Davi Elisa Fábio Gabi Heitor Iara João Kaio Lara Miguel Nina Otávio Paula Quim Rosa Sávio Tânia \
    Ulisses Vera Wagner Xênia Yuri Zélia Alice Bruno Cecília Diego Estela Felipe Giovana Hugo Ísis Júlio Kátia Lucas \
    Marina Nelson Olga Pedro Raquel Samuel Tereza Úrsula Vítor Wanda Yara Zeca Amanda Breno Carla Dante Flora \
    Gustavo Helena Ícaro Joana Leandro Lívia Mateus Noemi Orlando Priscila Rafael Sofia Tiago Valéria Wesley Yasmin \
    Zaqueu Aurora Benício Celina Dalila Enzo Fernanda Gael Heloísa Igor Júlia Lauro Maitê Nicolas Odete Renata \
    Sílvio Talita Vicente Wilma Ágata Baltazar Cíntia Diogo Elaine Frederico Glória Irene Leonel Adriana Afonso \
    Alana Alberto Alícia Álvaro Amélia André Anita Antônio Ariel Artur Augusto Bárbara Beatriz Bernardo Bianca Caio \
    Camila Carlos Carolina Cássio Catarina César Cláudio Cristina Daniel Débora Denise Dirceu Dora Douglas Edgar \
    Eduardo Elza Emanuel Érica Ernesto Eva Fabrício Fátima Flávio Francisco Gabriel Germano Gilberto Gisele Graça \
    Guilherme Hélio Henrique Hilda Horácio Inês Isaac Isabel Ivan Jaime Janaína Jorge José Juliano Jussara Laís \
    Laura Leila Leonardo Letícia Lia Lorena Luana Luciano Luís Luíza Magda Manuela Marcelo Márcia Marcos Mariana \
    Mário Marta Maurício Mauro Melissa Milena Moisés Mônica Murilo Nádia Natália Nestor Norma Olívia Osvaldo Pâmela \
    Patrícia Paulo Pietra Rebeca Regina Reinaldo Ricardo Rita Roberto Rodrigo Rogério Ronaldo Rosana Rúbia Rui \
    Sabrina Sandra Sara Saulo Sebastião Sérgio Simone Sônia Suzana Tales Tatiana Teodoro Thaís Tomás Túlio Valentina \
    Vanessa Vinícius Violeta Vitória Viviane Walter Zilda Abel Adélia Aline Amaro Ângela Anselmo Aparecida Arnaldo \
    Benedita Berenice Bráulio Cacilda Celso Cora Dário Dulce Edite Elias Estêvão Eunice Fausto Felícia Firmino \
    Gaspar Hermínia Iolanda Jacinto Joaquim Josué Lázaro Lídia Lourenço Madalena Matilde Nazaré Otília Plínio \
    Quitéria Raimundo Rômulo Salomé Serafim Tadeu Tarsila Ubirajara Valdir Zulmira Adriano Alessandra Benjamim \
    Betina Caetana Conrado Damião Dandara Eliane Emília Fabiana Gilda Guido Ingrid Jandira Jonas Kelly Lino Luna \
    Marlene Nilo Otto Pilar Ramiro Selma Tobias Vânia Zoraide Aurélio Bela";

/// Os sobrenomes das famílias.
pub const SOBRENOMES: &str = "\
    Ferraz Lima Souza Silva Santos Oliveira Pereira Costa Almeida Ribeiro Carvalho Gomes Martins Rocha Barbosa \
    Moreira Cardoso Teixeira Correia Fernandes Araújo Azevedo Barros Batista Borges Braga Brandão Brito Bueno Cabral \
    Caldeira Camargo Campos Castro Cavalcanti Chaves Coelho Cordeiro Cunha Dias Duarte Esteves Farias Figueiredo \
    Fonseca Fontes Freitas Furtado Garcia Godoy Guimarães Lacerda Leite Lopes Macedo Machado Maia Marques Matos \
    Medeiros Meireles Melo Mendes Miranda Monteiro Morais Moura Nascimento Neves Nogueira Nunes Pacheco Paiva \
    Peixoto Pimentel Pinheiro Pires Prado Queiroz Ramos Rangel Rezende Rios Sales Sampaio Siqueira Soares Tavares \
    Toledo Torres Valadares Vargas Vasconcelos Viana Vieira Xavier Abreu Aguiar Albuquerque Alencar Amaral Andrade \
    Antunes Aragão Assis Bastos Bezerra Bittencourt Calado Carneiro Casimiro Coutinho Damasceno Dantas Dutra Falcão \
    Feitosa Fialho Franco Galvão Gouveia Guedes Guerra Holanda Jardim Lemos Linhares Lobo Louzada Luz Magalhães \
    Malta Marinho Mesquita Muniz Navarro Negrão Novaes Ornelas Padilha Paes Paranhos Passos Pedrosa Pontes Portela \
    Quintana Rabelo Resende Sá Salgado Saraiva Seixas Serra Simões Tenório Trindade Uchoa Valente Veloso Ventura \
    Veríssimo Vidal Vilela Zanetti Arruda Baptista Barreto Bandeira Bragança Caetano Calixto Capistrano Cerqueira \
    Cidade Colares Cortez Drummond Espíndola Estrela Fagundes Faria Gadelha Gusmão Horta Junqueira Lago Leal \
    Madureira Maranhão Mascarenhas Montenegro Nóbrega Pessoa Quaresma Rosário Sardinha Taveira Varela Alves Amorim \
    Castilho Diniz Lins Motta Peçanha Rolim Sobral";

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn especie() -> Especie {
        serde_json::from_value(
            json!({"id": "x", "nome": "", "icone": "", "prefixo": "x", "controle": "", "frase": "", "genes": [
            {"k": "n", "tipo": "int", "min": 1, "max": 10, "passo": 1, "neutro": 5},
            {"k": "modo", "tipo": "op", "opcoes": ["a", "b"], "neutro": "a"},
            {"k": "q", "tipo": "num", "min": 0, "max": 1, "passo": 0.1, "neutro": 0.5, "so": {"modo": "b"}}]}),
        )
        .unwrap()
    }

    #[test]
    fn genes_no_dominio() {
        let e = especie();
        let g = e.com(&[("n", json!(99)), ("q", json!(0.31)), ("modo", json!("c"))]);
        assert_eq!(chave(&g), "modo=a|n=10|q=0.5"); // q não vale com o modo a
        assert_eq!(chave(&e.com(&[("q", json!(0.31)), ("modo", json!("b"))])), "modo=b|n=5|q=0.3");
        assert_eq!((romano(4), romano(14), romano(2026)), ("IV".into(), "XIV".into(), "MMXXVI".into()));
    }

    #[test]
    fn filha_nunca_e_igual_aos_pais() {
        let (e, mut r) = (especie(), Sorte::nova(1));
        let p = e.com(&[]);
        for _ in 0..200 {
            assert_ne!(chave(&e.cruzar(&mut r, &p, &p).0), chave(&p));
        }
    }
}
