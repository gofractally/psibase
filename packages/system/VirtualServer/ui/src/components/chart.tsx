// The page's charts, drawn as SVG here: a line, stacked areas, and
// candles, one column to a bar of the range chosen. One measure to a
// chart. Under the pointer (or the arrow keys) each gives that bar's
// figures; with nothing pointed at, the latest bar's. The same figures can
// be opened as a table.
import { type KeyboardEvent, type PointerEvent, type ReactNode, useEffect, useRef, useState } from "react";

import { axis, columnAt, columns, place } from "@/lib/scale";

/**
 * The drawing's width in its own units. On a wide card the drawing is 520 units scaled up to the card. ON A NARROW
 * ONE (a phone) IT IS THE CARD'S OWN WIDTH, one unit to a point, so that the axis' text is the size the style
 * says (11 pt, Apple's least) and not that size scaled down with the drawing.
 */
const WIDE = 520;
const NARROW = 260;
const H = 190;
const LEFT = 68;
const RIGHT = 10;
const TOP = 10;
const BOTTOM = 22;

export type Series = {
    label: string;
    /** The series' fixed colour: in use, reserved, the system's, the pool's. */
    color: 1 | 2 | 3 | 4;
    values: number[];
};

export type Candle = { open: number; high: number; low: number; close: number };

type Shape =
    | { kind: "line"; series: Series }
    | { kind: "stack"; series: Series[]; ceiling?: { label: string; values: number[] } }
    | { kind: "candle"; candles: Candle[] };

type Props = Shape & {
    /** For the tests and for `aria-label`. */
    id: string;
    title: string;
    /** When each column starts, in seconds since 1970, oldest first. */
    times: number[];
    /** A column's time as the figures and the axis say it. */
    stamp: (time: number) => string;
    /** A value as the axis and the figures say it. */
    format: (value: number) => string;
    /** Said in place of the chart when there are no columns. */
    empty?: string;
    /** Whether the axis starts at zero (a quantity) or near the least value (a price). */
    fromZero?: boolean;
    /** The least the axis reaches, whatever the figures: so that an empty chart has a scale that says something. */
    least?: number;
};

/** The figures of column `i`: what the pointer shows, and a row of the table. */
const figures = (props: Props, i: number): [string, string][] => {
    const { format } = props;
    switch (props.kind) {
        case "line":
            return [[props.series.label, format(props.series.values[i])]];
        case "stack":
            return [
                ...props.series.map((s): [string, string] => [s.label, format(s.values[i])]),
                ...(props.ceiling ? [[props.ceiling.label, format(props.ceiling.values[i])] as [string, string]] : []),
            ];
        case "candle": {
            const c = props.candles[i];
            return [
                ["start", format(c.open)],
                ["high", format(c.high)],
                ["low", format(c.low)],
                ["end", format(c.close)],
            ];
        }
    }
};

const extent = (props: Props): [number, number] => {
    const all: number[] = [];
    if (props.kind === "line") all.push(...props.series.values);
    if (props.kind === "candle") for (const c of props.candles) all.push(c.high, c.low);
    if (props.kind === "stack") {
        props.times.forEach((_, i) => all.push(props.series.reduce((sum, s) => sum + s.values[i], 0)));
        if (props.ceiling) all.push(...props.ceiling.values);
        all.push(0);
    }
    return [Math.min(...all), Math.max(...all)];
};

