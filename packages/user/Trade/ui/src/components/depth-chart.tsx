// The depth chart: how much would trade down (buyers, left) and up
// (sellers, right) to each price. Two parts, drawn apart so that the
// edge is plain to see: THE POOL's curve as a band of its own, and the
// resting ORDERS stacked on it. It follows the book and the pool by
// their events: the store's frame marks it and it is drawn once.
//
// The look (the two filled curves from the market's price outward, green
// and red, the dashed rules, the mark at the market's price, the ±%
// window with its − and + buttons) is the old Exchange page's
// `renderDepthChart` and `depthBounds` (packages/user/Exchange/ui/src/
// app.js and charts.js), drawn here on a canvas from the new page's store.
//
// BEYOND WHAT IS HELD: the page holds the first levels of each side
// (50, and 50 more for each press of "More"). The chart draws what is
// held. Where a side has more levels on the node and the last held one
// is inside the window, a dotted line marks that price ("orders held to
// here"): past it the orders' part is not known and stays flat; the
// pool's part is exact everywhere. Nothing is fetched for the chart.
import { useEffect, useRef, useState } from "react";

import { Chart, type Palette, alpha, axisWords, shortWords } from "@/lib/chart";
import { type DepthSide, type Trace, bookAt, depthBounds, depthSide, newTrace, poolBuys, poolSells, trace } from "@/lib/depth";
import { amountWords, gridPrice, priceWords } from "@/lib/num";
import type { Store } from "@/lib/store";

export const RANGES = [0.5, 1, 2, 5, 10, 25, 0] as const;

/** What the chart last drew, for a test to read (a canvas has no text). */
export type DepthShown = { bids: number; asks: number; price: number; bestBid: number; bestAsk: number; most: number; low: number; high: number; edges: number; readout: string };

export class DepthChart extends Chart {
    /** ±percent around the pool's price; 0: everything held. */
    percent = 2;
    shown: DepthShown | null = null;
    private sides: [DepthSide | null, DepthSide | null] = [null, null];
    private traces: [Trace, Trace] = [newTrace(), newTrace()];
    private off: () => void;

    constructor(
        canvas: HTMLCanvasElement,
        private store: Store,
    ) {
        super(canvas);
        this.off = store.onFlush((d) => {
            let any = d.pool;
            for (const s of [0, 1] as const) {
                if (d.levelsMoved[s] || d.levels[s].length !== 0) {
                    this.sides[s] = null;
                    any = true;
                }
            }
            if (any) this.changed();
        });
    }

    /** As if every level had changed: the next drawing adds the book up again (for the measurements). */
    invalidate() {
        this.sides = [null, null];
        this.dirty = true;
    }

    setPercent(percent: number) {
        this.percent = percent;
        this.mark();
    }

    destroy() {
        this.off();
        super.destroy();
    }

