//! Uma amostra 24 h depois: o que aconteceu com cada token e quanto cada regra teria dado. E, 7 dias depois, os que
//! ainda estavam vivos.

use super::carteiras;
use super::curva::{Custos, P_GRAD, SOL_DO_POOL, custo_da_rede};
use super::evolucao::Registro;
use super::fontes::{Pares, Rodada, freios_da_solana, motivo, primeiras};
use super::regras::{APOSTA, ESPERA, Lancado, Motivo, Vela, preco_em, simular};
use super::sinais::{Token, criador_vendeu};
use super::textos::{Entra, VERSOES};
use super::visto::{Golpe, Sinais, Vendeu, Visto, contagens, curto, eh_alto, eh_grande};
use super::{Amostra, Estado};
use crate::conta::{Curva, Eventos};
use crate::fonte::Resposta;
use crate::num::{arred, maior, menor, soma};
use crate::tempo::{DIA, HORA, dia_mes};
use crate::texto::moeda_br;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// A máxima ÷ o lançamento acima disso é erro de unidade.
const X_ABSURDO: f64 = 1e5;
/// Um formado com menos que esta parte da liquidez da graduação: ela foi retirada.
const LIQUIDEZ_RETIRADA: f64 = 0.05;
const BANCO_MAX: usize = 6000;
const SEMANA_MAX: usize = 1500;
const SEMANA: i64 = 7 * DIA;
/// Sem o GeckoTerminal até aqui, o ponto de 7 dias fica sem dados.
const DESISTIR: i64 = 10 * DIA;
const SOL_PADRAO: f64 = 150.0;

/// Um token à espera da olhada de 7 dias.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DaSemana {
    mint: String,
    t: i64,
    p0: f64,
    par: String,
    /// a hora e o preço da graduação
    tg: Option<i64>,
    pg: Option<f64>,
}

/// O placar de uma regra, no `extra` da conta dela.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Placar {
    pub apostas: i64,
    pub ganhas: i64,
    pub dobrou: i64,
    pub stop: i64,
    pub apostado: f64,
    pub resultado: f64,
    pub em_golpe: i64,
    pub resultado_golpe: f64,
    pub custos: Custos,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melhor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pior: Option<f64>,
    /// apostas que a conta não tinha como pagar
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sem_dinheiro: Option<i64>,
    pub acerto: Option<f64>,
    pub roi: Option<f64>,
    pub custo_pct: Option<f64>,
}

impl Placar {
    pub fn da_conta(c: &Curva) -> Self {
        serde_json::from_value(Value::Object(c.extra.clone())).unwrap_or_default()
    }
}

/// Uma aposta de uma regra num token da amostra.
struct Feita {
    em: i64,
    ganho: f64,
    motivo: Motivo,
    golpe: bool,
    custos: Custos,
}

/// As velas da curva e do pool juntas, em ordem, sem repetir o minuto (a curva vale até a graduação).
fn juntar(listas: Vec<Vec<Vela>>) -> Vec<Vela> {
    let mut por_t = BTreeMap::new();
    for v in listas.into_iter().flatten() {
        por_t.entry(v.t).or_insert(v);
    }
    por_t.into_values().collect()
}

/// O que as fontes de preço disseram de um token.
struct Leitura {
    lancado: Lancado,
    velas: Vec<Vela>,
    /// tinha par, mas as velas não vieram
    faltou: bool,
    sem_dados: bool,
    /// o par que vale agora, e a liquidez do pool da graduação
    par: Option<String>,
    do_pool: Option<f64>,
}

