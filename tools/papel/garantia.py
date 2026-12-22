"""BTC de garantia no Aave e o empréstimo numa pool de ETH, NO PAPEL (ideia do Órbita 1.0, vídeo do Canal do Marinho
ava0lOIC8qY; montada a pedido do Alediov em 08/12/2026). Roda dentro do Looping (`looping.py`): as versões entram na
mesma saída, no grupo "BTC de garantia + pool".

A ideia do vídeo: pôr bitcoin de garantia no Aave, pegar uns 30% do valor em dólar emprestado e pôr esse dólar numa pool
de ETH/USDG na rede Robinhood (Crystal Finance), que anunciava de 22% a 300% ao ano. O papel faz o mesmo onde há dados
públicos e grátis:

- **Garantia**: cbBTC (o bitcoin da Coinbase) no Aave v3 da Base, com o juro do depósito do dia e o limite de
  liquidação e o bônus da reserva (getReserveData, pelo looping); o preço pelas velas do BTC da Hyperliquid.
- **Dívida**: USDC no mesmo Aave, com o juro do empréstimo do dia (`bor:USDC`).
- **Pool**: a pool de WETH/USDC da Base com mais dinheiro na DefiLlama, como faixa cheia (o par ether × dólar, a
  matemática do produto constante: o valor anda com a raiz do preço do ether), com a taxa do dia (`apyBase`, sem as
  recompensas) posta de volta na posição. A pool da Robinhood não tem dados públicos: a Base fica no lugar dela
  (aviso na saída). Sem a taxa da pool, usa `POOL_APR_PADRAO` e avisa.

Liquidação pela regra do Aave v3 (metade da dívida, ou toda abaixo de 0,95, com o bônus para o liquidante), conferida
pela MÍNIMA de cada vela do bitcoin. A versão com defesa tira da pool e paga a dívida quando o empréstimo passa de
`DEFESA_LTV` do valor da garantia, voltando a `LTV_ALVO`. Régua: "Só BTC no Aave" (o bitcoin parado rendendo o depósito).
Montar e desmontar pagam a troca, o deslize e o gás de `looping.py`.
"""
from __future__ import annotations

import math

import rede
from conta import CAPITAL, DIA, Curva, dia_de, moeda_br, num_br, pct_br

ANO_MS = 365 * DIA
LTV_ALVO = 0.30            # o vídeo: ~30% da garantia em dólar emprestado
DEFESA_LTV = 0.45          # com defesa: passou disso, tira da pool e paga a dívida até LTV_ALVO
POOL_APR_PADRAO = 0.10     # a taxa da pool se a DefiLlama não responder (conservadora; o vídeo falava em 22% a 300%)
POOL_REFAZER = 12 * 3_600_000
POOL_LISTA_REFAZER = 7 * DIA
PARAMS_BTC = {"lt": 0.78, "bonus": 0.075}   # se o getReserveData do cbBTC não vier
FECHAMENTO_PARCIAL, HF_TODA = 0.5, 0.95
GRUPO = "BTC de garantia + pool"

