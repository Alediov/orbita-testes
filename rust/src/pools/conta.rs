//! A conta de uma versão: a liquidez na faixa, as taxas ainda não coletadas e as regras de remontar e reinvestir.

use super::par::{Faixa, GAS_UNIDADES, Medida, Par};
use crate::conta::{Curva, Eventos};
use crate::num::{arred, limitar, maior, pot};
use crate::tempo::{DIA, FUSO, HORA, dia_num, ms_do_dia, ordinal};
use crate::texto::moeda_br;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// No gauge: tirar do stake e pôr de novo (a mais, em cada reposicionamento).
const GAS_STAKE: f64 = 250_000.0;
/// No gauge: coletar o AERO e vender (uma vez por dia).
const GAS_VENDER: f64 = 350_000.0;
/// A taxa e o deslize da venda do AERO.
const CUSTO_VENDA_AERO: f64 = 0.004;
/// Coletar e aumentar a liquidez, contra o gás de um reposicionamento.
const GAS_REINVESTIR: f64 = 0.6;
/// A curva é marcada de 10 em 10 minutos, e no fim de cada pedaço de blocos.
const MARCA: i64 = 10 * 60_000;
const FORA_ESPERA: i64 = HORA;
/// À mão: a hora (Brasília) da olhada do dia e de quantos em quantos dias as taxas voltam para a posição.
const HORA_CONFERIR: i64 = 12;
const REINVESTIR_DIAS: i64 = 7;
/// "Taxas": no máximo 3% da moeda que sobrou é vendida.
const VENDA_MAX: f64 = 0.03;
const TAXAS_REINVESTIR_DIAS: i64 = 15;
/// Fora, mas a menos de meia largura da borda: não mexe.
const PERTO: f64 = 0.5;
/// "Sobra": a borda nova a 0,2% do preço, de propósito fora da faixa.
const FOLGA_SOBRA: f64 = 0.002;
/// As taxas da Krystal: da posição a cada remontagem, e das taxas reinvestidas (uma vez por dia).
const KRYSTAL_REMONTAR: f64 = 0.0001;
const KRYSTAL_REINVESTIR: f64 = 0.02;
const LARGURA_MAX: f64 = 0.5;

/// Quando a faixa é remontada (o porquê de cada regra está em tools/papel/pools.py).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regra {
    /// assim que o preço sai
    Sai,
    /// depois de 1 h fora
    Hora,
    Nunca,
    /// sem pool: metade em cada moeda
    Segurar,
    /// uma olhada por dia
    Dia,
    Espera3,
    Espera7,
    /// fora há 3 dias: do outro lado do preço, só com a moeda que sobrou
    Sobra,
    /// fora há 3 dias: no centro se a perda cabe nas taxas ganhas; senão, vendendo pouco
    Taxas,
    Krystal,
}

impl Regra {
    /// As de quem cuida da pool à mão.
    fn a_mao(self) -> bool {
        matches!(self, Regra::Dia | Regra::Espera3 | Regra::Espera7 | Regra::Sobra | Regra::Taxas)
    }

    pub fn espera_dias(self) -> i64 {
        match self {
            Regra::Espera7 => 7,
            Regra::Espera3 | Regra::Sobra | Regra::Taxas => 3,
            _ => 0,
        }
    }
}

/// A faixa para cada lado do preço.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Largura {
    Cheia,
    Fixa(f64),
    /// tantas vezes a oscilação diária do par
    Oscilacao(f64),
}

