//! "O bitcoin fecha acima de X amanhã?" na Hyperliquid (HIP-4) contra a chance que as opções da Deribit dão.
//! Regras e porquês em docs/regras/amanha.md.

mod textos;

use crate::conta::{Cdi, Evento, Eventos, Resumo, cdi_ano_da_serie};
use crate::fonte::{Fonte, Resposta, estrutura, inteiro, lista, numero, texto};
use crate::num::{arred, media};
use crate::opcoes::Moeda;
use crate::opcoes::chance::{acima_de, cadeia};
use crate::opcoes::mercado::Vivo;
use crate::previsao::conta::{APOSTA, Conta, Posicao, comprar_no_livro};
use crate::tempo::{DIA, HORA, MINUTO, de_iso, dia_de};
use crate::texto::{moeda_br, preco_br};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use textos::{VERSOES, Versao};

const CDI_PADRAO: f64 = 0.149;
/// Só olhando no começo.
const OBSERVAR: i64 = 7 * DIA;
/// Só as apostas que acabam em até tantas horas, e não as que estão no fim.
const LONGE: i64 = 40 * HORA;
const PERTO: i64 = HORA;
/// Quem ganha paga ao receber (a taxa do à vista a mercado).
const TAXA: f64 = 0.0007;
/// A corretora resolve na hora; sem resposta por tanto tempo, o mercado foi embora sem dizer.
const DESISTE: i64 = 3 * DIA;
const GUARDA: usize = 400;

/// Uma aposta de sim ou não sobre o preço de uma moeda.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Aposta {
    id: i64,
    moeda: Moeda,
    /// "sim" se o preço terminar aqui ou acima
    alvo: f64,
    fim: i64,
}

/// O que cada mercado achava na primeira vez que a rodada olhou, e o que aconteceu.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Vista {
    #[serde(flatten)]
    aposta: Aposta,
    em: i64,
    /// a chance do sim pelas opções e pelo meio do livro
    opcoes: f64,
    mercado: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deu: Option<f64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    /// a versão do formato, que a rodada confere
    #[serde(rename = "_v", skip_serializing_if = "Option::is_none")]
    v: Option<i64>,
    inicio: Option<i64>,
    contas: IndexMap<String, Conta>,
    abertas: Vec<Vista>,
    acabaram: Vec<Vista>,
    eventos: Vec<Evento>,
}

pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    pub cdi: &'a Cdi,
}

