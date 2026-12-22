//! A conta de uma versão: o caixa e as posições em cofres (cotas), e como ela vai de uma escolha para a outra
//! respeitando a trava do depósito, a comissão do líder e o que cada cofre aceita receber.

use super::regra::{Info, codigo_motivo};
use super::{HLP, STOP, TRAVA, TRAVA_HLP};
use crate::conta::{CAPITAL, Curva, Eventos, Resumo};
use crate::num::{arred, maior, menor, soma};
use crate::tempo::{DIA, quando_br};
use crate::texto::{dinheiro_curto, lista_nomes, moeda_br, pct_br};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};

/// Depois de sair por um sinal, 4 semanas sem voltar ao cofre.
const CASTIGO: i64 = 28 * DIA;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Posicao {
    /// cotas
    pub q: f64,
    pub custo: f64,
    /// a última cota vista
    pub i: f64,
    /// a comissão do líder
    pub com: f64,
    /// o nosso topo nele
    pub pico: f64,
    /// travado até
    pub ate: i64,
    pub desde: i64,
    /// marcado para sair: o motivo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sair: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avisou: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sinal: Option<String>,
}

impl Posicao {
    fn trava(&self, t: i64) -> bool {
        t < self.ate
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DadosCarteira {
    pub caixa: f64,
    pub h: IndexMap<String, Posicao>,
    /// cofre → até quando não volta a ele
    pub ban: IndexMap<String, i64>,
    pub pago: f64,
    pub curva: Curva,
}

pub type Carteira = DadosCarteira;

/// O que está em volta da carteira num instante.
pub struct Mundo<'a> {
    pub t: i64,
    pub info: &'a dyn Fn(&str) -> Info,
    pub cota: &'a dyn Fn(&str) -> Option<f64>,
}

/// O que muda num ajuste.
pub struct Ordem<'a> {
    /// por que um cofre saiu da lista
    pub motivos: &'a HashMap<String, String>,
    /// quanto dá para sacar dele agora (0 ou None = a corretora não disse: tudo)
    pub limite: &'a dyn Fn(&str) -> Option<f64>,
    /// sair agora, mesmo travado (fechou ou sumiu)
    pub forcar: &'a HashSet<String>,
    pub reequilibrar: bool,
}

struct Saida {
    cofre: String,
    motivo: String,
    voltou: f64,
    comissao: f64,
    parcial: bool,
}

pub fn trava_de(a: &str) -> i64 {
    if a == HLP { TRAVA_HLP } else { TRAVA }
}

fn texto_comissao(com: f64) -> String {
    if com > 0.005 { format!(" (comissão de {})", moeda_br(com)) } else { String::new() }
}

impl Carteira {
    pub fn nova(inicio: i64) -> Self {
        Carteira { caixa: CAPITAL, h: IndexMap::new(), ban: IndexMap::new(), pago: 0.0, curva: Curva::nova(inicio) }
    }

    /// O valor da posição se saísse agora (já sem a comissão).
    pub fn liquido(&self, a: &str, i: Option<f64>) -> f64 {
        let p = &self.h[a];
        let v = p.q * i.unwrap_or(p.i);
        v - p.com * maior(0.0, v - p.custo)
    }

    pub fn valor(&mut self, m: &Mundo) -> f64 {
        for (a, p) in &mut self.h {
            p.i = (m.cota)(a).unwrap_or(p.i);
        }
        self.h.keys().fold(self.caixa, |tot, a| tot + self.liquido(a, None))
    }

    pub fn entrar(&mut self, a: &str, valor: f64, m: &Mundo) -> bool {
        let valor = menor(valor, self.caixa);
        let Some(i) = (m.cota)(a).filter(|i| *i > 0.0 && valor > 0.01) else { return false };
        self.caixa -= valor;
        let com = (m.info)(a).com;
        let p = Posicao {
            q: valor / i,
            custo: valor,
            i,
            com,
            pico: valor,
            ate: m.t + trava_de(a),
            desde: m.t,
            sair: None,
            avisou: None,
            sinal: None,
        };
        self.h.insert(a.into(), p);
        self.curva.operou(0.0);
        true
    }

