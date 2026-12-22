// THE DRAWINGS' KIT: what every drawing of the docs and of the landing page is made of. Inline SVG, drawn by these
// components from figures of lib/example.ts: no picture file, no charting package, nothing fetched.
//
// A DRAWING IS READ AT 390 PX: its canvas is 360 units wide and is never shown smaller than that scale allows, so
// its words stay words (12 units and more). On a wide page it is shown a little larger, never stretched to the page.
// WHOSE MONEY IT IS is said three ways at once, never by colour alone: the words in the box, a mark at its left, and
// the key under the drawing. A loan is hatched as well. The colours are the page's own (docs.css), in the person's
// scheme. Each drawing has a caption and a text for a screen reader; a chart also has its figures as a table and a
// slider that reads one point at a time (the pointer does the same).
import { type ReactNode, useId, useState } from "react";

import { Link } from "../components/top";
import type { Features } from "../hooks";
import { usePage } from "../view";
import { DOCS, type DocName, docNamed } from "./contents";
import "./kit.css";

/** Whose it is: yours, the pool's, borrowed (owed), held by the exchange for an order, or somebody else's. */
export type Who = "you" | "pool" | "owed" | "held" | "other";
const WHO: Record<Who, string> = { you: "Yours", pool: "The pool's", owed: "Borrowed", held: "Held by the exchange", other: "Another trader's" };

/** A claim of the page: `k` is the name its source is listed under (docs/sources.ts; the mock's `?review=1` lists them). */
export const C = ({ k, children }: { k: string; children: ReactNode }) => <span data-claim={k}>{children}</span>;

/** What the drawings share: the hatch of a loan, and the hatch (in ink) of where a forced sale is made. Once on a page. */
export const Defs = () => (
    <svg className="figdefs" width="0" height="0" aria-hidden="true" focusable="false">
        <defs>
            <pattern id="fig-hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
                <line x1="0" y1="0" x2="0" y2="6" />
            </pattern>
            <pattern id="fig-hatch-ink" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(-45)">
                <line x1="0" y1="0" x2="0" y2="6" />
            </pattern>
        </defs>
    </svg>
);

/** A drawing: its canvas, its key, its caption and what a screen reader says of it. */
export function Fig({ id, title, alt, caption, h, w = 360, wide, keys, children, after }: {
    id: string; title: string; alt: string; caption: ReactNode; h: number; w?: number; /** May be shown wider than a phone. */ wide?: boolean;
    keys?: Who[]; children: ReactNode; /** Under the canvas: a reader of the chart, its table. */ after?: ReactNode;
}) {
    return (
        <figure className={"fig" + (wide ? " wide" : "")} id={id} data-fig={id}>
            <svg viewBox={`0 0 ${w} ${h}`} role="img" aria-labelledby={`${id}-t ${id}-d`}>
                <title id={`${id}-t`}>{title}</title>
                <desc id={`${id}-d`}>{alt}</desc>
                {children}
            </svg>
            {keys && (
                <ul className="figkey" aria-label="Key">
                    {keys.map((k) => <li key={k}><svg viewBox="0 0 18 12" aria-hidden="true" className={"who-" + k}><rect className="box" x="0.5" y="0.5" width="17" height="11" rx="3" />{k === "owed" && <rect className="hatch" x="0.5" y="0.5" width="17" height="11" rx="3" />}<rect className="side" x="0" y="0" width="4" height="12" rx="2" /></svg>{WHO[k]}</li>)}
                </ul>
            )}
            {after}
            <figcaption><b>{title}.</b> {caption}</figcaption>
        </figure>
    ); // prettier-ignore
}

/** A box of money: whose it is, what it is called, one or two lines about it, and (right) a figure or who may take it out. */
export function Node({ x, y, w, h = 46, who, title, lines = [], right, mark }: { x: number; y: number; w: number; h?: number; who: Who; title: string; lines?: string[]; right?: string; /** A word at the right of the title, in a tag. */ mark?: string }) {
    const tagW = mark ? mark.length * 5.6 + 12 : 0;
    return (
        <g className={"node who-" + who} data-node={title}>
            <rect className="box" x={x} y={y} width={w} height={h} rx="8" />
            {who === "owed" && <rect className="hatch" x={x} y={y} width={w} height={h} rx="8" />}
            <rect className="side" x={x} y={y} width="5" height={h} rx="2.5" />
            <text className="t" x={x + 14} y={y + (lines.length ? 18 : h / 2 + 4.5)}>{title}</text>
            {lines.map((l, i) => <text key={i} className="s" x={x + 14} y={y + 33 + i * 14}>{l}</text>)}
            {right && <text className="t num" x={x + w - 10} y={y + (lines.length ? 18 : h / 2 + 4.5)} textAnchor="end">{right}</text>}
            {mark && <g className="can"><rect x={x + w - tagW - 8} y={y + 6} width={tagW} height="17" rx="8.5" /><text x={x + w - 8 - tagW / 2} y={y + 18} textAnchor="middle">{mark}</text></g>}
        </g>
    ); // prettier-ignore
}