pub struct Resultado {
    /// O `amanha.json`, sem os campos comuns a todas as formas.
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

/// O livro de um lado: as ofertas de venda (como a conta das previsões as lê) e o meio.
struct Livro {
    ofertas: Value,
    meio: f64,
}

/// "class:priceBinary|underlying:BTC|expiry:20261226-0600|targetPrice:88000|period:1d"
fn ler_aposta(o: &Value) -> Option<Aposta> {
    let campos: IndexMap<&str, &str> = texto(&o["description"])?.split('|').filter_map(|x| x.split_once(':')).collect();
    if *campos.get("class")? != "priceBinary" {
        return None;
    }
    let moeda = Moeda::TODAS.into_iter().find(|m| Some(&m.nome()) == campos.get("underlying"))?;
    let (dia, hora) = campos.get("expiry")?.split_once('-')?;
    if dia.len() != 8 || hora.len() != 4 || !dia.is_ascii() || !hora.is_ascii() {
        return None;
    }
    let d = de_iso(&format!("{}-{}-{}", &dia[..4], &dia[4..6], &dia[6..]))?;
    let (h, m): (i64, i64) = (hora[..2].parse().ok()?, hora[2..].parse().ok()?);
    let alvo = campos.get("targetPrice")?.parse().ok().filter(|x: &f64| *x > 0.0)?;
    Some(Aposta { id: inteiro(&o["outcome"])?, moeda, alvo, fim: d * DIA + h * HORA + m * MINUTO })
}

fn ler_livro(r: &Value) -> Option<Livro> {
    let niveis = |k: usize| -> Vec<(f64, f64)> {
        lista(&r["levels"][k]).iter().filter_map(|x| Some((numero(&x["px"])?, numero(&x["sz"])?))).collect()
    };
    let (compras, vendas) = (niveis(0), niveis(1));
    let compra = compras.iter().map(|x| x.0).reduce(f64::max)?;
    let venda = vendas.iter().map(|x| x.0).reduce(f64::min)?;
    Some(Livro { ofertas: json!(vendas), meio: (compra + venda) / 2.0 })
}

impl Aposta {
    fn pergunta(&self) -> String {
        format!("{} em {} ou mais em {}?", self.moeda.nome(), preco_br(self.alvo), dia_mes(self.fim))
    }
}

/// "26/12"
fn dia_mes(ms: i64) -> String {
    let d = dia_de(ms);
    format!("{}/{}", &d[8..], &d[5..7])
}

fn sim_ou_nao(lado: usize) -> &'static str {
    ["Sim", "Não"][lado]
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte) -> Resposta<Resultado> {
    let Entrada { estado: mut est, agora, cdi } = entrada;
    let (mut log, mut erros) = (vec![], vec![]);
    let mut ev = Eventos(std::mem::take(&mut est.eventos));
    let estreia = est.inicio.is_none();
    let inicio = *est.inicio.get_or_insert(agora);
    for v in &VERSOES {
        est.contas.entry(v.id.into()).or_insert_with(|| Conta::nova(agora));
    }
    if estreia {
        let texto = "Começou a semana só de observação: as contas apostam a partir do 8º dia.";
        ev.add(agora, "aviso", texto.into(), None);
    }

    resolver(&mut est, fonte, agora, &mut ev, &mut erros);
    let r = fonte.desfechos()?;
    let todas = lista(&r["outcomes"]);
    let mut apostas: Vec<Aposta> = todas.iter().filter_map(ler_aposta).collect();
    apostas.retain(|a| (agora + PERTO..=agora + LONGE).contains(&a.fim));
    apostas.sort_by_key(|a| (a.moeda, a.fim, a.id));
    if estreia {
        log.push(format!("  amanhã: formato das apostas: {}", estrutura(&r, 3)));
        let exemplos: Vec<&str> = todas.iter().rev().take(4).filter_map(|o| texto(&o["description"])).collect();
        log.push(format!("  amanhã: exemplos: {}", exemplos.join(" ‖ ")));
    }
    log.push(format!("  amanhã: {} apostas de preço entre {} abertas", apostas.len(), todas.len()));

    let mut cadeias: IndexMap<Moeda, Option<Vivo>> = IndexMap::new();
    for a in &apostas {
        let mk = cadeias.entry(a.moeda).or_insert_with(|| {
            cadeia(fonte, a.moeda).map_err(|e| erros.push(format!("opções de {}: {e}", a.moeda.nome()))).ok()
        });
        let Some(opcoes) = mk.as_ref().and_then(|mk| acima_de(mk, a.moeda, agora, a.fim, a.alvo)) else {
            log.push(format!("  amanhã: sem a chance das opções para “{}”", a.pergunta()));
            continue;
        };
        let livros = [0, 1].map(|lado| match fonte.livro(&format!("#{}", 10 * a.id + lado)) {
            Ok(r) => ler_livro(&r),
            Err(e) => {
                erros.push(format!("livro de {}: {e}", a.id));
                None
            }
        });
        let [Some(sim), Some(nao)] = livros else {
            log.push(format!("  amanhã: sem livro para “{}”", a.pergunta()));
            continue;
        };
        if !est.abertas.iter().any(|v| v.aposta.id == a.id) {
            let (opcoes, mercado) = (arred(opcoes, 4), arred(sim.meio, 4));
            est.abertas.push(Vista { aposta: a.clone(), em: agora, opcoes, mercado, deu: None });
        }
        for v in &VERSOES {
            let conta = &mut est.contas[v.id];
            for (lado, l) in [&sim, &nao].into_iter().enumerate() {
                if let Some(p) = conta.pos.get_mut(&Posicao::chave(&a.id.to_string(), lado)) {
                    p.marcar(arred(l.meio, 5));
                }
            }
            if agora - inicio >= OBSERVAR {
                apostar(v, conta, a, opcoes, [&sim, &nao], agora, &mut ev);
            }
        }
    }

    let ano = cdi_ano_da_serie(cdi, CDI_PADRAO);
    let versoes: Vec<Value> = VERSOES
        .iter()
        .map(|v| {
            let c = &mut est.contas[v.id];
            c.curva.marcar(agora, c.valor());
            let ao_vivo = Resumo { extra: Some(c.extra()), ..c.curva.resumo() }.com_metricas(cdi, ano);
            json!({"id": v.id, "nome": v.nome, "frase": v.frase, "risco": v.risco, "grupo": v.grupo, "alav": 1,
                   "aoVivo": ao_vivo, "historico": null, "soAoVivo": true})
        })
        .collect();
    est.eventos = ev.em_ordem();
    let saida = json!({"frase": textos::FRASE, "comoFunciona": textos::COMO_FUNCIONA, "padrao": "dif3",
        "versoes": versoes, "eventos": est.eventos, "itens": itens(&est.contas), "avisos": textos::AVISOS,
        "observando": (agora - inicio < OBSERVAR).then_some(inicio + OBSERVAR), "acerto": acerto(&est.acabaram),
        "abertas": est.abertas.iter().map(vista_json).collect::<Vec<_>>(),
        "ultimas": est.acabaram.iter().rev().take(30).map(vista_json).collect::<Vec<_>>(),
        "config": {"frequencia": "a cada 6 h", "aposta": APOSTA, "observar": OBSERVAR / DIA, "taxa": TAXA,
                   "minimos": VERSOES.iter().map(|v| (v.id, v.minimo)).collect::<IndexMap<_, _>>()},
        "erros": erros});
    Ok(Resultado { saida, estado: est, log })
}