    /// Saca `fracao` da posição: (o que voltou, a comissão).
    pub fn sair(&mut self, a: &str, i: Option<f64>, fracao: f64) -> (f64, f64) {
        let p = &mut self.h[a];
        p.i = i.unwrap_or(p.i);
        let (v, custo) = (p.q * p.i * fracao, p.custo * fracao);
        let com = p.com * maior(0.0, v - custo);
        if fracao >= 0.999_999 {
            self.h.shift_remove(a);
        } else {
            p.q *= 1.0 - fracao;
            p.custo *= 1.0 - fracao;
            p.pico *= 1.0 - fracao;
        }
        self.caixa += v - com;
        self.pago += com;
        self.curva.operou(com);
        self.curva.fechou(v - com - custo);
        (v - com, com)
    }

    /// Põe mais dinheiro num cofre que já tem (a trava recomeça).
    fn aportar(&mut self, a: &str, valor: f64, m: &Mundo) {
        let valor = menor(valor, self.caixa);
        let Some(i) = (m.cota)(a).filter(|i| *i > 0.0 && valor > 0.01) else { return };
        self.caixa -= valor;
        let p = &mut self.h[a];
        p.q += valor / i;
        p.custo += valor;
        p.pico += valor;
        p.i = i;
        p.ate = p.ate.max(m.t + trava_de(a));
        self.curva.operou(0.0);
    }

    pub fn marcar(&mut self, m: &Mundo) {
        if m.t >= self.curva.t {
            let v = self.valor(m);
            self.curva.marcar(m.t, v);
        }
    }

    pub fn resumo(&self, agora: i64) -> Resumo {
        let trava = self.h.values().map(|p| p.ate).filter(|x| *x > agora).max();
        let extra = json!({"cofres": self.h.len(), "travadoAte": trava, "comissaoPaga": arred(self.pago, 4)});
        Resumo { extra: Some(extra), ..self.curva.resumo() }
    }

    /// Os cofres que ficam (não estão marcados para sair).
    fn ativos(&self) -> Vec<String> {
        self.h.iter().filter(|(_, p)| p.sair.is_none()).map(|(a, _)| a.clone()).collect()
    }

    /// Marca para sair o que deixou a lista (ou foi forçado) e sai do que a trava já deixa.
    fn sair_marcados(
        &mut self,
        vid: &str,
        deseja: &dyn Fn(&str) -> bool,
        m: &Mundo,
        o: &Ordem,
        ev: &mut Option<&mut Eventos>,
    ) -> Vec<Saida> {
        for (a, p) in &mut self.h {
            let motivo = |padrao: &str| Some(o.motivos.get(a).cloned().unwrap_or_else(|| padrao.into()));
            if o.forcar.contains(a) {
                p.sair = motivo("o cofre fechou");
            } else if !deseja(a) && p.sair.is_none() {
                p.sair = motivo("saiu da lista");
            }
        }
        let mut saidas = vec![];
        for a in self.h.keys().cloned().collect::<Vec<_>>() {
            let p = &mut self.h[&a];
            let Some(motivo) = p.sair.clone() else { continue };
            let forcado = o.forcar.contains(&a);
            if !forcado && p.trava(m.t) {
                if p.avisou != Some(true)
                    && let Some(ev) = ev
                {
                    let (nome, ate) = ((m.info)(&a).nome, quando_br(p.ate));
                    ev.add(
                        m.t,
                        "aviso",
                        format!("Quer sair do cofre {nome} ({motivo}), mas o dinheiro fica travado até {ate}."),
                        Some(vid),
                    );
                }
                p.avisou = Some(true);
                continue;
            }
            let i = (m.cota)(&a);
            let v = p.q * i.unwrap_or(p.i);
            let limite = (o.limite)(&a).filter(|l| *l != 0.0 && !forcado && *l < v && v > 0.0);
            let fracao = limite.map_or(1.0, |l| l / v);
            let (voltou, comissao) = self.sair(&a, i, fracao);
            saidas.push(Saida { cofre: a, motivo, voltou, comissao, parcial: fracao < 1.0 });
        }
        saidas
    }

