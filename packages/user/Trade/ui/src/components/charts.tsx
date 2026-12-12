// The charts' card: Price (candlesticks with volume) or Depth, by a
// switch, as the old Exchange page had them in one panel. Both are
// mounted; the one not shown is not drawn (lib/chart.ts) and is current
// the moment it is shown.
import { useCallback, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { useStorePart } from "@/hooks/use-trade";
import { priceWords } from "@/lib/num";

import { DepthView } from "./depth-chart";
import { PriceView } from "./price-chart";

/**
 * The large figure over the chart (the old page's): over Price, the last trade's price (the newest candle's close);
 * over Depth, and where nothing has traded yet, the pool's price.
 */
const Heading = ({ trade, view }: { trade: Trade; view: "price" | "depth" }) => {
    useStorePart(trade.store, (d) => d.candles || d.pool);
    const { store } = trade;
    const m = store.market();
    if (!m) return null;
    const [pb, pq] = [store.tokens.get(m.base)?.precision ?? 0, store.tokens.get(m.quote)?.precision ?? 0];
    const unit = 10 ** (pb - pq);
    const series = store.series;
    const last = view === "price" && series && series.state === "ready" && series.rows.length > 0 ? series.rows[series.rows.length - 1].c * unit : 0;
    const pool = Number(m.pool_base) > 0 ? (Number(m.pool_quote) / Number(m.pool_base)) * unit : 0;
    return (
        <p className="trade-chart-heading" id="chart-heading" data-of={last > 0 ? "last" : "pool"}>
            <strong id="chart-figure">{priceWords(last > 0 ? last : pool)}</strong>
            <span>
                {store.tokens.get(m.quote)?.label} · {last > 0 ? "last trade" : "pool price"}
            </span>
        </p>
    );
};

export const Charts = ({ trade }: { trade: Trade }) => {
    const [view, setView] = useState<"price" | "depth">("price");
    const chose = useRef(false);
    // A service with no price history yet: Depth is shown first; Price stays one press away and says so plainly.
    const none = useCallback(() => {
        if (!chose.current) setView("depth");
    }, []);
    const pick = (next: "price" | "depth") => {
        chose.current = true;
        setView(next);
    };
    return (
        <section className="trade-card trade-chart-card" aria-label="Charts">
            <Heading trade={trade} view={view} />
            <div className="trade-chart-switch" role="tablist" aria-label="Chart">
                <button type="button" role="tab" id="chart-price" className={`trade-pill${view === "price" ? " on" : ""}`} aria-selected={view === "price"} onClick={() => pick("price")}>
                    Price
                </button>
                <button type="button" role="tab" id="chart-depth" className={`trade-pill${view === "depth" ? " on" : ""}`} aria-selected={view === "depth"} onClick={() => pick("depth")}>
                    Depth
                </button>
            </div>
            <div hidden={view !== "price"} className="trade-chart-view">
                <PriceView trade={trade} onNone={none} />
            </div>
            <div hidden={view !== "depth"} className="trade-chart-view">
                <DepthView store={trade.store} />
            </div>
        </section>
    );
};