/** A movement of money: from one point to another, with its number in the story and a few words. */
export function Arrow({ from, to, n, label, sub, at = "right", who, faint }: {
    from: [number, number]; to: [number, number]; n?: number; label?: string; sub?: string;
    /** Where its words stand beside the middle of it. */ at?: "right" | "left" | "above" | "below"; who?: Who; faint?: boolean;
}) {
    const [x1, y1] = from, [x2, y2] = to, a = Math.atan2(y2 - y1, x2 - x1), mx = (x1 + x2) / 2, my = (y1 + y2) / 2; // prettier-ignore
    const head = [[0, 0], [-8, -4], [-8, 4]].map(([hx, hy]) => `${(x2 + hx * Math.cos(a) - hy * Math.sin(a)).toFixed(1)},${(y2 + hx * Math.sin(a) + hy * Math.cos(a)).toFixed(1)}`).join(" "); // prettier-ignore
    const pad = n ? 13 : 7;
    const tx = at === "right" ? mx + pad : at === "left" ? mx - pad : mx, ty = at === "above" ? my - (sub ? 22 : 9) : at === "below" ? my + 17 : my + (sub ? -2 : 4); // prettier-ignore
    const anchor = at === "right" ? "start" : at === "left" ? "end" : "middle";
    return (
        <g className={"flow" + (who ? " who-" + who : "") + (faint ? " faint" : "")}>
            <line x1={x1} y1={y1} x2={x2 - 6 * Math.cos(a)} y2={y2 - 6 * Math.sin(a)} />
            <polygon points={head} />
            {n !== undefined && <g className="step"><circle cx={mx} cy={my} r="9" /><text x={mx} y={my + 4} textAnchor="middle">{n}</text></g>}
            {label && <text className="t" x={tx} y={ty} textAnchor={anchor}>{label}</text>}
            {sub && <text className="s" x={tx} y={ty + 14} textAnchor={anchor}>{sub}</text>}
        </g>
    );
}

/** Words on a drawing. */
export const Say = ({ x, y, children, small, end, mid, strong }: { x: number; y: number; children: ReactNode; small?: boolean; end?: boolean; mid?: boolean; strong?: boolean }) => (
    <text className={(small ? "s" : "t") + (strong ? " strong" : "")} x={x} y={y} textAnchor={end ? "end" : mid ? "middle" : "start"}>{children}</text>
); // prettier-ignore

// --------------------------------------------------------------------- charts
export type PlotMark = { x: number; y: number; label?: string };
/** A stretch of a chart, named above it: from one value along the chart to another. */
export type PlotSpan = { from: number; to: number; label: string };
/**
 * A LINE OVER TIME (or over an amount), one line: the axis says its values, a few points are named on it, and no
 * number stands on every point. Under it a slider reads one point at a time in words (the pointer over the chart
 * moves it), and the figures are there as a table.
 */