/// Pergunta pelas que já acabaram e paga as contas.
fn resolver(est: &mut Estado, fonte: &mut dyn Fonte, agora: i64, ev: &mut Eventos, erros: &mut Vec<String>) {
    for mut v in std::mem::take(&mut est.abertas) {
        if v.aposta.fim > agora {
            est.abertas.push(v);
            continue;
        }
        let r = fonte.desfecho(v.aposta.id);
        let deu = r.as_ref().ok().and_then(|r| numero(&r["settleFraction"])).filter(|x| (0.0..=1.0).contains(x));
        if let Err(e) = &r {
            erros.push(format!("resultado de {}: {e}", v.aposta.id));
        }
        if deu.is_none() && agora - v.aposta.fim < DESISTE {
            est.abertas.push(v);
            continue;
        }
        for x in &VERSOES {
            let conta = &mut est.contas[x.id];
            for lado in [0, 1] {
                let Some(p) = conta.pos.shift_remove(&Posicao::chave(&v.aposta.id.to_string(), lado)) else { continue };
                // sem resposta, devolve o que a aposta custou
                let paga = deu.map_or(p.ent, |d| if lado == 0 { d } else { 1.0 - d } * (1.0 - TAXA));
                let resultado = conta.resolver(&p, paga);
                let (tipo, como) = match deu {
                    None => ("anulou", "ficou sem resultado"),
                    _ if resultado > 0.0 => ("ganhou", "acertou"),
                    _ => ("perdeu", "errou"),
                };
                let texto = format!("“{}”: {} {como} ({}).", p.q, sim_ou_nao(lado), moeda_br(resultado));
                ev.add(agora, tipo, texto, Some(x.id));
            }
        }
        if deu.is_some() {
            v.deu = deu;
            est.acabaram.push(v);
        }
    }
    let sobra = est.acabaram.len().saturating_sub(GUARDA);
    est.acabaram.drain(..sobra);
}

