//! Uma rodada dos Cofres: lê os cofres, anda a cota de cada um, escolhe (toda segunda) e leva cada versão até agora.

use super::carteira::{Carteira, Mundo, Ordem, pesos_mistura};
use super::dados::{Detalhe, Linha, Pontos, encadear, existe, janela, serie_cota, tvl_queda7, valor_em};
use super::estado::{Acompanhado, Estado, Item, Saiu};
use super::regra::{Info, codigo_motivo, medidas, ordem_de};
use super::{COMISSAO_PADRAO, HIST_A_CADA, HLP, LISTAS, VERSOES, simulacao};
use crate::conta::{CAPITAL, Cdi, Curva, Eventos};
use crate::fonte::{Erro, Fonte, Relogio, Resposta};
use crate::num::{arred, maior};
use crate::sim::dono;
use crate::tempo::{DIA, dia_num, quando_br, segunda_feira};
use crate::texto::curto;
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

const MAX_SAIDOS: usize = 10;

/// O que uma rodada recebe.
pub struct Entrada<'a> {
    pub estado: Estado,
    pub agora: i64,
    /// mercado de mentira: a evolução roda com uma população pequena
    pub exemplo: bool,
    pub cdi: &'a Cdi,
    /// os endereços que ele fixou (config/cofres-fixos.json)
    pub fixos: Vec<String>,
}

/// O que ela devolve.
pub struct Resultado {
    /// O `cofres.json`, sem os campos comuns a todas as formas (nome, agora, rodada…).
    pub saida: Value,
    pub estado: Estado,
    pub log: Vec<String>,
}

pub(super) struct Rodada<'a> {
    pub est: Estado,
    pub agora: i64,
    pub exemplo: bool,
    pub cdi: &'a Cdi,
    pub fixos: Vec<String>,
    pub fonte: &'a mut dyn Fonte,
    pub relogio: &'a mut dyn Relogio,
    pub log: Vec<String>,
    pub erros: Vec<String>,
    pub ev: Eventos,
    /// o `vaultDetails` dos cofres lidos nesta rodada
    pub dets: IndexMap<String, Value>,
    /// a cota de cada acompanhado: o ponto da rodada anterior e os novos
    pub pts: HashMap<String, Pontos>,
    /// por que cada cofre está saindo
    pub motivos: HashMap<String, String>,
    /// a lista da corretora (~14 MB): baixada no máximo uma vez por rodada
    lista: Option<IndexMap<String, Linha>>,
}

pub fn rodar(entrada: Entrada, fonte: &mut dyn Fonte, relogio: &mut dyn Relogio) -> Resposta<Resultado> {
    let Entrada { mut estado, agora, exemplo, cdi, fixos } = entrada;
    let ev = Eventos(std::mem::take(&mut estado.eventos));
    let mut r = Rodada {
        est: estado,
        agora,
        exemplo,
        cdi,
        fixos,
        fonte,
        relogio,
        log: vec![],
        erros: vec![],
        ev,
        dets: IndexMap::new(),
        pts: HashMap::new(),
        motivos: HashMap::new(),
        lista: None,
    };
    let saida = r.rodar()?;
    Ok(Resultado { saida, estado: r.est, log: r.log })
}

/// O que se sabe de um acompanhado agora.
pub(super) fn info_de(cofres: &IndexMap<String, Acompanhado>, a: &str) -> Info {
    let Some(c) = cofres.get(a) else {
        return Info { endereco: a.into(), nome: curto(a), com: COMISSAO_PADRAO, ..Default::default() };
    };
    Info {
        endereco: a.into(),
        nome: c.nome.clone(),
        com: c.com,
        aceita: c.aceita,
        fechado: c.fechado,
        tvl: c.tvl,
        lucro_mes: c.lucro_mes,
        lf: c.lf,
        tvl_queda7: c.tvl_queda7,
    }
}

