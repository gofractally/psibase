// The health page's figures that are not charts over time
// (gofractally/psibase#2396): a tile for one number, a bar for one whole
// split into parts, a list of bars for ranked kinds, and the map of the
// store's segments.
import { useLayoutEffect, useRef, useState } from "react";

import { Card, CardContent, CardHeader, CardTitle } from "@shared/shadcn/ui/card";

import { SEGMENT, type Segment } from "./record";
import { type KindRate, formatBytes, formatCount, formatSeconds } from "./series";

// ------------------------------------------------------------------- a tile

export const Tile = ({
    label,
    value,
    detail,
    share,
    testId,
}: {
    label: string;
    /** Nothing: the figure was not measured. */
    value: string | undefined;
    detail?: string;
    /** 0 to 1: drawn as a thin bar, the part used of a limit. */
    share?: number;
    testId: string;
}) => (
    <div className="bg-card rounded-xl border px-4 py-3" data-testid={testId}>
        <div className="text-muted-foreground text-xs">{label}</div>
        <div className="mt-0.5 text-xl font-semibold" data-testid={`${testId}-value`}>
            {value ?? "–"}
        </div>
        {share !== undefined ? (
            <div className="mt-1.5 h-1 w-full rounded-full" style={{ background: "var(--viz-track)" }} role="presentation">
                <div
                    className="h-1 rounded-full"
                    style={{ width: `${Math.max(0, Math.min(1, share)) * 100}%`, background: "var(--series-1)" }}
                />
            </div>
        ) : null}
        <div className="text-muted-foreground mt-1 min-h-4 text-xs">{value === undefined ? "not measured" : detail}</div>
    </div>
);

// --------------------------------------------------- one whole, in its parts

export interface Part {
    key: string;
    label: string;
    value: number;
    /** 1 to 6: the part's colour, the same wherever the part is drawn. */
    color: number;
}

/** One whole split into at most six parts: each a block, its share printed on it where it fits. */
export const SplitBar = ({ parts, total, testId }: { parts: Part[]; total: number; testId: string }) => {
    const ref = useRef<HTMLDivElement>(null);
    const [width, setWidth] = useState(0);
    useLayoutEffect(() => {
        const element = ref.current;
        if (!element) return;
        const observer = new ResizeObserver(() => setWidth(element.clientWidth));
        observer.observe(element);
        setWidth(element.clientWidth);
        return () => observer.disconnect();
    }, []);
    const shown = parts.filter((p) => p.value > 0);
    const share = (p: Part) => (total > 0 ? p.value / total : 0);
    const percent = (p: Part) => `${(share(p) * 100).toFixed(share(p) < 0.1 ? 1 : 0)}%`;
    return (
        <div data-testid={testId}>
            <div
                ref={ref}
                className="flex h-7 w-full gap-0.5"
                role="img"
                aria-label={shown.map((p) => `${p.label} ${formatBytes(p.value)}, ${percent(p)}`).join("; ")}
            >
                {shown.map((p) => {
                    const fits = share(p) * width >= percent(p).length * 7 + 14;
                    return (
                        <div
                            key={p.key}
                            title={`${p.label}: ${formatBytes(p.value)} (${percent(p)})`}
                            className="flex h-7 items-center rounded px-1.5 text-xs font-medium"
                            style={{
                                flexGrow: p.value,
                                flexBasis: 0,
                                minWidth: 2,
                                background: `var(--series-${p.color})`,
                                color: p.color === 4 ? "var(--viz-on-4)" : "#ffffff",
                            }}
                        >
                            {fits ? percent(p) : null}
                        </div>
                    );
                })}
            </div>
            <ul className="mt-2 grid grid-cols-2 gap-x-4 gap-y-1 text-xs sm:grid-cols-3">
                {parts.map((p) => (
                    <li key={p.key} className="flex items-baseline justify-between gap-2" data-testid={`${testId}-${p.key}`}>
                        <span style={{ color: "var(--viz-ink-2)" }}>
                            <span className="viz-swatch mr-1.5" style={{ background: `var(--series-${p.color})` }} />
                            {p.label}
                        </span>
                        <span className="tabular-nums">{formatBytes(p.value)}</span>
                    </li>
                ))}
            </ul>
        </div>
    );
};

// ------------------------------------------------------------ ranked kinds