/// Compra o lado que as opções acham barato (ou o outro), no máximo uma vez por aposta.
fn apostar(v: &Versao, conta: &mut Conta, a: &Aposta, sim: f64, livros: [&Livro; 2], agora: i64, ev: &mut Eventos) {
    let id = a.id.to_string();
    if conta.tem(&id, 0) || conta.tem(&id, 1) {
        return;
    }
    let precos = livros.map(|l| comprar_no_livro(&l.ofertas, APOSTA));
    let chance = [sim, 1.0 - sim];
    // o que se espera ganhar por cota, já sem a taxa
    let vantagem = |l: usize| precos[l].map(|p| chance[l] * (1.0 - TAXA) - p.medio);
    let melhor = [0, 1].into_iter().filter_map(|l| Some((l, vantagem(l)?))).max_by(|a, b| a.1.total_cmp(&b.1));
    let Some((lado, _)) = melhor.filter(|x| x.1 >= v.minimo) else { return };
    let lado = if v.contra { 1 - lado } else { lado };
    let Some(preco) = precos[lado] else { return };
    let p = Posicao {
        mid: id,
        lado,
        nome: sim_ou_nao(lado).into(),
        q: a.pergunta(),
        cat: "Cripto".into(),
        fim: Some(a.fim),
        outra: Some("Opções".into()),
        outra_preco: Some(arred(chance[lado], 4)),
        ..Default::default()
    };
    if conta.comprar(p, preco, agora, 0.0) {
        let texto = format!(
            "“{}”: comprou {} a {} centavos; pelas opções valia {}.",
            a.pergunta(),
            sim_ou_nao(lado),
            cent(preco.medio),
            cent(chance[lado])
        );
        ev.add(agora, "entrou", texto, Some(v.id));
    }
}

/// 0,956 → "95,6"
fn cent(p: f64) -> String {
    format!("{:.1}", p * 100.0).replace('.', ",")
}

/// Quem acerta mais, pela nota de Brier de cada mercado que já acabou.
fn acerto(acabaram: &[Vista]) -> Value {
    let brier = |chance: fn(&Vista) -> f64| -> Option<f64> {
        let erros: Vec<f64> = acabaram.iter().filter_map(|v| Some((chance(v) - v.deu?).powi(2))).collect();
        (!erros.is_empty()).then(|| arred(media(&erros), 4))
    };
    let distancias: Vec<f64> = acabaram.iter().map(|v| (v.opcoes - v.mercado).abs()).collect();
    json!({"n": acabaram.len(), "opcoes": brier(|v| v.opcoes), "mercado": brier(|v| v.mercado), "moeda": 0.25,
           "distancia": (!distancias.is_empty()).then(|| arred(media(&distancias), 4)),
           "sim": acabaram.iter().filter(|v| v.deu == Some(1.0)).count()})
}

fn vista_json(v: &Vista) -> Value {
    json!({"moeda": v.aposta.moeda.nome(), "alvo": v.aposta.alvo, "fim": v.aposta.fim, "em": v.em,
           "opcoes": v.opcoes, "mercado": v.mercado, "deu": v.deu})
}

