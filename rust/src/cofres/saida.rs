//! O `cofres.json` que o app lê (docs/FORMATO.md).

use super::estado::{Item, NaLista};
use super::regra::{CONST_DIAS, CONST_MAIOR_DIA, FICA, SINAL_TVL, ordem_de};
use super::rodada::Rodada;
use super::{
    HLP, IDADE_MIN_DIAS, LISTAS, PARTE_LIDER_MIN, QUEDA_MAX, STOP, TRAVA, TRAVA_HLP, TVL_GRANDE, TVL_MIN, VERSOES,
};
use crate::conta::Resumo;
use crate::num::arred;
use crate::partidas::Contra;
use crate::tempo::DIA;
use indexmap::IndexMap;
use serde_json::{Value, json};

const FRASE: &str = "Você deposita dólares num cofre e ele negocia por você: o HLP, da própria corretora, ou o de um trader, que fica com 10% do lucro.";
const COMO_FUNCIONA: [&str; 7] = [
    "Cada versão começa com US$ 1.000 fictícios. O dinheiro segue o rendimento por cota do cofre (como uma cota de fundo): o que os outros depositam ou sacam não muda o seu resultado.",
    "Toda segunda o robô escolhe os cofres: abertos, aceitando depósito, com pelo menos US$ 100 mil, 30 dias de vida, o líder com 5% ou mais do próprio dinheiro dentro, lucro no mês e desde o início e queda máxima de 30%. Ganha quem rende bem caindo pouco. Um escolhido fica pelo menos 4 semanas.",
    "O valor mostrado já desconta a comissão do líder (10% do lucro, como se você sacasse agora). Depois de entrar, o dinheiro fica travado: 4 dias no HLP e 1 dia nos outros.",
    "Outras escolhas: Constância (os 5 que mais renderam em 90 dias para o quanto oscilaram, sem os que fizeram mais da metade do lucro num dia só) e Só cofres grandes (US$ 1 milhão ou mais). As misturas põem metade ou um quarto no HLP e o resto nos 5 melhores, voltando às partes certas toda segunda.",
    "A versão com sinais sai de um cofre (depois da trava) quando ele cai 15% do topo, quando o líder fica com menos de 5% do cofre, quando o TVL cai 30% em 7 dias ou quando o cofre fecha para depósitos.",
    "Há dois testes no passado. O do período da escolha (otimista) refaz as versões nos últimos 180 dias com os cofres escolhidos hoje, que foram escolhidos justamente por terem ido bem: sai melhor que a realidade. O fora da amostra escolhe toda segunda das últimas 12 semanas só com o que se sabia naquele dia, entre os cofres da lista inteira (também os que fecharam), e mede nas semanas seguintes. Os dois são aproximados.",
    "Cofre × copiar o líder: para os 5 melhores, a mesma quantia copiando no papel as operações que o líder faz no cofre (1×, 1 minuto depois, com taxas e financiamento), sem pagar os 10% de comissão.",
];
const AVISOS: [&str; 7] = [
    "Um cofre pode perder muito num dia só: em março de 2025 (caso JELLY) o HLP herdou posições ruins de uma manipulação de preço. O papel só vê isso depois que acontece.",
    "O líder pode fechar o cofre ou parar de aceitar depósitos a qualquer hora.",
    "Um saque grande pode sair em partes ou com deslize; aqui o depósito é pequeno e sai pelo valor da cota.",
    "Há o risco da própria corretora e da ponte do USDC (Arbitrum), que o papel não mede.",
    "O teste no período da escolha usa os cofres escolhidos hoje (os que quebraram e sumiram não entram) e supõe que a parte do líder e os depósitos eram como hoje: tende a sair melhor que a realidade.",
    "O fora da amostra também é aproximado: só entram os cofres que ainda estão na lista da corretora (os fechados entram; os apagados, não), os abertos pela ordem do TVL de hoje, a parte do líder é a de hoje, o histórico antigo de cada cofre tem poucos pontos e não se sabe quando um cofre fechou para depósitos.",
    "Copiar o líder não é igual a estar no cofre: o líder pode operar em moedas sem preço aqui (outros dex, à vista), as operações chegam com 1 minuto de atraso e o tamanho é proporcional ao patrimônio do cofre.",
];

