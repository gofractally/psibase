// THE CHARTS, drawn here as SVG (no chart library), as the confirmed mock
// draws them: candles with volume; depth with the pool's curve underneath
// and the limit orders stacked on it; the pool's size, fees and the value of
// one share over time; and (stage 2) the borrow rate against its target.
import { type PointerEvent, type ReactNode, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import type { Candle, Depth, Level, Market, Order, PoolPoint, Ppm, Price, RatePoint } from "../hooks";
import { about, dayText, fixed, pct, shortStamp, timeText, trim, units } from "../lib/num";
import { type PoolRow, carried, depthPoints, levelBase } from "../lib/pool";
import { compare, gridRatio } from "../lib/price";
import { useSize } from "../lib/use";
import { prices } from "../view";

const R = 74; // the price axis at the right
const tickText = (t: number, iv: number) => (iv >= 86400 ? dayText(t) : timeText(t));

/** A box that knows its size and where the pointer is over it. */
/** What a chart draws: the line of figures that goes with it (placed by the panel that owns the chart), and the picture. */
type Drawn = [ReactNode, ReactNode];
function Plot({ label, children, onWheel, onPinch, readInto }: { label: string; children: (w: number, h: number, at: number | null) => Drawn; onWheel?: (d: number) => void; onPinch?: (d: number) => void; readInto: HTMLElement | null }) {
    const ref = useRef<HTMLDivElement>(null);
    const { w, h } = useSize(ref);
    const [at, setAt] = useState<number | null>(null);
    const touches = useRef(new Map<number, number>());
    const pinch = useRef(0);
    const wheeled = useRef(0);
    const move = (e: PointerEvent<HTMLDivElement>) => {
        if (e.pointerType === "touch" && onPinch) {
            touches.current.set(e.pointerId, e.clientX);
            if (touches.current.size === 2) {
                const [a, b] = [...touches.current.values()], d = Math.abs(a - b); // prettier-ignore
                if (!pinch.current) pinch.current = d;
                else if (d > pinch.current * 1.3 || d < pinch.current * 0.77) {
                    onPinch(d > pinch.current ? -1 : 1);
                    pinch.current = 0;
                    touches.current.clear();
                }
                return;
            }
        }
        setAt(e.clientX - e.currentTarget.getBoundingClientRect().left);
    };
    const up = (e: PointerEvent<HTMLDivElement>) => {
        touches.current.delete(e.pointerId);
        pinch.current = 0;
    };
    const drawn = w > 0 && h > 0 ? children(Math.max(200, w), Math.max(160, h), at) : null;
    return (
        <div
            className="plotbox"
            ref={ref}
            role="img"
            aria-label={label}
            onPointerMove={move}
            onPointerDown={move}
            onPointerUp={up}
            onPointerCancel={up}
            onPointerLeave={() => setAt(null)}
            onWheel={onWheel && ((e) => {
                if (Date.now() - wheeled.current < 160) return;
                wheeled.current = Date.now();
                onWheel(e.deltaY > 0 ? 1 : -1);
            })} // prettier-ignore
        >
            {drawn?.[1]}
            {readInto && drawn ? createPortal(drawn[0], readInto) : null}
        </div>
    );
}
const Empty = ({ children }: { children: ReactNode }) => <div className="empty">{children}</div>;
const ChartIcon = () => (
    <svg viewBox="0 0 48 48" fill="none" stroke="currentColor" strokeWidth="2">
        <path d="M6 40h36M12 32V20m0 12h0M24 34V12M36 30V18" />
    </svg>
);

// ------------------------------------------------------------------ price
export function PriceChart({ market, candles, interval, now, readInto }: { market: Market; candles: Candle[]; interval: number; now: number; readInto: HTMLElement | null }) {
    const px = prices(market);
    return (
        <Plot label="Price chart" readInto={readInto}>
            {(W, H, at) => {
                const Bm = 20, VH = Math.round(H * 0.16), PH = H - Bm - VH - 10, top = 6, slot = W < 500 ? 8 : 11; // prettier-ignore
                const oldest = candles.length ? candles[candles.length - 1].start : now;
                const n = Math.max(1, Math.min(Math.floor((W - R) / slot), Math.ceil((now - oldest) / interval) + 1));
                const t1 = now - (now % interval), t0 = t1 - (n - 1) * interval, rows = candles.filter((c) => c.start >= t0); // prettier-ignore
                if (!rows.length) return [null, <Empty><ChartIcon />No trades yet</Empty>]; // prettier-ignore
                const hi = Math.max(...rows.map((c) => px.ratio(c.high))), lo = Math.min(...rows.map((c) => px.ratio(c.low))), pad = (hi - lo) * 0.06 || hi * 0.01; // prettier-ignore
                const y = (p: number) => top + ((hi + pad - p) / (hi - lo + 2 * pad)) * PH, xOf = (t: number) => ((t - t0) / interval) * slot + slot / 2; // prettier-ignore
                const vmax = Math.max(...rows.map((c) => Number(c.base)), 1), bw = Math.max(3, slot - 3), every = Math.ceil(n / (W < 500 ? 4 : 7)); // prettier-ignore
                const hover = at === null ? null : (rows.find((c) => c.start === t0 + Math.round((at - slot / 2) / slot) * interval) ?? null);
                const c = hover ?? rows[0], up = px.ratio(c.close) >= px.ratio(c.open); // prettier-ignore
                const lp = px.last, ly = Math.min(Math.max(y(lp), top), top + PH); // prettier-ignore
                const ticks: number[] = [];
                for (let i = Math.ceil(every / 2); i < n; i += every) ticks.push(t0 + i * interval);
                return [
                            <>
                                <span className="faint">{shortStamp(c.start)}</span> &nbsp;O <b>{px.text(px.ratio(c.open))}</b>H <b>{px.text(px.ratio(c.high))}</b>L <b>{px.text(px.ratio(c.low))}</b>C{" "}
                                <b className={up ? "up" : "down"}>{up ? "▲" : "▼"} {px.text(px.ratio(c.close))}</b>V <b>{trim(units(c.base, px.bp), 3)}</b>
                            </>
                        , // prettier-ignore
                        <svg viewBox={`0 0 ${W} ${H}`} width={W} height={H}>
                            {[0, 1, 2, 3, 4].map((i) => {
                                const p = lo - pad + ((hi - lo + 2 * pad) * i) / 4;
                                return <g key={i}><line className="grid" x1="0" x2={W - R} y1={y(p)} y2={y(p)} /><text x={W - R + 6} y={y(p) + 4}>{px.text(p)}</text></g>; // prettier-ignore
                            })}
                            {ticks.map((t) => <text key={t} x={xOf(t)} y={H - 5} textAnchor="middle">{tickText(t, interval)}</text>)} {/* prettier-ignore */}
                            {rows.map((c) => {
                                const o = px.ratio(c.open), cl = px.ratio(c.close), u = cl >= o, col = u ? "var(--up)" : "var(--down)", x = xOf(c.start); // prettier-ignore
                                const vh = Math.max(1, (Number(c.base) / vmax) * VH);
                                return (
                                    <g key={c.start} className="candle">
                                        <line x1={x} x2={x} y1={y(px.ratio(c.high))} y2={y(px.ratio(c.low))} stroke={col} strokeWidth="1.5" />
                                        {/* rising: hollow, falling: filled */}
                                        <rect x={x - bw / 2} y={y(Math.max(o, cl))} width={bw} height={Math.max(1.5, Math.abs(y(o) - y(cl)))} rx="1" fill={u ? "var(--panel)" : col} stroke={col} strokeWidth="1.5" />
                                        <rect x={x - bw / 2} y={top + PH + 10 + VH - vh} width={bw} height={vh} rx="1" fill={col} opacity=".45" />
                                    </g>
                                );
                            })}
                            <line className="cross" x1="0" x2={W - R} y1={ly} y2={ly} />
                            <rect x={W - R + 1} y={ly - 9} width={R - 3} height="18" rx="4" fill="var(--ink)" />
                            <text x={W - R + 6} y={ly + 4} style={{ fill: "var(--bg)", fontWeight: 600 }}>{px.text(lp)}</text> {/* prettier-ignore */}
                            <line className="axis" x1={W - R} x2={W - R} y1="0" y2={H - Bm} />
                            {hover && <line className="cross" x1={xOf(hover.start)} x2={xOf(hover.start)} y1="0" y2={H - Bm} />}
                        </svg>,
                ];
            }}
        </Plot>
    );
}

// ------------------------------------------------------------------ depth
export const ZOOMS = [5000, 10000, 20000, 50000, 100000, 0]; // part of the price shown each side of it, in ppm; 0: all

export function DepthChart(props: {
    market: Market; book: Level[]; zoom: number; onZoom: (d: number) => void; readInto: HTMLElement | null;
    /** STAGE 2, where lending is open: the plugin's picture out to `span` (ppm of the price) each side, in place of the book's; with it the earning threshold of each side. */
    depth?: { data: Depth; span: Ppm } | null;
    /** The person's marked order, and whether it is a lending order. */
    marked?: { order: Order; lend: boolean } | null;
    /** A lend order being typed: its price. */
    preview?: number | null;
}) {
    const { market, book, zoom, depth, marked, preview } = props; // prettier-ignore
    const px = prices(market);
    const bids = useMemo(() => book.filter((l) => l.side === "BUY"), [book]);
    const asks = useMemo(() => book.filter((l) => l.side === "SELL"), [book]);
    const points = useMemo(() => depthPoints(market.pool, bids, asks, ZOOMS[zoom]), [market.pool, bids, asks, zoom]);
    return (
        <Plot label="Depth chart" onWheel={props.onZoom} onPinch={props.onZoom} readInto={props.readInto}>
            {(W, H, at) => {
                const Bm = 20, top = 8, PH = H - Bm - top, P = px.pool; // prettier-ignore
                if (!(depth ? depth.data.bids.length + depth.data.asks.length : points.length) || !P) return [null, <Empty>No orders</Empty>]; // prettier-ignore
                const poolR = { quote: market.pool.quote, base: market.pool.base };
                const side = (up: boolean) => {
                    const pts = points.filter((q) => (up ? compare(gridRatio(q.price), poolR) > 0 : compare(gridRatio(q.price), poolR) <= 0));
                    const out = (up ? pts : pts.slice().reverse()).map((q) => ({ p: px.num(q.price), pool: units(q.pool, px.bp), orders: units(q.orders, px.bp) }));
                    return [{ p: P, pool: 0, orders: 0 }, ...out];
                };
                const given = (pts: Depth["bids"]) => [{ p: P, pool: 0, orders: 0 }, ...pts.map((q) => ({ p: px.ratio(q.price), pool: units(q.pool, px.bp), orders: units(q.orders, px.bp) }))];
                const B_ = depth ? given(depth.data.bids) : side(false), A_ = depth ? given(depth.data.asks) : side(true); // prettier-ignore
                const span = depth ? (P * depth.span) / 1e6 : ZOOMS[zoom] ? (P * ZOOMS[zoom]) / 1e6 : Math.max(P - B_[B_.length - 1].p, A_[A_.length - 1].p - P) || P * 0.03;
                const lo = Math.max(P - span, 0), hi = P + span, tot = (u: { pool: number; orders: number }) => u.pool + u.orders; // prettier-ignore
                const cmax = Math.max(tot(B_[B_.length - 1]), tot(A_[A_.length - 1]), 1e-9) * 1.08;
                const x = (p: number) => ((p - lo) / (hi - lo)) * (W - R), y = (c: number) => top + PH - (c / cmax) * PH; // prettier-ignore
                const pt = (p: number, c: number) => x(p).toFixed(1) + "," + y(c).toFixed(1);
                /** The pool's curve is a line through its points; the orders step up at each price that holds some. */
                const poolLine = (a: typeof B_) => a.map((u, i) => (i ? "L" : "M") + pt(u.p, u.pool)).join("");
                const totalPts = (a: typeof B_) => a.flatMap((u, i) => (i && a[i - 1].orders !== u.orders ? [pt(u.p, u.pool + a[i - 1].orders), pt(u.p, tot(u))] : [pt(u.p, tot(u))]));
                const dec = cmax < 1 ? 4 : cmax < 100 ? 2 : 0, nx = W < 500 ? 2 : 4, cl = (p: number) => Math.min(Math.max(p, lo), hi); // prettier-ignore
                const eb = depth?.data.threshold_bid ? px.ratio(depth.data.threshold_bid) : null, ea = depth?.data.threshold_ask ? px.ratio(depth.data.threshold_ask) : null; // prettier-ignore
                // what the pointer is over
                const hp = at === null ? null : lo + (Math.min(Math.max(at, 0), W - R) / (W - R)) * (hi - lo);
                const atPrice = (p: number) => {
                    const a = p < P ? B_ : A_;
                    let pool = 0, orders = 0; // prettier-ignore
                    for (let i = 1; i < a.length; i++) {
                        const inside = p < P ? a[i].p >= p - 1e-12 : a[i].p <= p + 1e-12;
                        if (inside) { pool = a[i].pool; orders = a[i].orders; } // prettier-ignore
                        else { pool += ((a[i].pool - pool) * Math.abs(p - a[i - 1].p)) / (Math.abs(a[i].p - a[i - 1].p) || 1); break; } // prettier-ignore
                    }
                    return { pool, orders };
                };
                const h = hp === null ? null : atPrice(hp);
                const mo = marked?.order.market === market.id ? marked.order : null;
                const mp = mo ? px.num(mo.price) : 0;
                const moText = mo ? (mo.side === "SELL" ? px.base(mo.remaining) : px.quote(mo.remaining)) + " " + (mo.side === "SELL" ? market.base.name : market.quote.name) : "";
                const mw = moText.length * 6.6 + 16;
                return [
                            <>
                                <span className="key" id="k-pool"><svg width="22" height="10"><line x1="1" x2="21" y1="5" y2="5" stroke="var(--pool)" strokeWidth="2" strokeDasharray="6 4" /></svg>Pool{h && <> <b>{trim(h.pool, 4)}</b></>}</span>
                                <span className="key" id="k-orders"><svg width="22" height="10"><line x1="1" x2="11" y1="5" y2="5" stroke="var(--up)" strokeWidth="2" /><line x1="11" x2="21" y1="5" y2="5" stroke="var(--down)" strokeWidth="2" /></svg>Orders{h && <> <b>{trim(h.orders, 4)}</b></>}</span>
                                {h && hp !== null && <><span className="key" id="k-total">Total <b>{trim(h.pool + h.orders, 4)} {market.base.name ?? "shares"}</b></span><span className="faint">{px.text(hp)}</span></>}
                            </>
                        , // prettier-ignore
                        <svg viewBox={`0 0 ${W} ${H}`} width={W} height={H}>
                            <defs>
                                <pattern id="hatch" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
                                    <line x1="0" y1="0" x2="0" y2="7" stroke="var(--ink3)" strokeWidth="1.2" opacity=".55" />
                                </pattern>
                            </defs>
                            {[1, 2, 3, 4].map((i) => {
                                const c = (cmax * i) / 4.3;
                                return <g key={i}><line className="grid" x1="0" x2={W - R} y1={y(c)} y2={y(c)} /><text x={W - R + 6} y={y(c) + 4}>{trim(c, dec)}</text></g>; // prettier-ignore
                            })}
                            {Array.from({ length: nx + 1 }, (_, i) => lo + ((hi - lo) * i) / nx).map((p, i) => (
                                <text key={i} x={Math.min(Math.max(x(p), 34), W - R - 34)} y={H - 5} textAnchor="middle">{px.text(p)}</text>
                            ))} {/* prettier-ignore */}
                            {/* the earning threshold: hatched from the price out to it, a dotted line where it is in view */}
                            {eb !== null && <><rect id="earn-b" x={x(cl(eb))} y={top} width={x(P) - x(cl(eb))} height={PH} fill="url(#hatch)" />{eb >= lo && <line className="edge" x1={x(eb)} x2={x(eb)} y1={top} y2={top + PH} />}</>} {/* prettier-ignore */}
                            {ea !== null && <><rect id="earn-a" x={x(P)} y={top} width={x(cl(ea)) - x(P)} height={PH} fill="url(#hatch)" />{ea <= hi && <line className="edge" x1={x(ea)} x2={x(ea)} y1={top} y2={top + PH} />}</>} {/* prettier-ignore */}
                            {([[B_, "up"], [A_, "down"]] as const).map(([a, col]) => {
                                const end = a[a.length - 1].p, pool = poolLine(a), total = totalPts(a); // prettier-ignore
                                const back = a.slice().reverse().map((u) => "L" + pt(u.p, u.pool)).join("");
                                return (
                                    <g key={col} className={"depth-" + col}>
                                        <path d={`${pool}L${x(end)},${y(0)}L${x(P)},${y(0)}Z`} fill="var(--pool-soft)" />
                                        <path d={`M${total.join("L")}${back}Z`} fill={`var(--${col}-soft)`} />
                                        <path className="poolcurve" d={pool} fill="none" stroke="var(--pool)" strokeWidth="2" strokeDasharray="6 4" />
                                        <path className="ordersline" d={`M${total.join("L")}`} fill="none" stroke={`var(--${col})`} strokeWidth="2" strokeLinejoin="round" />
                                    </g>
                                );
                            })} {/* prettier-ignore */}
                            <line className="axis" x1={W - R} x2={W - R} y1="0" y2={H - Bm} />
                            <text x={x((lo + P) / 2)} y={top + 14} textAnchor="middle" style={{ fontWeight: 600 }}>Buyers</text> {/* prettier-ignore */}
                            <text x={x(hi - span / 2)} y={top + 14} textAnchor="middle" style={{ fontWeight: 600 }}>Sellers</text> {/* prettier-ignore */}
                            {(eb !== null || ea !== null) && (() => {
                                const c = (x(eb !== null ? cl(eb) : P) + x(ea !== null ? cl(ea) : P)) / 2;
                                return <><rect x={c - 30} y={top + 22} width="60" height="18" rx="9" fill="var(--panel)" stroke="var(--line)" /><text id="earnlabel" x={c} y={top + 35} textAnchor="middle" style={{ fill: "var(--ink)", fontWeight: 600 }}>Earning</text></>; // prettier-ignore
                            })()}
                            {/* the person's marked order: a line at its price, labelled with its amount */}
                            {mo && mp >= lo && mp <= hi && (() => {
                                const xx = x(mp), lx = Math.min(Math.max(xx - mw / 2, 2), W - R - mw - 2); // prettier-ignore
                                return (
                                    <g>
                                        <line id="markline" className="markline" x1={xx} x2={xx} y1={top + 48} y2={top + PH} strokeWidth={marked?.lend ? 2.5 : 1.2} />
                                        <path d={`M${xx - 5},${top + PH}L${xx},${top + PH - 7}L${xx + 5},${top + PH}Z`} fill="var(--ink)" />
                                        <rect x={lx} y={top + 46} width={mw} height="20" rx="4" fill="var(--ink)" />
                                        <text id="marklabel" x={lx + mw / 2} y={top + 60} textAnchor="middle" style={{ fill: "var(--bg)", fontWeight: 600 }}>{moText}</text>
                                    </g>
                                ); // prettier-ignore
                            })()}
                            {preview && preview >= lo && preview <= hi && (
                                <g>
                                    <line id="previewline" className="markline" x1={x(preview)} x2={x(preview)} y1={top + 48} y2={top + PH} strokeWidth="1.5" strokeDasharray="5 4" />
                                    <rect x={Math.min(Math.max(x(preview) - 20, 2), W - R - 42)} y={top + 46} width="40" height="20" rx="4" fill="var(--panel)" stroke="var(--ink)" />
                                    <text x={Math.min(Math.max(x(preview), 22), W - R - 22)} y={top + 60} textAnchor="middle" style={{ fill: "var(--ink)", fontWeight: 600 }}>New</text>
                                </g>
                            )} {/* prettier-ignore */}
                            {h && hp !== null && at !== null && (
                                <g>
                                    <line className="cross" x1={x(hp)} x2={x(hp)} y1="0" y2={H - Bm} />
                                    <circle cx={x(hp)} cy={y(h.pool)} r="4" fill="var(--pool)" stroke="var(--panel)" strokeWidth="2" />
                                    <circle cx={x(hp)} cy={y(h.pool + h.orders)} r="4" fill={hp < P ? "var(--up)" : "var(--down)"} stroke="var(--panel)" strokeWidth="2" />
                                </g>
                            )}
                        </svg>,
                ];
            }}
        </Plot>
    );
}
/** How far a price is from the pool's, as the smallest zoom level that holds it. */
/** The lend chart's zoom levels (plugin-2.schema, `depth`): how far each side of the price, in ppm. */
export const SPANS = [20_000, 100_000, 500_000, 2_000_000];
export const zoomFor = (market: Market, price: Price, from: number, levels: number[] = ZOOMS): number => {
    const px = prices(market), d = px.pool ? (Math.abs(px.num(price) - px.pool) / px.pool) * 1e6 : 0; // prettier-ignore
    let z = from;
    while (levels[z] && z < levels.length - 1 && d > levels[z]) z++;
    return z;
};
/** All the orders of one side, in base atoms (for the book's bars). */
export const sideTotal = (levels: Level[]) => levels.reduce((t, l) => t + levelBase(l), 0n);

// ------------------------------------------------------------------- pool
/** Three panels, one time axis: the pool's size, the fees taken, the value of one share. */
export function PoolChart({ market, points, interval, now, inBase, readInto }: { market: Market; points: PoolPoint[]; interval: number; now: number; inBase: boolean; readInto: HTMLElement | null }) {
    const px = prices(market), unitName = (inBase ? market.base.name : market.quote.name) ?? "shares"; // prettier-ignore
    return (
        <Plot label="Pool chart" readInto={readInto}>
            {(W, H, at) => {
                const Bm = 18, top = 18, gap = 22, all = H - Bm - top - 2 * gap, PH = Math.round(all * 0.4), FH = Math.round(all * 0.25), SH = all - PH - FH; // prettier-ignore
                // one row an interval: where the history has no point (the pool did not change), the one before is carried forward
                type Row = PoolRow & { time: number };
                const rows: Row[] = carried(points, interval, now, Math.floor((W - R) / (W < 500 ? 5 : 8))).map((r) => ({ ...r, time: r.start }));
                if (rows.length < 2) return [null, <Empty>No history yet</Empty>]; // prettier-ignore
                const price = (r: Row) => units(r.quote, px.qp) / (units(r.base, px.bp) || 1), dec = inBase ? Math.min(4, px.bp) : 0, fd = inBase ? 6 : 2, most = inBase ? px.bp : px.qp; // prettier-ignore
                const part = (v: { quote: bigint; base: bigint }, precision: number) => (v.base > 0n ? Number(v.quote) / Number(v.base) / 10 ** (precision - px.bp) : 0);
                const size = (r: Row) => (inBase ? 2 * units(r.base, px.bp) : units(r.size_quote, px.qp));
                // fees are taken in both tokens (a buy's in quote, a sell's in base): shown in one, at the interval's price
                const fees = (r: Row) => (inBase ? units(r.fee_base, px.bp) + units(r.fee_quote, px.qp) / (price(r) || 1) : units(r.fee_quote, px.qp) + units(r.fee_base, px.bp) * price(r));
                // one share: its part of both sides, said in one token (both sides are worth the same)
                const share = (r: Row) => 2 * (inBase ? part(r.share_base, px.bp) : part(r.share_quote, px.qp));
                const t0 = rows[0].time, t1 = rows[rows.length - 1].time, slot = (W - R) / rows.length; // prettier-ignore
                const x = (t: number) => ((t - t0) / (t1 - t0 || 1)) * (W - R - slot) + slot / 2;
                let y0 = top;
                const panel = (name: string, f: (r: Row) => number, h: number, kind: "area" | "bars" | "line", d: number) => {
                    const v = rows.map(f), lo = kind === "bars" ? 0 : Math.min(...v), hi = Math.max(...v, 1e-12), pad = kind === "bars" ? 0 : (hi - lo) * 0.12 || hi * 0.01, base = y0; // prettier-ignore
                    const y = (w: number) => base + h - ((w - (lo - pad)) / (hi - lo + 2 * pad || 1)) * h;
                    const dd = rows.map((r, i) => `${i ? "L" : "M"}${x(r.time).toFixed(1)},${y(f(r)).toFixed(1)}`).join("");
                    const bw = Math.max(2, slot - 3);
                    y0 += h + gap;
                    return (
                        <g key={name}>
                            <line className="grid" x1="0" x2={W - R} y1={y(hi)} y2={y(hi)} />
                            <text x={W - R + 6} y={y(hi) + 4}>{about(hi, most, d)}</text>
                            {kind !== "bars" && <text x={W - R + 6} y={y(lo) + 4}>{about(lo, most, d)}</text>}
                            {kind === "bars" && rows.map((r) => <rect key={r.time} className="feebar" x={x(r.time) - bw / 2} y={y(f(r))} width={bw} height={Math.max(0.5, base + h - y(f(r)))} rx="1" fill="var(--pool)" opacity=".75" />)}
                            {kind === "area" && <path d={`${dd}L${x(t1)},${base + h}L${x(t0)},${base + h}Z`} fill="var(--pool-soft)" />}
                            {kind !== "bars" && <path className="poolline" d={dd} fill="none" stroke="var(--pool)" strokeWidth="2" strokeDasharray={kind === "area" ? undefined : "6 4"} />}
                            <text x="6" y={base - 6} style={{ fontWeight: 600 }}>{name}</text>
                        </g>
                    ); // prettier-ignore
                };
                const total = rows.reduce((t, r) => t + fees(r), 0);
                const hover = at === null ? null : rows[Math.min(rows.length - 1, Math.max(0, Math.floor(at / slot)))];
                const r = hover ?? rows[rows.length - 1], every = Math.ceil(rows.length / (W < 500 ? 3 : 6)); // prettier-ignore
                return [
                            <>
                                <span className="key">Pool size <b>{about(size(r), most, dec)} {unitName}</b></span>
                                <span className="key">Fees <b>{about(fees(r), most, fd)}</b></span>
                                <span className="key">Shown <b className="feetotal">{about(total, most, fd)}</b></span>
                                <span className="key">One share <b>{about(share(r), most, fd)}</b></span>
                                <span className="faint">{shortStamp(r.time)}</span>
                            </>
                        , // prettier-ignore
                        <svg viewBox={`0 0 ${W} ${H}`} width={W} height={H}>
                            {panel("Pool size", size, PH, "area", dec)}
                            {panel("Fees", fees, FH, "bars", fd)}
                            {panel("One share", share, SH, "line", fd)}
                            {rows.map((row, i) => (i >= Math.ceil(every / 2) && (i - Math.ceil(every / 2)) % every === 0 ? <text key={row.time} x={x(row.time)} y={H - 4} textAnchor="middle">{tickText(row.time, interval)}</text> : null))} {/* prettier-ignore */}
                            <line className="axis" x1={W - R} x2={W - R} y1="0" y2={H - Bm} />
                            {hover && <line className="cross phx" x1={x(hover.time)} x2={x(hover.time)} y1="0" y2={H - Bm} />}
                        </svg>,
                ];
            }}
        </Plot>
    );
}

// ------------------------------------------------------------------- rate
/** Stage 2. Above: the rate, a step line. Below: what is borrowed against the pool, and its target. One token at a time. */
export function RateChart({ points: history, rule, target, interval, readInto }: { points: RatePoint[]; rule: { floor: Ppm; ceiling: Ppm }; target: number; interval: number; readInto: HTMLElement | null }) {
    return (
        <Plot label="Rate chart" readInto={readInto}>
            {(W, H, at) => {
                const Bm = 20, top = 10, gap = 26, all = H - Bm - top - gap, PH = Math.round(all * 0.58), UH = all - PH, utop = top + PH + gap; // prettier-ignore
                // what is borrowed against what could be: the figure the rate follows
                const points = history.map((p) => ({ time: p.start, rate: p.rate_ppm, utilisation: p.lendable > 0n ? Number((p.borrowed * 1_000_000n) / p.lendable) : 0 }));
                const rows = points.slice(0, Math.floor((W - R) / (W < 500 ? 4 : 6))).reverse();
                if (rows.length < 2) return [null, <Empty>No history yet</Empty>]; // prettier-ignore
                const t0 = rows[0].time, t1 = rows[rows.length - 1].time + interval; // prettier-ignore
                const rmax = Math.max(...rows.map((r) => r.rate)) * 1.15, umax = Math.max(target, ...rows.map((r) => r.utilisation)) * 1.15, umin = Math.min(target, ...rows.map((r) => r.utilisation)) * 0.85; // prettier-ignore
                const x = (t: number) => ((t - t0) / (t1 - t0)) * (W - R), y = (v: number) => top + PH - (v / rmax) * PH, yu = (v: number) => utop + UH - ((v - umin) / (umax - umin)) * UH; // prettier-ignore
                const ty = yu(target), last = rows[rows.length - 1], every = Math.ceil(rows.length / (W < 500 ? 3 : 6)); // prettier-ignore
                const hp = at === null ? null : t0 + (Math.min(Math.max(at, 0), W - R) / (W - R)) * (t1 - t0);
                const r = hp === null ? last : ([...rows].reverse().find((q) => q.time <= hp) ?? rows[0]);
                const over = r.utilisation > target;
                const util = rows.map((q, i) => `${i ? "L" : "M"}${x(q.time).toFixed(1)},${yu(q.utilisation).toFixed(1)}`).join("");
                const above = rows.map((q, i) => `${i ? "L" : "M"}${x(q.time).toFixed(1)},${Math.min(ty, yu(q.utilisation)).toFixed(1)}`).join("") + `L${x(last.time)},${ty}L0,${ty}Z`;
                const rate = rows.map((q, i) => (i ? `H${x(q.time).toFixed(1)}V` : "M0,") + y(q.rate).toFixed(1)).join("") + `H${W - R}`;
                return [
                            <>
                                <span className="key" id="k-rate">Rate <b>{pct(r.rate)}</b></span>
                                <span className="key" id="k-util">Borrowed / pool <b>{over ? "▲" : "▼"} {pct(r.utilisation)}</b></span>
                                <span className="key" id="k-target">Target <b>{pct(target)}</b></span>
                                <span className="faint">{shortStamp(r.time)}</span>
                            </>
                        , // prettier-ignore
                        <svg viewBox={`0 0 ${W} ${H}`} width={W} height={H}>
                            {[1, 2, 3].map((i) => <g key={i}><line className="grid" x1="0" x2={W - R} y1={y((rmax * i) / 3.3)} y2={y((rmax * i) / 3.3)} /><text x={W - R + 6} y={y((rmax * i) / 3.3) + 4}>{pct((rmax * i) / 3.3)}</text></g>)} {/* prettier-ignore */}
                            <line className="grid" x1="0" x2={W - R} y1={yu(umin + (umax - umin) * 0.9)} y2={yu(umin + (umax - umin) * 0.9)} />
                            <text x={W - R + 6} y={yu(umin + (umax - umin) * 0.9) + 4}>{pct(umin + (umax - umin) * 0.9)}</text>
                            {rows.map((q, i) => (i >= Math.ceil(every / 2) && (i - Math.ceil(every / 2)) % every === 0 ? <text key={q.time} x={x(q.time)} y={H - 5} textAnchor="middle">{tickText(q.time, interval)}</text> : null))} {/* prettier-ignore */}
                            {([[rule.floor, "Floor"], [rule.ceiling, "Ceiling"]] as const).map(([v, name]) => v <= rmax && (
                                <g key={name}><line x1="0" x2={W - R} y1={y(v)} y2={y(v)} stroke="var(--ink3)" strokeWidth="1" strokeDasharray="1 5" /><text x="6" y={y(v) - 5} style={{ fill: "var(--ink3)" }}>{name} {pct(v)}</text></g>
                            ))} {/* prettier-ignore */}
                            <text x="6" y={top + 12} style={{ fontWeight: 600 }}>Rate</text>
                            <text x="6" y={utop - 6} style={{ fontWeight: 600 }}>Borrowed / pool</text>
                            <line id="g-target" x1="0" x2={W - R} y1={ty} y2={ty} stroke="var(--ink)" strokeWidth="1.2" strokeDasharray="6 4" />
                            <rect x={W - R + 1} y={ty - 9} width={R - 3} height="18" rx="4" fill="var(--panel)" stroke="var(--ink3)" />
                            <text x={W - R + 6} y={ty + 4} style={{ fill: "var(--ink)", fontWeight: 600 }}>{fixed(target / 1e4, 1)}% ◂</text>
                            {/* above the target the area is filled: there the rate climbs */}
                            <path d={above} fill="var(--ink3)" opacity=".28" />
                            <path id="util-line" d={util} fill="none" stroke="var(--ink2)" strokeWidth="1.6" />
                            <path id="rate-line" d={rate} fill="none" stroke="var(--ink)" strokeWidth="2" />
                            <line className="axis" x1={W - R} x2={W - R} y1="0" y2={H - Bm} />
                            <line className="axis" x1="0" x2={W - R} y1={top + PH + 8} y2={top + PH + 8} />
                            {hp !== null && <line className="cross" x1={x(hp)} x2={x(hp)} y1="0" y2={H - Bm} />}
                        </svg>,
                ];
            }}
        </Plot>
    );
}