fn ler(tok: &Token, pares: &Pares, r: &mut Rodada) -> Leitura {
    // a curva em outra moeda (o preço do lançamento não é em SOL) ou só pools de fora: não se sabe o que aconteceu
    let sem_dados = pares.outra_moeda || (pares.outros && pares.curva.is_none() && pares.pool.is_none());
    let (curva, pool) = if sem_dados { (None, None) } else { (pares.curva.as_ref(), pares.pool.as_ref()) };
    let mut graduacao = pool.and_then(|p| p.criado()).or(tok.graduacao);
    let do_pool = graduacao.map_or(primeiras(tok.t), |g| r.agora.min(primeiras(tok.t.max(g))));
    let (mut listas, mut faltou) = (vec![], false);
    for (par, antes) in [(curva, primeiras(tok.t)), (pool, do_pool)] {
        let Some(par) = par else { continue };
        match r.velas(&par.endereco, &tok.mint, antes) {
            Some(vs) => listas.push(vs),
            None => faltou = true,
        }
    }
    let mut velas = juntar(listas);
    graduacao = graduacao.or_else(|| velas.iter().find(|v| v.maxima >= P_GRAD).map(|v| v.t));
    if velas.iter().any(|v| v.maxima / tok.p0 > X_ABSURDO) {
        (faltou, velas) = (true, vec![]);
        r.repetido(format!("velas fora de escala em {}", curto(&tok.mint)));
    }
    let par = pool.or(curva);
    let lancado = Lancado {
        t: tok.t,
        p0: tok.p0,
        depois_do_bundle: tok.depois_do_bundle,
        graduacao,
        p24: par.and_then(|p| p.preco),
        liquidez: par.map(|p| p.liquidez).filter(|l| *l != 0.0),
    };
    Leitura {
        lancado,
        velas,
        faltou,
        sem_dados,
        par: par.map(|p| p.endereco.clone()),
        do_pool: pool.map(|p| p.liquidez),
    }
}

/// Os tokens de uma amostra, com o tempo que a rodada tem: os que não couberem ficam nela, para a próxima. Devolve
/// quantos foram vistos.
pub fn analisar(am: &mut Amostra, est: &mut Estado, ev: &mut Eventos, r: &mut Rodada) -> Resposta<usize> {
    let mints: Vec<&str> = am.tokens.iter().map(|t| t.mint.as_str()).collect();
    let pares = r.pares(&mints)?;
    let sol = am.sol.filter(|s| *s != 0.0).or_else(|| r.preco_do_sol(am.t)).filter(|s| *s != 0.0).unwrap_or(SOL_PADRAO);
    let rede = custo_da_rede(am.prioridade, am.gorjeta);
    let mut freios = freios_da_solana();
    let mut feitas: [Vec<Feita>; VERSOES.len()] = Default::default();
    let mut vistos = vec![];
    for tok in &am.tokens {
        if r.restante() <= 60.0 {
            break;
        }
        let l = ler(tok, &pares.get(&tok.mint).cloned().unwrap_or_default(), r);
        let (lancado, velas) = (&l.lancado, l.velas.as_slice());
        let sabe = !l.sem_dados && !l.faltou;
        let mut v = Visto::novo(&tok.mint, lancado, (&tok.rc, tok.cr), velas, !sabe);
        if l.sem_dados {
            v = v.sem_dados();
        }
        if let Some(sg) = &tok.sg {
            v.sg = Some(Sinais { cg: Some(eh_grande(tok.cr)), rc: tok.rc.clone(), ..sg.clone() });
            if sabe {
                let mut vendeu_em_24h = || match tok.cs {
                    _ if tok.cr <= 0.0 => Some(false), // não comprou nada: não tem o que vender
                    Some(Vendeu::Com(_)) => Some(true),
                    _ if tok.criador.is_some() => criador_vendeu(tok, r, &mut freios),
                    _ => None,
                };
                v.gl = Some(Golpe {
                    q: Some(v.gp),
                    rc: eh_alto(&tok.rc),
                    cs: if tok.cr > 0.0 { tok.cs } else { Some(Vendeu::Nao(false)) },
                    chk: tok.chk,
                    cs24: vendeu_em_24h(),
                    lq: if v.g {
                        l.do_pool.map(|x| x < LIQUIDEZ_RETIRADA * 2.0 * SOL_DO_POOL * sol)
                    } else {
                        Some(false)
                    },
                });
            }
        }
        let graduou = lancado.graduacao.filter(|_| v.g && sabe);
        v.gr = graduou.and_then(|tg| v.depois_de(tg, velas));
        if let Some(c) = tok.criador.as_ref().filter(|_| !l.sem_dados).and_then(|a| est.criadores.get_mut(a)) {
            c.a += 1;
            c.m += i64::from(v.mo);
            c.d += i64::from(v.x >= 2.0);
        }
        // a seleção da semana anterior, antes de contar este
        let mut copiar = false;
        if !tok.cedo.is_empty() && sabe {
            let quais = carteiras::a_copiar(&mut est.copia_sel, &est.carteiras, tok.t);
            copiar = tok.cedo.iter().any(|w| quais.contains(w));
            carteiras::anotar(tok, v.x >= 2.0, &mut est.carteiras, &est.criadores);
        }
        if sabe {
            match l.par {
                Some(par) if !v.mo || v.g => {
                    let tg = graduou.filter(|_| v.gr.is_some());
                    let pg = tg.map(|t| preco_em(velas, t, P_GRAD));
                    est.semana7.push(DaSemana { mint: tok.mint.clone(), t: tok.t, p0: tok.p0, par, tg, pg });
                }
                // morto em 24 h conta como morto em 7 dias
                _ => v.em_7_dias(0.0),
            }
            est.banco_ev.push(Registro::novo(tok, lancado, velas, sol, rede));
            let sobra = est.banco_ev.len().saturating_sub(BANCO_MAX);
            est.banco_ev.drain(..sobra);
            for (regra, dela) in VERSOES.iter().zip(&mut feitas) {
                if (regra.filtro && tok.rc.as_deref() != Some("ok")) || (regra.entra == Entra::Copia && !copiar) {
                    continue;
                }
                let feita = simular(lancado, velas, regra, sol, rede);
                dela.extend(feita.map(|a| Feita {
                    em: a.em,
                    ganho: a.ganho,
                    motivo: a.motivo,
                    golpe: v.eh_golpe(),
                    custos: a.custos,
                }));
            }
        }
        vistos.push(v);
    }
    let n = vistos.len();
    am.tokens.drain(..n);
    let sobra = est.semana7.len().saturating_sub(SEMANA_MAX);
    est.semana7.drain(..sobra);
    if let Some(m) = motivo(&freios) {
        est.sem_dados_rodada.insert("rpc24h".into(), m);
    }
    if n == 0 {
        return Ok(0);
    }
    let fim = am.t + ESPERA;
    for (regra, dela) in VERSOES.iter().zip(feitas) {
        let (apostas, ganhas, total) = fechar(&mut est.vivo[regra.id], dela, fim, sol);
        if regra.id == "min1" && apostas > 0 {
            let texto = format!(
                "Amostra de {} ({n} lançamentos): {apostas} apostas, {ganhas} com lucro, resultado {}.",
                dia_mes(am.t),
                moeda_br(total)
            );
            ev.add(fim, "resumo", texto, Some(regra.id));
        }
    }
    let c = contagens(&vistos.iter().collect::<Vec<_>>());
    let texto = format!(
        "Dos {n} lançamentos sorteados há 24 h: {} dobraram, {} se formaram, {} caíram mais de 90% em minutos e {} morreram.",
        c["dobraram"], c["graduaram"], c["golpes"], c["morreram"]
    );
    ev.add(fim, "resumo", texto, None);
    est.tokens.extend(vistos);
    Ok(n)
}