# (id, nome, tipo, ltv, defesa, risco, frase)
VERSOES = [
    ("btcPool", "BTC de garantia, 30% na pool", "btcpool", LTV_ALVO, None, "alto",
     "Põe o bitcoin de garantia no Aave, pega 30% do valor em dólar emprestado e põe o dólar numa pool de ether × "
     "dólar. Ganha o depósito do bitcoin e a taxa da pool, paga o juro do dólar; liquidada se o bitcoin cair uns 60%."),
    ("btcPoolDef", "BTC de garantia, 30% na pool, com defesa", "btcpool", LTV_ALVO, DEFESA_LTV, "alto",
     "O mesmo, mas quando a dívida passa de 45% da garantia (o bitcoin caiu ou o ether derrubou a pool) tira da pool, "
     "paga a dívida e volta a 30%."),
    ("btc1", "Só BTC no Aave", "btc", 0.0, None, "alto",
     "Régua: só compra bitcoin e deixa de garantia no Aave, sem empréstimo. Mostra quanto das outras é só o bitcoin."),
]
ACC = ("dep", "juro", "pool", "il", "troca", "desl", "gas", "liq", "defesas")
AVISOS = [
    "A pool do vídeo (ETH/USDG na rede Robinhood, Crystal Finance) não tem dados públicos e grátis: o papel usa a pool "
    "de WETH/USDC da Base com mais dinheiro, em faixa cheia. Faixas estreitas pagam mais taxa e perdem mais quando o "
    "preço sai delas (ver a forma Pools).",
    "As taxas de 22% a 300% ao ano anunciadas no vídeo costumam vir de recompensas em moedas novas do próprio protocolo, "
    "que caem rápido; o papel conta só a taxa das trocas.",
    "São dois riscos de preço juntos: o bitcoin cair leva à liquidação da garantia, e o ether cair (ou subir muito) "
    "tira valor da pool, que é quem paga a dívida.",
]


def _f(x, padrao=None):
    try:
        v = float(x)
        return v if math.isfinite(v) else padrao
    except (TypeError, ValueError):
        return padrao


def _cresce(taxa, ms):
    return (1 + max(-0.99, taxa)) ** (ms / ANO_MS)


def grupo_de(cfg):
    return "Referência" if cfg[2] == "btc" else GRUPO


def contra_de(cfg):
    return "cdi" if cfg[2] == "btc" else "btc1"