    /// Leva a versão para os `desejados` (em ordem de preferência; `n` vagas): sai do que deixou a lista e entra nos que
    /// faltam com o caixa em partes iguais. Ao `reequilibrar` (a escolha da semana), os novos entram com a parte igual,
    /// tirada dos outros se preciso, e o dinheiro parado vai para os cofres que já tem.
    pub fn ajustar(
        &mut self,
        vid: &str,
        desejados: &[String],
        n: usize,
        m: &Mundo,
        o: &Ordem,
        mut ev: Option<&mut Eventos>,
    ) {
        let saidas = self.sair_marcados(vid, &|a| desejados.iter().any(|d| d == a), m, o, &mut ev);
        let vagas = n.saturating_sub(self.ativos().len());
        self.ban.retain(|_, ate| *ate > m.t);
        let parte_nova = self.valor(m) / n.max(1) as f64;
        let novos: Vec<&String> = desejados
            .iter()
            .filter(|a| {
                let inf = (m.info)(a);
                let barrado = self.h.contains_key(*a) || self.ban.contains_key(*a) || o.forcar.contains(*a);
                !barrado && inf.recebe() && (m.cota)(a).is_some() && inf.cabe(parte_nova)
            })
            .take(vagas)
            .collect();
        let primeira = self.curva.ops == 0;
        let ativos = self.ativos();
        let alvo = o.reequilibrar.then(|| self.valor(m) / (ativos.len() + novos.len()).max(1) as f64);
        let mut tirado = 0.0;
        if let Some(alvo) = alvo.filter(|_| !novos.is_empty()) {
            // o que falta para os novos sai dos cofres que já dá para sacar, em proporção
            let falta = alvo * novos.len() as f64 - self.caixa;
            let livres: Vec<&String> = ativos.iter().filter(|a| !self.h[*a].trava(m.t)).collect();
            let total = soma(livres.iter().map(|a| self.liquido(a, (m.cota)(a))));
            if falta > 1.0 && total > 0.0 {
                let fr = menor(0.95, falta / total);
                for a in livres {
                    tirado += self.sair(a, (m.cota)(a), fr).0;
                }
            }
        }
        let mut entradas: Vec<(String, f64)> = vec![];
        if !novos.is_empty() && self.caixa > 0.01 {
            let igual = self.caixa / novos.len() as f64;
            let parte = alvo.map_or(igual, |x| menor(igual, x));
            for a in novos {
                if self.entrar(a, parte, m) {
                    entradas.push((a.clone(), parte));
                }
            }
        }
        let aportado = if o.reequilibrar { self.usar_o_parado(m, o) } else { 0.0 };
        let Some(ev) = ev else { return };
        eventos_do_ajuste(ev, vid, m, &saidas, &entradas, primeira && entradas.len() > 1);
        if tirado > 1.0 {
            let nomes: Vec<String> = entradas.iter().map(|(a, _)| (m.info)(a).nome).collect();
            let texto = format!(
                "Reequilibrou as partes: tirou {} dos outros cofres para entrar em {}.",
                moeda_br(tirado),
                lista_nomes(&nomes)
            );
            ev.add(m.t, "reequilibrou", texto, Some(vid));
        }
        if aportado > 1.0 {
            ev.add(
                m.t,
                "reequilibrou",
                format!("Pôs {} que estavam parados nos cofres que já tinha.", moeda_br(aportado)),
                Some(vid),
            );
        }
    }