/// As apostas de uma regra numa amostra, na conta dela: (quantas, com lucro, o resultado em US$). Ficam abertas ao mesmo
/// tempo: só cabem as que o dinheiro paga.
fn fechar(c: &mut Curva, mut feitas: Vec<Feita>, fim: i64, sol: f64) -> (usize, usize, f64) {
    let mut x = Placar::da_conta(c);
    let cabem = (maior(0.0, c.ultimo) / APOSTA).floor() as usize;
    if feitas.len() > cabem {
        x.sem_dinheiro = Some(x.sem_dinheiro.unwrap_or(0) + (feitas.len() - cabem) as i64);
    }
    feitas.sort_by_key(|a| a.em);
    feitas.truncate(cabem);
    for a in &feitas {
        c.operou_n(soma(a.custos.partes()) * sol, 2);
        c.fechou(a.ganho);
    }
    let total = soma(feitas.iter().map(|a| a.ganho));
    c.marcar(fim, c.ultimo + total);
    let quantas = |f: &dyn Fn(&Feita) -> bool| feitas.iter().filter(|a| f(a)).count();
    let ganhas = quantas(&|a| a.ganho > 0.0);
    x.apostas += feitas.len() as i64;
    x.ganhas += ganhas as i64;
    x.dobrou += quantas(&|a| a.motivo == Motivo::Dobrou) as i64;
    x.stop += quantas(&|a| a.motivo == Motivo::Caiu) as i64;
    x.apostado = arred(x.apostado + APOSTA * feitas.len() as f64, 2);
    x.resultado = arred(x.resultado + total, 4);
    x.em_golpe += quantas(&|a| a.golpe) as i64;
    x.resultado_golpe = arred(x.resultado_golpe + soma(feitas.iter().filter(|a| a.golpe).map(|a| a.ganho)), 4);
    let mais = |antes: f64, valor: f64| arred(antes + valor * sol, 4);
    for a in &feitas {
        x.custos.taxa = mais(x.custos.taxa, a.custos.taxa);
        x.custos.rede = mais(x.custos.rede, a.custos.rede);
        x.custos.deslize = mais(x.custos.deslize, a.custos.deslize);
        x.melhor = Some(x.melhor.map_or(a.ganho, |m| maior(m, a.ganho)));
        x.pior = Some(x.pior.map_or(a.ganho, |m| menor(m, a.ganho)));
    }
    (x.melhor, x.pior) = (x.melhor.map(|m| arred(m, 2)), x.pior.map(|m| arred(m, 2)));
    x.acerto = (x.apostas > 0).then(|| arred(x.ganhas as f64 / x.apostas as f64, 4));
    let do_apostado = |v: f64| (x.apostado > 0.0).then(|| arred(v / x.apostado, 4));
    (x.roi, x.custo_pct) = (do_apostado(x.resultado), do_apostado(soma(x.custos.partes())));
    if let Ok(Value::Object(extra)) = serde_json::to_value(&x) {
        c.extra = extra;
    }
    (feitas.len(), ganhas, total)
}