class Conta:
    """`a` = bitcoin de garantia, `b` = dívida em dólar, `L` = a liquidez da pool de faixa cheia (valor = 2·L·√preço do
    ether). Mede em dólar."""

    def __init__(self, cfg, inicio, params, estado=None):
        self.id, self.nome, self.tipo, self.ltv, self.defesa, self.risco, self.frase = cfg
        e = estado or {}
        self.curva = Curva.de_json(e.get("curva")) or Curva(inicio=inicio)
        self.a, self.b, self.L = float(e.get("a", 0.0)), float(e.get("b", 0.0)), float(e.get("L", 0.0))
        self.montada = bool(e.get("montada"))
        self.t = int(e.get("t") or inicio)
        self.pb, self.pe = e.get("pb"), e.get("pe")
        acc = e.get("acc") or {}
        self.acc = {k: float(acc.get(k, 0.0)) for k in ACC}
        p = (params or {}).get("cbBTC") or {}
        self.lt = _f(p.get("lt"), PARAMS_BTC["lt"]) or PARAMS_BTC["lt"]
        self.bonus = _f(p.get("bonus"), PARAMS_BTC["bonus"])
        self.novo = not estado

    def para_json(self):
        return {"curva": self.curva.para_json(), "a": self.a, "b": self.b, "L": self.L, "montada": self.montada,
                "t": self.t, "pb": self.pb, "pe": self.pe, "acc": self.acc}

    def _ev(self, ev, t, tipo, texto):
        if ev is not None:
            ev.add(t, tipo, texto, self.id)

    def pool_us(self, pe):
        return 2 * self.L * math.sqrt(pe) if self.L > 0 and pe else 0.0

    def valor(self, pb, pe):
        return self.a * pb + self.pool_us(pe) - self.b

    def saude(self, pb):
        return self.a * pb * self.lt / self.b if self.b > 1e-9 else None

    def preco_liquidacao(self):
        return self.b / (self.a * self.lt) if self.b > 1e-9 and self.a > 0 else None

    def _custos(self, troca_us, gas=True):
        import looping as LP
        tr, de = troca_us * LP.TAXA_TROCA, troca_us * LP.DESLIZE
        g = LP.GAS_US if gas else 0.0
        self.acc["troca"] += tr
        self.acc["desl"] += de
        self.acc["gas"] += g
        return tr + de + g

    def montar(self, t, pb, pe, ev):
        E = self.curva.ultimo if self.curva.ultimo > 0 else CAPITAL
        custo = self._custos(E)
        self.a = (E - custo) / pb
        if self.tipo == "btcpool":
            self.b = self.ltv * self.a * pb
            c2 = self._custos(self.b / 2)            # metade do dólar vira ether para a pool
            self.L = (self.b - c2) / (2 * math.sqrt(pe))
            custo += c2
            hf = self.saude(pb)
            self._ev(ev, t, "abriu", f"Pôs {moeda_br(self.a * pb)} em bitcoin de garantia no Aave, pegou "
                                     f"{moeda_br(self.b)} em dólar e pôs na pool de ether × dólar (fator de saúde "
                                     f"{num_br(hf, 2) if hf else '—'}; custou {moeda_br(custo)}).")
        else:
            self._ev(ev, t, "abriu", f"Comprou {moeda_br(self.a * pb)} em bitcoin e deixou de garantia no Aave, sem "
                                     f"empréstimo (custou {moeda_br(custo)}).")
        self.curva.operou(custo, 1)
        self.montada = True

    def _liquidar(self, t, pbmin, ev):
        n = 0
        while self.b > 1e-9 and self.a > 0 and n < 20:
            hf = self.saude(pbmin)
            if hf is None or hf >= 1:
                break
            # o liquidante age no preço em que o fator chega a 1, como no looping
            pl = max(pbmin, self.preco_liquidacao())
            parte = self.b if self.saude(pl) < HF_TODA else self.b * FECHAMENTO_PARCIAL
            tomado = min(self.a, parte * (1 + self.bonus) / pl)
            pago = tomado * pl / (1 + self.bonus)
            multa = tomado * pl - pago
            self.a -= tomado
            self.b = max(0.0, self.b - pago)
            self.acc["liq"] += multa
            self.curva.liquidou(t, "BTC", multa)
            self._ev(ev, t, "liquidou", f"O bitcoin caiu a {moeda_br(pl, 0)}: o Aave vendeu {num_br(tomado, 5)} BTC "
                                        f"da garantia para pagar {moeda_br(pago)} da dívida (multa de {moeda_br(multa)}).")
            n += 1

    def _defender(self, t, pb, pe, ev):
        if not self.defesa or self.b <= 1e-9 or self.a <= 0:
            return
        if self.b / (self.a * pb) <= self.defesa:
            return
        alvo = self.ltv * self.a * pb
        tirar = min(self.pool_us(pe), self.b - alvo)
        if tirar <= 0:
            return
        custo = self._custos(tirar / 2)          # a metade em ether volta a dólar
        self.L -= tirar / (2 * math.sqrt(pe))
        self.L = max(0.0, self.L)
        self.b = max(0.0, self.b - (tirar - custo))
        self.acc["defesas"] += 1
        self.curva.operou(custo, 1)
        self._ev(ev, t, "reequilibrou", f"A dívida passou de {round(self.defesa * 100)}% da garantia: tirou "
                                        f"{moeda_br(tirar)} da pool e pagou a dívida (custou {moeda_br(custo)}).")

    def passo(self, t, dt_ms, pb, pbmin, pe, tx, ev=None, apr=None):
        """O período que termina em `t`: bitcoin fechando em `pb` (mínima `pbmin`), ether em `pe`, a taxa da pool `apr`
        (ao ano; None = POOL_APR_PADRAO)."""
        self.t = t
        if pb:
            self.pb = pb
        if pe:
            self.pe = pe
        pb, pe = self.pb, self.pe
        if not pb or not pe:
            return
        if not self.montada:
            self.montar(t, pb, pe, ev)
            self.curva.marcar(t, self.valor(pb, pe))
            self._extra(pb, pe, tx, t, apr)
            return
        a0, b0 = self.a, self.b
        self.a *= _cresce(tx.taxa("sup:cbBTC", t - 1), dt_ms)
        self.b *= _cresce(tx.taxa("bor:USDC", t - 1), dt_ms)
        self.acc["dep"] += (self.a - a0) * pb
        self.acc["juro"] += self.b - b0
        if self.L > 0:
            v0 = self.pool_us(pe)
            self.L *= _cresce(POOL_APR_PADRAO if apr is None else apr, dt_ms)
            self.acc["pool"] += self.pool_us(pe) - v0
        self._liquidar(t, pbmin or pb, ev)
        self._defender(t, pb, pe, ev)
        self.curva.marcar(t, self.valor(pbmin or pb, pe))
        self.curva.marcar(t, self.valor(pb, pe))
        self._extra(pb, pe, tx, t, apr)

    def _extra(self, pb, pe, tx, t, apr):
        hf = self.saude(pb)
        pl = self.preco_liquidacao()
        self.curva.extra = {
            "hf": round(hf, 4) if hf is not None else None, "garantia": "cbBTC", "divida": "USDC" if self.b > 0 else None,
            "precoLiquidacao": round(pl, 2) if pl else None, "precoBtc": round(pb, 2), "precoEth": round(pe, 2),
            "emprestado": round(self.b / (self.a * pb), 4) if self.a > 0 and pb else None,
            "naPool": round(self.pool_us(pe), 2), "taxaPool": round(POOL_APR_PADRAO if apr is None else apr, 5),
            "taxaPoolFonte": "padrão" if apr is None else "DefiLlama",
            "porDentro": {k: round(v, 4) for k, v in self.acc.items()},
        }


