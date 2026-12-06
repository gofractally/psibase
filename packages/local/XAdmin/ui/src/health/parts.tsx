// The health page's figures that are not charts over time
// (gofractally/psibase#2396): a tile for one number, a bar for one whole
// split into parts, a list of bars for ranked kinds, and the map of the
// store's segments.
import { memo, useLayoutEffect, useMemo, useRef, useState } from "react";

import { Card, CardContent, CardHeader, CardTitle } from "@shared/shadcn/ui/card";

import type { Segment } from "./record";
import { type Block, STATES, STATE_COLOR, groupSegments, groupSizeFor } from "./segment-states";
import { type KindRate, formatBytes, formatCount, formatSeconds } from "./series";
import type { StoreRules } from "./store-rules";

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

/** What lightens the freed part of a block: the surface, most of the way. */
const FREED = "color-mix(in oklab, var(--viz-surface) 70%, transparent)";

/** A block's background: its states side by side in their colours, and over them the freed share, lighter, from the top. */
const paint = (block: Block, segmentSize: number | undefined): string => {
    const stops: string[] = [];
    let at = 0;
    for (const state of STATES) {
        const share = block.states[state.key] / block.count;
        if (!share) continue;
        stops.push(`${STATE_COLOR[state.key]} ${(at * 100).toFixed(2)}% ${((at + share) * 100).toFixed(2)}%`);
        at += share;
    }
    if (at < 1) stops.push(`transparent ${(at * 100).toFixed(2)}% 100%`);
    const states = `linear-gradient(to right, ${stops.join(", ")})`;
    const freed = segmentSize && block.inUse ? Math.max(0, Math.min(1, block.freed / (block.count * segmentSize))) : 0;
    return freed > 0 ? `linear-gradient(to bottom, ${FREED} ${(freed * 100).toFixed(2)}%, transparent ${(freed * 100).toFixed(2)}%), ${states}` : states;
};

