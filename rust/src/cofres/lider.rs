//! Cofre × copiar o líder (tools/papel/cofres_lider.py): nos 5 melhores, a mesma quantia no cofre e copiando no papel as
//! operações que ele faz (1×, 1 minuto depois, com taxas e financiamento, sem a comissão).

use super::dados::Pontos;
use super::estado::{Acompanhado, Copia, CopiaSaiu};
use super::rodada::Rodada;
use crate::conta::{CAPITAL, Resumo};
use crate::fonte::{Erro, Resposta, inteiro, lista, numero};
use crate::num::{arred, maior, menor, soma};
use crate::sim::{Conta, Execucao, Mercado, Patrimonio, ResumoCopia, Velas, dono, operacoes, simular, taxas_da_api};
use crate::tempo::{dia_de, dia_num, iso, ordinal};
use crate::texto::curto;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const ATRASO: i64 = 60_000;
const ALAV: i64 = 1;
const INTERVALO: &str = "15m";
const PASSO: i64 = 900_000;
const MAX_FILLS: usize = 4000;
/// Segundos por rodada; com menos que `RESTANTE_MIN` na rodada, fica para a próxima.
const TEMPO_MAX: f64 = 120.0;
const RESTANTE_MIN: f64 = 300.0;
const MAX_SAIDOS: usize = 10;

/// O patrimônio do cofre ao longo do tempo (as janelas mais finas por cima das grossas).
fn patrimonio_do_cofre(d: &Value) -> Pontos {
    let mut pts = BTreeMap::new();
    for nome in ["allTime", "month", "week", "day"] {
        for par in lista(&d["portfolio"]).iter().filter(|p| p[0] == nome) {
            pts.extend(
                lista(&par[1]["accountValueHistory"]).iter().filter_map(|p| Some((inteiro(&p[0])?, numero(&p[1])?))),
            );
        }
    }
    pts.into_iter().collect()
}

/// O resumo da cópia no formato das contas do papel.
fn conta_papel(r: ResumoCopia, inicio: i64) -> Resumo {
    let liq = &r.liquidacoes[r.liquidacoes.len().saturating_sub(10)..];
    Resumo {
        inicio,
        serie: r.serie,
        retorno: r.retorno,
        pior_queda: r.pior_queda,
        ops: r.ops,
        taxas: r.taxas,
        liquidacoes: liq.iter().map(|l| json!(l)).collect(),
        n_liq: r.n_liq as i64,
        extra: Some(json!({"financiamento": r.funding, "posicoes": r.posicoes.len()})),
        acerto: r.acerto,
        ..Default::default()
    }
}

/// A conta própria do cofre (US$ 1.000 só nele, já sem a comissão).
fn conta_do_cofre(c: Option<&Acompanhado>) -> Option<Resumo> {
    Some(c?.curva.resumo().so_o_comum())
}

/// US$ 1.000 em cada conta, juntas (a soma ÷ o número de contas); antes do 1º ponto de cada uma, US$ 1.000.
fn media(contas: &[&Resumo], de: &str, ate: &str) -> Resumo {
    let mapas: Vec<HashMap<&str, f64>> =
        contas.iter().map(|c| c.serie.iter().map(|(d, v)| (d.as_str(), *v)).collect()).collect();
    let mut ultimos = vec![CAPITAL; mapas.len()];
    let (mut serie, mut pico, mut queda) = (vec![], CAPITAL, 0.0);
    for d in ordinal(de)..=ordinal(ate) {
        let k = iso(d);
        for (u, m) in ultimos.iter_mut().zip(&mapas) {
            *u = m.get(k.as_str()).copied().unwrap_or(*u);
        }
        let v = arred(soma(ultimos.iter().copied()) / ultimos.len() as f64, 2);
        pico = maior(pico, v);
        queda = maior(queda, 1.0 - v / pico);
        serie.push((k, v));
    }
    Resumo {
        inicio: contas.iter().map(|c| c.inicio).min().unwrap_or(0),
        retorno: arred(serie.last().map_or(CAPITAL, |x| x.1) / CAPITAL - 1.0, 6),
        serie,
        pior_queda: arred(queda, 6),
        ops: contas.iter().map(|c| c.ops).sum(),
        taxas: arred(soma(contas.iter().map(|c| c.taxas)), 4),
        n_liq: contas.iter().map(|c| c.n_liq).sum(),
        ..Default::default()
    }
}

/// O que as cópias desta rodada já baixaram: moeda → desde quando.
#[derive(Default)]
struct Precos {
    mercado: Mercado,
    desde: HashMap<String, i64>,
}