    /// O dinheiro parado (um cofre que fechou sem substituto) vai, em partes iguais, para os cofres que já tem.
    fn usar_o_parado(&mut self, m: &Mundo, o: &Ordem) -> f64 {
        if self.caixa <= maior(1.0, 0.01 * self.valor(m)) {
            return 0.0;
        }
        let mut abertos = self.ativos();
        abertos.retain(|a| {
            let inf = (m.info)(a);
            (m.cota)(a).is_some_and(|c| c != 0.0) && inf.recebe() && !o.forcar.contains(a) && inf.cabe(self.caixa)
        });
        if abertos.is_empty() {
            return 0.0;
        }
        let parte = self.caixa / abertos.len() as f64;
        abertos.iter().fold(0.0, |tot, a| {
            self.aportar(a, parte, m);
            tot + parte
        })
    }

    /// As misturas: leva a versão para os `pesos` (cofre → parte). Ao `reequilibrar`, tira o que passou da parte certa;
    /// o caixa vai para os que estão abaixo dela, em proporção ao que falta.
    pub fn ajustar_pesos(
        &mut self,
        vid: &str,
        pesos: &IndexMap<String, f64>,
        m: &Mundo,
        o: &Ordem,
        mut ev: Option<&mut Eventos>,
    ) {
        let saidas = self.sair_marcados(vid, &|a| pesos.contains_key(a), m, o, &mut ev);
        let total = self.valor(m);
        let entra = |c: &Self, a: &str, w: f64| match c.h.get(a) {
            Some(p) => p.sair.is_none(),
            None => {
                let inf = (m.info)(a);
                let barrado = o.forcar.contains(a) || c.ban.get(a).is_some_and(|ate| *ate > m.t);
                !barrado && inf.recebe() && (m.cota)(a).is_some() && inf.cabe(w * total)
            }
        };
        let mut validos: IndexMap<String, f64> =
            pesos.iter().filter(|(a, w)| entra(self, a, **w)).map(|(a, w)| (a.clone(), *w)).collect();
        let soma_w = soma(validos.values().copied());
        if soma_w <= 0.0 {
            if let Some(ev) = ev.filter(|_| !saidas.is_empty()) {
                eventos_do_ajuste(ev, vid, m, &saidas, &[], false);
            }
            return;
        }
        validos.values_mut().for_each(|w| *w /= soma_w);
        let mut tirado = 0.0;
        if o.reequilibrar {
            for a in self.ativos() {
                let Some(w) = validos.get(&a).filter(|_| !self.h[&a].trava(m.t)) else { continue };
                let (v, alvo) = (self.liquido(&a, (m.cota)(&a)), w * total);
                if v > alvo * 1.02 && v > 1.0 {
                    tirado += self.sair(&a, (m.cota)(&a), menor(0.95, (v - alvo) / v)).0;
                }
            }
        }
        let falta: Vec<(String, f64)> = validos
            .iter()
            .map(|(a, w)| {
                let tem = if self.h.contains_key(a) { self.liquido(a, (m.cota)(a)) } else { 0.0 };
                let f = maior(0.0, w * total - tem);
                (a.clone(), if (m.info)(a).cabe(f) { f } else { 0.0 })
            })
            .collect();
        let soma_falta = soma(falta.iter().map(|x| x.1));
        let (primeira, caixa) = (self.curva.ops == 0, self.caixa);
        let mut entradas = vec![];
        if soma_falta > 0.01 && caixa > 0.01 {
            for (a, f) in falta {
                let valor = f * menor(1.0, caixa / soma_falta);
                if valor <= 0.01 {
                    continue;
                }
                if self.h.contains_key(&a) {
                    self.aportar(&a, valor, m);
                } else if self.entrar(&a, valor, m) {
                    entradas.push((a, valor));
                }
            }
        }
        let Some(ev) = ev else { return };
        if primeira && !entradas.is_empty() {
            let partes: Vec<String> =
                entradas.iter().map(|(a, _)| format!("{} {}", (m.info)(a).nome, pct_br(validos[a], 0))).collect();
            ev.add(m.t, "entrou", format!("Montou a mistura: {}.", partes.join(", ")), Some(vid));
        } else {
            eventos_do_ajuste(ev, vid, m, &saidas, &entradas, false);
        }
        if tirado > 1.0 {
            let texto = format!(
                "Voltou às partes certas: tirou {} de quem passou da parte e pôs em quem ficou abaixo.",
                moeda_br(tirado)
            );
            ev.add(m.t, "reequilibrou", texto, Some(vid));
        }
    }

