// The price chart: candlesticks with volume bars under them, and a
// switch of the interval (1 m, 5 m, 1 h, 1 d). Amendment 11, C4 (a).
//
// WHERE THE CANDLES COME FROM: one read of the newest 100 when the chart
// is first shown or the interval is changed (`candles` of the plugin:
// the service's public query); after that each `traded` event is folded
// into the newest candle by the store (lib/candles.ts; C3), which marks
// this chart; it is drawn once in the store's frame. Older candles are
// read a page at a time as the chart is moved back to them.
//
// THE ONE TIMER OF THE PAGE is here: shortly after each boundary of the
// interval shown, IF a trade was folded since the last answer and the
// chart is on screen in a tab that is shown, the newest two candles are
// asked again (one small public request for an interval at most; none
// when nothing traded, none off screen). It is there because the page is
// not told a block's time (SPEC-PROBLEMS P18). It is not set at all
// while the chart is not drawn (in the dock: another app in front).
//
// The look is the old Exchange page's `renderPriceChart` and
// `chartWindow` (packages/user/Exchange/ui/src/app.js and charts.js): a
// fixed number of slots (30, 60 or 100: at most 100 candles on screen),
// the newest at the right, green where the close is not under the open
// and red otherwise, the dashed rules with the prices beside them, a
// dashed line at the last close, the volume bars in the lower quarter
// with their largest figure, the − and + of the zoom, "Older" and
// "Latest". A GAP IS DRAWN AS A GAP: where no candle exists between two
// (nothing traded), one slot is left empty with the old page's dotted
// mark in it, whatever the length of the time missing.
import { useCallback, useEffect, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { type Candle, INTERVALS, INTERVAL_WORDS, SHORT_INTERVALS, Series, timeWords } from "@/lib/candles";
import { Chart, type Palette, alpha, axisWords, placeLabels, priceRange, shortWords } from "@/lib/chart";
import { amountWords, priceWords } from "@/lib/num";
import type { Store } from "@/lib/store";

export const ZOOMS = [30, 60, 100] as const;

/** A slot of the chart: a candle, or the gap before one. */
type Cell = { candle: Candle | null; from: number; to: number };

/** What the chart last drew, for a test to read. */
export type PriceShown = { state: string; held: number; shown: number; gaps: number; first: number; last: number; close: number; high: number; low: number; volume: number; trades: number; readout: string };

export class PriceChart extends Chart {
    count: number = 60;
    /** How many of the newest slots are moved off the right edge. */
    skip = 0;
    shown: PriceShown | null = null;
    /** Asked when the chart is moved near the oldest candle held. */
    wantOlder: () => void = () => undefined;
    /** Told when what is on the buttons changes (older to show, latest to return to). */
    onMoved: () => void = () => undefined;
    onSeen: (visible: boolean) => void = () => undefined;
    /** Asked by the wheel over the chart: more candles on screen (1) or fewer (-1). */
    onZoom: (by: number) => void = () => undefined;
    /** For the measurements: every candle held in view at once, whatever the zoom. */
    all = false;
    private cells: Cell[] = [];
    private cellsOf = -1;
    private cellsFor: Series | null = null;
    private off: (() => void)[] = [];
    private seen = false;

    constructor(
        canvas: HTMLCanvasElement,
        private store: Store,
    ) {
        super(canvas);
        this.off.push(
            store.onFlush((d) => {
                if (d.candles) this.changed();
            }),
        );
        // Moving it back and forward: a drag, or a sideways wheel.
        let from: { x: number; skip: number } | null = null;
        const down = (e: PointerEvent) => {
            from = { x: e.clientX, skip: this.skip };
            canvas.setPointerCapture?.(e.pointerId);
        };
        const move = (e: PointerEvent) => {
            if (!from || e.buttons === 0) return;
            this.moveTo(from.skip + Math.round((e.clientX - from.x) / this.slotWidth()));
        };
        const up = () => (from = null);
        const wheel = (e: WheelEvent) => {
            // The wheel up and down: fewer or more candles on screen (the old page's zoom); sideways: back and forward in time.
            if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) {
                if (!e.deltaY) return;
                e.preventDefault();
                this.onZoom(e.deltaY > 0 ? 1 : -1);
                return;
            }
            e.preventDefault();
            this.moveTo(this.skip - Math.sign(e.deltaX) * Math.max(1, Math.round(Math.abs(e.deltaX) / this.slotWidth())));
        };
        canvas.addEventListener("pointerdown", down);
        canvas.addEventListener("pointermove", move);
        canvas.addEventListener("pointerup", up);
        canvas.addEventListener("pointercancel", up);
        canvas.addEventListener("wheel", wheel, { passive: false });
        this.off.push(
            () => canvas.removeEventListener("pointerdown", down),
            () => canvas.removeEventListener("pointermove", move),
            () => canvas.removeEventListener("pointerup", up),
            () => canvas.removeEventListener("pointercancel", up),
            () => canvas.removeEventListener("wheel", wheel),
        );
    }

    private slotWidth(): number {
        return Math.max(1, (this.width - 64) / this.count);
    }

    /** The slots, oldest first: every candle held, and one empty slot where time is missing before one. */
    private slots(): Cell[] {
        const series = this.store.series;
        if (!series) return (this.cells = []);
        if (this.cellsFor !== series || this.cellsOf !== series.version) {
            const cells: Cell[] = [];
            const rows = series.rows;
            for (let i = 0; i < rows.length; i++) {
                if (i > 0 && rows[i].start - rows[i - 1].start > series.interval) cells.push({ candle: null, from: rows[i - 1].start + series.interval, to: rows[i].start });
                cells.push({ candle: rows[i], from: rows[i].start, to: rows[i].start + series.interval });
            }
            this.cells = cells;
            this.cellsFor = series;
            this.cellsOf = series.version;
        }
        return this.cells;
    }

    moveTo(skip: number) {
        const cells = this.slots();
        const next = Math.max(0, Math.min(skip, Math.max(0, cells.length - Math.ceil(this.count / 2))));
        if (cells.length - next - this.count < 20) this.wantOlder();
        if (next === this.skip) return;
        this.skip = next;
        this.onMoved();
        this.mark();
    }

    setCount(count: number) {
        this.count = count;
        this.moveTo(this.skip);
        this.mark();
    }

    paint() {
        if (this.visible !== this.seen) {
            this.seen = this.visible;
            this.onSeen(this.seen);
        }
        super.paint();
    }

    destroy() {
        for (const off of this.off) off();
        super.destroy();
    }

    protected draw(ctx: CanvasRenderingContext2D, W: number, H: number, c: Palette) {
        const store = this.store;
        const series = store.series;
        const m = store.market();
        this.shown = { state: series?.state ?? "loading", held: series?.rows.length ?? 0, shown: 0, gaps: 0, first: 0, last: 0, close: 0, high: 0, low: 0, volume: 0, trades: 0, readout: "" };
        if (!series || !m || series.rows.length === 0) return;
        const base = store.tokens.get(m.base);
        const quote = store.tokens.get(m.quote);
        const [pb, pq] = [base?.precision ?? 0, quote?.precision ?? 0];
        const unit = 10 ** (pb - pq);
        const cells = this.slots();
        const count = this.all ? Math.max(cells.length, 1) : this.count;
        const end = cells.length - (this.all ? 0 : this.skip);
        const begin = Math.max(0, end - count);
        const n = end - begin;

        let [lo, hi, most, gaps] = [Infinity, 0, 0, 0];
        let last: Candle | null = null;
        let first: Candle | null = null;
        for (let i = begin; i < end; i++) {
            const k = cells[i].candle;
            if (!k) {
                gaps += 1;
                continue;
            }
            if (k.l < lo) lo = k.l;
            if (k.h > hi) hi = k.h;
            if (k.v > most) most = k.v;
            first ??= k;
            last = k;
        }
        if (!last || !first) return;
        const { low, high } = priceRange(lo, hi);
        // The figures beside the rules decide how much room the left edge needs: none is cut.
        ctx.font = "10px ui-sans-serif, system-ui, sans-serif";
        const RULES = [0, 0.25, 0.5, 0.75, 1];
        const figures = RULES.map((f) => axisWords((low + (high - low) * f) * unit, (high - low) * unit));
        let widest = ctx.measureText(shortWords(most / 10 ** pb)).width;
        for (const f of figures) widest = Math.max(widest, ctx.measureText(f).width);
        const [left, right, top, volumeBottom] = [Math.max(54, Math.ceil(widest) + 12), W - 10, 30, H - 22];
        const bottom = top + (volumeBottom - top) * 0.73;
        const volumeTop = bottom + 13;
        const slot = (right - left) / count;
        const width = Math.max(1, Math.min(18, slot * 0.66));
        const x = (i: number) => left + (count - n + (i - begin) + 0.5) * slot;
        const py = (p: number) => bottom - ((p - low) / (high - low)) * (bottom - top);

        // The rules and the prices beside them.
        ctx.textBaseline = "middle";
        ctx.textAlign = "right";
        ctx.fillStyle = c.ink;
        ctx.strokeStyle = c.rule;
        ctx.lineWidth = 1;
        ctx.setLineDash([2, 5]);
        ctx.beginPath();
        for (let r = 0; r < RULES.length; r++) {
            const y = Math.round(py(low + (high - low) * RULES[r])) + 0.5;
            ctx.moveTo(left, y);
            ctx.lineTo(right, y);
            ctx.fillText(figures[r], left - 6, y);
        }
        ctx.stroke();
        // The last close.
        ctx.strokeStyle = alpha(c.ink, 0.5);
        ctx.setLineDash([3, 5]);
        ctx.beginPath();
        const yc = Math.round(py(last.c)) + 0.5;
        ctx.moveTo(left, yc);
        ctx.lineTo(right, yc);
        ctx.stroke();

        // Gaps: an empty slot with a dotted mark.
        if (gaps) {
            ctx.strokeStyle = c.mark;
            ctx.setLineDash([1, 4]);
            ctx.beginPath();
            for (let i = begin; i < end; i++) {
                if (cells[i].candle) continue;
                const gx = Math.round(x(i)) + 0.5;
                ctx.moveTo(gx, top);
                ctx.lineTo(gx, volumeBottom);
            }
            ctx.stroke();
        }
        ctx.setLineDash([]);

        // The candles and their volume: all of one colour in one path each.
        const now = store.clock() / 1000;
        for (const up of [true, false]) {
            const colour = up ? c.green : c.red;
            ctx.strokeStyle = colour;
            ctx.lineWidth = 1.2;
            ctx.beginPath();
            for (let i = begin; i < end; i++) {
                const k = cells[i].candle;
                if (!k || k.c >= k.o !== up) continue;
                const cx = Math.round(x(i)) + 0.5;
                ctx.moveTo(cx, py(k.h));
                ctx.lineTo(cx, py(k.l));
            }
            ctx.stroke();
            ctx.fillStyle = colour;
            for (let i = begin; i < end; i++) {
                const k = cells[i].candle;
                if (!k || k.c >= k.o !== up) continue;
                const y = Math.min(py(k.o), py(k.c));
                // (A candle whose interval has not ended is lighter.)
                ctx.globalAlpha = k.start + series.interval > now ? 0.7 : 1;
                ctx.fillRect(x(i) - width / 2, y, width, Math.max(1.5, Math.abs(py(k.o) - py(k.c))));
            }
            ctx.globalAlpha = 0.33;
            for (let i = begin; i < end; i++) {
                const k = cells[i].candle;
                if (!k || k.c >= k.o !== up) continue;
                const h = Math.max(1, (k.v / (most || 1)) * (volumeBottom - volumeTop));
                ctx.fillRect(x(i) - width / 2, volumeBottom - h, width, h);
            }
            ctx.globalAlpha = 1;
        }

        // The volume's own line and words; the times under it.
        ctx.strokeStyle = c.rule;
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(left, Math.round(volumeTop) + 0.5);
        ctx.lineTo(right, Math.round(volumeTop) + 0.5);
        ctx.stroke();
        ctx.fillStyle = c.ink;
        ctx.font = "9px ui-sans-serif, system-ui, sans-serif";
        ctx.textAlign = "right";
        ctx.fillText(shortWords(most / 10 ** pb), left - 6, volumeTop + 6);
        ctx.textAlign = "left";
        ctx.fillText(`Volume ${base?.label ?? ""}`, left + 4, volumeTop + 7);
        ctx.font = "10px ui-sans-serif, system-ui, sans-serif";
        ctx.textBaseline = "alphabetic";
        const days = Math.floor(first.start / 86400) !== Math.floor(last.start / 86400) || Math.floor(last.start / 86400) !== Math.floor(now / 86400);
        // The newest candle's time first, then the oldest shown, then the middle: one that would print over another is left out.
        const marks: number[] = [];
        for (const i of [end - 1, begin, begin + (n >> 1)]) {
            let at = i;
            while (at < end - 1 && !cells[at].candle) at += 1;
            if (cells[at].candle && !marks.includes(at)) marks.push(at);
        }
        const words = marks.map((at) => timeWords(cells[at].candle!.start, series.interval, days));
        ctx.textAlign = "left";
        for (const label of placeLabels(marks.map((at, j) => ({ x: x(at), width: ctx.measureText(words[j]).width })), left, right)) ctx.fillText(words[label.index], label.x, H - 6);

        // Under the pointer: one candle's figures, or what a gap is.
        let readout = "";
        const at = this.pointer;
        ctx.font = "11px ui-sans-serif, system-ui, sans-serif";
        ctx.textAlign = "left";
        if (at && at.x >= left && at.x <= right) {
            const i = begin + Math.floor((at.x - left) / slot) - (count - n);
            const cell = i >= begin && i < end ? cells[i] : null;
            if (cell) {
                const gx = Math.round(x(i)) + 0.5;
                ctx.strokeStyle = alpha(c.text, 0.45);
                ctx.beginPath();
                ctx.moveTo(gx, top);
                ctx.lineTo(gx, volumeBottom);
                ctx.stroke();
                const k = cell.candle;
                const p = (v: number) => priceWords(v * unit);
                readout = k
                    ? `${timeWords(k.start, series.interval, true)} · O ${p(k.o)} H ${p(k.h)} L ${p(k.l)} C ${p(k.c)} · Vol ${amountWords(k.volumeBase.toString(), pb)} ${base?.label ?? ""} · ${k.trades} ${k.trades === 1 ? "trade" : "trades"}`
                    : `No trades from ${timeWords(cell.from, series.interval, true)} to ${timeWords(cell.to, series.interval, true)}`;
            }
        }
        const said = readout || `Last ${priceWords(last.c * unit)} ${quote?.label ?? ""}`;
        ctx.fillStyle = readout ? c.text : c.ink;
        if (ctx.measureText(said).width > W - 8 && readout.includes(" · Vol")) {
            const [one, two] = [readout.slice(0, readout.indexOf(" · Vol")), readout.slice(readout.indexOf(" · Vol") + 3)];
            ctx.fillText(one, 4, 11);
            ctx.fillStyle = c.ink;
            ctx.fillText(two, 4, 24);
        } else ctx.fillText(said, 4, 12);

        this.shown = { state: series.state, held: series.rows.length, shown: n - gaps, gaps, first: first.start, last: last.start, close: last.c * unit, high: hi * unit, low: lo * unit, volume: Number(last.volumeBase), trades: last.trades, readout };
    }
}

