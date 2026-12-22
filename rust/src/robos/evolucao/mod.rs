//! A Evolução dos Robôs (tools/papel/evolucao.py, onde as regras e o formato estão explicados): cada espécie é uma
//! população de versões. No laboratório elas se cruzam todo dia no passado; na liga, toda semana ao vivo, contra a versão
//! padrão (o controle).

mod especies;
mod laboratorio;
mod liga;
mod saida;

use super::conta::{Buffer, Robo};
use super::horas::Horas;
use super::mercado::{self, MIN, Pares, Taxas, Vela, alavancagem_conhecida, ler_velas};
use super::regras::{AQUECER_SINAL, Mercado};
use crate::aave::{self, Aave};
use crate::conta::{Cdi, Evento, Eventos, cdi_ano_da_serie};
use crate::fonte::{Erro, Fonte, Relogio, Resposta};
use crate::genetica::{Genes, Origem};
use crate::linhagem::{Linhagem, Nascida};
use crate::sorte::Sorte;
use crate::tempo::{DIA, HORA, dia_de, dia_num, semana_num};
use especies::Especie;
use indexmap::IndexMap;
use laboratorio::Laboratorio;
use liga::{Liga, NaLiga};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Segundos que ficam para a liga quando o laboratório para.
const SEG_MIN: f64 = 360.0;
const CDI_PADRAO: f64 = 0.149;

const FRASE: &str = "Cada estratégia vira uma população de versões que evoluem: as piores saem, as melhores se cruzam (cada gene vem do pai ou da mãe) e às vezes nasce uma mutação. No laboratório isso acontece todo dia no passado; na liga, toda semana ao vivo.";
const COMO_FUNCIONA: [&str; 4] = [
    "Laboratório: todo dia, até 10 gerações nos últimos 180 dias (velas de 1 h, aproximado). A nota vem dos primeiros 135 dias, em 3 janelas (retorno ao mês − ½ pior queda), premiando a constância; os últimos 45 dias são a prova.",
    "Em cada geração ficam as 12 melhores de 24; nascem 8 filhas (genes do pai ou da mãe), 2 mutantes e 2 novatas.",
    "Liga: 24 versões ao vivo e o controle (a versão padrão de hoje). Toda segunda saem as 6 piores (média de 4 semanas) e entram até 3 aprovadas do laboratório (melhores que o controle no treino e na prova), filhas e uma mutante.",
    "Campeã: a que vence o controle 4 semanas seguidas. Ela roda ao lado da versão padrão, não no lugar dela.",
];
const AVISOS: [&str; 2] = [
    "Tudo no papel: contas fictícias de US$ 1.000, nenhuma ordem.",
    "Quanto mais gerações no mesmo passado, mais a população se ajusta a ele: por isso a prova fica de fora e só a liga, ao vivo, decide a campeã.",
];

/// Os números da evolução.
struct Parametros {
    pop: usize,
    sobrevivem: usize,
    filhas: usize,
    mutantes: usize,
    novatas: usize,
    geracoes_dia: i64,
    hist_dias: i64,
    min_ops: i64,
    pop_liga: usize,
    saem_liga: usize,
    do_lab: usize,
    mutantes_liga: usize,
    semanas_nota: usize,
    semanas_coroa: usize,
    /// quantas da 1ª liga são sorteadas
    novatas_semente: usize,
}

impl Parametros {
    fn novos(exemplo: bool) -> Self {
        let reais = Parametros {
            pop: 24,
            sobrevivem: 12,
            filhas: 8,
            mutantes: 2,
            novatas: 2,
            geracoes_dia: 10,
            hist_dias: 180,
            min_ops: 5,
            pop_liga: 24,
            saem_liga: 6,
            do_lab: 3,
            mutantes_liga: 1,
            semanas_nota: 4,
            semanas_coroa: 4,
            novatas_semente: 6,
        };
        if !exemplo {
            return reais;
        }
        Parametros {
            pop: 8,
            sobrevivem: 4,
            filhas: 2,
            mutantes: 1,
            novatas: 1,
            geracoes_dia: 2,
            hist_dias: 20,
            min_ops: 2,
            pop_liga: 8,
            saem_liga: 2,
            do_lab: 1,
            mutantes_liga: 1,
            semanas_coroa: 2,
            novatas_semente: 2,
            ..reais
        }
    }
}

