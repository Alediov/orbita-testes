//! A rodada das formas do ramo `papel` (papel; formato em FORMATO.md): cada uma recebe o estado dela e
//! devolve o <forma>.json. A que falha fica `ok: false` no índice, com o que já estava guardado, e as outras seguem.

use super::publicar::Dieta;
use super::{CDI_PADRAO, Log, Mundo, data_br, fechamentos, gravar, indice_cdi, ler_estado};
use crate::conta::{Cdi, cdi_ano_da_serie};
use crate::formas::Pedido;
use crate::num::arred;
use crate::tempo::{DIA, dia_de, dia_num, dia_utc, iso_utc, ordinal};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

const V: i64 = 1;
const REF_DIAS: i64 = 400;
/// O CDI guardado vai mais longe: o teste no passado das apostas começa ~2,5 anos atrás.
const CDI_DIAS: i64 = 900;
const MAX_LOG: usize = 400;

/// (a forma, o nome no app, a versão do estado dela)
const FORMAS: [(&str, &str, i64); 12] = [
    ("cofres", "Cofres", 1),
    ("funding", "Funding", 1),
    ("robos", "Robôs", 1),
    ("bolsa", "Bolsa", 1),
    ("apostas", "Apostas", 1),
    ("looping", "Looping", 1),
    ("opcoes", "Opções", 1),
    ("pools", "Pools", 1),
    ("previsao", "Previsão", 1),
    ("amanha", "Bitcoin amanhã", 1),
    ("memes", "Memecoins", 2),
    ("evolucao", "Evolução", 3),
];

/// As que rodam a cada 6 h (as memecoins e a Evolução têm horário próprio).
pub fn de_sempre() -> Vec<String> {
    FORMAS[..10].iter().map(|f| f.0.to_string()).collect()
}

pub struct Entrada<'a> {
    pub pasta: &'a Path,
    pub agora: i64,
    pub formas: Vec<String>,
    /// mercado de mentira
    pub exemplo: bool,
    pub buscar_cdi: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Referencias {
    btc: BTreeMap<String, f64>,
    cdi: Cdi,
    /// reais por dólar
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    dolar: BTreeMap<String, f64>,
}

/// Uma rodada das formas pedidas. Devolve as que falharam.
pub fn rodar(e: Entrada, mundo: &mut dyn Mundo, mut log: Log) -> Result<Vec<String>, Box<dyn Error>> {
    let Entrada { pasta, agora, formas, exemplo, buscar_cdi } = e;
    if let Some(f) = formas.iter().find(|f| !FORMAS.iter().any(|x| x.0 == **f)) {
        return Err(format!("forma desconhecida: {f:?}").into());
    }
    let mut est = ler_estado(&pasta.join("estado.json"), Some(V))?;
    let mut das_formas: Map<String, Value> = campo(&mut est, "formas")?;
    let mut refs: Referencias = campo(&mut est, "ref")?;
    let mut indice = ler_estado(&pasta.join("indice.json"), None).unwrap_or_default();
    let mut no_indice: Map<String, Value> = campo(&mut indice, "formas")?;
    log.nota(format!("rodada {}Z", iso_utc(agora)[..16].replace('T', " ")));
    let fonte = referencias(&mut refs, agora, buscar_cdi, mundo, &mut log);
    let cdi_ano = cdi_ano_da_serie(&refs.cdi, CDI_PADRAO);

    let mut falharam = vec![];
    for (forma, nome, versao) in formas.iter().filter_map(|f| FORMAS.iter().find(|x| x.0 == f)) {
        let arquivo = pasta.join(format!("{forma}.json"));
        let antes = mundo.gastos();
        let feita = estado_da_forma(das_formas.get(*forma), *versao).and_then(|estado| {
            let (cdi, btc) = (refs.cdi.clone(), refs.btc.clone());
            let forma = forma.to_string();
            mundo.forma(Pedido { forma, estado, agora, exemplo, cdi, btc, fixos: vec![], bdm: vec![], chaves: vec![] })
        });
        match feita {
            Ok(r) => {
                r.log.into_iter().for_each(|l| log.nota(l));
                let mut saida = r.saida;
                let gasto = mundo.gastos().desde(antes);
                let segundos = arred(gasto.segundos, 1);
                let erros = tirar(&mut saida, "erros").unwrap_or(json!([]));
                for (k, v) in [
                    ("v", json!(V)),
                    ("forma", json!(forma)),
                    ("nome", json!(nome)),
                    ("agora", json!(agora)),
                    ("rodada", json!({"pedidos": gasto.pedidos, "segundos": segundos, "erros": erros})),
                ] {
                    saida[k] = v;
                }
                if exemplo {
                    saida["exemplo"] = json!(true);
                }
                // arquivos a mais ao lado da forma (o theo.json das apostas, para o Placar)
                if let Some(Value::Object(arquivos)) = tirar(&mut saida, "_arquivos") {
                    arquivos.iter().try_for_each(|(n, dados)| gravar(&pasta.join(n), dados))?;
                }
                Dieta::ler().emagrecer(&mut saida, "versoes");
                gravar(&arquivo, &saida)?;
                das_formas.insert(forma.to_string(), r.estado);
                let linha = json!({"arquivo": format!("{forma}.json"), "agora": agora, "nome": nome, "ok": true});
                no_indice.insert(forma.to_string(), linha);
                let versoes = saida["versoes"].as_array().map_or(0, Vec::len);
                log.nota(format!("  {forma}: ok ({versoes} versões, {} pedidos, {segundos:.1} s)", gasto.pedidos));
            }
            Err(e) => {
                let erro = e.to_string();
                log.nota(format!("  {forma}: ERRO {erro}"));
                falharam.push(forma.to_string());
                if arquivo.exists() {
                    let linha = no_indice.entry(*forma).or_insert_with(|| json!({}));
                    linha["arquivo"] = json!(format!("{forma}.json"));
                    linha["nome"] = json!(nome);
                    linha["ok"] = json!(false);
                    linha["erro"] = json!(erro.chars().take(200).collect::<String>());
                } else {
                    no_indice.shift_remove(*forma);
                }
            }
        }
    }

    let cdi = indice_cdi(&refs.cdi, dia_num(agora) - REF_DIAS, dia_num(agora), cdi_ano);
    let mut referencias =
        json!({"btc": refs.btc.iter().collect::<Vec<_>>(), "cdi": cdi, "cdiAno": cdi_ano, "cdiFonte": fonte});
    if !refs.dolar.is_empty() {
        referencias["dolar"] = json!(refs.dolar.iter().collect::<Vec<_>>());
    }
    let indice = json!({"v": V, "agora": agora, "formas": no_indice, "ref": referencias, "exemplo": exemplo});
    gravar(&pasta.join("indice.json"), &indice)?;
    est.insert("v".into(), json!(V));
    est.insert("formas".into(), Value::Object(das_formas));
    est.insert("ref".into(), serde_json::to_value(refs)?);
    gravar(&pasta.join("estado.json"), &est)?;
    let total = mundo.gastos();
    log.nota(format!("fim: {} pedidos, {:.0} s", total.pedidos, total.segundos));
    let novas = log.linhas.len();
    log.gravar(&pasta.join("log.txt"), MAX_LOG.saturating_sub(novas))?;
    Ok(falharam)
}