const plural = (n: number, one: string, many: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** A block in words: which segments, how many in each state, what is freed, how many are over the line. */
export const blockWords = (block: Block, segmentSize: number | undefined): string => {
    const which =
        block.count === 1
            ? `Segment ${block.first.toLocaleString("en-US")}`
            : `Segments ${block.first.toLocaleString("en-US")} to ${(block.first + block.count - 1).toLocaleString("en-US")}${segmentSize ? ` (${formatBytes(block.count * segmentSize)})` : ""}`;
    const states = STATES.filter((state) => block.states[state.key]).map((state) => (block.count === 1 ? state.short : `${block.states[state.key].toLocaleString("en-US")} ${state.short}`));
    if (block.other) states.push(block.count === 1 ? "no state given" : `${block.other} with no state given`);
    const parts = [`${which}: ${states.join(", ")}`];
    if (block.pinned) parts.push(block.count === 1 ? "pinned in memory" : `${block.pinned} pinned in memory`);
    if (block.inUse) parts.push(`${formatBytes(block.freed)} freed`);
    if (block.readOnly)
        parts.push(
            block.count === 1
                ? block.compactable
                    ? "over the compactor's line"
                    : "under the compactor's line: left alone"
                : `${plural(block.compactable, "segment", "segments")} over the compactor's line`,
        );
    if (block.count === 1 && block.oldest) parts.push(`${formatSeconds(block.oldest)} old`);
    return parts.join("; ");
};

/**
 * The store's segments, in the file's order. A block is one segment, or a
 * run of them where there are too many to draw each (src/health/segment-states.ts).
 *
 * The colours are the states', the same as in the chart of segments over
 * time; a block of several segments shows its states side by side, each as
 * wide as its share. In every block the freed part is drawn the same way:
 * lighter, from the top, as much of the block's height as is freed of its
 * bytes. A block that holds a segment freed down to the compactor's line
 * (src/health/store-rules.ts) is outlined in the colour of "compactable";
 * where a block is one read-only segment, a tick marks that line, so that
 * freed space above the tick reads as what it is: left alone on purpose.
 *
 * A free segment counts as nothing freed whatever the store still says of
 * it: its freed bytes and its age are left over from before it was freed.
 */
export const SegmentMap = memo(function SegmentMap({
    segments,
    segmentSize,
    rules,
    why,
    time,
    testId,
}: {
    /** Where the rules are assumed: why the node gave none, in words. */
    why?: string;
    segments: Segment[];
    /** Bytes in a segment, where it is known. */
    segmentSize: number | undefined;
    /** The compactor's lines: the node's word, or this page's assumption. */
    rules: StoreRules;
    /** When the node sent them (unix seconds). */
    time: number;
    testId: string;
}) {
    const size = groupSizeFor(segments.length);
    const blocks = useMemo(() => groupSegments(segments, size, rules), [segments, size, rules]);
    const total = useMemo(() => groupSegments(segments, Math.max(1, segments.length), rules)[0], [segments, rules]);
    const sent = new Date(time * 1000);
    const pinned = (total?.pinned ?? 0) > 0;
    const line = rules.compactAtFreed;
    return (
        <Card data-testid={testId} className="gap-2 py-4">
            <CardHeader className="px-4">
                <CardTitle className="text-sm font-medium">Segments</CardTitle>
                <p className="text-muted-foreground mt-0.5 text-xs" data-testid={`${testId}-caption`}>
                    {segments.length.toLocaleString("en-US")} in the file, in its order, as of {sent.toLocaleTimeString()};{" "}
                    {size === 1
                        ? `each block is one segment${segmentSize ? ` (${formatBytes(segmentSize)})` : ""}`
                        : `each block is ${segmentSize ? `${formatBytes(size * segmentSize)} (${size.toLocaleString("en-US")} segments)` : `${size.toLocaleString("en-US")} segments`}`}
                    .
                </p>
            </CardHeader>
            <CardContent className="px-4">
                <ul className="mb-3 flex flex-wrap gap-x-4 gap-y-1 text-xs" style={{ color: "var(--viz-ink-2)" }}>
                    {STATES.filter((state) => total?.states[state.key]).map((state) => (
                        <li key={state.key} data-testid={`${testId}-legend-${state.key}`}>
                            <span className="viz-swatch mr-1.5" style={{ background: STATE_COLOR[state.key] }} />
                            {state.label} ({total.states[state.key].toLocaleString("en-US")})
                        </li>
                    ))}
                    {segmentSize ? (
                        <li data-testid={`${testId}-legend-freed`}>
                            <span
                                className="viz-swatch mr-1.5"
                                style={{ background: `linear-gradient(to bottom, ${FREED} 50%, transparent 50%), ${STATE_COLOR["read-only"]}` }}
                            />
                            Lighter, from the top: the part that is freed
                        </li>
                    ) : null}
                    {total?.readOnly ? (
                        <li data-testid={`${testId}-legend-over`}>
                            <span className="viz-swatch viz-over mx-1.5" style={{ background: STATE_COLOR["read-only"], width: 8, height: 8 }} />
                            Outlined: {size === 1 ? "freed down to the compactor's line" : "holds a segment freed down to the compactor's line"} (
                            {plural(total.compactable, "segment", "segments")})
                        </li>
                    ) : null}
                    {/* Always said, also when there are none: a reader who looks for the pinned ones should not have to guess. */}
                    <li data-testid={`${testId}-legend-pinned`}>
                        {/* A swatch of no state's colour: a pinned segment can be in any state. */}
                        <span className="viz-swatch viz-pinned mr-1.5" style={{ background: "color-mix(in oklab, var(--viz-ink) 22%, transparent)" }} />
                        {total?.pinned
                            ? `Bar at the top: pinned in memory (${plural(total.pinned, "segment", "segments")})`
                            : "Bar at the top: pinned in memory (none pinned)"}
                    </li>
                    {size === 1 && segmentSize && total?.readOnly ? (
                        <li data-testid={`${testId}-legend-line`}>
                            <span
                                className="viz-swatch mr-1.5"
                                style={{ background: `linear-gradient(to bottom, transparent 40%, var(--viz-ink) 40%, var(--viz-ink) 60%, transparent 60%), ${STATE_COLOR["read-only"]}` }}
                            />
                            Tick: the compactor's line
                        </li>
                    ) : null}
                </ul>
                <div className="flex flex-wrap gap-1.5 p-1" role="list" aria-label="The store's segments">
                    {blocks.map((block) => {
                        const words = blockWords(block, segmentSize);
                        const tick = size === 1 && segmentSize && block.readOnly ? Math.min(1, (block.pinned ? rules.compactAtFreedPinned : line) / segmentSize) : undefined;
                        return (
                            <div
                                key={block.first}
                                role="listitem"
                                tabIndex={0}
                                title={words}
                                aria-label={words}
                                className={`viz-block${block.compactable ? " viz-over" : ""}${block.pinned ? " viz-pinned" : ""}`}
                                data-pinned={block.pinned ? String(block.pinned) : undefined}
                                data-over={block.readOnly ? String(block.compactable > 0) : undefined}
                                data-state={size === 1 ? STATES.find((state) => block.states[state.key])?.key : undefined}
                                style={{ background: paint(block, segmentSize) }}
                            >
                                {tick !== undefined ? (
                                    <div
                                        className="absolute inset-x-0"
                                        data-part="line"
                                        style={{ top: `calc(${tick * 100}% - 1px)`, height: 2, background: "var(--viz-ink)" }}
                                    />
                                ) : null}
                            </div>
                        );
                    })}
                </div>
                <p className="text-muted-foreground mt-3 text-xs" data-testid={`${testId}-rule`}>
                    The compactor takes a read-only segment only once at least {formatBytes(line)}
                    {segmentSize ? ` of its ${formatBytes(segmentSize)}` : ""} are freed
                    {pinned ? ` (${formatBytes(rules.compactAtFreedPinned)} for one pinned in memory)` : ""}; below that line it leaves
                    the segment alone on purpose. {total ? `${total.compactable.toLocaleString("en-US")} of the ${total.readOnly.toLocaleString("en-US")} read-only segments ${total.compactable === 1 ? "is" : "are"} over it.` : ""}
                    {rules.assumed ? (
                        <span data-testid={`${testId}-assumed`}>
                            {" "}
                            These numbers are assumed: {why ?? "this node does not say its store's sizes"}.
                        </span>
                    ) : null}
                </p>
            </CardContent>
        </Card>
    );
});