# ---------------------------------------------------------------------------------------------------- dados
def ler_pool(ctx, est, log, erros, agora):
    """A taxa ao ano da pool de WETH/USDC da Base com mais dinheiro na DefiLlama: {"serie": {dia: taxa}, "taxa", "info"}
    (a lista de pools a cada 7 dias, a série a cada 12 h; na falha, fica a anterior e `motivo` diz o porquê)."""
    import looping as LP
    g = est.setdefault("poolEth", {})
    if g.get("serie") is not None and agora - int(g.get("em") or 0) < POOL_REFAZER:
        return g
    llama = rede.fonte_de(ctx, "llama")
    try:
        info = g.get("info") or {}
        if not info.get("pool") or agora - int(info.get("em") or 0) >= POOL_LISTA_REFAZER:
            r = llama.llama("/pools") or {}
            cands = [x for x in r.get("data") or [] if isinstance(x, dict) and str(x.get("chain", "")).lower() == "base"
                     and str(x.get("symbol", "")).upper().replace("WETH", "ETH") in ("ETH-USDC", "USDC-ETH")
                     and _f(x.get("tvlUsd"), 0) > 0 and _f(x.get("apyBase")) is not None]
            if not cands:
                raise rede.Erro("DefiLlama: nenhuma pool de WETH/USDC na Base")
            m = max(cands, key=lambda x: _f(x.get("tvlUsd"), 0))
            info = {"pool": m.get("pool"), "projeto": m.get("project"), "tvl": _f(m.get("tvlUsd")),
                    "apyBase": _f(m.get("apyBase")), "meta": m.get("poolMeta"), "em": agora}
        serie = LP._chart_llama(llama, info["pool"])
        taxa = LP.taxa_llama(serie, info)
        g.update({"serie": serie or g.get("serie") or {}, "taxa": taxa, "info": info, "em": agora, "motivo": None})
    except LP.ERROS + (TypeError, ValueError, KeyError, AttributeError) as e:
        erros.append(f"pool de ether (DefiLlama): {e}")
        log(f"  looping: pool de ether (DefiLlama): {e}; usando {pct_br(POOL_APR_PADRAO)} ao ano")
        g["motivo"] = str(e)[:200]
        g["em"] = agora
        g.setdefault("serie", {})
    return g