export function Plot({ id, title, alt, caption, xs, ys, yFrom, yTo, yTicks, xTicks, fx, fy, rules = [], zone, marks = [], spans = [], read, head, rows, who = "other", h = 220, step }: {
    id: string; title: string; alt: string; caption: ReactNode; xs: number[]; ys: number[]; yFrom: number; yTo: number; yTicks: number[]; xTicks: number[];
    fx: (x: number) => string; fy: (y: number) => string;
    /** A level named across the chart. */ rules?: { y: number; label: string; /** Its words stand at the left end. */ left?: boolean }[];
    /** A hatched band between two values, named. */ zone?: { from: number; to: number; label: string };
    marks?: PlotMark[]; /** Stretches named above the chart, in words. */ spans?: PlotSpan[]; /** What the slider says of point i. */ read: (i: number) => ReactNode;
    /** The table: its head and a row for each point (or for the points that say something). */ head: string[]; rows: (string | number)[][];
    who?: Who; h?: number; /** The line holds its value until the next point (a rate that moves in steps). */ step?: boolean;
}) {
    const W = 360, L = 46, R = 10, T = spans.length ? 30 : 12, B = 26, pw = W - L - R, ph = h - T - B; // prettier-ignore
    const [at, setAt] = useState(0), name = useId(); // prettier-ignore
    const x0 = xs[0], x1 = xs[xs.length - 1]; // prettier-ignore
    const X = (x: number) => L + ((x - x0) / (x1 - x0)) * pw, Y = (y: number) => T + (1 - (Math.min(yTo, Math.max(yFrom, y)) - yFrom) / (yTo - yFrom)) * ph; // prettier-ignore
    const d = xs.map((x, i) => (i === 0 ? `M${X(x).toFixed(1)} ${Y(ys[i]).toFixed(1)}` : step ? `H${X(x).toFixed(1)}V${Y(ys[i]).toFixed(1)}` : `L${X(x).toFixed(1)} ${Y(ys[i]).toFixed(1)}`)).join("");
    const nearest = (clientX: number, box: DOMRect) => {
        const x = x0 + ((((clientX - box.left) / box.width) * W - L) / pw) * (x1 - x0);
        return xs.reduce((best, v, i) => (Math.abs(v - x) < Math.abs(xs[best] - x) ? i : best), 0);
    };
    return (
        <Fig id={id} title={title} alt={alt} caption={caption} h={h} wide after={
            <>
                <label className="reader" htmlFor={name}>
                    <input id={name} type="range" min={0} max={xs.length - 1} step={1} value={at} onChange={(e) => setAt(Number(e.target.value))} />
                    <output htmlFor={name} aria-live="polite">{read(at)}</output>
                </label>
                {/* (A table of many columns is too wide for a phone: there each row is a block, its figures two abreast, each under its column's head. kit.css) */}
                <details className={head.length > 4 ? "figtable many" : "figtable"}>
                    <summary>The figures as a table</summary>
                    <table><thead><tr>{head.map((c) => <th key={c} scope="col">{c}</th>)}</tr></thead><tbody>{rows.map((r, i) => <tr key={i}>{r.map((c, j) => <td key={j} data-h={head[j]}>{c}</td>)}</tr>)}</tbody></table>
                </details>
            </>
        }>
            <g className={"plot who-" + who} onPointerMove={(e) => setAt(nearest(e.clientX, e.currentTarget.ownerSVGElement!.getBoundingClientRect()))}>
                <rect className="hit" x={L} y={T} width={pw} height={ph} />
                {yTicks.map((t) => <g key={t} className="tick"><line x1={L} y1={Y(t)} x2={W - R} y2={Y(t)} /><text x={L - 6} y={Y(t) + 4} textAnchor="end">{fy(t)}</text></g>)}
                {xTicks.map((t) => (X(t) > W - 24 ? <text key={t} className="xt" x={W - 2} y={h - 8} textAnchor="end">{fx(t)}</text> : <text key={t} className="xt" x={X(t)} y={h - 8} textAnchor="middle">{fx(t)}</text>))}
                {zone && <g className="zone"><rect x={L} y={Y(zone.to)} width={pw} height={Y(zone.from) - Y(zone.to)} /><text x={L + 6} y={Y(zone.from) - 6}>{zone.label}</text></g>}
                {spans.map((s, i) => <g key={i} className="span">{i > 0 && <line x1={X(s.from)} y1={T - 7} x2={X(s.from)} y2={T + ph} />}<path d={`M${(X(s.from) + 3).toFixed(1)} ${T - 5}H${(X(s.to) - 3).toFixed(1)}`} /><text x={((X(s.from) + X(s.to)) / 2).toFixed(1)} y={T - 11} textAnchor="middle">{s.label}</text></g>)}
                {rules.map((r) => <g key={r.label} className="rule"><line x1={L} y1={Y(r.y)} x2={W - R} y2={Y(r.y)} /><text x={r.left ? L + 6 : W - R - 4} y={Y(r.y) - 5} textAnchor={r.left ? "start" : "end"}>{r.label}</text></g>)}
                <path className="ln" d={d} />
                {marks.map((m, i) => <g key={i} className="mark"><circle cx={X(m.x)} cy={Y(m.y)} r="4.5" />{m.label && <text x={X(m.x)} y={Y(m.y) - 9} textAnchor="middle">{m.label}</text>}</g>)}
                <g className="at"><line x1={X(xs[at])} y1={T} x2={X(xs[at])} y2={T + ph} /><circle cx={X(xs[at])} cy={Y(ys[at])} r="4.5" /></g>
            </g>
        </Fig>
    ); // prettier-ignore
}

