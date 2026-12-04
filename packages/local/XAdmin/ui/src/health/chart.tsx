// A figure over time, for the health page (gofractally/psibase#2396).
//
// One axis, from 0. A line per series, 2px, in the series' own colour
// wherever it appears; a single series has a light wash under it, and where
// the points are intervals of a range, the wash is the interval's least to
// greatest. A gap in the records is a gap in the line. The pointer (or the
// arrow keys, with the plot in focus) picks a moment, and one readout gives
// every series there. "Table" shows the same numbers as a table.
import { useEffect, useId, useMemo, useRef, useState } from "react";

import { Button } from "@shared/shadcn/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@shared/shadcn/ui/card";

import { type Line, type Unit, axisSteps, formatSeconds, formatValue } from "./series";

const HEIGHT = 168;
const TOP = 8;
const BOTTOM = 22;
const LEFT = 58;
const RIGHT = 12;
const LABELS = 112;

const TIME_STEPS = [5, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400, 21600, 43200, 86400, 172800];

const two = (n: number) => String(n).padStart(2, "0");
const clock = (time: number, withSeconds: boolean) => {
    const d = new Date(time * 1000);
    return `${two(d.getHours())}:${two(d.getMinutes())}${withSeconds ? `:${two(d.getSeconds())}` : ""}`;
};
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const day = (time: number) => {
    const d = new Date(time * 1000);
    return `${DAYS[d.getDay()]} ${d.getDate()}`;
};

/** The words for a moment on the axis and in the readout. */
export const timeLabel = (time: number, span: number, step: number) =>
    span > 86400 ? (step >= 86400 ? day(time) : `${day(time)} ${clock(time, false)}`) : clock(time, step < 60);

const useWidth = () => {
    const ref = useRef<HTMLDivElement>(null);
    const [width, setWidth] = useState(0);
    useEffect(() => {
        const element = ref.current;
        if (!element) return;
        const observer = new ResizeObserver(() => setWidth(element.clientWidth));
        observer.observe(element);
        setWidth(element.clientWidth);
        return () => observer.disconnect();
    }, []);
    return [ref, width] as const;
};

export interface TimeChartProps {
    title: string;
    /** What the title leaves unsaid, in a few words. */
    note?: string;
    unit: Unit;
    lines: Line[];
    /** The first second of each point, ascending; one per value of every line. */
    times: number[];
    /** Seconds a point covers. */
    seconds: number;
    /** The moments the axis runs from and to (unix seconds). */
    from: number;
    to: number;
    /** The colour of each line: 1 to 6, or a colour of the page's own; the same for the same thing wherever it is drawn. */
    colors?: (number | string)[];
    testId: string;
    /** A reload is under way: the last drawing stays, dimmed. */
    stale?: boolean;
    /** The lines are not all an interval's mean (one is its greatest): the readout names the interval and leaves the kind to each line's name. */
    mixed?: boolean;
}