def apr_do_dia(pool, t):
    """A taxa da pool no dia (UTC) do período que termina em `t` (a do último dia conhecido; None = sem dado)."""
    import looping as LP
    s = (pool or {}).get("serie") or {}
    if not s:
        return (pool or {}).get("taxa")
    d = LP.dia_utc(t - 1)
    if d in s:
        return s[d]
    antes = [x for x in s if x <= d]
    return s[max(antes)] if antes else s[min(s)]


def velas_btc(cli, intervalo, ini, fim, erros):
    """[(t do fim da vela, fechamento, mínima)] do bitcoin na Hyperliquid."""
    import looping as LP
    passo = 3_600_000 if intervalo == "1h" else DIA
    out = []
    try:
        for c in cli.velas("BTC", intervalo, ini, fim):
            fe, mi = _f(c.get("c")), _f(c.get("l"))
            if fe:
                out.append((int(c["t"]) + passo, fe, mi or fe))
    except LP.ERROS as e:
        erros.append(f"velas {intervalo} do bitcoin: {e}")
    return sorted(out)


def ao_vivo(vivo, cfgs, horarias_btc, horarias_eth, fim, tx, params, ev, pool, erros, log):
    """Anda as contas até `fim` (as velas do bitcoin e do ether da mesma hora)."""
    eth = {t: p for t, p, _ in horarias_eth}
    for cfg in cfgs:
        vid = cfg[0]
        try:
            c = Conta(cfg, fim, params, vivo.get(vid))
            if c.novo:
                ult = [x for x in horarias_btc if x[0] <= fim and x[0] in eth]
                if ult:
                    t, p, _ = ult[-1]
                    c.passo(fim, 0, p, p, eth[t], tx, ev, apr_do_dia(pool, fim))
            else:
                for t, p, mi in horarias_btc:
                    if c.t < t <= fim and t in eth:
                        c.passo(t, t - c.t, p, mi, eth[t], tx, ev, apr_do_dia(pool, t))
            vivo[vid] = c.para_json()
        except Exception as e:  # noqa: BLE001
            erros.append(f"{vid} ao vivo: {e}")
            log(f"  looping: {vid} ao vivo: {e}")


def teste_no_passado(diarias_btc, diarias_eth, tx, params, pool, inicio=None):
    out = {}
    eth = {t: p for t, p, _ in diarias_eth}
    janela = [x for x in diarias_btc if (inicio is None or x[0] >= inicio) and x[0] in eth]
    if len(janela) < 3:
        return out
    ini = janela[0][0]
    for cfg in VERSOES:
        c = Conta(cfg, ini, params)
        ant = None
        for t, p, mi in janela:
            c.passo(t, DIA if ant else 0, p, mi, eth[t], tx, apr=apr_do_dia(pool, t))
            ant = t
        nota = ("Aproximado: juros do Aave pela média de cada dia, o bitcoin e o ether pelas velas de 1 dia (a "
                "liquidação confere a mínima do dia) e a pool pela taxa de cada dia da DefiLlama, em faixa cheia.")
        out[cfg[0]] = c.curva.resumo(de=dia_de(ini), ate=dia_de(janela[-1][0]), aproximado=True, nota=nota)
    return out


def versao_saida(cfg, e, h, pool):
    vid, nome, tipo, ltv, defesa, risco, frase = cfg
    v = {"id": vid, "nome": nome, "frase": frase, "risco": risco, "alav": round(1 + ltv, 2), "grupo": grupo_de(cfg),
         "medida": "dolar", "contra": contra_de(cfg), "aoVivo": Curva.de_json(e["curva"]).resumo() if e else None,
         "historico": h}
    if tipo == "btcpool":
        info = (pool or {}).get("info") or {}
        v["pool"] = {"projeto": info.get("projeto"), "tvl": info.get("tvl"), "taxa": (pool or {}).get("taxa"),
                     "fonte": "DefiLlama" if (pool or {}).get("serie") else "padrão", "motivo": (pool or {}).get("motivo")}
    return v