// ------------------------------------------------------------- the page's parts
/**
 * A small table that is read, not scanned: the first cell of a row names it. On a phone each row is a block, and each
 * cell stands under its column's head (kit.css), so nothing of it is off the side of the window.
 */
export function Rows({ id, head, rows }: { id?: string; head: string[]; rows: ReactNode[][] }) {
    return (
        <table className="plain" id={id}>
            <thead><tr>{head.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
            <tbody>
                {rows.map((r, i) => <tr key={i}>{r.map((c, j) => (j === 0 ? <th key={j} scope="row">{c}</th> : <td key={j} data-h={head[j]}>{c}</td>))}</tr>)}
            </tbody>
        </table>
    ); // prettier-ignore
}
/** The fine print of a page: said as plainly as what the page promises. */
export const Fine = ({ children }: { children: ReactNode }) => (
    <section className="fine" id="fine" aria-labelledby="fine-h">
        <h2 id="fine-h">Fine print</h2>
        <ul>{children}</ul>
    </section>
);
/** The way to the page after this one. */
export function Next({ after }: { after: DocName }) {
    const next = DOCS[DOCS.findIndex((d) => d.name === after) + 1];
    return (
        <nav className="next" aria-label="Next">
            {next ? <Link to={{ at: "docs", doc: next.name, part: null }} data-next={next.name}><small>Next</small><b>{next.title}</b><span>{next.line}</span></Link>
                : <Link to={{ at: "landing", part: "limits" }} data-next="limits"><small>Next</small><b>Limits and fine print</b><span>What is in the exchange&rsquo;s hands, what can be refused, what is not here yet.</span></Link>}
        </nav>
    ); // prettier-ignore
}

/** A way to another page of the docs, by that page's own title. Nothing where the page is not written: no way leads nowhere. */
export function DocLink({ to, part, children }: { to: DocName; part?: string; children?: ReactNode }) {
    const d = docNamed(to);
    return d ? <Link to={{ at: "docs", doc: to, part: part ?? null }} data-doclink={to}>{children ?? d.title}</Link> : null;
}

/** WHAT OF THE EXCHANGE IS ON THIS NETWORK, as the page's own flags say it (`features`): never written by hand. */
export type Part = "spot" | "margin" | "lending" | "stops" | "exit";
export const PARTS: { part: Part; name: string; what: string; doc: DocName }[] = [
    { part: "spot", name: "Spot trading, the pool and its shares", what: "Orders, the pool, pool shares, new markets.", doc: "pool" },
    { part: "margin", name: "Margin", what: "Buying or selling more than a margin account holds, on a loan from the pool.", doc: "margin" },
    { part: "lending", name: "Lending from an order", what: "A resting order whose waiting funds earn interest.", doc: "lending" },
    { part: "stops", name: "Stop orders", what: "An order sent when the price reaches one you set.", doc: "stops" },
    { part: "exit", name: "Leaving the pool a part at a time", what: "Where a pool lends, what leaves it is paid out a little at a time, not all at once.", doc: "shares" },
];
/**
 * Whether a part is on this network. The page itself is spot, the pool and its shares; the rest follows the flags
 * (hooks.ts `Features`: `stage2` is the mock-up's switch for all of them at once).
 */
export const here = (f: Features, part: Part): boolean =>
    part === "spot" ? true : part === "margin" ? f.stage2 || !!f.margin : part === "lending" ? !!f.lending : part === "stops" ? f.stage2 || !!f.margin_stops : f.stage2;
/**
 * One line on a page about a part that is not on this network: with the way to the status box. Nothing where it is.
 * `children`: what the line says of the place it stands at, where that is not the page's whole subject.
 */
export function NotHere({ part, children }: { part: Part; children?: ReactNode }) {
    const { features } = usePage();
    if (here(features, part)) return null;
    return (
        <p className="nothere" data-nothere={part} role="note">
            <svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6.5" /><path d="M8 4.5v4M8 11v.5" /></svg>
            <span><b>Not on this network.</b> {children ?? <>This page says how {PARTS.find((p) => p.part === part)!.name.toLowerCase()} works where it is switched on.</>} <Link to={{ at: "landing", part: "status" }}>What is on this network</Link></span>
        </p>
    );
}