impl Rodada<'_> {
    pub fn nota(&mut self, texto: impl Into<String>) {
        self.log.push(texto.into());
    }

    /// A lista da corretora.
    pub fn linhas(&mut self) -> Resposta<&IndexMap<String, Linha>> {
        if self.lista.is_none() {
            let linhas: IndexMap<String, Linha> =
                self.fonte.cofres()?.iter().filter_map(Linha::ler).map(|l| (l.endereco.clone(), l)).collect();
            if linhas.is_empty() {
                return Err(Erro("a lista de cofres veio vazia".into()));
            }
            self.lista = Some(linhas);
        }
        Ok(self.lista.as_ref().unwrap_or_else(|| unreachable!("acabou de ser lida")))
    }

    pub fn nome_de(&self, a: &str) -> String {
        self.est.cofres.get(a).map_or_else(|| curto(a), |c| c.nome.clone())
    }

    fn rodar(&mut self) -> Resposta<Value> {
        let primeira_vez = self.est.versoes.is_empty();
        let antes = std::mem::replace(&mut self.est.fixos, self.fixos.clone());
        for a in antes.iter().filter(|a| !self.fixos.contains(a)) {
            self.ev.add(
                self.agora,
                "aviso",
                format!("Você tirou o cofre {} dos fixados.", self.nome_de(a)),
                Some("fixos"),
            );
            self.est.motivo_saida.entry(a.clone()).or_insert_with(|| "você tirou dos fixados".into());
        }
        self.ler_acompanhados()?;
        self.andar_cotas();
        for a in [HLP.to_string()].into_iter().chain(self.fixos.clone()) {
            if !self.est.cofres.contains_key(&a) && self.dets.contains_key(&a) {
                let motivo = if a == HLP { "o cofre da própria corretora" } else { "você fixou" };
                self.acompanhar(&a, motivo.into());
            }
        }
        for a in self.fixos.iter().filter(|a| !antes.contains(a) && !primeira_vez) {
            self.ev.add(self.agora, "aviso", format!("Você fixou o cofre {}.", self.nome_de(a)), Some("fixos"));
        }
        let escolheu = self.escolher_se_for_a_hora(primeira_vez)?;
        self.tirar_os_que_acabaram();
        let ordem = ordem_de(&self.est.seguidos);
        self.andar_versoes(&ordem, escolheu, antes != self.fixos);
        self.largar_os_sem_uso();
        self.historico_dos_itens();

        // nas sobras de tempo; um erro aqui não derruba a rodada
        let cinco = &ordem[..ordem.len().min(5)];
        if let Err(e) = self.avancar_lider(cinco) {
            self.erros.push(format!("cofre × líder: {e}"));
            self.nota(format!("  cofre × líder: {e}"));
        }
        if let Err(e) = self.avancar_passado() {
            self.erros.push(format!("fora da amostra: {e}"));
            self.nota(format!("  fora da amostra: {e}"));
        }
        let evolucao = self.avancar_evolucao().unwrap_or_else(|e| {
            self.erros.push(format!("evolução: {e}"));
            self.nota(format!("  evolução: {e}"));
            Value::Null
        });
        self.jogar_partidas();
        self.est.eventos = std::mem::take(&mut self.ev).em_ordem();
        if escolheu {
            let melhor = self.est.semana_alvo.as_ref().map_or("-".into(), |a| self.nome_de(a));
            self.nota(format!("  escolha: {} seguidos; melhor da semana: {melhor}", self.est.seguidos.len()));
        }
        Ok(self.saida(evolucao))
    }

    /// O `vaultDetails` dos acompanhados, dos fixados e do HLP.
    fn ler_acompanhados(&mut self) -> Resposta<()> {
        let mut quais: BTreeSet<String> = self.est.cofres.keys().chain(&self.fixos).cloned().collect();
        quais.insert(HLP.into());
        let mut falhou = 0;
        for a in &quais {
            match self.fonte.cofre(a) {
                Err(e) => {
                    falhou += 1;
                    self.erros.push(format!("vaultDetails {}: {e}", curto(a)));
                }
                Ok(d) if existe(&d) => {
                    self.dets.insert(a.clone(), d);
                }
                Ok(_) => match self.est.cofres.get_mut(a) {
                    Some(c) if c.sumiu.is_none() => {
                        c.sumiu = Some(self.agora);
                        self.nota(format!("  cofre {} sumiu da API", curto(a)));
                    }
                    Some(_) => {}
                    None => self.erros.push(format!("cofre fixado {} não existe na API", curto(a))),
                },
            }
        }
        if falhou == quais.len() {
            return Err(Erro(format!("vaultDetails falhou em todos os {falhou} cofres")));
        }
        Ok(())
    }

    /// Os números e a cota de cada acompanhado andam até agora, e a conta própria dele também.
    fn andar_cotas(&mut self) {
        for (a, d) in &self.dets {
            let Some(c) = self.est.cofres.get_mut(a) else { continue }; // novo: entra depois
            let inf = Detalhe::ler(d, None);
            c.atualizar(d, &inf, self.agora);
            let semana: Pontos = janela(d, "week").iter().map(|p| (p.t, p.patrimonio)).collect();
            c.tvl_queda7 = tvl_queda7(&semana, self.agora);
            c.lider = dono(&d["leader"]);
            c.sumiu = None;
            let (mut novos, mut coberto) = (vec![], false);
            for nome in ["week", "month", "allTime"] {
                let jan = janela(d, nome);
                if jan.is_empty() {
                    continue;
                }
                let lacuna;
                (novos, lacuna) = encadear(&jan, c.t, c.i);
                if !lacuna {
                    coberto = true;
                    if nome != "week" {
                        self.log.push(format!(
                            "  {}: a semana não cobre desde a última rodada; usou a janela {nome}",
                            c.nome
                        ));
                    }
                    break;
                }
            }
            if !coberto && !novos.is_empty() {
                self.log.push(format!(
                    "  {}: nenhuma janela cobre desde {}; o trecho sem dados fica sem retorno",
                    c.nome,
                    quando_br(c.t)
                ));
            }
            let mut pts = vec![(c.t, c.i)];
            pts.extend(&novos);
            if let Some(&(t, i)) = novos.last() {
                (c.t, c.i) = (t, i);
            }
            for (t, i) in novos {
                if t > c.curva.t {
                    let v = c.q * i;
                    c.curva.marcar(t, v - c.com * maior(0.0, v - CAPITAL));
                }
            }
            self.pts.insert(a.clone(), pts);
        }
    }

    /// Começa a acompanhar um cofre (já lido nesta rodada): a cota dele nasce agora.
    pub fn acompanhar(&mut self, a: &str, motivo: String) {
        let Some(d) = self.dets.get(a) else { return };
        let inf = Detalhe::ler(d, self.lista.as_ref().and_then(|l| l.get(a)));
        let mut c = Acompanhado::novo(&inf, motivo, self.agora);
        c.atualizar(d, &inf, self.agora);
        self.est.cofres.insert(a.into(), c);
        self.pts.insert(a.into(), vec![(self.agora, 1.0)]);
    }

    /// A escolha é na 1ª rodada de cada semana. As listas próprias nascem fora da segunda, uma vez.
    fn escolher_se_for_a_hora(&mut self, primeira_vez: bool) -> Resposta<bool> {
        let semana = |ms: i64| segunda_feira(dia_num(ms));
        let nova = primeira_vez || self.est.selecao_em.is_none_or(|t| semana(self.agora) != semana(t));
        if !nova && LISTAS.iter().all(|(id, _)| self.est.listas.contains_key(*id)) {
            return Ok(false);
        }
        match self.escolher(nova) {
            Ok(()) => Ok(nova),
            Err(e) if primeira_vez => Err(e),
            Err(e) => {
                self.erros.push(format!("escolha: {e}"));
                self.nota(format!("  escolha adiada: {e}"));
                Ok(false)
            }
        }
    }

    /// Os seguidos e os das listas que fecharam ou sumiram saem já.
    fn tirar_os_que_acabaram(&mut self) {
        let acabaram: IndexMap<String, &str> =
            self.est.cofres.iter().filter_map(|(a, c)| Some((a.clone(), c.motivo_acabou()?))).collect();
        for a in self.est.seguidos.keys().cloned().collect::<Vec<_>>() {
            if let Some(m) = acabaram.get(&a) {
                self.motivos.insert(a.clone(), (*m).into());
                self.sair_dos_seguidos(&a, m);
            }
        }
        for (id, _) in LISTAS {
            let Some(l) = self.est.listas.get_mut(id) else { continue };
            for a in l.keys().filter(|a| acabaram.contains_key(*a)) {
                self.motivos.insert(a.clone(), acabaram[a].into());
            }
            l.retain(|a, _| !acabaram.contains_key(a));
        }
        for (a, m) in acabaram {
            let m = if m.contains("sumiu") { "o cofre sumiu da corretora (saída pelo último valor)" } else { m };
            self.motivos.entry(a).or_insert_with(|| m.into());
        }
    }

    pub fn sair_dos_seguidos(&mut self, a: &str, motivo: &str) {
        if self.est.seguidos.shift_remove(a).is_none() {
            return;
        }
        self.est.motivo_saida.insert(a.into(), motivo.into());
        self.guardar_saido(a, motivo);
        let texto = format!("O cofre {} saiu da lista dos seguidos: {motivo}.", self.nome_de(a));
        self.ev.com_motivo(self.agora, "saiu", texto, None, Some(codigo_motivo(motivo)));
    }

    fn guardar_saido(&mut self, a: &str, motivo: &str) {
        let Some(c) = self.est.cofres.get(a) else { return };
        let item = Item { saiu: Some(Saiu { em: self.agora, motivo: motivo.into() }), ..c.item(a, self.agora, false) };
        let l = &mut self.est.saidos;
        l.retain(|x| x.endereco != a);
        l.push(item);
        l.drain(..l.len().saturating_sub(MAX_SAIDOS));
    }

    /// As versões andam pelos pontos novos da cota e se ajustam agora.
    fn andar_versoes(&mut self, ordem: &[String], escolheu: bool, mudou_os_fixos: bool) {
        let agora = self.agora;
        let Estado { cofres, versoes, listas, semana_alvo, .. } = &mut self.est;
        let (cofres, pts, ev) = (&*cofres, &self.pts, &mut self.ev);
        let info = |a: &str| info_de(cofres, a);
        let cota_agora = |a: &str| cofres.get(a).map(|c| c.i);
        let cota_em = |a: &str, t: i64| match pts.get(a) {
            Some(p) => valor_em(p, t).or(Some(p[0].1)),
            None => cota_agora(a),
        };
        let forcar: HashSet<String> =
            cofres.iter().filter(|(_, c)| c.motivo_acabou().is_some()).map(|(a, _)| a.clone()).collect();
        let da_lista = |id: &str| listas.get(id).map(ordem_de).unwrap_or_default();
        let agora_mesmo = Mundo { t: agora, info: &info, cota: &cota_agora };
        for v in &VERSOES {
            if v.id == "fixos" && self.fixos.is_empty() && !versoes.contains_key(v.id) {
                continue;
            }
            let cart = versoes.entry(v.id.into()).or_insert_with(|| Carteira::nova(agora));
            let da_conta = cart.curva.t;
            let novos = cart.h.keys().filter_map(|a| pts.get(a)).flat_map(|p| &p[1..]).map(|p| p.0);
            let tempos: BTreeSet<i64> = novos.filter(|t| *t > da_conta && *t <= agora).collect();
            let confere = matches!(v.id, "top5s" | "sinais");
            for t in tempos {
                let m = Mundo { t, info: &info, cota: &|a| cota_em(a, t) };
                if confere {
                    cart.conferir_sinais(v.id, &m, false, true, Some(ev)); // os sinais: só agora
                }
                cart.marcar(&m);
            }
            let mut motivos = self.motivos.clone();
            let padrao = match v.id {
                "semana" => Some("deixou de ser o melhor da semana"),
                "fixos" => Some("você tirou dos fixados"),
                _ => None,
            };
            if let Some(m) = padrao {
                for a in cart.h.keys() {
                    motivos.entry(a.clone()).or_insert_with(|| m.into());
                }
            }
            if confere {
                cart.conferir_sinais(v.id, &agora_mesmo, v.id == "sinais", true, Some(ev));
            }
            let limite = |a: &str| cofres.get(a).and_then(|c| c.max_saque);
            let mut o = Ordem { motivos: &motivos, limite: &limite, forcar: &forcar, reequilibrar: escolheu };
            if let Some(parte) = v.no_hlp {
                o.reequilibrar |= cart.curva.ops == 0;
                let pesos = pesos_mistura(parte, &ordem[..ordem.len().min(5)], true);
                cart.ajustar_pesos(v.id, &pesos, &agora_mesmo, &o, Some(ev));
            } else {
                o.reequilibrar |= v.id == "fixos" && mudou_os_fixos;
                let desejo = match v.id {
                    "hlp" => vec![HLP.to_string()],
                    "semana" => semana_alvo.iter().cloned().collect(),
                    "fixos" => self.fixos.clone(),
                    "constancia" | "grandes" => da_lista(v.id),
                    _ => ordem.to_vec(),
                };
                let n = if v.n == 0 { self.fixos.len() } else { v.n };
                cart.ajustar(v.id, &desejo, n, &agora_mesmo, &o, Some(ev));
            }
            cart.marcar(&agora_mesmo);
        }
    }

    /// Os cofres que ninguém mais usa deixam de ser acompanhados.
    fn largar_os_sem_uso(&mut self) {
        let e = &self.est;
        let mut usados: HashSet<String> = e.seguidos.keys().chain(&self.fixos).chain(&e.semana_alvo).cloned().collect();
        usados.insert(HLP.into());
        usados.extend(e.versoes.values().flat_map(|v| v.h.keys()).cloned());
        usados.extend(e.listas.values().flat_map(|l| l.keys()).cloned());
        let fora: Vec<String> = e.cofres.keys().filter(|a| !usados.contains(*a)).cloned().collect();
        for a in fora {
            let motivo = self.est.motivo_saida.get(&a).or(self.motivos.get(&a)).cloned();
            self.guardar_saido(&a, &motivo.unwrap_or_else(|| "saiu da lista".into()));
            self.est.cofres.shift_remove(&a);
        }
        let Estado { motivo_saida, cofres, .. } = &mut self.est;
        motivo_saida.retain(|a, _| cofres.contains_key(a));
    }

    /// O teste no passado de cada item, a cada 7 dias.
    fn historico_dos_itens(&mut self) {
        for (a, c) in &mut self.est.cofres {
            let Some(d) = self.dets.get(a) else { continue };
            if c.hist.is_none() || self.agora - c.hist_em.unwrap_or(0) >= HIST_A_CADA {
                c.hist = simulacao::historico_item(d, self.agora, c.com);
                c.hist_em = Some(self.agora);
            }
        }
    }
}

