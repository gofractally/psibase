// The charts' card: Price (candlesticks with volume) or Depth, by a
// switch, as the old Exchange page had them in one panel. Both are
// mounted; the one not shown is not drawn (lib/chart.ts) and is current
// the moment it is shown.
import { useCallback, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";

import { DepthView } from "./depth-chart";
import { PriceView } from "./price-chart";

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