export const Chart = (props: Props) => {
    const { id, title, times, stamp, format, empty, fromZero = false, least = 0 } = props;
    const [pointed, setPointed] = useState<number | null>(null);
    const [table, setTable] = useState(false);
    const [W, setW] = useState(WIDE);
    const frame = useRef<HTMLDivElement>(null);
    const n = times.length;
    const drawnAtAll = n > 0;
    useEffect(() => {
        const el = frame.current;
        if (!el || typeof ResizeObserver === "undefined") return;
        const fit = () => {
            const width = Math.round(el.clientWidth);
            if (width > 0) setW(Math.max(NARROW, Math.min(WIDE, width)));
        };
        fit();
        const watch = new ResizeObserver(fit);
        watch.observe(el);
        return () => watch.disconnect();
    }, [drawnAtAll]);

    if (n === 0) {
        return (
            <p className="text-muted-foreground py-10 text-center text-sm" data-testid={`${id}-empty`}>
                {empty ?? "No figures yet for this range."}
            </p>
        );
    }

    const [min, max] = extent(props);
    const { marks, low, high } = axis(min, Math.max(max, least), fromZero || props.kind === "stack");
    const xs = columns(n, LEFT, W - RIGHT);
    const y = (value: number) => place(value, low, high, H - BOTTOM, TOP);
    const shown = pointed !== null && pointed < n ? pointed : n - 1;
    const path = (values: number[]) => values.map((v, i) => `${i === 0 ? "M" : "L"}${xs[i].toFixed(1)},${y(v).toFixed(1)}`).join("");

    const marksOfX = n === 1 ? [0] : n === 2 ? [0, 1] : [0, Math.floor((n - 1) / 2), n - 1];

    let drawn: ReactNode = null;
    if (props.kind === "line") {
        const { values, color } = props.series;
        drawn = (
            <>
                {n > 1 && <path className={`line s${color}`} d={path(values)} />}
                <circle className={`dot f${color}`} cx={xs[shown]} cy={y(values[shown])} r={4} />
            </>
        );
    } else if (props.kind === "stack") {
        // Each series sits on the ones before it; a 2px surface line parts them.
        const base = times.map(() => 0);
        const half = n > 1 ? (xs[1] - xs[0]) / 2 : (W - RIGHT - LEFT) / 2;
        drawn = (
            <>
                {props.series.map((s) => {
                    const from = [...base];
                    s.values.forEach((v, i) => (base[i] += v));
                    const to = [...base];
                    // A single day is a band across the plot: an area needs width.
                    if (n === 1) {
                        const [top, bottom] = [y(to[0]), y(from[0])];
                        return <rect key={s.label} className={`area f${s.color}`} x={xs[0] - half} y={top} width={2 * half} height={Math.max(0, bottom - top)} />;
                    }
                    const upper = to.map((v, i) => `${xs[i].toFixed(1)},${y(v).toFixed(1)}`);
                    const lower = from.map((v, i) => `${xs[i].toFixed(1)},${y(v).toFixed(1)}`).reverse();
                    return <polygon key={s.label} className={`area f${s.color}`} points={[...upper, ...lower].join(" ")} />;
                })}
                {props.ceiling && (
                    <path
                        className="ref"
                        d={n === 1 ? `M${LEFT},${y(props.ceiling.values[0])}L${W - RIGHT},${y(props.ceiling.values[0])}` : path(props.ceiling.values)}
                        fill="none"
                    />
                )}
            </>
        );
    } else {
        const width = Math.max(2, Math.min(14, ((W - RIGHT - LEFT) / n) * 0.6));
        drawn = (
            <>
                {props.candles.map((c, i) => {
                    const [top, bottom] = [y(Math.max(c.open, c.close)), y(Math.min(c.open, c.close))];
                    return (
                        <g key={times[i]}>
                            <line className="wick" x1={xs[i]} x2={xs[i]} y1={y(c.high)} y2={y(c.low)} />
                            <rect
                                className={`body ${c.close >= c.open ? "up" : "down"}`}
                                x={xs[i] - width / 2}
                                y={top}
                                width={width}
                                height={Math.max(1.5, bottom - top)}
                            />
                        </g>
                    );
                })}
            </>
        );
    }

    const point = (event: PointerEvent<SVGSVGElement>) => {
        const box = event.currentTarget.getBoundingClientRect();
        if (box.width === 0) return;
        setPointed(columnAt(((event.clientX - box.left) / box.width) * W, n, LEFT, W - RIGHT));
    };
    const key = (event: KeyboardEvent<SVGSVGElement>) => {
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        event.preventDefault();
        setPointed(Math.max(0, Math.min(n - 1, shown + (event.key === "ArrowLeft" ? -1 : 1))));
    };

    return (
        <div className="vz-root" ref={frame}>
            <p className="text-muted-foreground flex min-h-5 flex-wrap gap-x-3 text-xs tabular-nums" data-testid={`${id}-figures`}>
                <span className="text-foreground font-medium">{stamp(times[shown])}</span>{" "}
                {figures(props, shown).map(([label, value]) => (
                    <span key={label}>
                        {label} <span className="text-foreground">{value}</span>{" "}
                    </span>
                ))}
            </p>
            <svg
                className="vz"
                viewBox={`0 0 ${W} ${H}`}
                role="img"
                aria-label={`${title}. Use the left and right arrow keys to read each bar.`}
                tabIndex={0}
                data-testid={`${id}-chart`}
                onPointerMove={point}
                onPointerDown={point}
                onPointerLeave={() => setPointed(null)}
                onKeyDown={key}
                onBlur={() => setPointed(null)}
            >
                {marks.map((mark) => (
                    <g key={mark}>
                        <line className="grid" x1={LEFT} x2={W - RIGHT} y1={y(mark)} y2={y(mark)} />
                        <text x={LEFT - 6} y={y(mark) + 3} textAnchor="end">
                            {format(mark)}
                        </text>
                    </g>
                ))}
                {marksOfX.map((i, at) => (
                    <text key={i} x={xs[i]} y={H - 6} textAnchor={n === 1 ? "middle" : at === 0 ? "start" : at === marksOfX.length - 1 ? "end" : "middle"}>
                        {stamp(times[i])}
                    </text>
                ))}
                {drawn}
                {pointed !== null && <line className="cross" x1={xs[shown]} x2={xs[shown]} y1={TOP} y2={H - BOTTOM} />}
            </svg>
            <details className="text-xs" onToggle={(event) => setTable((event.target as HTMLDetailsElement).open)}>
                <summary className="text-muted-foreground cursor-pointer select-none">Figures as a table</summary>
                {table && (
                    <div className="max-h-56 overflow-auto">
                        <table className="w-full tabular-nums" data-testid={`${id}-table`}>
                            <thead>
                                <tr className="text-muted-foreground text-left">
                                    <th className="py-1 pr-3 font-medium">From</th>
                                    {figures(props, 0).map(([label]) => (
                                        <th key={label} className="py-1 pr-3 text-right font-medium">
                                            {label}
                                        </th>
                                    ))}
                                </tr>
                            </thead>
                            <tbody>
                                {times.map((time, i) => (
                                    <tr key={time} className="border-t">
                                        <td className="py-1 pr-3">{stamp(time)}</td>
                                        {figures(props, i).map(([label, value]) => (
                                            <td key={label} className="py-1 pr-3 text-right">
                                                {value}
                                            </td>
                                        ))}
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </details>
        </div>
    );
};

/** A chart's key: a colour and its name, for each of two or more series. */
export const Key = ({ entries }: { entries: { label: string; swatch: "k1" | "k2" | "k3" | "k4" | "hollow" | null }[] }) => (
    <p className="vz-root text-muted-foreground flex flex-wrap gap-x-4 text-xs">
        {entries.map(({ label, swatch }) => (
            <span key={label}>
                {swatch && <i className={`vz-sw ${swatch}`} />}
                {label}
            </span>
        ))}
    </p>
);