/** How long after a boundary of the interval the newest candles are checked (the index trails by a block). */
const AFTER_BOUNDARY_MS = 3000;

/** The price chart with its interval switch, its zoom and its way back in time. */
export const PriceView = ({ trade, onNone }: { trade: Trade; onNone: () => void }) => {
    const { store, plugin } = trade;
    const ref = useRef<HTMLCanvasElement>(null);
    const chart = useRef<PriceChart | null>(null);
    const [interval, setInterval_] = useState<number>(60);
    const [count, setCount] = useState<number>(60);
    const [note, setNote] = useState("Loading price history…");
    const [moved, setMoved] = useState({ older: false, latest: false });
    // (A build from before Amendment 13 answers `bad interval` for the 5 and 15 second candles: the two are then not offered.)
    const [noShort, setNoShort] = useState(false);

    useEffect(() => {
        const c = new PriceChart(ref.current!, store);
        chart.current = c;
        (ref.current as HTMLCanvasElement & { chart?: PriceChart }).chart = c;
        return () => c.destroy();
    }, [store]);
    useEffect(() => chart.current?.setCount(count), [count]);

    const buttons = useCallback(() => {
        const c = chart.current;
        const s = store.series;
        if (c) setMoved({ older: !!s && (s.older !== "" || s.rows.length > c.count + c.skip), latest: c.skip > 0 });
    }, [store]);

    // The series of the market and interval shown: read once, then kept by events.
    useEffect(() => {
        const c = chart.current!;
        let series: Series | null = null;
        let timer: ReturnType<typeof setTimeout> | undefined;
        let over = false;
        // (Whether the chart said "no trades yet": the first trade's event takes the words away.)
        let empty = false;
        const said = () => {
            const s = series;
            empty = !!s && s.state === "ready" && s.rows.length === 0;
            setNote(!s || s.state === "loading" ? "Loading price history…" : s.state === "none" ? "No price history from this service yet." : s.state === "problem" ? `Price history could not be read: ${s.problem}` : s.rows.length === 0 ? "No trades yet: the first one starts the chart." : "");
            buttons();
            if (s?.state === "none") onNone();
        };
        const newest = async (first: number) => {
            const s = series;
            if (!s) return;
            try {
                const got = await plugin.call("candles", { market: s.market, interval: s.interval, first, after: "" });
                if (over || store.series !== s) return;
                if (got.unavailable) s.state = "none";
                else store.takeNewestCandles(got, first >= 100);
            } catch (e) {
                if (over || store.series !== s) return;
                // (A check after a boundary that failed leaves what is held.)
                if (s.state === "loading") {
                    s.state = "problem";
                    s.problem = e instanceof Error ? e.message : String(e);
                    if (SHORT_INTERVALS.includes(s.interval) && s.problem.includes("bad interval")) {
                        setNoShort(true);
                        setInterval_(60);
                        return;
                    }
                }
            }
            store.candlesChanged();
            said();
        };
        const begin = () => {
            if (store.marketId === 0) return;
            series = store.series = new Series(store.marketId, interval);
            c.skip = 0;
            said();
            void newest(100);
        };
        c.wantOlder = () => {
            const s = series;
            if (!s || s.state !== "ready" || s.older === "" || s.loadingOlder) return;
            s.loadingOlder = true;
            void plugin
                .call("candles", { market: s.market, interval: s.interval, first: 100, after: s.older })
                .then((got) => {
                    if (over || store.series !== s) return;
                    s.takeOlder(got.rows, got.next);
                    store.candlesChanged();
                    buttons();
                })
                .catch(() => (s.loadingOlder = false));
        };
        c.onMoved = buttons;
        c.onZoom = (by) => setCount((n) => ZOOMS[Math.max(0, Math.min(ZOOMS.length - 1, ZOOMS.indexOf(n as (typeof ZOOMS)[number]) + by))]);
        // THE TIMER: set only while the chart is drawn; asks only if a trade was folded since the last answer.
        const arm = () => {
            clearTimeout(timer);
            if (over || !c.visible) return;
            const now = store.clock();
            const step = interval * 1000;
            timer = setTimeout(
                () => {
                    const s = series;
                    if (s && s.state === "ready" && s.folded > 0 && c.visible && !document.hidden) void newest(2);
                    arm();
                },
                Math.floor(now / step) * step + step + AFTER_BOUNDARY_MS - now,
            );
        };
        c.onSeen = arm;
        arm();
        begin();
        // Another market, or what was followed was read again: the series is read again.
        let entered = store.entered;
        const off = store.onFlush((d) => {
            if (d.markets && store.entered !== entered) {
                entered = store.entered;
                begin();
            } else if (d.candles && series && series.state === "ready" && (series.rows.length === 0) !== empty) said();
        });
        return () => {
            over = true;
            clearTimeout(timer);
            off();
            c.wantOlder = c.onMoved = c.onSeen = c.onZoom = () => undefined;
            if (store.series === series) store.series = null;
        };
    }, [store, plugin, interval, buttons, onNone]);

    const zoom = (by: number) => setCount((n) => ZOOMS[Math.max(0, Math.min(ZOOMS.length - 1, ZOOMS.indexOf(n as (typeof ZOOMS)[number]) + by))]);
    return (
        <>
            <div className="trade-chart-controls">
                <span className="trade-pills" role="group" aria-label="Candle interval">
                    {INTERVALS.filter((i) => !noShort || !SHORT_INTERVALS.includes(i)).map((i) => (
                        <button key={i} type="button" id={`interval-${i}`} className={`trade-pill${interval === i ? " on" : ""}`} aria-pressed={interval === i} onClick={() => setInterval_(i)}>
                            {INTERVAL_WORDS[i]}
                        </button>
                    ))}
                </span>
                <span className="trade-grow" />
                {moved.older && (
                    <button type="button" className="trade-pill" id="older-candles" onClick={() => chart.current?.moveTo(chart.current.skip + Math.ceil(chart.current.count / 2))}>
                        ← Older
                    </button>
                )}
                {moved.latest && (
                    <button type="button" className="trade-pill" id="latest-candles" onClick={() => chart.current?.moveTo(0)}>
                        Latest
                    </button>
                )}
                <button type="button" className="trade-pill" id="more-candles" aria-label="Show more candles" onClick={() => zoom(1)} disabled={count === ZOOMS[ZOOMS.length - 1]}>
                    −
                </button>
                <button type="button" className="trade-pill" id="fewer-candles" aria-label="Show fewer candles" onClick={() => zoom(-1)} disabled={count === ZOOMS[0]}>
                    +
                </button>
            </div>
            <div className="trade-chart-wrap">
                <canvas ref={ref} id="price-chart" className="trade-chart" role="img" aria-label="Price: candlesticks with volume" />
                {note && (
                    <p className="trade-chart-note" id="price-note" role="status">
                        {note}
                    </p>
                )}
            </div>
        </>
    );
};
