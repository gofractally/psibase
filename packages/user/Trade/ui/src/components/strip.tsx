// The market's strip: its price (large), what the candle of the chosen
// interval says (last trade, change, high, low, volume), what is in the
// pool, and the spread of the orders. Everything here is from what the
// page already holds (the pool by `poolChanged`, the candles the price
// chart reads and folds, the book's best levels): nothing is asked for it.
import type { Trade } from "@/hooks/use-trade";
import { useStorePart } from "@/hooks/use-trade";
import { INTERVAL_WORDS } from "@/lib/candles";
import { amountWords, priceWords } from "@/lib/num";
import { shareWords } from "@/lib/pool";
import type { Store } from "@/lib/store";

import { percentWords, spreadOf } from "./book";

/** A market's name by its two tokens as far as they are known to this page ("PSI / USD"), else by its number. */
export const marketName = (store: Store, id: number): string => {
    const m = store.markets.get(id);
    if (!m) return id ? `Market ${id}` : "";
    const [base, quote] = [store.tokens.get(m.base), store.tokens.get(m.quote)];
    return base && quote ? `${base.label} / ${quote.label}` : `Market ${id}`;
};

/**
 * How the tokens of every listed market are written, asked of the plugin for those not known yet (for an account it
 * asks the wallet, once a token; a visitor is told the number). Asked when a list of all markets is opened, never at load.
 */
export const learnTokens = async (trade: Trade): Promise<void> => {
    const { store, plugin } = trade;
    const ids = new Set<number>();
    for (const m of store.markets.values()) for (const id of [m.base, m.quote]) if (!store.tokens.has(id)) ids.add(id);
    if (ids.size === 0) return;
    for (const id of ids) {
        try {
            store.tokens.set(id, await plugin.call("token", { id }));
        } catch {
            // (A token nobody names is shown by its market's number.)
        }
    }
    store.setMarkets([]);
};

export const MarketPicker = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.markets);
    const { store } = trade;
    if (store.markets.size < 2) return <span className="trade-market">{marketName(store, store.marketId)}</span>;
    return (
        <select id="market" className="trade-market" value={store.marketId} onPointerDown={() => void learnTokens(trade)} onFocus={() => void learnTokens(trade)} onChange={(e) => trade.open(Number(e.target.value))} aria-label="Market">
            {[...store.markets.keys()].map((id) => (
                <option key={id} value={id}>
                    {marketName(store, id)}
                </option>
            ))}
        </select>
    );
};

export const MarketStrip = ({ trade, onPool }: { trade: Trade; onPool?: () => void }) => {
    useStorePart(trade.store, (d) => d.pool || d.candles || d.funds || d.levelsMoved[0] || d.levelsMoved[1]);
    const { store } = trade;
    const m = store.market();
    if (!m) return null;
    const base = store.tokens.get(m.base);
    const quote = store.tokens.get(m.quote);
    const [pb, pq] = [base?.precision ?? 0, quote?.precision ?? 0];
    const unit = 10 ** (pb - pq);
    const price = Number(m.pool_base) > 0 ? (Number(m.pool_quote) / Number(m.pool_base)) * unit : 0;
    // The newest candle of the interval the price chart shows.
    const series = store.series;
    const candle = series && series.state === "ready" && series.rows.length > 0 ? series.rows[series.rows.length - 1] : null;
    const interval = series ? (INTERVAL_WORDS[series.interval] ?? "") : "";
    const change = candle && candle.o > 0 ? ((candle.c - candle.o) / candle.o) * 100 : 0;
    const { spread, percent } = spreadOf(store);
    const mine = BigInt(store.shares.get(m.id) ?? "0");
    return (
        <section className="trade-card trade-strip" id="pool" aria-label="The market">
            <div className="trade-strip-main">
                <div className="trade-label">Price</div>
                <div className="trade-big" id="pool-price">
                    {priceWords(price)} <small>{quote?.label}</small>
                </div>
            </div>
            <div data-figure="last">
                <div className="trade-label">Last trade</div>
                <div id="strip-last">{candle ? priceWords(candle.c * unit) : "—"}</div>
            </div>
            <div data-figure="change">
                <div className="trade-label">Change · {interval || "—"}</div>
                <div id="strip-change" className={candle ? (change >= 0 ? "trade-up" : "trade-down") : ""}>
                    {candle ? `${change >= 0 ? "+" : "−"}${percentWords(Math.abs(change))}` : "—"}
                </div>
            </div>
            <div data-figure="range">
                <div className="trade-label">High · low · {interval || "—"}</div>
                <div id="strip-range">{candle ? `${priceWords(candle.h * unit)} · ${priceWords(candle.l * unit)}` : "—"}</div>
            </div>
            <div data-figure="volume">
                <div className="trade-label">Volume · {interval || "—"}</div>
                <div id="strip-volume">{candle ? `${amountWords(`${candle.volumeBase}`, pb)} ${base?.label ?? ""}` : "—"}</div>
            </div>
            <div>
                <div className="trade-label">In the pool</div>
                <div id="pool-reserves">
                    {amountWords(m.pool_base, pb)} {base?.label} · {amountWords(m.pool_quote, pq)} {quote?.label}
                </div>
            </div>
            <div>
                <div className="trade-label">Spread of the orders</div>
                <div id="strip-spread">{spread > 0 ? `${priceWords(spread)} (${percentWords(percent)})` : "—"}</div>
            </div>
            {trade.user && onPool && (
                <div>
                    <div className="trade-label">Your share of the pool</div>
                    <div id="strip-share" data-share={shareWords(mine, BigInt(m.shares))}>
                        {mine > 0n ? shareWords(mine, BigInt(m.shares)) : "None"}{" "}
                        <button type="button" className="trade-link trade-link-tight" id="strip-pool" onClick={onPool}>
                            {mine > 0n ? "Add or take out" : "Add to the pool"}
                        </button>
                    </div>
                </div>
            )}
            <div>
                <div className="trade-label">Fees earned by the pool</div>
                <div id="pool-fees">
                    {amountWords(m.fee_base, pb)} {base?.label} · {amountWords(m.fee_quote, pq)} {quote?.label}
                </div>
            </div>
        </section>
    );
};