impl Acompanhado {
    fn novo(inf: &Detalhe, motivo: String, agora: i64) -> Self {
        let mut curva = Curva::nova(agora);
        curva.marcar(agora, CAPITAL);
        curva.operou(0.0);
        Acompanhado {
            t: agora,
            i: 1.0,
            q: CAPITAL,
            desde: agora,
            nome: String::new(),
            com: inf.com,
            lf: None,
            aceita: true,
            fechado: false,
            tvl: None,
            apr: None,
            max_saque: None,
            seguidores: None,
            filho_hlp: false,
            criado: inf.criado,
            lucro_mes: None,
            lucro_total: None,
            pior_queda: None,
            motivo: Some(motivo),
            curva,
            tvl_queda7: None,
            lider: None,
            sumiu: None,
            hist: None,
            hist_em: None,
        }
    }

    /// Os números de agora, do `vaultDetails`.
    fn atualizar(&mut self, d: &Value, inf: &Detalhe, agora: i64) {
        self.nome = inf.nome.clone();
        (self.com, self.lf, self.aceita, self.fechado) = (inf.com, Some(inf.lf), inf.aceita, inf.fechado);
        (self.tvl, self.apr, self.max_saque) = (Some(inf.tvl), Some(inf.apr), inf.max_saque);
        (self.seguidores, self.filho_hlp) = (inf.seguidores, inf.filho_hlp);
        let (s, av) = serie_cota(d);
        let m = medidas(&s, &av, inf.criado, agora, Some(inf.tvl));
        self.lucro_mes = m.map(|m| m.lucro_mes);
        self.lucro_total = m.map(|m| m.lucro_total);
        self.pior_queda = m.map(|m| m.pior_queda);
    }

    /// O cofre na lista de itens do app.
    pub(super) fn item(&self, a: &str, agora: i64, fixo: bool) -> Item {
        Item {
            endereco: a.into(),
            nome: self.nome.clone(),
            tvl: arred(self.tvl.unwrap_or(0.0), 2),
            apr: self.apr,
            idade_dias: self.criado.filter(|c| *c != 0).map(|c| (agora - c) / DIA),
            comissao: Some(self.com),
            seguidores_max: None,
            seguidores: self.seguidores,
            fixo,
            motivo: self.motivo.clone().unwrap_or_default(),
            desde: Some(self.desde),
            ao_vivo: Some(self.curva.resumo()),
            historico: self.hist.clone(),
            saiu: None,
            listas: None,
        }
    }
}