/** Kinds ranked by rate: a bar each on one baseline, one colour, the figures beside it. */
export const KindBars = ({ kinds, testId }: { kinds: KindRate[]; testId: string }) => {
    const most = kinds.reduce((m, k) => Math.max(m, k.rate), 0);
    return (
        <table className="w-full text-xs" data-testid={testId}>
            <thead>
                <tr className="text-muted-foreground text-left">
                    <th className="w-48 py-1 pr-3 font-normal">Kind</th>
                    <th className="py-1 font-normal">
                        <span className="sr-only">Share of the busiest kind</span>
                    </th>
                    <th className="w-24 py-1 pl-3 text-right font-normal">A second</th>
                    <th className="w-24 py-1 pl-3 text-right font-normal">Most</th>
                </tr>
            </thead>
            <tbody>
                {kinds.map((k) => (
                    <tr key={k.kind} data-testid={`${testId}-${k.kind}`}>
                        <td className="py-1 pr-3">{k.label}</td>
                        <td className="py-1">
                            <div
                                className="h-3 rounded-r"
                                style={{
                                    width: most > 0 && k.rate > 0 ? `max(2px, ${(k.rate / most) * 100}%)` : 0,
                                    background: "var(--series-1)",
                                }}
                            />
                        </td>
                        <td className="py-1 pl-3 text-right tabular-nums">{formatCount(k.rate)}</td>
                        <td className="py-1 pl-3 text-right tabular-nums">{formatCount(k.peak)}</td>
                    </tr>
                ))}
            </tbody>
        </table>
    );
};

// -------------------------------------------------------- the segment map

/** A segment's state for the map: one of these, the first that its bits say. */
export const SEGMENT_STATES = [
    { key: "free", label: "Free", bit: SEGMENT.free, color: undefined },
    { key: "pending", label: "Emptied, waiting for readers", bit: SEGMENT.pending, color: 3 },
    { key: "queued", label: "Queued for a session", bit: SEGMENT.queued, color: 4 },
    { key: "active", label: "Being written", bit: SEGMENT.active, color: 2 },
    { key: "read-only", label: "Read-only", bit: SEGMENT.readOnly, color: 1 },
] as const;

export const stateOf = (segment: Segment) =>
    SEGMENT_STATES.find((state) => segment.flags & state.bit) ?? { key: "other", label: "No state given", bit: 0, color: undefined };

/**
 * One cell per segment, in the file's order. The colour is the state; the
 * cell is filled up to the part of the segment that is NOT freed, so a
 * segment that compaction would mostly give back is mostly hollow. A free
 * segment is grey and empty whatever the store still says of it: its freed
 * bytes and its age are left over from before it was freed.
 */
export const SegmentMap = ({
    segments,
    segmentSize,
    time,
    testId,
}: {
    segments: Segment[];
    /** Bytes in a segment, where it is known. */
    segmentSize: number | undefined;
    /** When the node sent them (unix seconds). */
    time: number;
    testId: string;
}) => {
    const present = SEGMENT_STATES.filter((state) => segments.some((s) => stateOf(s).key === state.key));
    const sent = new Date(time * 1000);
    return (
        <Card data-testid={testId} className="gap-2 py-4">
            <CardHeader className="px-4">
                <CardTitle className="text-sm font-medium">Segments</CardTitle>
                <p className="text-muted-foreground mt-0.5 text-xs">
                    {segments.length} in the file, in its order, as of {sent.toLocaleTimeString()}. A cell is filled up to the part of the
                    segment that is not freed{segmentSize ? ` (a segment is ${formatBytes(segmentSize)})` : ""}.
                </p>
            </CardHeader>
            <CardContent className="px-4">
                <ul className="mb-2 flex flex-wrap gap-x-4 gap-y-1 text-xs" style={{ color: "var(--viz-ink-2)" }}>
                    {present.map((state) => (
                        <li key={state.key} data-testid={`${testId}-legend-${state.key}`}>
                            <span
                                className="viz-swatch mr-1.5"
                                style={
                                    state.color
                                        ? { background: `var(--series-${state.color})` }
                                        : { background: "transparent", boxShadow: "inset 0 0 0 1px var(--viz-neutral)" }
                                }
                            />
                            {state.label} ({segments.filter((s) => stateOf(s).key === state.key).length})
                        </li>
                    ))}
                </ul>
                <div className="flex flex-wrap gap-0.5" role="list" aria-label="The store's segments">
                    {segments.map((segment, i) => {
                        const state = stateOf(segment);
                        const free = state.key === "free";
                        const kept = free || !segmentSize ? (free ? 0 : 1) : Math.max(0, Math.min(1, 1 - segment.freed / segmentSize));
                        const words = free
                            ? `Segment ${i}: free`
                            : `Segment ${i}: ${state.label.toLowerCase()}${segment.flags & SEGMENT.pinned ? ", pinned in memory" : ""}; ${formatBytes(segment.freed)} freed${
                                  segment.age ? `; ${formatSeconds(segment.age)} old` : ""
                              }`;
                        return (
                            <div
                                key={i}
                                role="listitem"
                                tabIndex={0}
                                title={words}
                                aria-label={words}
                                className="viz-cell"
                                data-state={state.key}
                                style={
                                    state.color
                                        ? { background: `color-mix(in oklab, var(--series-${state.color}) 22%, var(--viz-surface))` }
                                        : { boxShadow: "inset 0 0 0 1px var(--viz-neutral)" }
                                }
                            >
                                {state.color ? (
                                    <div
                                        className="absolute inset-x-0 bottom-0"
                                        style={{ height: `${kept * 100}%`, background: `var(--series-${state.color})` }}
                                    />
                                ) : null}
                            </div>
                        );
                    })}
                </div>
            </CardContent>
        </Card>
    );
};