// ---------------------------------------------------------------------------------------------- o estado
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Estado {
    /// a versão do formato, que o papel.py confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    pares: Pares,
    #[serde(skip_serializing_if = "Option::is_none")]
    pares_em: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aave: Option<Aave>,
    /// "robos.<espécie>" → a população dela
    esp: IndexMap<String, Populacao>,
    /// "mercado|moeda" → as velas de 1 h, uma cópia só para todas as contas dele
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    hb: IndexMap<String, Horas>,
    eventos: Vec<Evento>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Populacao {
    #[serde(flatten)]
    linhagem: Linhagem,
    #[serde(skip_serializing_if = "Option::is_none")]
    lab: Option<Laboratorio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    liga: Option<Liga>,
}

/// Quem é uma versão, no laboratório ou na liga.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Versao {
    id: String,
    nome: String,
    /// os sobrenomes da família
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sob: Vec<String>,
    genes: Genes,
    tipo: String,
    pais: Vec<String>,
    origem: Origem,
    // o Python lê sem perguntar se existe: vai sempre
    g: Option<i64>,
    /// a versão dos Robôs de que ela veio
    #[serde(skip_serializing_if = "Option::is_none")]
    de: Option<String>,
}

// ---------------------------------------------------------------------------------------------- a rodada
pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    pub exemplo: bool,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `evolucao.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

/// O que não muda durante a rodada.
struct Rodada {
    agora: i64,
    hoje: String,
    semana: i64,
    p: Parametros,
    /// None: o caixa na Aave rende 0
    aave: Option<Aave>,
}

/// Um mercado: o à vista ou o perpétuo de uma moeda.
type Onde = (Mercado, &'static str);

/// Uma espécie durante a rodada.
struct Frente<'a> {
    esp: &'a Especie,
    r: &'a Rodada,
    sorte: Sorte,
    pop: Populacao,
}

impl Frente<'_> {
    fn id(&self) -> &str {
        &self.esp.genetica.id
    }

    fn onde(&self, genes: &Genes) -> Onde {
        let r = self.esp.regras(genes);
        (r.mercado, r.moeda)
    }

    fn robo(&self, genes: &Genes) -> Robo<'_> {
        let r = self.esp.regras(genes);
        Robo::novo("", r, alavancagem_conhecida(r.moeda), self.r.aave.as_ref(), false)
    }

    fn nascer(&mut self, genes: Genes, tipo: &str, pais: &[&str], origem: Option<Origem>, g: Option<i64>) -> Versao {
        let pais: Vec<String> = pais.iter().map(|x| x.to_string()).collect();
        let Nascida { id, nome, sobrenomes } =
            self.pop.linhagem.nascer(&mut self.sorte, &self.esp.genetica.prefixo, tipo, &pais, g);
        let origem = origem.unwrap_or_else(|| genes.keys().map(|k| (k.clone(), "novo".into())).collect());
        Versao { id, nome, sob: sobrenomes, genes, tipo: tipo.into(), pais, origem, g, de: None }
    }

    /// Só os antepassados próximos das versões vivas, da campeã e das coroadas.
    fn podar_a_arvore(&mut self) {
        let mut contam: Vec<String> = self.pop.lab.iter().flat_map(|l| &l.pop).map(|i| i.v.id.clone()).collect();
        if let Some(l) = &self.pop.liga {
            contam.extend(l.pop.iter().map(|i| i.v.id.clone()));
            contam.extend(l.campea.iter().chain(&l.coroadas).map(|c| c.id.clone()));
        }
        self.pop.linhagem.podar(contam);
    }
}

/// As velas de 1 h de um mercado para o laboratório: as de aquecer, as do teste e o financiamento.
struct Passado {
    antes: Vec<Vela>,
    depois: Vec<Vela>,
    taxas: Taxas,
}

/// Os pedidos à corretora desta forma.
struct Leitor<'a> {
    fonte: &'a mut dyn Fonte,
    pares: Pares,
    agora: i64,
    erros: Vec<String>,
    log: Vec<String>,
}

impl Leitor<'_> {
    fn coin(&self, (mercado, moeda): Onde) -> String {
        mercado::na_corretora(mercado, moeda, &self.pares).to_string()
    }

    fn velas(&mut self, coin: &str, intervalo: &str, ini: i64) -> Resposta<Vec<Vela>> {
        self.fonte.velas(coin, intervalo, ini, self.agora).map(|v| ler_velas(&v, intervalo, self.agora))
    }

    /// As velas e, no perpétuo, o financiamento.
    fn com_taxas(&mut self, onde: Onde, intervalo: &str, ini: i64, taxas_de: i64) -> Resposta<(Vec<Vela>, Taxas)> {
        let velas = self.velas(&self.coin(onde), intervalo, ini)?;
        let taxas = match onde.0 {
            Mercado::Vista => Taxas::default(),
            Mercado::Perpetuo => Taxas::ler(&self.fonte.financiamento(onde.1, taxas_de, self.agora)?),
        };
        Ok((velas, taxas))
    }

    fn passado(&mut self, dias: i64) -> HashMap<Onde, Passado> {
        let ini = self.agora - dias * DIA;
        let mut out = HashMap::new();
        for onde in mercado::todos() {
            let coin = self.coin(onde);
            let (mut antes, taxas) = match self.com_taxas(onde, "1h", ini - AQUECER_SINAL * DIA, ini - HORA) {
                Ok(x) => x,
                Err(e) => {
                    self.erros.push(format!("evolucao: velas de 1 h {coin} ({e})"));
                    continue;
                }
            };
            let depois = antes.split_off(antes.partition_point(|v| v.t < ini));
            if depois.len() < 24 * 7 {
                self.erros.push(format!("evolucao: poucas velas de 1 h em {coin} ({})", depois.len()));
                continue;
            }
            let (de, ate) = (dia_de(depois[0].t), dia_de(depois[depois.len() - 1].fim));
            self.log.push(format!("  evolucao: {} velas de 1 h de {coin} ({de} a {ate})", depois.len()));
            out.insert(onde, Passado { antes, depois, taxas });
        }
        out
    }

    /// As velas de 1 h dos últimos dias, para as versões que entram na liga.
    fn para_aquecer(&mut self, passado: &HashMap<Onde, Passado>) -> HashMap<Onde, Vec<Vela>> {
        let corte = self.agora - (AQUECER_SINAL + 1) * DIA;
        let mut out = HashMap::new();
        for onde in mercado::todos() {
            if let Some(p) = passado.get(&onde) {
                out.insert(onde, p.antes.iter().chain(&p.depois).filter(|v| v.t >= corte).copied().collect());
                continue;
            }
            let coin = self.coin(onde);
            match self.velas(&coin, "1h", corte) {
                Ok(v) => _ = out.insert(onde, v),
                Err(e) => self.erros.push(format!("evolucao: velas de 1 h para aquecer {coin} ({e})")),
            }
        }
        out
    }
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, exemplo, cdi } = entrada;
    let (mut erros, mut log) = (vec![], vec![]);
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    let pares = mercado::pares(fonte, (&mut est.pares, &mut est.pares_em), agora, &mut erros);
    est.aave = aave::ler(fonte, est.aave.take(), agora, &mut erros, &mut log);
    let r = Rodada {
        agora,
        hoje: dia_de(agora),
        semana: semana_num(dia_num(agora)),
        p: Parametros::novos(exemplo),
        aave: est.aave.clone().filter(|a| !a.serie.is_empty()),
    };
    let mut l = Leitor { fonte, pares, agora, erros, log };
    let especies = especies::especies();
    let mut frentes: Vec<Frente> = especies
        .iter()
        .map(|esp| {
            let chave = format!("robos.{}", esp.genetica.id);
            let sorte = Sorte::de_texto(&format!("{chave}.{agora}"));
            Frente { esp, r: &r, sorte, pop: est.esp.shift_remove(&chave).unwrap_or_default() }
        })
        .collect();

    // ---- o laboratório
    let precisa = frentes.iter().any(|f| f.falta_laboratorio());
    let passado = if precisa { l.passado(r.p.hist_dias) } else { HashMap::new() };
    if !passado.is_empty() {
        rodar_laboratorios(&mut frentes, &passado, relogio, &mut l.log);
    } else if precisa {
        l.log.push("  evolucao: sem velas de 1 h; o laboratório fica para a próxima rodada".into());
    }

    // ---- a liga
    repartir_horas(&mut frentes, &est.hb);
    andar_ao_vivo(&mut frentes, &mut l);
    let mut aquecer = None;
    for f in &mut frentes {
        let vira = f.pop.liga.as_ref().is_some_and(|x| x.semana != r.semana);
        let comeca = f.pop.liga.is_none() && f.pop.lab.as_ref().is_some_and(Laboratorio::tem_nota);
        if vira || comeca {
            let velas = aquecer.get_or_insert_with(|| l.para_aquecer(&passado));
            if vira {
                f.fechar_semana(velas, &mut ev, &mut l.log);
            } else {
                f.semear_liga(velas, &mut ev);
                l.log.push(format!("  evolucao: {} começou a liga", f.id()));
            }
        }
        f.podar_a_arvore();
    }
    juntar_horas(&mut frentes, &mut est.hb);
    if precisa && passado.is_empty() && frentes.iter().all(|f| f.pop.liga.is_none()) {
        let n = l.erros.len().min(3);
        return Err(Erro(format!("sem dados da Hyperliquid: {}", l.erros[..n].join("; "))));
    }

    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let populacoes: Vec<Value> = frentes.iter().map(|f| f.json(cdi, ano)).collect();
    est.eventos = ev.em_ordem();
    let saida = json!({"frase": FRASE, "comoFunciona": COMO_FUNCIONA, "avisos": AVISOS, "padrao": null, "versoes": [],
        "eventos": est.eventos, "formas": [{"id": "robos", "nome": "Robôs", "especies": populacoes}],
        "regras": r.p.json(), "erros": l.erros});
    est.esp.extend(frentes.into_iter().map(|f| (format!("robos.{}", f.id()), f.pop)));
    Ok(Resultado { saida, estado: est, log: l.log })
}

/// Uma geração de cada espécie por vez, para o prazo se dividir entre elas.
fn rodar_laboratorios(
    frentes: &mut [Frente],
    passado: &HashMap<Onde, Passado>,
    relogio: &mut dyn Relogio,
    log: &mut Vec<String>,
) {
    let mut caches = vec![HashMap::new(); frentes.len()];
    let mut rodando: Vec<usize> = (0..frentes.len()).collect();
    while !rodando.is_empty() && relogio.restante() > SEG_MIN {
        rodando.retain(|&k| frentes[k].rodar_laboratorio(passado, &mut caches[k], relogio));
    }
    for f in frentes {
        let (g, hoje) = f.pop.lab.as_ref().map_or((0, 0), |l| (l.g, l.hoje));
        log.push(format!("  evolucao: {} geração {g} ({hoje} hoje)", f.id()));
    }
}

// ---------------------------------------------------------------------------------------------- as contas ao vivo
fn chave_de((mercado, moeda): Onde) -> String {
    format!("{}|{moeda}", if mercado == Mercado::Vista { "spot" } else { "perp" })
}

/// Cada conta da liga ganha a cópia dela das velas de 1 h, só até onde ela parou (nenhuma vê o futuro).
fn repartir_horas(frentes: &mut [Frente], hb: &IndexMap<String, Horas>) {
    for f in frentes {
        let Some(mut liga) = f.pop.liga.take() else { continue };
        for i in liga.todas_mut() {
            if matches!(i.s.hb, Buffer::EmComum) {
                let todas = hb.get(&chave_de(f.onde(&i.v.genes)));
                let ate = todas.map(|h| h.0.range(..i.s.ate).map(|(k, v)| (*k, *v)).collect());
                i.s.hb = Buffer::Tem(Horas(ate.unwrap_or_default()));
            }
        }
        f.pop.liga = Some(liga);
    }
}

/// O contrário de `repartir_horas`: fica a cópia mais nova (e, no empate, a mais comprida) de cada mercado.
fn juntar_horas(frentes: &mut [Frente], hb: &mut IndexMap<String, Horas>) {
    let (mut novas, mut alguma_usa) = (IndexMap::<String, Horas>::new(), false);
    let ordem = |h: &Horas| (h.0.last_key_value().map(|x| *x.0), h.0.len());
    for f in frentes {
        let Some(mut liga) = f.pop.liga.take() else { continue };
        for i in liga.todas_mut() {
            let onde = chave_de(f.onde(&i.v.genes));
            match std::mem::take(&mut i.s.hb) {
                Buffer::NaoUsa => continue,
                Buffer::Tem(h) if !h.0.is_empty() && novas.get(&onde).is_none_or(|x| ordem(&h) > ordem(x)) => {
                    novas.insert(onde, h);
                }
                _ => {}
            }
            (i.s.hb, alguma_usa) = (Buffer::EmComum, true);
        }
        f.pop.liga = Some(liga);
    }
    if !novas.is_empty() || !alguma_usa {
        *hb = novas;
    }
}

/// Leva todas as contas da liga (e os controles) de onde pararam até agora.
fn andar_ao_vivo(frentes: &mut [Frente], l: &mut Leitor) {
    let mut ligas: Vec<Option<Liga>> = frentes.iter_mut().map(|f| f.pop.liga.take()).collect();
    let mut grupos: IndexMap<Onde, Vec<(&Frente, &mut NaLiga)>> = IndexMap::new();
    for (f, liga) in frentes.iter().zip(&mut ligas) {
        for i in liga.iter_mut().flat_map(Liga::todas_mut) {
            grupos.entry(f.onde(&i.v.genes)).or_default().push((f, i));
        }
    }
    for (onde, contas) in grupos {
        let vivas = contas.iter().filter(|c| !c.1.s.morta).map(|c| c.1.s.ate);
        let Some(ini) = vivas.min().filter(|ini| l.agora - ini >= MIN) else { continue };
        let (coin, (intervalo, _)) = (l.coin(onde), mercado::intervalo_desde(ini, l.agora));
        let (velas, taxas) = match l.com_taxas(onde, intervalo, ini, ini - HORA) {
            Ok(x) => x,
            Err(e) => {
                l.erros.push(format!("evolucao: velas {coin} {intervalo} ({e})"));
                continue;
            }
        };
        if intervalo != "1m" {
            l.log.push(format!("  evolucao: {coin} alcançou o atraso com velas de {intervalo}"));
        }
        let quantas = contas.len();
        for (f, i) in contas {
            i.andar(&f.robo(&i.v.genes), &velas, &taxas);
        }
        l.log.push(format!(
            "  evolucao: {quantas} contas ao vivo no {} de {} ({} velas de {intervalo})",
            if onde.0 == Mercado::Vista { "à vista" } else { "perpétuo" },
            onde.1,
            velas.len()
        ));
    }
    for (f, liga) in frentes.iter_mut().zip(ligas) {
        f.pop.liga = liga;
    }
}