fn campo<T: Default + serde::de::DeserializeOwned>(d: &mut Map<String, Value>, nome: &str) -> serde_json::Result<T> {
    d.get_mut(nome).map_or(Ok(T::default()), |x| serde_json::from_value(x.take()))
}

fn tirar(saida: &mut Value, campo: &str) -> Option<Value> {
    saida.as_object_mut()?.shift_remove(campo)
}

/// O estado de uma forma, com a versão dele. Um de outra versão para a forma, em vez de recomeçar os testes dela.
fn estado_da_forma(guardado: Option<&Value>, versao: i64) -> Result<Value, Box<dyn Error>> {
    match guardado.filter(|x| x.as_object().is_some_and(|d| !d.is_empty())) {
        None => Ok(json!({"_v": versao})),
        Some(x) if x["_v"] == json!(versao) => Ok(x.clone()),
        Some(x) => Err(format!("o estado é da versão {}, e não da {versao}", x["_v"]).into()),
    }
}

/// Traz as referências até agora e tira o que é velho demais. Devolve a fonte do CDI: "bcb" ou "fixa".
fn referencias(
    refs: &mut Referencias,
    agora: i64,
    buscar_cdi: bool,
    mundo: &mut dyn Mundo,
    log: &mut Log,
) -> &'static str {
    let ini = agora - REF_DIAS * DIA;
    // a partir de 2 dias antes do último guardado (à meia-noite UTC)
    let desde = refs.btc.keys().next_back().map_or(ini, |d| (ordinal(d) - 2) * DIA);
    match mundo.bitcoin(ini.max(desde), agora) {
        Ok(velas) => refs.btc.extend(fechamentos(&velas)),
        Err(e) => log.nota(format!("  bitcoin: {e}")),
    }
    let mut fonte = "fixa";
    if buscar_cdi {
        match mundo.cdi(&data_br(dia_utc(agora - CDI_DIAS * DIA)), &data_br(dia_utc(agora))) {
            Ok(serie) => {
                refs.cdi.extend(serie);
                fonte = "bcb";
            }
            Err(e) => {
                let taxa = cdi_ano_da_serie(&refs.cdi, CDI_PADRAO) * 100.0;
                let dias = refs.cdi.len();
                log.nota(format!(
                    "  CDI do Banco Central: {e}; ficam os {dias} dias já guardados e, depois deles, {taxa:.2}% ao ano"
                ));
            }
        }
    }
    if buscar_cdi {
        // uma semana de volta: num feriado longo a série não tem nada, e o BC responde 404
        let desde = refs.dolar.keys().next_back().map_or(dia_utc(ini), |d| ordinal(d) - 7);
        match mundo.dolar(&data_br(desde), &data_br(dia_utc(agora))) {
            Ok(serie) => refs.dolar.extend(serie),
            Err(e) => log.nota(format!("  dólar do Banco Central: {e}; ficam os dias já guardados")),
        }
    }
    refs.dolar = refs.dolar.split_off(&dia_de(ini));
    refs.btc = refs.btc.split_off(&dia_de(ini));
    refs.cdi = refs.cdi.split_off(&dia_de(agora - CDI_DIAS * DIA));
    fonte
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn estado_de_outra_versao_nao_recomeca() {
        assert_eq!(estado_da_forma(None, 2).unwrap(), json!({"_v": 2}));
        assert_eq!(estado_da_forma(Some(&json!({})), 2).unwrap(), json!({"_v": 2}));
        assert!(estado_da_forma(Some(&json!({"_v": 1, "x": 1})), 2).is_err());
        let certo = json!({"_v": 2, "x": 1});
        assert_eq!(estado_da_forma(Some(&certo), 2).unwrap(), certo);
    }
}