    protected draw(ctx: CanvasRenderingContext2D, W: number, H: number, c: Palette) {
        const store = this.store;
        const m = store.market();
        this.shown = null;
        if (!m) return;
        const base = store.tokens.get(m.base);
        const quote = store.tokens.get(m.quote);
        const [pb, pq] = [base?.precision ?? 0, quote?.precision ?? 0];
        const unit = 10 ** (pb - pq);
        const [X, Y] = [Number(m.pool_base), Number(m.pool_quote)];
        if (!(X > 0) || !(Y > 0)) return;
        const mid = Y / X;
        const bids = (this.sides[0] ??= depthSide(store.sides[0]));
        const asks = (this.sides[1] ??= depthSide(store.sides[1]));

        let low: number;
        let high: number;
        if (this.percent === 0) {
            low = Math.min(mid * 0.995, bids.n ? bids.prices[bids.n - 1] : mid);
            high = Math.max(mid * 1.005, asks.n ? asks.prices[asks.n - 1] : mid);
            const pad = (high - low) * 0.03;
            low = Math.max(low - pad, mid * 1e-6);
            high += pad;
        } else ({ low, high } = depthBounds(mid, this.percent));

        const [left, right, top, bottom] = [54, W - 10, 30, H - 22];
        const px = (p: number) => left + ((p - low) / (high - low)) * (right - left);
        const tb = trace(this.traces[0], bids, true, mid, low, X, Y, px);
        const ta = trace(this.traces[1], asks, false, mid, high, X, Y, px);
        const most = Math.max(tb.max, ta.max, 1) * 1.06;
        const py = (v: number) => bottom - (v / most) * (bottom - top);

        // The rules and the amounts beside them.
        ctx.font = "10px ui-sans-serif, system-ui, sans-serif";
        ctx.lineWidth = 1;
        ctx.textBaseline = "middle";
        ctx.textAlign = "right";
        ctx.fillStyle = c.ink;
        ctx.strokeStyle = c.rule;
        ctx.setLineDash([2, 5]);
        ctx.beginPath();
        for (const f of [0.25, 0.5, 0.75, 1]) {
            const y = Math.round(py((most / 1.06) * f)) + 0.5;
            ctx.moveTo(left, y);
            ctx.lineTo(right, y);
            ctx.fillText(shortWords(((most / 1.06) * f) / 10 ** pb), left - 6, y);
        }
        ctx.stroke();
        ctx.setLineDash([]);

        // Each side: the pool's band, then the orders on it.
        for (const [t, colour] of [
            [tb, c.green],
            [ta, c.red],
        ] as const) {
            if (t.n < 2) continue;
            ctx.beginPath();
            ctx.moveTo(t.x[0], bottom);
            for (let i = 0; i < t.n; i++) ctx.lineTo(t.x[i], py(t.pool[i]));
            ctx.lineTo(t.x[t.n - 1], bottom);
            ctx.closePath();
            ctx.fillStyle = alpha(c.pool, 0.2);
            ctx.fill();
            ctx.beginPath();
            for (let i = 0; i < t.n; i++) ctx.lineTo(t.x[i], py(t.pool[i]));
            ctx.strokeStyle = alpha(c.pool, 0.9);
            ctx.lineWidth = 1;
            ctx.stroke();

            ctx.beginPath();
            ctx.moveTo(t.x[0], py(t.total[0]));
            for (let i = 1; i < t.n; i++) ctx.lineTo(t.x[i], py(t.total[i]));
            for (let i = t.n - 1; i >= 0; i--) ctx.lineTo(t.x[i], py(t.pool[i]));
            ctx.closePath();
            const fill = ctx.createLinearGradient(0, top, 0, bottom);
            fill.addColorStop(0, alpha(colour, 0.34));
            fill.addColorStop(1, alpha(colour, 0.06));
            ctx.fillStyle = fill;
            ctx.fill();
            ctx.beginPath();
            ctx.moveTo(t.x[0], py(t.total[0]));
            for (let i = 1; i < t.n; i++) ctx.lineTo(t.x[i], py(t.total[i]));
            ctx.strokeStyle = colour;
            ctx.lineWidth = 2;
            ctx.stroke();
        }

        // The edge: the pool's price, and the best price of each side.
        const xm = Math.round(px(mid)) + 0.5;
        ctx.lineWidth = 1;
        ctx.strokeStyle = c.mark;
        ctx.setLineDash([3, 5]);
        ctx.beginPath();
        ctx.moveTo(xm, top);
        ctx.lineTo(xm, bottom);
        ctx.stroke();
        ctx.setLineDash([]);
        let edges = 0;
        for (const [d, colour, bid] of [
            [bids, c.green, true],
            [asks, c.red, false],
        ] as const) {
            if (d.n === 0) continue;
            const best = d.prices[0];
            if (best >= low && best <= high) {
                const x = Math.round(px(bid ? Math.min(best, mid) : Math.max(best, mid))) + 0.5;
                ctx.strokeStyle = colour;
                ctx.lineWidth = 2;
                ctx.beginPath();
                ctx.moveTo(x, bottom - 7);
                ctx.lineTo(x, bottom + 4);
                ctx.stroke();
                ctx.lineWidth = 1;
            }
            // Where what is held of this side ends, if the node has more.
            const last = d.prices[d.n - 1];
            if (d.more && last > low && last < high) {
                const x = Math.round(px(last)) + 0.5;
                edges += 1;
                ctx.strokeStyle = c.ink;
                ctx.setLineDash([1, 3]);
                ctx.beginPath();
                ctx.moveTo(x, top);
                ctx.lineTo(x, bottom);
                ctx.stroke();
                ctx.setLineDash([]);
                ctx.fillStyle = c.ink;
                ctx.textAlign = bid ? "left" : "right";
                ctx.fillText("orders held to here", x + (bid ? 4 : -4), top + 6);
            }
        }
        ctx.strokeStyle = c.axis;
        ctx.beginPath();
        ctx.moveTo(left, bottom + 0.5);
        ctx.lineTo(right, bottom + 0.5);
        ctx.stroke();

        // The prices under it.
        ctx.fillStyle = c.ink;
        ctx.textBaseline = "alphabetic";
        const span = (high - low) * unit;
        const marks = [low, (low + mid) / 2, mid, (mid + high) / 2, high];
        for (let i = 0; i < marks.length; i++) {
            ctx.textAlign = i === 0 ? "left" : i === 4 ? "right" : "center";
            if (W < 360 && (i === 1 || i === 3)) continue;
            ctx.fillText(axisWords(marks[i] * unit, span), px(marks[i]), H - 6);
        }

        // Under the pointer: the price, and what would trade to it.
        let readout = "";
        const at = this.pointer;
        if (at && at.x >= left && at.x <= right) {
            const p = low + ((at.x - left) / (right - left)) * (high - low);
            const bid = p < mid;
            const grid = gridPrice(p * unit, pb, pq, !bid);
            const book = bookAt(bid ? bids : asks, bid, p);
            const pool = grid ? (bid ? poolBuys : poolSells)(BigInt(m.pool_base), BigInt(m.pool_quote), grid) : 0n;
            const x = Math.round(at.x) + 0.5;
            ctx.strokeStyle = c.text;
            ctx.globalAlpha = 0.45;
            ctx.beginPath();
            ctx.moveTo(x, top);
            ctx.lineTo(x, bottom);
            ctx.stroke();
            ctx.globalAlpha = 1;
            const words = (v: bigint) => `${amountWords(v.toString(), pb)}`;
            const first = `${bid ? "Down" : "Up"} to ${priceWords(p * unit)} ${quote?.label ?? ""}: ${words(book + pool)} ${base?.label ?? ""} ${bid ? "wanted" : "offered"}`;
            const second = `orders ${words(book)} · pool ${words(pool)}`;
            readout = `${first} (${second})`;
            ctx.font = "11px ui-sans-serif, system-ui, sans-serif";
            ctx.fillStyle = c.text;
            ctx.textAlign = "center";
            const half = Math.max(ctx.measureText(first).width, ctx.measureText(second).width) / 2;
            const cx = Math.max(half + 4, Math.min(W - half - 4, xm));
            ctx.fillText(first, cx, 11);
            ctx.fillStyle = c.ink;
            ctx.fillText(second, cx, 24);
        } else {
            ctx.textAlign = "center";
            ctx.fillStyle = c.ink;
            const label = `pool price ${priceWords(mid * unit)}`;
            const half = ctx.measureText(label).width / 2;
            ctx.fillText(label, Math.max(half + 4, Math.min(W - half - 4, xm)), 12);
        }
        this.shown = { bids: bids.n, asks: asks.n, price: mid * unit, bestBid: bids.n ? bids.prices[0] * unit : 0, bestAsk: asks.n ? asks.prices[0] * unit : 0, most: most / 1.06 / 10 ** pb, low: low * unit, high: high * unit, edges, readout };
    }
}