impl Rodada<'_> {
    pub(super) fn saida(&self, evolucao: Value) -> Value {
        let (agora, cdi) = (self.agora, self.cdi);
        let ano = super::cdi_ano(cdi);
        let metricas = |r: Resumo| r.com_metricas(cdi, ano);
        let sem_fixos = self.fixos.is_empty();
        let mut versoes = vec![];
        for v in VERSOES.iter().filter(|v| v.id != "fixos" || !sem_fixos) {
            let Some(cart) = self.est.versoes.get(v.id) else { continue };
            let historico = self.est.hist.as_ref().and_then(|h| h.versoes.get(v.id)).cloned().map(metricas);
            let partidas = self
                .est
                .partidas
                .as_ref()
                .and_then(|p| p.versoes.get(v.id)?.contra(&Contra::Cdi(cdi, ano), "cdi", "CDI"));
            let mut x = json!({"id": v.id, "nome": v.nome, "frase": v.frase, "alav": 1, "grupo": v.grupo, "risco": v.risco,
                               "aoVivo": metricas(cart.resumo(agora)), "historico": historico,
                               "partidas": partidas});
            if v.id == "fixos" {
                x["fixa"] = json!(true);
                x["risco"] = json!(if self.fixos.len() < 3 { "alto" } else { v.risco });
            }
            versoes.push(x);
        }
        let itens: Vec<Item> = self
            .itens()
            .into_iter()
            .map(|i| Item { ao_vivo: i.ao_vivo.map(metricas), historico: i.historico.map(metricas), ..i })
            .collect();
        let misturas: IndexMap<&str, Value> = VERSOES
            .iter()
            .filter_map(|v| Some((v.id, v.no_hlp?)))
            .map(|(id, w)| (id, json!({"hlp": w, "top5": arred(1.0 - w, 2)})))
            .collect();
        json!({
            "frase": FRASE,
            "comoFunciona": COMO_FUNCIONA,
            "padrao": "top5",
            "versoes": versoes,
            "eventos": self.est.eventos,
            "itens": itens,
            "candidatos": self.est.candidatos,
            "avisos": AVISOS,
            "config": {
                "frequencia": "a cada 6 h",
                "escolha": "toda segunda-feira",
                "regra": {"tvlMin": TVL_MIN, "idadeMinDias": IDADE_MIN_DIAS, "parteLiderMin": PARTE_LIDER_MIN,
                          "quedaMax": QUEDA_MAX, "ficaSemanas": FICA / (7 * DIA), "stop": STOP},
                "sinais": {"stop": STOP, "parteLiderMin": PARTE_LIDER_MIN, "tvlQueda7": SINAL_TVL, "deposito": true},
                "constancia": {"dias": CONST_DIAS, "maiorDiaMax": CONST_MAIOR_DIA},
                "tvlGrande": TVL_GRANDE,
                "misturas": misturas,
                "travaDias": {"hlp": TRAVA_HLP / DIA, "outros": TRAVA / DIA},
                "fixos": self.fixos.len(),
            },
            "passado": self.passado_json(&metricas),
            "lider": self.lider_json(&metricas),
            "evolucao": evolucao,
            "erros": self.erros,
        })
    }

    /// Os cofres acompanhados (o HLP, os fixados, os seguidos e os das listas próprias) e os que saíram.
    fn itens(&self) -> Vec<Item> {
        let e = &self.est;
        let mut ordem: Vec<String> = [HLP.to_string()].into_iter().chain(self.fixos.clone()).collect();
        ordem.extend(ordem_de(&e.seguidos));
        for (id, _) in LISTAS {
            ordem.extend(e.listas.get(id).map(ordem_de).unwrap_or_default());
        }
        let mut out: IndexMap<String, Item> = IndexMap::new();
        for a in ordem {
            let Some(c) = e.cofres.get(&a).filter(|_| !out.contains_key(&a)) else { continue };
            let mut item = c.item(&a, self.agora, self.fixos.contains(&a));
            let nas_listas: Vec<(&str, &NaLista)> =
                LISTAS.iter().filter_map(|(id, _)| Some((*id, e.listas.get(*id)?.get(&a)?))).collect();
            let seguido = e.seguidos.get(&a);
            if let Some(m) =
                seguido.or(nas_listas.first().map(|x| x.1)).and_then(|x| x.motivo.clone()).filter(|m| !m.is_empty())
            {
                item.motivo = m;
            }
            if let Some(s) = seguido {
                item.desde = Some(s.desde);
            }
            let ids = seguido.map(|_| "seguidos").into_iter().chain(nas_listas.iter().map(|x| x.0));
            item.listas = Some(ids.map(Into::into).collect());
            out.insert(a, item);
        }
        for x in e.saidos.iter().rev() {
            out.entry(x.endereco.clone()).or_insert_with(|| x.clone());
        }
        out.into_values().collect()
    }
}