impl Rodada<'_> {
    /// Anda as cópias dos `alvos` (os 5 melhores de agora) no tempo que sobrar.
    pub(super) fn avancar_lider(&mut self, alvos: &[String]) -> Resposta<()> {
        self.trocar_alvos(alvos);
        if self.relogio.restante() < RESTANTE_MIN {
            self.nota("  cofre × líder: pouco tempo, fica para a próxima");
            return Ok(());
        }
        let prazo = self.relogio.agora() + menor(TEMPO_MAX, self.relogio.restante() - RESTANTE_MIN);
        let mut ordem: Vec<(i64, String)> = self.est.lider.iter().map(|(a, x)| (x.cursor, a.clone())).collect();
        ordem.sort_by_key(|x| x.0); // os mais atrasados primeiro
        let mut precos = Precos::default();
        for (_, a) in ordem {
            if self.relogio.agora() > prazo {
                self.nota("  cofre × líder: o tempo acabou; os outros alcançam na próxima");
                break;
            }
            let Some(mut x) = self.est.lider.get(&a).cloned() else { continue };
            if let Some(c) = self.est.cofres.get(&a) {
                x.nome = Some(c.nome.clone());
            }
            self.andar_copia(&a, &mut x, &mut precos)?;
            self.est.lider.insert(a, x);
        }
        let em_dia = self.est.lider.values().filter(|x| x.em == Some(self.agora)).count();
        self.nota(format!("  cofre × líder: {em_dia} de {} cofres em dia", self.est.lider.len()));
        Ok(())
    }

    fn trocar_alvos(&mut self, alvos: &[String]) {
        let fora: Vec<String> = self.est.lider.keys().filter(|a| !alvos.contains(a)).cloned().collect();
        for a in fora {
            let Some((x, copia)) =
                self.est.lider.shift_remove(&a).and_then(|mut x| Some((x.resumo.take()?, x))).map(|(c, x)| (x, c))
            else {
                continue;
            };
            let l = &mut self.est.lider_saidos;
            l.retain(|s| s.endereco != a);
            let cofre = conta_do_cofre(self.est.cofres.get(&a));
            l.push(CopiaSaiu { endereco: a, nome: x.nome, desde: x.desde, saiu: self.agora, copia, cofre });
            l.drain(..l.len().saturating_sub(MAX_SAIDOS));
        }
        for a in alvos {
            let (Some(c), Some(d)) = (self.est.cofres.get(a), self.dets.get(a)) else { continue };
            self.est.lider.entry(a.clone()).or_insert_with(|| Copia {
                desde: c.desde,
                cursor: c.desde,
                nome: Some(c.nome.clone()),
                lider: dono(&d["leader"]),
                conta: Conta::nova(ALAV, ATRASO, CAPITAL, c.desde),
                muitas: None,
                resumo: None,
                ops: None,
                em: None,
            });
        }
    }

    /// Copia as execuções novas de um cofre. Se faltar algum dado, a conta não anda (a próxima rodada tenta de novo).
    fn andar_copia(&mut self, a: &str, x: &mut Copia, precos: &mut Precos) -> Resposta<()> {
        let agora = self.agora;
        let fills = match self.fonte.execucoes_entre(a, x.cursor + 1, agora, MAX_FILLS) {
            Ok(f) => Execucao::ler_todas(&f).map_err(Erro)?,
            Err(e) => {
                self.erros.push(format!("execuções do cofre {}: {e}", curto(a)));
                return Ok(());
            }
        };
        let mut ops = operacoes(&fills);
        ops.retain(|o| o.t > x.cursor && o.t + ATRASO <= agora);
        let muitas = fills.len() >= MAX_FILLS;
        x.muitas = Some(muitas);
        // veio só uma parte das execuções: a cópia anda até a última que veio e o resto entra na próxima rodada
        let ultima = fills.iter().map(|f| f.t).max().filter(|_| muitas).unwrap_or(agora - ATRASO);
        let fim = agora.min(ultima + ATRASO);
        let moedas: BTreeSet<&str> =
            ops.iter().map(|o| o.moeda.as_str()).chain(x.conta.pos.keys().map(String::as_str)).collect();
        let ini = x.cursor.min(x.conta.t) - 2 * PASSO;
        for m in moedas {
            if precos.desde.get(m).is_some_and(|d| *d <= ini) {
                continue;
            }
            let baixar = |f: &mut dyn crate::fonte::Fonte| {
                Ok((f.velas(m, INTERVALO, ini, agora)?, f.financiamento(m, ini, agora)?))
            };
            let (velas, taxas) = match baixar(self.fonte) {
                Ok(v) => v,
                Err::<_, Erro>(e) => {
                    self.erros.push(format!("preços de {m}: {e}"));
                    return Ok(());
                }
            };
            precos.mercado.velas.insert(m.into(), Velas::da_api(&velas).map_err(Erro)?);
            precos.mercado.financiamento.insert(m.into(), taxas_da_api(&taxas).map_err(Erro)?);
            precos.desde.insert(m.into(), ini);
        }
        let det = self.dets.get(a);
        let mut patrimonio = det.map(patrimonio_do_cofre).unwrap_or_default();
        if patrimonio.is_empty() {
            patrimonio.push((agora, 1.0));
        }
        simular(&ops, &Patrimonio(patrimonio), &precos.mercado, &mut x.conta, fim);
        x.cursor = x.cursor.max(fim - ATRASO);
        x.resumo = Some(conta_papel(x.conta.resumo(Some(&precos.mercado), fim), x.desde));
        x.ops = Some(x.conta.ops);
        x.em = Some(agora);
        x.lider = det.and_then(|d| dono(&d["leader"])).or(x.lider.take());
        Ok(())
    }

    /// O `lider` do cofres.json: por cofre, o cofre × a cópia e, no total, as duas juntas.
    pub(super) fn lider_json(&self, metricas: &dyn Fn(Resumo) -> Resumo) -> Value {
        let mut quais: Vec<(&String, &Copia)> = self.est.lider.iter().collect();
        quais.sort_by_key(|x| x.1.desde);
        let pares: Vec<(&String, &Copia, Resumo, &Resumo)> = quais
            .into_iter()
            .filter_map(|(a, x)| Some((a, x, conta_do_cofre(self.est.cofres.get(a))?, x.resumo.as_ref()?)))
            .collect();
        let diferenca = |copia: &Resumo, cofre: &Resumo| arred(copia.retorno - cofre.retorno, 6);
        let linhas: Vec<Value> = pares
            .iter()
            .map(|(a, x, cofre, copia)| {
                json!({"endereco": a, "nome": x.nome.clone().unwrap_or_else(|| curto(a)), "desde": x.desde, "em": x.em,
                       "lider": x.lider, "fonte": "operações do próprio cofre", "muitas": x.muitas.unwrap_or(false),
                       "cofre": metricas(cofre.clone()), "copia": metricas((*copia).clone()),
                       "diferenca": diferenca(copia, cofre)})
            })
            .collect();
        let total = pares.iter().map(|p| dia_num(p.1.desde)).min().map(|de| {
            let (de, ate) = (iso(de), dia_de(self.agora));
            let cofre = media(&pares.iter().map(|p| &p.2).collect::<Vec<_>>(), &de, &ate);
            let copia = media(&pares.iter().map(|p| p.3).collect::<Vec<_>>(), &de, &ate);
            let diferenca_total = diferenca(&copia, &cofre);
            json!({"cofre": metricas(cofre), "copia": metricas(copia), "diferenca": diferenca_total, "n": pares.len(),
                   "copiaGanhou": pares.iter().filter(|p| diferenca(p.3, &p.2) > 0.0).count()})
        });
        let saidos: Vec<Value> = self
            .est
            .lider_saidos
            .iter()
            .map(|s| {
                json!({"endereco": s.endereco, "nome": s.nome, "desde": s.desde, "saiu": s.saiu, "copia": metricas(s.copia.clone()),
                       "cofre": s.cofre.clone().map(metricas), "diferenca": s.cofre.as_ref().map(|c| diferenca(&s.copia, c))})
            })
            .collect();
        json!({"atraso": ATRASO / 60_000, "alav": ALAV, "cofres": linhas, "total": total, "saidos": saidos})
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_media_das_contas() {
        let conta = |serie: &[(&str, f64)]| Resumo {
            serie: serie.iter().map(|(d, v)| (d.to_string(), *v)).collect(),
            ops: 1,
            ..Default::default()
        };
        let (a, b) = (conta(&[("2026-12-01", 1100.0), ("2026-12-03", 900.0)]), conta(&[("2026-12-02", 1200.0)]));
        let m = media(&[&a, &b], "2026-12-01", "2026-12-03");
        assert_eq!(m.serie.iter().map(|x| x.1).collect::<Vec<_>>(), [1050.0, 1150.0, 1050.0]);
        assert_eq!((m.retorno, m.pior_queda, m.ops), (0.05, 0.086957, 2));
    }
}