/// Os que ainda negociavam em 24 h (ou se formaram), com velas de 1 h até 7 dias depois. Devolve quantos foram vistos.
pub fn olhar_7_dias(est: &mut Estado, r: &mut Rodada) -> usize {
    let mut por_chave: HashMap<(i64, String), &mut Visto> =
        est.tokens.iter_mut().map(|x| ((x.t, x.m.clone()), x)).collect();
    let mut ordem: Vec<usize> = (0..est.semana7.len()).filter(|i| est.semana7[*i].t + SEMANA <= r.agora).collect();
    ordem.sort_by_key(|i| est.semana7[*i].t);
    let (mut saem, mut feitos) = (vec![false; est.semana7.len()], 0);
    for i in ordem {
        let item = &est.semana7[i];
        if r.restante() < 90.0 {
            break;
        }
        let fim = item.t + SEMANA;
        let Some(visto) = por_chave.get_mut(&(item.t, curto(&item.mint))) else {
            saem[i] = true;
            continue;
        };
        let Some(velas) = r.velas_de_hora(&item.par, &item.mint, fim + HORA) else {
            saem[i] = r.agora - item.t > DESISTIR;
            continue;
        };
        saem[i] = true;
        feitos += 1;
        // sem velas, o par sumiu ou ninguém negociou na semana
        let ultima = velas.iter().take_while(|v| v.t <= fim).last().or(velas.last());
        visto.em_7_dias(ultima.map_or(0.0, |v| arred(v.fecha / item.p0, 4)));
        if let Some(maxima) = velas.iter().map(|v| v.maxima).reduce(maior) {
            let antes = visto.xs.filter(|x| *x != 0.0).unwrap_or(visto.x);
            visto.xs = Some(arred(maior(antes, maxima / item.p0), 3));
            if let (Some(tg), Some(pg), Some(gr)) = (item.tg, item.pg.filter(|p| *p != 0.0), &mut visto.gr) {
                gr.c[4] = Some(arred(preco_em(&velas, tg + ESPERA, pg) / pg, 4));
            }
        }
    }
    let mut i = 0..;
    est.semana7.retain(|_| !i.next().is_some_and(|i| saem[i]));
    feitos
}

#[cfg(test)]
mod testes {
    use super::super::regras::MIN;
    use super::*;

    #[test]
    fn so_cabem_as_que_o_dinheiro_paga() {
        let mut c = Curva::nova(0);
        let feita = |em, ganho| Feita {
            em,
            ganho,
            motivo: if ganho > 0.0 { Motivo::Dobrou } else { Motivo::Caiu },
            golpe: ganho < 0.0,
            custos: Custos { taxa: 0.001, rede: 0.002, deslize: 0.0 },
        };
        c.marcar(MIN, 25.0);
        assert_eq!(fechar(&mut c, vec![feita(3, 9.0), feita(2, -5.0), feita(1, 8.0)], DIA, 100.0), (2, 1, 3.0));
        let x = Placar::da_conta(&c);
        assert_eq!((x.apostas, x.sem_dinheiro, x.acerto, x.roi), (2, Some(1), Some(0.5), Some(0.15)));
        assert_eq!((x.melhor, x.pior, x.em_golpe, x.resultado_golpe), (Some(8.0), Some(-5.0), 1, -5.0));
        assert_eq!((x.custo_pct, c.ultimo, c.ops), (Some(0.03), 28.0, 4));
    }
}