    /// Atualiza o nosso topo em cada cofre e sai (assim que a trava deixa) do que caiu 15% dele e, com `sinais`, do que
    /// deu um sinal de saída.
    pub fn conferir_sinais(
        &mut self,
        vid: &str,
        m: &Mundo,
        sinais: bool,
        usar_lider: bool,
        mut ev: Option<&mut Eventos>,
    ) {
        for a in self.h.keys().cloned().collect::<Vec<_>>() {
            self.h[&a].i = (m.cota)(&a).unwrap_or(self.h[&a].i);
            let v = self.liquido(&a, None);
            let p = &mut self.h[&a];
            p.pico = maior(p.pico, v);
            if p.sair.is_none() {
                let achado = if p.pico > 0.0 && v <= (1.0 - STOP) * p.pico {
                    Some(("stop", format!("caiu {} do topo", pct_br(1.0 - v / p.pico, 0))))
                } else if sinais {
                    (m.info)(&a).sinal(usar_lider)
                } else {
                    None
                };
                if let Some((codigo, texto)) = achado {
                    (p.sair, p.sinal) = (Some(texto), Some(codigo.into()));
                    self.ban.insert(a.clone(), m.t + CASTIGO);
                }
            }
            let Some(motivo) = p.sair.clone().filter(|_| !p.trava(m.t)) else { continue };
            let codigo = p.sinal.clone().or_else(|| motivo.starts_with("caiu").then(|| "stop".into()));
            let Some(codigo) = codigo else { continue };
            let (voltou, com) = self.sair(&a, None, 1.0);
            if let Some(ev) = &mut ev {
                let texto = format!(
                    "Saiu do cofre {}: {motivo}. Voltaram {}{}.",
                    (m.info)(&a).nome,
                    moeda_br(voltou),
                    texto_comissao(com)
                );
                ev.com_motivo(m.t, "saiu", texto, Some(vid), Some(&codigo));
            }
        }
    }
}

fn eventos_do_ajuste(
    ev: &mut Eventos,
    vid: &str,
    m: &Mundo,
    saidas: &[Saida],
    entradas: &[(String, f64)],
    primeira: bool,
) {
    let nome = |a: &str| (m.info)(a).nome;
    let descrever = |a: &str| {
        let i = (m.info)(a);
        format!(
            "TVL de {}; lucro de {} no mês",
            dinheiro_curto(i.tvl.unwrap_or(0.0)),
            pct_br(i.lucro_mes.unwrap_or(0.0), 1)
        )
    };
    if primeira {
        let nomes: Vec<String> = entradas.iter().map(|(a, _)| nome(a)).collect();
        let texto = format!(
            "Montou a carteira com {} cofres ({}): {} em cada.",
            entradas.len(),
            lista_nomes(&nomes),
            moeda_br(entradas[0].1)
        );
        ev.add(m.t, "entrou", texto, Some(vid));
        return;
    }
    if let ([s], [(b, _)]) = (saidas, entradas)
        && !s.parcial
    {
        let com = if s.comissao > 0.005 { format!(", comissão de {}", moeda_br(s.comissao)) } else { String::new() };
        let texto = format!(
            "Trocou de cofre: saiu de {} ({}; voltaram {}{com}) e entrou em {} ({}).",
            nome(&s.cofre),
            s.motivo,
            moeda_br(s.voltou),
            nome(b),
            descrever(b)
        );
        ev.com_motivo(m.t, "trocou", texto, Some(vid), Some(codigo_motivo(&s.motivo)));
        return;
    }
    for s in saidas {
        let verbo = if s.parcial { "Sacou parte do" } else { "Saiu do" };
        let texto = format!(
            "{verbo} cofre {}: {}. Voltaram {}{}.",
            nome(&s.cofre),
            s.motivo,
            moeda_br(s.voltou),
            texto_comissao(s.comissao)
        );
        ev.com_motivo(m.t, "saiu", texto, Some(vid), Some(codigo_motivo(&s.motivo)));
    }
    for (a, valor) in entradas {
        ev.add(
            m.t,
            "entrou",
            format!("Entrou no cofre {} ({}) com {}.", nome(a), descrever(a), moeda_br(*valor)),
            Some(vid),
        );
    }
}