export const TimeChart = ({ title, note, unit, lines, times, seconds, from, to, colors, testId, stale, mixed }: TimeChartProps) => {
    const [ref, width] = useWidth();
    const [picked, setPicked] = useState<number>();
    const [table, setTable] = useState(false);
    const id = useId();
    const colorOf = (i: number) => {
        const color = colors?.[i] ?? i + 1;
        return typeof color === "number" ? `var(--series-${color})` : color;
    };

    const most = useMemo(() => {
        let m = 0;
        for (const line of lines) for (const v of line.high ?? line.values) if (v !== undefined && v > m) m = v;
        return m;
    }, [lines]);
    const { step, top } = axisSteps(most, unit);
    const span = Math.max(1, to - from);

    // Where each line ends, to see whether the names fit beside the ends.
    const plotH = HEIGHT - TOP - BOTTOM;
    const y = (v: number) => TOP + plotH - (v / top) * plotH;
    const ends = lines.map((line) => {
        for (let i = line.values.length - 1; i >= 0; --i) {
            const v = line.values[i];
            if (v !== undefined) return { i, v };
        }
        return undefined;
    });
    const named =
        lines.length >= 2 &&
        lines.length <= 4 &&
        width >= 420 &&
        ends.every((e) => e !== undefined) &&
        ends
            .map((e) => y(e!.v))
            .sort((a, b) => a - b)
            .every((at, i, all) => i === 0 || at - all[i - 1] >= 13);
    const right = named ? LABELS : RIGHT;
    const plotW = Math.max(0, width - LEFT - right);
    const x = (time: number) => LEFT + ((time - from) / span) * plotW;

    const paths = useMemo(
        () =>
            lines.map((line) => {
                const runs: number[][] = [];
                let run: number[] = [];
                for (let i = 0; i < times.length; ++i) {
                    const gap = i > 0 && times[i] - times[i - 1] > seconds * 1.5;
                    if (line.values[i] === undefined || gap) {
                        if (run.length) runs.push(run);
                        run = [];
                    }
                    if (line.values[i] !== undefined) run.push(i);
                }
                if (run.length) runs.push(run);
                return runs;
            }),
        [lines, times, seconds],
    );

    const timeStep = TIME_STEPS.find((s) => span / s <= Math.max(2, Math.floor(plotW / 90))) ?? 172800;
    const ticks: number[] = [];
    if (plotW > 0) {
        // On whole steps of local time.
        const offset = new Date(from * 1000).getTimezoneOffset() * 60;
        for (let t = Math.ceil((from - offset) / timeStep) * timeStep + offset; t <= to; t += timeStep) ticks.push(t);
    }

    const nearest = (clientX: number, box: DOMRect) => {
        if (!times.length || plotW <= 0) return undefined;
        const time = from + ((clientX - box.left - LEFT) / plotW) * span - seconds / 2;
        let best = 0;
        for (let i = 1; i < times.length; ++i) if (Math.abs(times[i] - time) < Math.abs(times[best] - time)) best = i;
        return best;
    };

    const at = picked !== undefined && picked < times.length ? picked : undefined;
    const pointX = (i: number) => x(times[i] + (seconds > 1 ? seconds / 2 : 0));
    const moment = (i: number) =>
        seconds > 1
            ? `${timeLabel(times[i], span, seconds)} to ${timeLabel(times[i] + seconds, span, seconds)}, ${mixed ? "" : "mean of "}${formatSeconds(seconds)}`
            : clock(times[i], true);
    const has = times.length > 0 && lines.some((l) => l.values.some((v) => v !== undefined));

    return (
        <Card data-testid={testId} className="gap-2 py-4">
            <CardHeader className="flex flex-row items-start justify-between gap-2 px-4">
                <div>
                    <CardTitle className="text-sm font-medium">{title}</CardTitle>
                    {note ? <p className="text-muted-foreground mt-0.5 text-xs">{note}</p> : null}
                </div>
                <Button
                    variant="ghost"
                    size="sm"
                    className="h-6 px-2 text-xs"
                    aria-pressed={table}
                    onClick={() => setTable(!table)}
                >
                    {table ? "Chart" : "Table"}
                </Button>
            </CardHeader>
            <CardContent className="px-4">
                {lines.length >= 2 ? (
                    <ul className="mb-1 flex flex-wrap gap-x-4 gap-y-1 text-xs" style={{ color: "var(--viz-ink-2)" }}>
                        {lines.map((line, i) => (
                            <li key={line.key}>
                                <span className="viz-key mr-1.5" style={{ background: colorOf(i) }} />
                                {line.label}
                            </li>
                        ))}
                    </ul>
                ) : null}
                {table ? (
                    <div className="max-h-56 overflow-auto">
                        <table className="w-full text-xs tabular-nums" aria-describedby={id}>
                            <caption id={id} className="sr-only">
                                {title}
                            </caption>
                            <thead>
                                <tr className="text-muted-foreground text-left">
                                    <th className="py-1 pr-3 font-normal">Time</th>
                                    {lines.map((line) => (
                                        <th key={line.key} className="py-1 pr-3 text-right font-normal">
                                            {line.label}
                                        </th>
                                    ))}
                                </tr>
                            </thead>
                            <tbody>
                                {times
                                    .map((_, i) => i)
                                    .reverse()
                                    .slice(0, 300)
                                    .map((i) => (
                                        <tr key={times[i]} className="border-t">
                                            <td className="py-0.5 pr-3">{timeLabel(times[i], span, seconds)}</td>
                                            {lines.map((line) => (
                                                <td key={line.key} className="py-0.5 pr-3 text-right">
                                                    {line.values[i] === undefined ? "–" : formatValue(line.values[i]!, unit)}
                                                </td>
                                            ))}
                                        </tr>
                                    ))}
                            </tbody>
                        </table>
                    </div>
                ) : (
                    <div ref={ref} className="relative" style={{ height: HEIGHT, opacity: stale ? 0.55 : 1 }}>
                        {width > 0 ? (
                            <svg
                                width={width}
                                height={HEIGHT}
                                role="img"
                                aria-label={`${title}. Use the arrow keys to read values; the Table button shows them all.`}
                                tabIndex={0}
                                className="viz-plot block"
                                onPointerMove={(e) => setPicked(nearest(e.clientX, e.currentTarget.getBoundingClientRect()))}
                                onPointerLeave={() => setPicked(undefined)}
                                onFocus={() => setPicked((now) => now ?? (times.length ? times.length - 1 : undefined))}
                                onBlur={() => setPicked(undefined)}
                                onKeyDown={(e) => {
                                    if (!times.length) return;
                                    const now = at ?? times.length - 1;
                                    if (e.key === "ArrowLeft") setPicked(Math.max(0, now - 1));
                                    else if (e.key === "ArrowRight") setPicked(Math.min(times.length - 1, now + 1));
                                    else if (e.key === "Home") setPicked(0);
                                    else if (e.key === "End") setPicked(times.length - 1);
                                    else return;
                                    e.preventDefault();
                                }}
                            >
                                {Array.from({ length: Math.round(top / step) + 1 }, (_, i) => i * step).map((v) => (
                                    <g key={v}>
                                        <line
                                            x1={LEFT}
                                            x2={LEFT + plotW}
                                            y1={y(v)}
                                            y2={y(v)}
                                            stroke={v === 0 ? "var(--viz-axis)" : "var(--viz-grid)"}
                                            strokeWidth={1}
                                            shapeRendering="crispEdges"
                                        />
                                        <text x={LEFT - 6} y={y(v) + 4} textAnchor="end">
                                            {formatValue(v, unit)}
                                        </text>
                                    </g>
                                ))}
                                {ticks.map((t) => (
                                    <text key={t} x={x(t)} y={HEIGHT - 6} textAnchor="middle">
                                        {timeLabel(t, span, timeStep)}
                                    </text>
                                ))}
                                {lines.map((line, li) =>
                                    paths[li].map((run) => {
                                        const first = run[0];
                                        const d = run.map((i, n) => `${n ? "L" : "M"}${pointX(i).toFixed(1)},${y(line.values[i]!).toFixed(1)}`).join("");
                                        const banded = line.low && line.high;
                                        const wash =
                                            lines.length !== 1
                                                ? undefined
                                                : banded
                                                  ? run.map((i, n) => `${n ? "L" : "M"}${pointX(i).toFixed(1)},${y(line.high![i] ?? line.values[i]!).toFixed(1)}`).join("") +
                                                    run
                                                        .slice()
                                                        .reverse()
                                                        .map((i) => `L${pointX(i).toFixed(1)},${y(line.low![i] ?? line.values[i]!).toFixed(1)}`)
                                                        .join("") +
                                                    "Z"
                                                  : `${d}L${pointX(run[run.length - 1]).toFixed(1)},${y(0)}L${pointX(first).toFixed(1)},${y(0)}Z`;
                                        return (
                                            <g key={`${line.key}-${times[first]}`}>
                                                {wash ? <path d={wash} fill={colorOf(li)} fillOpacity={banded ? 0.18 : 0.1} /> : null}
                                                {run.length === 1 ? (
                                                    <circle cx={pointX(first)} cy={y(line.values[first]!)} r={2} fill={colorOf(li)} />
                                                ) : (
                                                    <path d={d} fill="none" stroke={colorOf(li)} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
                                                )}
                                            </g>
                                        );
                                    }),
                                )}
                                {named
                                    ? lines.map((line, li) => (
                                          <text
                                              key={line.key}
                                              x={LEFT + plotW + 8}
                                              y={y(ends[li]!.v) + 4}
                                              style={{ fill: "var(--viz-ink)" }}
                                          >
                                              {line.label}
                                          </text>
                                      ))
                                    : null}
                                {at !== undefined ? (
                                    <g>
                                        <line
                                            x1={pointX(at)}
                                            x2={pointX(at)}
                                            y1={TOP}
                                            y2={TOP + plotH}
                                            stroke="var(--viz-axis)"
                                            strokeWidth={1}
                                            shapeRendering="crispEdges"
                                        />
                                        {lines.map((line, li) =>
                                            line.values[at] === undefined ? null : (
                                                <circle
                                                    key={line.key}
                                                    cx={pointX(at)}
                                                    cy={y(line.values[at]!)}
                                                    r={4}
                                                    fill={colorOf(li)}
                                                    stroke="var(--viz-surface)"
                                                    strokeWidth={2}
                                                />
                                            ),
                                        )}
                                    </g>
                                ) : null}
                            </svg>
                        ) : null}
                        {!has ? (
                            <p className="text-muted-foreground absolute inset-0 flex items-center justify-center text-xs">
                                No records in this time.
                            </p>
                        ) : null}
                        {at !== undefined ? (
                            <div
                                className="viz-tip"
                                role="status"
                                style={
                                    pointX(at) > width / 2
                                        ? { right: width - pointX(at) + 10, top: TOP }
                                        : { left: pointX(at) + 10, top: TOP }
                                }
                            >
                                <div style={{ color: "var(--viz-ink-2)" }}>{moment(at)}</div>
                                {lines.map((line, li) => (
                                    <div key={line.key}>
                                        <span className="viz-key mr-1.5" style={{ background: colorOf(li) }} />
                                        <strong className="font-semibold">
                                            {line.values[at] === undefined ? "not measured" : formatValue(line.values[at]!, unit)}
                                        </strong>
                                        {line.low?.[at] !== undefined && line.high?.[at] !== undefined ? (
                                            <span style={{ color: "var(--viz-ink-2)" }}>
                                                {" "}
                                                ({formatValue(line.low[at]!, unit)} to {formatValue(line.high[at]!, unit)})
                                            </span>
                                        ) : null}
                                        {lines.length >= 2 ? <span style={{ color: "var(--viz-ink-2)" }}> {line.label}</span> : null}
                                    </div>
                                ))}
                            </div>
                        ) : null}
                    </div>
                )}
            </CardContent>
        </Card>
    );
};