/** The next range out (`by` 1) or in (-1): the presets in turn; from a typed figure, the nearest preset that way. */
export const rangeStep = (percent: number, by: number): number => {
    if (percent === 0) return by > 0 ? 0 : 25;
    const presets = RANGES.filter((r) => r !== 0) as number[];
    if (by > 0) return presets.find((r) => r > percent + 1e-9) ?? 0;
    return [...presets].reverse().find((r) => r < percent - 1e-9) ?? presets[0];
};

/** The depth chart with its window's control: the presets by − and + (or the wheel over the chart), or any figure typed, 0.05 to 25. */
export const DepthView = ({ store }: { store: Store }) => {
    const ref = useRef<HTMLCanvasElement>(null);
    const chart = useRef<DepthChart | null>(null);
    const [percent, setPercent] = useState(2);
    // (What is in the field while it is typed: a figure that is not yet a range leaves the chart as it is.)
    const [typed, setTyped] = useState("2");
    const [problem, setProblem] = useState("");
    useEffect(() => {
        const c = new DepthChart(ref.current!, store);
        chart.current = c;
        (ref.current as HTMLCanvasElement & { chart?: DepthChart }).chart = c;
        return () => c.destroy();
    }, [store]);
    useEffect(() => chart.current?.setPercent(percent), [percent]);
    const choose = (next: number) => {
        setPercent(next);
        setProblem("");
        if (next !== 0) setTyped(String(next));
    };
    const step = (by: number) => choose(rangeStep(percent, by));
    const type = (text: string) => {
        setTyped(text);
        const value = Number(text);
        if (text.trim() !== "" && Number.isFinite(value) && value >= 0.05 && value <= 25) {
            setPercent(value);
            setProblem("");
        } else setProblem(text.trim() === "" ? "" : "From 0.05 to 25.");
    };
    // The wheel over the chart: wider and closer (the page does not scroll while the pointer is on the chart).
    useEffect(() => {
        const canvas = ref.current!;
        const wheel = (e: WheelEvent) => {
            if (!e.deltaY || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
            e.preventDefault();
            setPercent((p) => {
                const next = rangeStep(p, e.deltaY > 0 ? 1 : -1);
                if (next !== 0) setTyped(String(next));
                return next;
            });
        };
        canvas.addEventListener("wheel", wheel, { passive: false });
        return () => canvas.removeEventListener("wheel", wheel);
    }, []);
    return (
        <>
            <div className="trade-chart-controls">
                <span className="trade-legend">
                    <i className="buy" /> Buy orders <i className="sell" /> Sell orders <i className="pool" /> Pool
                </span>
                <span className="trade-grow" />
                {problem && (
                    <span className="trade-warn trade-small" id="depth-problem">
                        {problem}
                    </span>
                )}
                <button type="button" className="trade-pill" id="depth-wider" aria-label="Show a wider range of prices" onClick={() => step(1)} disabled={percent === 0}>
                    −
                </button>
                <label className="trade-depth-typed" htmlFor="depth-range">
                    ±
                    <input id="depth-range" inputMode="decimal" autoComplete="off" aria-label="Range of prices shown, in percent around the price" value={percent === 0 ? "" : typed} placeholder={percent === 0 ? "all" : ""} list="depth-presets" onChange={(e) => type(e.target.value)} />%
                </label>
                <datalist id="depth-presets">
                    {RANGES.filter((r) => r !== 0).map((r) => (
                        <option key={r} value={r} />
                    ))}
                </datalist>
                <button type="button" className={`trade-pill${percent === 0 ? " on" : ""}`} id="depth-all" aria-pressed={percent === 0} onClick={() => choose(percent === 0 ? 2 : 0)}>
                    All held
                </button>
                <button type="button" className="trade-pill" id="depth-closer" aria-label="Show a narrower range of prices" onClick={() => step(-1)} disabled={percent !== 0 && percent <= 0.5}>
                    +
                </button>
            </div>
            <canvas ref={ref} id="depth-chart" className="trade-chart" role="img" aria-label="Depth: how much would trade down and up to each price, orders and pool" />
        </>
    );
};