impl Largura {
    /// None = a cheia.
    pub fn agora(self, par: &Par, oscilacao: f64) -> Option<f64> {
        match self {
            Largura::Cheia => None,
            Largura::Fixa(v) => Some(v),
            Largura::Oscilacao(n) => Some(limitar(n * maior(0.0, oscilacao), par.largura_min(), LARGURA_MAX)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Versao {
    pub id: String,
    /// sem o prefixo do pool
    pub vid: String,
    pub nome: String,
    pub largura: Largura,
    pub regra: Regra,
    pub risco: &'static str,
    pub frase: String,
    /// em stake no gauge do Aerodrome: ganha AERO, e não as taxas
    pub no_gauge: bool,
}

/// As constantes das regras, que na Evolução são genes.
#[derive(Clone, Copy, Debug)]
pub struct Opcoes {
    pub fora: i64,
    pub espera_dias: i64,
    /// 0 = nunca
    pub reinvestir_dias: i64,
}

impl Opcoes {
    pub fn da(regra: Regra) -> Self {
        let reinvestir_dias = match regra {
            Regra::Krystal => 1,
            Regra::Taxas => TAXAS_REINVESTIR_DIAS,
            _ => REINVESTIR_DIAS,
        };
        Opcoes { fora: FORA_ESPERA, espera_dias: regra.espera_dias(), reinvestir_dias }
    }
}

/// O que se sabe do gauge numa hora.
#[derive(Clone, Copy, Debug)]
pub struct Gauge {
    /// AERO por segundo
    pub por_segundo: f64,
    /// a fração da liquidez ativa em stake
    pub em_stake: f64,
    pub preco: Option<f64>,
}

/// O que vem com cada troca além do preço.
#[derive(Clone, Copy, Debug)]
pub struct Momento {
    pub gas_wei: f64,
    /// a oscilação diária medida no pool
    pub oscilacao: f64,
    /// a liquidez ativa (crua) no trecho
    pub liq: Option<f64>,
    pub gauge: Option<Gauge>,
    /// quantas vezes o preço passou pelo trecho (o caminho resumido da Evolução)
    pub peso: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Acumulado {
    pub taxas: f64,
    pub gas: f64,
    pub repos: f64,
    /// a perda impermanente já realizada (≤ 0)
    pi: f64,
    /// ms dentro da faixa e no total
    pub dentro: f64,
    pub total: f64,
    dia_repos: f64,
    reinv: f64,
    aero: f64,
    #[serde(rename = "aeroUS")]
    aero_us: f64,
    pub krystal: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoEstado {
    pub curva: Curva,
    #[serde(rename = "L", default)]
    l: f64,
    #[serde(default)]
    sa: f64,
    #[serde(default)]
    sb: f64,
    #[serde(default)]
    fx: f64,
    #[serde(default)]
    fy: f64,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    /// as moedas logo depois de pôr, para a perda impermanente
    #[serde(default)]
    dep: Option<(f64, f64)>,
    #[serde(default)]
    pub montada: bool,
    /// desde quando o preço está fora
    #[serde(default)]
    fora: Option<i64>,
    pub t: i64,
    #[serde(default)]
    marca: i64,
    /// o último √P visto
    #[serde(default)]
    s: Option<f64>,
    #[serde(default)]
    pub acc: Acumulado,
    #[serde(default)]
    dia: Option<i64>,
    #[serde(default)]
    aviso_fora: bool,
    /// à mão: o dia da última olhada
    #[serde(default)]
    olhou: Option<i64>,
    /// o dia (na Krystal, o instante) em que pôs as taxas de volta
    #[serde(default)]
    reinvestiu: Option<i64>,
    /// a largura usada na faixa de agora
    #[serde(default)]
    w: Option<f64>,
    /// AERO ganho e ainda não vendido
    #[serde(default)]
    aero: f64,
    /// medida em bitcoin: o preço dele quando a conta começou
    #[serde(default)]
    pref: Option<f64>,
    /// "taxas": o orçamento da perda, as taxas desde a última remontagem
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orc: Option<f64>,
}

impl NoEstado {
    pub fn novo(inicio: i64) -> Self {
        NoEstado {
            curva: Curva::nova(inicio),
            l: 0.0,
            sa: 0.0,
            sb: 0.0,
            fx: 0.0,
            fy: 0.0,
            x: 0.0,
            y: 0.0,
            dep: None,
            montada: false,
            fora: None,
            t: inicio,
            marca: 0,
            s: None,
            acc: Acumulado::default(),
            dia: None,
            aviso_fora: false,
            olhou: None,
            reinvestiu: None,
            w: None,
            aero: 0.0,
            pref: None,
            orc: None,
        }
    }
}

pub struct Conta {
    pub v: Versao,
    opc: Opcoes,
    pub e: NoEstado,
    gauge: Option<Gauge>,
    /// a Evolução marca a curva por fora
    sem_curva: bool,
}

/// A linha do tempo, quando a conta tem uma (o ao vivo).
type Linha<'a> = Option<&'a mut Eventos>;

impl Conta {
    pub fn nova(v: Versao, mut e: NoEstado) -> Self {
        // uma versão que entrou depois das outras foi guardada (até 22/12/2026) com o começo delas
        if let Some(d) = e.curva.serie.keys().min() {
            e.curva.inicio = e.curva.inicio.max(ms_do_dia(ordinal(d)));
        }
        if v.regra == Regra::Taxas {
            e.orc.get_or_insert(0.0);
        }
        Conta { opc: Opcoes::da(v.regra), v, e, gauge: None, sem_curva: false }
    }

    pub fn da_evolucao(v: Versao, opc: Opcoes, inicio: i64) -> Self {
        Conta { opc, v, e: NoEstado::novo(inicio), gauge: None, sem_curva: true }
    }

    fn evento(&self, ev: &mut Linha, t: i64, tipo: &str, texto: String) {
        if let Some(ev) = ev {
            ev.add(t, tipo, texto, Some(&self.v.id));
        }
    }

    fn faixa(&self) -> Faixa {
        Faixa { a: self.e.sa, b: self.e.sb }
    }

    fn por_faixa(&mut self, f: Faixa) {
        (self.e.sa, self.e.sb) = (f.a, f.b);
    }

    pub fn dentro(&self, s: f64) -> bool {
        self.faixa().tem(s)
    }

    /// (token0, token1) da posição sem as taxas.
    fn moedas(&self, s: f64) -> (f64, f64) {
        if self.v.regra == Regra::Segurar { (self.e.x, self.e.y) } else { self.faixa().quantias(self.e.l, s) }
    }

    fn u1(&self, par: &Par, s: f64) -> f64 {
        par.u1(s, self.e.pref)
    }

    /// O patrimônio na unidade da conta (sem o AERO não vendido).
    pub fn valor(&self, par: &Par, s: f64) -> f64 {
        let (x, y) = self.moedas(s);
        ((x + self.e.fx) * (s * s) + y + self.e.fy) * self.u1(par, s)
    }

    /// O valor sem as taxas contra segurar o que foi posto (≤ 0).
    fn perda_impermanente(&self, par: &Par, s: f64) -> f64 {
        let Some((d0, d1)) = self.e.dep.filter(|_| self.v.regra != Regra::Segurar) else { return 0.0 };
        let ((x, y), p) = (self.moedas(s), s * s);
        ((x * p + y) - (d0 * p + d1)) * self.u1(par, s)
    }

    fn gas_t1(&self, par: &Par, m: &Momento, s: f64, t: i64, fracao: f64) -> f64 {
        par.gas_t1(m.gas_wei, s, t, GAS_UNIDADES + if self.v.no_gauge { GAS_STAKE } else { 0.0 }, fracao)
    }

    // ------------------------------------------------------------------ pôr e remontar
    /// Põe a posição em volta de `s` com `x0` e `y0`, trocando o que precisa. Devolve o custo em token1 (a troca, o
    /// deslize e o gás).
    fn por(&mut self, par: &Par, s: f64, (x0, y0): (f64, f64), gas: f64, oscilacao: f64) -> f64 {
        let (p, c) = (s * s, par.custo());
        let v = x0 * p + y0;
        if self.v.regra == Regra::Segurar {
            let alvo = (v - gas) / 2.0;
            let custo = gas + (alvo - x0 * p).abs() * c;
            let sobra = v - custo;
            (self.e.x, self.e.y) = (sobra / 2.0 / p, sobra / 2.0);
            return custo;
        }
        self.e.w = self.v.largura.agora(par, oscilacao);
        let f = self.e.w.map_or_else(|| par.cheia(), |w| par.faixa(s, w));
        self.por_faixa(f);
        let (x1, y1) = f.quantias(1.0, s);
        let u = x1 * p + y1;
        // o custo da troca sai do que vai para a posição, comprando token0 ou vendendo
        let mut l = (v - gas + c * x0 * p) / (u + c * x1 * p);
        if x0 > l * x1 {
            l = (v - gas - c * x0 * p) / (u - c * x1 * p);
        }
        self.e.l = maior(0.0, l);
        (self.e.fx, self.e.fy) = (0.0, 0.0);
        let (x, y) = f.quantias(self.e.l, s);
        self.e.dep = Some((x, y));
        v - (x * p + y)
    }

    fn montar(&mut self, par: &Par, t: i64, s: f64, m: &Momento, ev: &mut Linha) {
        if par.medida == Medida::Btc && self.e.pref.is_none_or(|v| v == 0.0) {
            self.e.pref = Some(par.btc.em(t));
        }
        self.e.curva.inicio = self.e.curva.inicio.max(t); // a conta começa quando põe o dinheiro
        let v = if self.e.curva.ultimo > 0.0 { self.e.curva.ultimo } else { crate::conta::CAPITAL };
        let (gas, u1) = (self.gas_t1(par, m, s, t, 1.0), self.u1(par, s));
        let custo = self.por(par, s, (0.0, v / u1), gas, m.oscilacao);
        self.e.curva.operou(custo * u1);
        self.e.acc.gas += gas * u1;
        self.e.montada = true;
        if ev.is_none() {
            return;
        }
        let (posto, custou, preco) = (moeda_br(v - custo * u1), moeda_br(custo * u1), par.texto_preco(s));
        let texto = if self.v.regra == Regra::Segurar {
            let (base, cot) = (par.nome_base(), par.nome_cot());
            format!("Guardou metade em {base} (a {preco}) e metade em {cot} (custou {custou}).")
        } else if self.v.largura == Largura::Cheia {
            let base = par.nome_base();
            format!("Pôs {posto} no pool na faixa cheia, com o {base} a {preco} (custou {custou}).")
        } else {
            let onde = if self.v.no_gauge { " (no gauge)" } else { "" };
            format!("Pôs {posto} no pool na faixa de {}{onde} (custou {custou}).", self.texto_da_faixa(par))
        };
        self.evento(ev, t, "abriu", texto);
    }

    /// (mínimo, máximo) do preço da base na cotação.
    pub fn precos_da_faixa(&self, par: &Par) -> (f64, f64) {
        let (a, b) = (self.e.sa * self.e.sa, self.e.sb * self.e.sb);
        if par.cot0 { (1.0 / b, 1.0 / a) } else { (a, b) }
    }

    /// "US$ 2.425 a US$ 2.575"
    pub fn texto_da_faixa(&self, par: &Par) -> String {
        let (lo, hi) = self.precos_da_faixa(par);
        format!("{} a {}", par.texto(lo), par.texto(hi))
    }

    fn contar_remontagem(&mut self, custo: f64, gas: f64) {
        self.e.curva.operou(custo);
        self.e.acc.gas += gas;
        self.e.acc.repos += 1.0;
        self.e.acc.dia_repos += 1.0;
    }

    fn reposicionar(&mut self, par: &Par, t: i64, s: f64, m: &Momento) {
        let ((x, y), u1) = (self.moedas(s), self.u1(par, s));
        self.e.acc.pi += self.perda_impermanente(par, s);
        let gas = self.gas_t1(par, m, s, t, 1.0);
        let custo = self.por(par, s, (x + self.e.fx, y + self.e.fy), gas, m.oscilacao);
        self.contar_remontagem(custo * u1, gas * u1);
        self.e.fora = None;
    }

    /// Fora da faixa, mas a menos de meia largura da borda mais próxima.
    fn perto(&self, s: f64) -> bool {
        let Faixa { a, b } = self.faixa();
        if a <= 0.0 || b <= 0.0 {
            return false;
        }
        let meia = pot(b / a, PERTO);
        (s < a && s * meia >= a) || (s > b && s <= b * meia)
    }

    /// O tamanho da faixa de agora, em √P.
    fn tamanho(&self) -> f64 {
        if self.e.sa > 0.0 { self.e.sb / self.e.sa } else { pot(1.05, 0.5) / pot(0.95, 0.5) }
    }

    /// A faixa do mesmo tamanho logo do outro lado do preço, só com a moeda que a posição tem. As taxas da outra
    /// moeda ficam guardadas.
    fn remontar_com_a_sobra(&mut self, par: &Par, t: i64, s: f64, m: &Momento, ev: &mut Linha) {
        let ((x, y), u1, p, tamanho) = (self.moedas(s), self.u1(par, s), s * s, self.tamanho());
        let gas = self.gas_t1(par, m, s, t, 1.0);
        self.e.acc.pi += self.perda_impermanente(par, s);
        let k = pot(1.0 + FOLGA_SOBRA, 0.5);
        if s < self.e.sa {
            let tem = x + self.e.fx - gas / p;
            if tem <= 0.0 {
                return;
            }
            self.e.sa = s * k;
            self.e.sb = self.e.sa * tamanho;
            self.e.l = tem / (1.0 / self.e.sa - 1.0 / self.e.sb);
            self.e.fx = 0.0;
        } else {
            let tem = y + self.e.fy - gas;
            if tem <= 0.0 {
                return;
            }
            self.e.sb = s / k;
            self.e.sa = self.e.sb / tamanho;
            self.e.l = tem / (self.e.sb - self.e.sa);
            self.e.fy = 0.0;
        }
        self.e.dep = Some(self.faixa().quantias(self.e.l, s));
        self.contar_remontagem(gas * u1, gas * u1);
        self.e.fora = Some(t);
        let (dias, faixa) = (self.v.regra.espera_dias(), self.texto_da_faixa(par));
        let texto = format!("Fora havia {dias} dias: remontou sem vender, na faixa de {faixa}, só com o que sobrou.");
        self.evento(ev, t, "reequilibrou", texto);
    }

    /// Se a perda que remontar no centro realiza cabe nas taxas ganhas, remonta no centro; senão, vende no máximo
    /// `VENDA_MAX` da moeda que sobrou e põe a faixa do mesmo tamanho com o preço logo dentro.
    fn remontar_com_as_taxas(&mut self, par: &Par, t: i64, s: f64, m: &Momento, ev: &mut Linha) {
        let perda = maior(0.0, -self.perda_impermanente(par, s));
        let (orcamento, dias) = (self.e.orc.unwrap_or(0.0), self.v.regra.espera_dias());
        if perda <= orcamento {
            self.e.orc = Some(orcamento - perda);
            self.reposicionar(par, t, s, m);
            let (perda, faixa) = (moeda_br(perda), self.texto_da_faixa(par));
            let texto = format!(
                "Fora havia {dias} dias: a perda ({perda}) cabia nas taxas ganhas; remontou no centro, de {faixa}."
            );
            return self.evento(ev, t, "reequilibrou", texto);
        }
        let ((x, y), u1, p, tamanho) = (self.moedas(s), self.u1(par, s), s * s, self.tamanho());
        let c = par.custo();
        let gas = self.gas_t1(par, m, s, t, 1.0);
        self.e.acc.pi += self.perda_impermanente(par, s);
        let (vendido, tem0, tem1);
        if s < self.e.sa {
            let tem = x + self.e.fx - gas / p;
            if tem <= 0.0 {
                return;
            }
            vendido = tem * VENDA_MAX * p;
            (tem0, tem1) = (tem * (1.0 - VENDA_MAX), vendido * (1.0 - c) + self.e.fy);
        } else {
            let tem = y + self.e.fy - gas;
            if tem <= 0.0 {
                return;
            }
            vendido = tem * VENDA_MAX;
            (tem0, tem1) = (vendido / p * (1.0 - c) + self.e.fx, tem * (1.0 - VENDA_MAX));
        }
        // a borda de baixo entre s/tamanho (tudo na moeda 1) e s (tudo na moeda 0), pela parte da moeda 1 no valor
        let alvo = tem1 / (tem0 * p + tem1);
        let (mut lo, mut hi) = (s / tamanho, s);
        for _ in 0..80 {
            let a = (lo + hi) / 2.0;
            let (x1, y1) = Faixa { a, b: a * tamanho }.quantias(1.0, s);
            if y1 / (x1 * p + y1) > alvo {
                lo = a;
            } else {
                hi = a;
            }
        }
        let a = (lo + hi) / 2.0;
        let f = Faixa { a, b: a * tamanho };
        self.por_faixa(f);
        let (x1, y1) = f.quantias(1.0, s);
        let cabe = |tem: f64, um: f64| if um > 0.0 { tem / um } else { f64::INFINITY };
        self.e.l = cabe(tem0, x1).min(cabe(tem1, y1));
        let (d0, d1) = f.quantias(self.e.l, s);
        self.e.dep = Some((d0, d1));
        // o que não coube, por arredondamento, fica guardado com as taxas
        self.e.fx = 0.0;
        self.e.fy = maior(0.0, (tem0 * p + tem1) - (d0 * p + d1));
        self.contar_remontagem((gas + vendido * c) * u1, gas * u1);
        self.e.fora = None;
        let texto = format!(
            "Fora havia {dias} dias: a perda ({}) passava das taxas ganhas ({}); vendeu só {}% e remontou de {}, quase toda na moeda que sobrou.",
            moeda_br(perda),
            moeda_br(orcamento),
            arred(VENDA_MAX * 100.0, 0),
            self.texto_da_faixa(par)
        );
        self.evento(ev, t, "reequilibrou", texto);
    }

    /// O auto rebalance da Krystal: a taxa dela sai das duas moedas antes de remontar.
    fn remontar_na_krystal(&mut self, par: &Par, t: i64, s: f64, m: &Momento) {
        let ((x, y), p) = (self.moedas(s), s * s);
        let v = (x + self.e.fx) * p + y + self.e.fy;
        let k = v * KRYSTAL_REMONTAR;
        if v > 0.0 {
            self.e.fx -= k * ((x + self.e.fx) * p / v) / p;
            self.e.fy -= k * ((y + self.e.fy) / v);
        }
        let taxa = k * self.u1(par, s);
        self.e.acc.krystal += taxa;
        self.e.curva.operou_n(taxa, 0);
        self.reposicionar(par, t, s, m);
    }

    /// Põe as taxas de volta na mesma faixa. À mão, só se pagam 5 vezes o gás; a Krystal reinveste na hora marcada,
    /// pague ou não, e fica com a parte dela.
    fn reinvestir(&mut self, par: &Par, t: i64, s: f64, m: &Momento) -> bool {
        let p = s * s;
        let mut v = self.e.fx * p + self.e.fy;
        let gas = self.gas_t1(par, m, s, t, GAS_REINVESTIR);
        let krystal = self.v.regra == Regra::Krystal;
        if v <= 0.0 || (v < 5.0 * gas && !krystal) {
            return false;
        }
        if krystal {
            let k = v * KRYSTAL_REINVESTIR;
            let taxa = k * self.u1(par, s);
            self.e.acc.krystal += taxa;
            self.e.fx *= 1.0 - KRYSTAL_REINVESTIR;
            self.e.fy *= 1.0 - KRYSTAL_REINVESTIR;
            self.e.curva.operou_n(taxa, 0);
            v -= k;
        }
        let f = self.faixa();
        let (x1, y1) = f.quantias(1.0, s);
        let u = x1 * p + y1;
        if u <= 0.0 {
            return false;
        }
        let l = (v - gas) / u;
        let l = maior(0.0, (v - gas - par.custo() * (self.e.fx * p - l * x1 * p).abs()) / u);
        let (x, y) = f.quantias(l, s);
        self.e.l += l;
        (self.e.fx, self.e.fy) = (0.0, 0.0);
        self.e.dep = self.e.dep.map(|(d0, d1)| (d0 + x, d1 + y));
        let u1 = self.u1(par, s);
        self.e.curva.operou((v - (x * p + y)) * u1);
        self.e.acc.gas += gas * u1;
        self.e.acc.reinv += 1.0;
        true
    }

    /// À mão: a olhada do dia, na 1ª troca depois do meio-dia.
    fn olhar(&mut self, par: &Par, t: i64, s: f64, m: &Momento, ev: &mut Linha) {
        let hoje = dia_num(t);
        if self.e.olhou == Some(hoje) || (t + FUSO).rem_euclid(DIA) < HORA_CONFERIR * HORA {
            return;
        }
        self.e.olhou = Some(hoje);
        if !self.dentro(s) {
            let desde = *self.e.fora.get_or_insert(t);
            let esperou = t - desde >= self.opc.espera_dias * DIA;
            match self.v.regra {
                Regra::Dia => self.reposicionar(par, t, s, m),
                _ if !esperou => {}
                Regra::Sobra => self.remontar_com_a_sobra(par, t, s, m, ev),
                _ if self.perto(s) => {}
                Regra::Taxas => self.remontar_com_as_taxas(par, t, s, m, ev),
                _ => self.reposicionar(par, t, s, m),
            }
        }
        let ultima = *self.e.reinvestiu.get_or_insert(hoje);
        let cada = self.opc.reinvestir_dias;
        if cada > 0 && hoje - ultima >= cada {
            if self.reinvestir(par, t, s, m) {
                let quais = if self.v.regra == Regra::Taxas { "dos 15 dias" } else { "da semana" };
                let ganhos = moeda_br(self.e.acc.taxas);
                let texto = format!("Pôs de volta na posição as taxas {quais} (até agora {ganhos} ganhos no total).");
                self.evento(ev, t, "reequilibrou", texto);
            }
            self.e.reinvestiu = Some(hoje);
        }
    }

    /// No gauge: vende o AERO do dia, se pagar 5 vezes o gás.
    fn vender_aero(&mut self, par: &Par, t: i64, s: f64, m: &Momento) {
        let Some(preco) = self.gauge.and_then(|g| g.preco).filter(|p| *p != 0.0) else { return };
        if self.e.aero <= 0.0 {
            return;
        }
        let vale = self.e.aero * preco;
        let usd = vale * (1.0 - CUSTO_VENDA_AERO);
        let gas = par.gas_usd(m.gas_wei, s, t, GAS_VENDER);
        if usd < 5.0 * gas {
            return;
        }
        let em_t1 = maior(1e-18, par.usd_t1(s, t));
        let t1 = (usd - gas) / em_t1;
        self.e.fy += t1;
        let u1 = self.u1(par, s);
        self.e.acc.aero_us += t1 * u1;
        self.e.acc.gas += gas / em_t1 * u1;
        self.e.curva.operou((vale * CUSTO_VENDA_AERO + gas) / em_t1 * u1);
        self.e.aero = 0.0;
    }

    // ------------------------------------------------------------------ cada troca
    /// Uma troca levou o preço de `s0` (None no começo e depois de um pulo de blocos) a `s`.
    pub fn troca(&mut self, par: &Par, t: i64, s0: Option<f64>, s: f64, m: &Momento, mut ev: Linha) {
        self.gauge = m.gauge.or(self.gauge);
        if !self.e.montada {
            self.montar(par, t, s, m, &mut ev);
            if self.v.regra.a_mao() {
                self.e.olhou = Some(dia_num(t)); // pôr a posição conta como a olhada do dia
            }
            (self.e.t, self.e.s, self.e.marca) = (t, Some(s), t);
            let v = self.valor(par, s);
            return self.e.curva.marcar(t, v);
        }
        let hoje = dia_num(t);
        if self.e.dia.is_some_and(|d| d != hoje) {
            self.fechar_dia(par, t, s, m, &mut ev);
        }
        self.e.dia = Some(hoje);
        if self.v.regra != Regra::Segurar {
            self.ganhar(par, t, s0, s, m);
            self.conferir_a_faixa(par, t, s, m, &mut ev);
        }
        (self.e.t, self.e.s) = (t, Some(s));
        if !self.sem_curva && t.div_euclid(MARCA) != self.e.marca.div_euclid(MARCA) {
            self.e.marca = t;
            let v = self.valor(par, s);
            self.e.curva.marcar(t, v);
        }
    }

    /// O que a posição ganhou desde a troca anterior: o AERO pelo tempo ou a taxa pelo trecho.
    fn ganhar(&mut self, par: &Par, t: i64, s0: Option<f64>, s: f64, m: &Momento) {
        let Some(s0) = s0 else { return }; // num pulo de blocos, não se sabe se ficou dentro
        let ms = (t - self.e.t).max(0) as f64;
        self.e.acc.total += ms;
        if self.e.s.is_some_and(|x| self.dentro(x)) {
            self.e.acc.dentro += ms;
            let liq = m.liq.filter(|l| *l != 0.0 && self.v.no_gauge && ms > 0.0);
            if let (Some(g), Some(liq)) = (m.gauge, liq) {
                let nossa = self.e.l * par.escala_l;
                let ativa = g.em_stake * liq + nossa;
                if ativa > 0.0 && g.por_segundo > 0.0 {
                    let ganho = g.por_segundo * ms / 1000.0 * nossa / ativa;
                    self.e.aero += ganho;
                    self.e.acc.aero += ganho;
                }
            }
        }
        if self.v.no_gauge {
            return;
        }
        let (fx, fy) = self.faixa().taxa_no_trecho(self.e.l, s0, s, par.taxa());
        if fx == 0.0 && fy == 0.0 {
            return;
        }
        let k = (1.0 - par.parte_gauge()) * m.peso;
        let (fx, fy) = (fx * k, fy * k);
        self.e.fx += fx;
        self.e.fy += fy;
        let ganho = (fx * (s * s) + fy) * self.u1(par, s);
        self.e.acc.taxas += ganho;
        self.e.orc = self.e.orc.map(|o| o + ganho);
    }

    fn conferir_a_faixa(&mut self, par: &Par, t: i64, s: f64, m: &Momento, ev: &mut Linha) {
        if self.dentro(s) {
            self.e.fora = None;
            if std::mem::take(&mut self.e.aviso_fora) && self.v.regra == Regra::Nunca {
                let (base, preco) = (par.nome_base(), par.texto_preco(s));
                let texto = format!("O {base} voltou à faixa ({preco}): voltou a ganhar a taxa.");
                self.evento(ev, t, "entrou", texto);
            }
        } else {
            let fora = t - *self.e.fora.get_or_insert(t);
            match self.v.regra {
                Regra::Sai => self.reposicionar(par, t, s, m),
                Regra::Hora if fora >= self.opc.fora => self.reposicionar(par, t, s, m),
                Regra::Krystal if fora >= self.opc.fora => self.remontar_na_krystal(par, t, s, m),
                Regra::Nunca if fora >= FORA_ESPERA && !self.e.aviso_fora && self.v.largura != Largura::Cheia => {
                    self.e.aviso_fora = true;
                    let (base, preco) = (par.nome_base(), par.texto_preco(s));
                    let (lado, moeda) = if par.preco_base(s) > self.precos_da_faixa(par).1 {
                        ("acima", par.nome_cot())
                    } else {
                        ("abaixo", base)
                    };
                    let texto = format!(
                        "O {base} ficou {lado} da faixa por 1 hora ({preco}): a posição parou de ganhar e está toda em {moeda}."
                    );
                    self.evento(ev, t, "saiu", texto);
                }
                _ => {}
            }
        }
        if self.v.regra.a_mao() {
            self.olhar(par, t, s, m, ev);
        }
        if self.v.regra == Regra::Krystal {
            let ultima = *self.e.reinvestiu.get_or_insert(t);
            if self.opc.reinvestir_dias > 0 && t - ultima >= self.opc.reinvestir_dias * DIA {
                self.reinvestir(par, t, s, m);
                self.e.reinvestiu = Some(t);
            }
        }
    }

    fn fechar_dia(&mut self, par: &Par, t: i64, s: f64, m: &Momento, ev: &mut Linha) {
        if self.v.no_gauge {
            self.vender_aero(par, t, s, m);
        }
        let n = std::mem::take(&mut self.e.acc.dia_repos) as i64;
        if n == 0 || ev.is_none() {
            return;
        }
        let ganho = if self.v.no_gauge {
            format!("já ganhou {} em AERO vendido", moeda_br(self.e.acc.aero_us))
        } else {
            format!("já ganhou {} de taxa", moeda_br(self.e.acc.taxas))
        };
        let (vezes, dia, perda) = (if n == 1 { "vez" } else { "vezes" }, super::dia_br(t - 1), moeda_br(self.e.acc.pi));
        let texto =
            format!("Reposicionou {n} {vezes} em {dia}: {ganho} e a perda impermanente realizada soma {perda}.");
        self.evento(ev, t - 1, "reequilibrou", texto);
    }

    /// No fim de um pedaço de blocos: a curva até `t` (o preço continua o da última troca) e os números do app.
    pub fn fechar(&mut self, par: &Par, t: i64) {
        if let Some(s) = self.e.s.filter(|_| self.e.montada) {
            let v = self.valor(par, s);
            self.e.curva.marcar(t.max(self.e.t), v);
            self.resumir(par, s);
        }
    }

    fn resumir(&mut self, par: &Par, s: f64) {
        let ((x, y), p, u1) = (self.moedas(s), s * s, self.u1(par, s));
        let (no0, no1) = ((x + self.e.fx) * p * u1, (y + self.e.fy) * u1);
        let (na_base, na_cotacao) = if par.cot0 { (no1, no0) } else { (no0, no1) };
        let casas = |v: f64| {
            if par.em_btc() {
                8
            } else if v < 10.0 {
                6
            } else {
                2
            }
        };
        let (acc, preco) = (&self.e.acc, par.preco_base(s));
        let mut e = json!({"taxasGanhas": arred(acc.taxas, 4), "gasPago": arred(acc.gas, 4),
            "reposicoes": acc.repos as i64, "reinvestimentos": acc.reinv as i64, "preco": arred(preco, casas(preco)),
            "naBase": arred(na_base, 2), "naCotacao": arred(na_cotacao, 2)});
        if self.v.regra == Regra::Krystal {
            e["taxaKrystal"] = json!(arred(acc.krystal, 4));
        }
        if par.legado {
            e["precoEth"] = json!(arred(p, 2));
            e["noEther"] = json!(arred(no0, 2));
            e["noDolar"] = json!(arred(no1, 2));
        }
        if self.v.regra != Regra::Segurar {
            e["perdaImp"] = json!(arred(acc.pi + self.perda_impermanente(par, s), 4));
            e["dentro"] = json!(self.dentro(s));
            e["dentroFrac"] = json!((acc.total > 0.0).then(|| arred(acc.dentro / acc.total, 4)));
            if self.v.largura != Largura::Cheia {
                let (lo, hi) = self.precos_da_faixa(par);
                e["faixa"] = json!([arred(lo, casas(hi)), arred(hi, casas(hi))]);
            }
            if let (Largura::Oscilacao(_), Some(w)) = (self.v.largura, self.e.w) {
                e["largura"] = json!(arred(w, 6));
            }
        }
        if self.v.no_gauge {
            let preco = self.gauge.and_then(|g| g.preco).unwrap_or(0.0);
            e["aeroGanho"] = json!(arred(acc.aero, 4));
            e["aeroVendido"] = json!(arred(acc.aero_us, 4));
            e["aeroParado"] = json!(arred(self.e.aero * preco, 4));
        }
        if let (Medida::Btc, Some(pref)) = (par.medida, self.e.pref) {
            e["precoRef"] = json!(arred(pref, 2));
            e["emDolar"] = json!(arred(self.valor(par, s) / pref * par.btc.em(self.e.t), 2));
        }
        self.e.curva.extra = e.as_object().cloned().unwrap_or_default();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const T0: i64 = 1_793_707_200_000; // 03/11/2026, 9h em Brasília
    const MIN: i64 = 60_000;

    fn versao(regra: Regra, largura: Largura) -> Versao {
        let texto = || "x".to_string();
        Versao { id: texto(), vid: texto(), nome: texto(), largura, regra, risco: "", frase: texto(), no_gauge: false }
    }

    fn momento() -> Momento {
        Momento { gas_wei: 0.0, oscilacao: 0.03, liq: None, gauge: None, peso: 1.0 }
    }

    /// Uma troca por minuto pelos preços, a partir do 1º.
    fn pelos_precos(c: &mut Conta, precos: impl IntoIterator<Item = f64>) -> i64 {
        let (par, mut antes, mut t) = (Par::de_sempre(), c.e.s, c.e.t);
        for p in precos {
            t += MIN;
            c.troca(&par, t, antes, p.sqrt(), &momento(), None);
            antes = Some(p.sqrt());
        }
        t
    }

    #[test]
    fn ganha_no_vai_e_vem_e_perde_na_queda() {
        let mut c = Conta::nova(versao(Regra::Hora, Largura::Fixa(0.03)), NoEstado::novo(T0));
        pelos_precos(&mut c, (0..300).map(|k| if k % 2 == 0 { 2500.0 } else { 2510.0 }));
        assert!(c.e.acc.taxas > 5.0 && c.e.acc.repos == 0.0);
        pelos_precos(&mut c, std::iter::repeat_n(2300.0, 70));
        assert_eq!((c.e.acc.repos, c.e.fora), (1.0, None));
        assert!(c.e.acc.pi < 0.0 && c.dentro(2300f64.sqrt()));
    }

    #[test]
    fn o_pulo_nao_conta_como_dentro() {
        let mut c = Conta::nova(versao(Regra::Nunca, Largura::Fixa(0.03)), NoEstado::novo(T0));
        let t = pelos_precos(&mut c, [2500.0, 2501.0, 2502.0]);
        let antes = c.e.acc.total;
        c.troca(&Par::de_sempre(), t + 20 * DIA, None, 50.0, &momento(), None);
        assert_eq!((c.e.acc.total, c.e.acc.dentro), (antes, antes));
    }

    #[test]
    fn a_versao_nova_comeca_no_dia_dela() {
        let mut e = NoEstado::novo(T0);
        e.curva.serie.insert("2026-11-23".into(), 1000.0);
        let c = Conta::nova(versao(Regra::Krystal, Largura::Fixa(0.1)), e);
        assert_eq!(crate::tempo::dia_de(c.e.curva.inicio), "2026-11-23");
    }

    #[test]
    fn com_a_sobra_nao_vende() {
        let mut c = Conta::nova(versao(Regra::Sobra, Largura::Fixa(0.05)), NoEstado::novo(T0));
        pelos_precos(&mut c, std::iter::once(2500.0).chain(std::iter::repeat_n(2200.0, 5 * 24 * 60)));
        assert_eq!(c.e.acc.repos, 1.0);
        let (x, y) = c.moedas(2200f64.sqrt());
        assert!(x > 0.0 && y == 0.0 && c.e.sa > 2200f64.sqrt());
    }
}