/// As apostas abertas de todas as contas.
fn itens(contas: &IndexMap<String, Conta>) -> Vec<Value> {
    let todas = VERSOES.iter().flat_map(|v| contas[v.id].pos.values().map(move |p| (v, p)));
    todas
        .map(|(v, p)| {
            json!({"versao": v.id, "mercado": p.mid, "pergunta": p.q, "lado": p.nome, "preco": p.ent, "agora": p.vale(),
                   "valor": APOSTA, "em": p.em, "fim": p.fim, "cat": p.cat, "outra": p.outra, "outraPreco": p.outra_preco})
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::hl::de_mentira::corretora;
    use crate::tempo::instante_iso;
    use std::cell::Cell;

    const AS: &str = "2026-12-25T06:23:00Z";

    fn descricao(expira: &str, alvo: &str) -> String {
        format!("class:priceBinary|underlying:BTC|expiry:{expira}|targetPrice:{alvo}|period:1d")
    }

    #[test]
    fn le_a_descricao() {
        let ler = |d: &str| ler_aposta(&json!({"outcome": 7, "name": "Recurring", "description": d}));
        let a = ler(&descricao("20261226-0600", "88000.5")).unwrap();
        assert_eq!((a.id, a.alvo, a.fim), (7, 88000.5, instante_iso("2026-12-26T06:00:00Z").unwrap()));
        assert_eq!(
            a.pergunta(),
            "BTC em 88.000,50 ou mais em 26/12?".to_string().replace("88.000,50", &preco_br(88000.5))
        );
        for ruim in ["", "class:priceBucket|underlying:BTC", &descricao("2026", "1"), &descricao("20261226-0600", "x")]
        {
            assert!(ler(ruim).is_none(), "{ruim}");
        }
        assert!(ler("class:priceBinary|underlying:HYPE|expiry:20261226-0600|targetPrice:30").is_none());
        assert!(ler("class:priceBinary|expiry:20261226-0600|targetPrice:30").is_none());
    }

    #[test]
    fn observa_uma_semana_e_so_depois_aposta() {
        let hoje = Cell::new(instante_iso(AS).unwrap());
        // o preço da aposta é sempre 40 centavos no sim; as opções dizem ~50
        let responder = |c: &Value| -> Value {
            let dia = hoje.get().div_euclid(DIA);
            match c["type"].as_str() {
                Some("outcomeMeta") => {
                    let amanha = crate::tempo::iso(dia + 1).replace('-', "");
                    json!({"outcomes": [{"outcome": dia, "name": "Recurring", "description": descricao(&format!("{amanha}-0600"), "100000")}]})
                }
                Some("settledOutcome") => json!({"settleFraction": "1.0"}),
                Some("l2Book") => {
                    let sim = c["coin"].as_str().unwrap().ends_with('0');
                    let (b, a) = if sim { ("0.39", "0.40") } else { ("0.60", "0.61") };
                    json!({"levels": [[{"px": b, "sz": "900"}], [{"px": a, "sz": "900"}]]})
                }
                _ if c.as_str().is_some_and(|u| u.contains("get_book_summary")) => {
                    let (a, m, d) = crate::tempo::ano_mes_dia(dia + 1);
                    let mes = ["JAN", "DEC"][usize::from(m == 12)];
                    let uma = |k: i64| {
                        json!({"instrument_name": format!("BTC-{d}{mes}{}-{k}-C", a % 100), "underlying_price": 100_000.0,
                               "mark_iv": 50.0, "mark_price": 0.01})
                    };
                    json!({"result": (90..110).map(|k| uma(k * 1000)).collect::<Vec<_>>()})
                }
                _ => json!({"result": {"index_price": 100_000.0}}),
            }
        };
        let (cdi, mut estado, mut fonte) = (Cdi::new(), Estado::default(), corretora(responder));
        let mut saida = Value::Null;
        for _ in 0..10 {
            let r = rodar(Entrada { estado, agora: hoje.get(), cdi: &cdi }, &mut fonte).unwrap();
            // o estado passa pelo JSON, como de uma rodada para a outra
            (saida, estado) = (r.saida, serde_json::from_value(serde_json::to_value(r.estado).unwrap()).unwrap());
            assert!(saida["erros"].as_array().unwrap().is_empty(), "{}", saida["erros"]);
            hoje.set(hoje.get() + DIA);
        }
        let da =
            |id: &str| saida["versoes"].as_array().unwrap().iter().find(|v| v["id"] == id).unwrap()["aoVivo"].clone();
        // 10 rodadas: aposta na 8ª, 9ª e 10ª; as duas primeiras pagaram 1 por 0,40
        assert_eq!((&da("dif3")["extra"]["posicoes"], &da("dif3")["extra"]["ganhas"]), (&json!(3), &json!(2)));
        assert!((da("dif3")["retorno"].as_f64().unwrap() - 0.06).abs() < 0.001, "{}", da("dif3")["retorno"]);
        assert!(da("contra3")["retorno"].as_f64().unwrap() < -0.039 && da("dif5")["ops"] == json!(3));
        assert_eq!((&saida["acerto"]["n"], saida["observando"].is_null()), (&json!(9), true));
        // o sim aconteceu sempre: quem dava 50% errou menos do que quem dava 39,5%
        assert!(saida["acerto"]["opcoes"].as_f64() < saida["acerto"]["mercado"].as_f64());
        assert_eq!(saida["itens"].as_array().unwrap().len(), 4);
    }
}