/// {cofre: parte} de uma mistura: `no_hlp` no HLP e o resto nos `top`, partes iguais.
pub fn pesos_mistura(no_hlp: f64, top: &[String], tem_hlp: bool) -> IndexMap<String, f64> {
    let top: Vec<&String> = top.iter().filter(|a| *a != HLP).collect();
    let hlp = match (tem_hlp, top.is_empty()) {
        (false, _) => 0.0,
        (true, true) => 1.0,
        (true, false) => no_hlp,
    };
    let mut p = IndexMap::new();
    if tem_hlp {
        p.insert(HLP.to_string(), hlp);
    }
    p.extend(
        top.iter()
            .map(|a| ((*a).clone(), if tem_hlp { (1.0 - hlp) / top.len() as f64 } else { 1.0 / top.len() as f64 })),
    );
    p
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tempo::HORA;

    fn info(a: &str) -> Info {
        Info {
            endereco: a.into(),
            nome: a.into(),
            com: if a == HLP { 0.0 } else { 0.1 },
            aceita: true,
            tvl: Some(1e6),
            lucro_mes: Some(0.01),
            ..Default::default()
        }
    }

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|x| x.to_string()).collect()
    }

    fn ordem<'a>(motivos: &'a HashMap<String, String>, forcar: &'a HashSet<String>, reequilibrar: bool) -> Ordem<'a> {
        Ordem { motivos, limite: &|_| None, forcar, reequilibrar }
    }

    /// Ajusta com todas as cotas em `cota`.
    fn ajustar(
        c: &mut Carteira,
        t: i64,
        desejados: &[&str],
        n: usize,
        cota: f64,
        reequilibrar: bool,
        ev: &mut Eventos,
    ) {
        let (motivos, forcar) = (HashMap::new(), HashSet::new());
        let m = Mundo { t, info: &info, cota: &|_| Some(cota) };
        c.ajustar("v", &v(desejados), n, &m, &ordem(&motivos, &forcar, reequilibrar), Some(ev));
    }

    #[test]
    fn a_comissao_sai_so_do_lucro() {
        let mut c = Carteira::nova(0);
        c.entrar("a", 1000.0, &Mundo { t: 0, info: &info, cota: &|_| Some(1.0) });
        assert!((c.valor(&Mundo { t: 0, info: &info, cota: &|_| Some(0.9) }) - 900.0).abs() < 1e-9);
        assert!((c.valor(&Mundo { t: 0, info: &info, cota: &|_| Some(1.2) }) - 1180.0).abs() < 1e-9);
        let (voltou, com) = c.sair("a", Some(1.2), 1.0);
        assert!((voltou - 1180.0).abs() < 1e-9 && (com - 20.0).abs() < 1e-9 && c.curva.ops == 2);
    }

    #[test]
    fn a_trava_segura_e_o_reequilibrio_divide() {
        let (mut c, mut ev) = (Carteira::nova(0), Eventos::default());
        ajustar(&mut c, 0, &["a", "b"], 2, 1.0, false, &mut ev);
        assert!(ev.0[0].texto.contains("Montou a carteira com 2 cofres"));
        ajustar(&mut c, HORA, &["b", "c"], 2, 1.0, false, &mut ev);
        assert!(c.h["a"].sair.is_some() && ev.0[1].texto.contains("travado"));
        ajustar(&mut c, DIA + 1, &["b", "c"], 2, 1.1, false, &mut ev);
        assert!(!c.h.contains_key("a") && (c.h["c"].custo - 545.0).abs() < 1e-9 && ev.0[2].tipo == "trocou");

        let mut c = Carteira::nova(0);
        ajustar(&mut c, 0, &["a", "b"], 3, 1.0, false, &mut ev);
        ajustar(&mut c, 2 * DIA, &["a", "b", "c"], 3, 1.0, true, &mut ev);
        assert!(c.h.values().all(|p| (p.custo - 1000.0 / 3.0).abs() < 1e-6));
        c.caixa += 90.0;
        ajustar(&mut c, 3 * DIA, &["a", "b", "c"], 3, 1.0, true, &mut ev);
        assert!(c.caixa < 1e-9 && ev.0.last().unwrap().texto.contains("parados"));
    }

    #[test]
    fn cofre_fechado_sai_mesmo_travado() {
        let mut c = Carteira::nova(0);
        let (motivos, forcar) = (HashMap::new(), HashSet::from([HLP.to_string()]));
        let m = Mundo { t: 0, info: &info, cota: &|_| Some(1.0) };
        c.entrar(HLP, 1000.0, &m);
        assert_eq!(c.h[HLP].ate, 4 * DIA);
        c.ajustar("hlp", &v(&[HLP]), 1, &m, &ordem(&motivos, &forcar, false), None);
        assert!(c.h.is_empty());
    }

    #[test]
    fn nao_deposita_onde_a_corretora_recusaria() {
        let frio =
            |a: &str| if a == "a" { Info { lf: Some(0.050001), tvl: Some(261_688.0), ..info(a) } } else { info(a) };
        let (motivos, forcar) = (HashMap::new(), HashSet::new());
        let m = Mundo { t: 0, info: &frio, cota: &|_| Some(1.0) };
        let mut c = Carteira::nova(0);
        c.ajustar("v", &v(&["a", "b", "c"]), 2, &m, &ordem(&motivos, &forcar, false), None);
        assert_eq!(c.h.keys().collect::<Vec<_>>(), ["b", "c"]);
        let mut c = Carteira::nova(0);
        let pesos = IndexMap::from([("a".to_string(), 0.5), ("b".to_string(), 0.5)]);
        c.ajustar_pesos("mix50", &pesos, &m, &ordem(&motivos, &forcar, false), None);
        assert!(c.h.len() == 1 && c.caixa < 1e-6);
    }

    #[test]
    fn stop_espera_a_trava() {
        let mut c = Carteira::nova(0);
        c.entrar("a", 1000.0, &Mundo { t: 0, info: &info, cota: &|_| Some(1.0) });
        c.conferir_sinais("top5s", &Mundo { t: HORA, info: &info, cota: &|_| Some(0.8) }, false, true, None);
        assert!(c.h["a"].sair.as_ref().unwrap().starts_with("caiu") && c.ban.contains_key("a"));
        c.conferir_sinais("top5s", &Mundo { t: DIA + 1, info: &info, cota: &|_| Some(0.9) }, false, true, None);
        assert!(c.h.is_empty() && (c.caixa - 900.0).abs() < 1e-9);
    }

    #[test]
    fn misturas() {
        assert_eq!(pesos_mistura(0.5, &v(&["a", "b"]), true).values().copied().collect::<Vec<_>>(), [0.5, 0.25, 0.25]);
        assert_eq!(pesos_mistura(0.5, &[], true).values().copied().collect::<Vec<_>>(), [1.0]);
        assert!(pesos_mistura(0.5, &[], false).is_empty());
    }
}
