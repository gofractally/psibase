// DATABASE HEALTH (gofractally/psibase#2396): what the node's store, its
// process and its machine are doing, from the record the node takes once a
// second (doc/node-files/health-ring.md).
//
// The last five minutes are live, over the node's stream; an hour, a day or
// seven days are asked of the node, which reduces them to intervals (the
// times offered are the ones the node's record holds; a node that keeps no
// record has the live view alone, filled while the page is open; turning
// the record off deletes it, so the switch asks first). The
// time chosen in the one row above scopes every chart below it. The tiles and
// the segment map are always the latest the stream gave.
//
// THE PAGE JUDGES NOTHING YET. It shows values; which of them are healthy
// has not been decided (src/health/thresholds.ts is where that will go).
import { useEffect, useMemo, useState } from "react";

import { PageHeading } from "@/components/page-heading";

import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@shared/shadcn/ui/alert-dialog";
import { Card, CardContent, CardHeader, CardTitle } from "@shared/shadcn/ui/card";
import { Label } from "@shared/shadcn/ui/label";
import { Switch } from "@shared/shadcn/ui/switch";

import { TimeChart } from "./chart";
import "./health.css";
import { KindBars, type Part, SegmentMap, SplitBar, Tile } from "./parts";
import { FLAG, type HealthRecord } from "./record";
import {
    BLOCKS,
    CPU,
    DISK,
    LARGEST_BLOCK,
    MEMORY,
    type Line,
    type Metric,
    OPERATIONS,
    PAGE_FAULTS,
    READER_LAG,
    RECLAIMABLE,
    SEGMENT_LINES,
    STORE_SIZE,
    TRANSACTIONS,
    WORST_BLOCK,
    formatBytes,
    formatCount,
    formatSeconds,
    lineOf,
    memoryTotal,
    operationKinds,
    writeAmplification,
    peakLinesOf,
    pointsOfBuckets,
    pointsOfRecords,
} from "./series";
import { ASSUMED_CAPACITY, VERSION, liveSeconds, reach, recordState, timeChoices } from "./info";
import { NOT_PERSISTED, NO_SPAN, turnOffQuestion } from "./recorder";
import { RECORD_SIZE } from "./record";
import { ASSUMED, reclaimOf } from "./store-rules";
import { RECORDER_OFF } from "./stream";
import { useHealthInfo, useHealthRange, useHealthStream, useRecorder, useReread, useSetRecorder } from "./use-health";

const LIMIT_KIND = ["", "the size it is configured for", "the disk's space"];

const Notice = ({ testId, children }: { testId: string; children: React.ReactNode }) => (
    <p className="bg-muted/50 rounded-lg border px-3 py-2 text-sm" role="status" data-testid={testId}>
        {children}
    </p>
);

const Section = ({ title, children }: { title: string; children: React.ReactNode }) => (
    <section className="space-y-3">
        <h3 className="text-muted-foreground text-xs font-medium uppercase tracking-wide">{title}</h3>
        {children}
    </section>
);

export const HealthPage = () => {
    const recorder = useRecorder();
    const setRecorder = useSetRecorder();
    const present = recorder.data !== undefined && !recorder.data.absent;
    // The node's word on its record and its store, asked each time the page opens (src/health/info.ts).
    const info = useHealthInfo(present);
    const readable = info.data?.known !== false;
    const stream = useHealthStream(present && info.data !== undefined && readable);
    const rules = info.data?.known ? info.data.rules : ASSUMED;
    const capacity = info.data?.known ? info.data.capacity : ASSUMED_CAPACITY;
    // The record is off (the recorder was turned off, or the node's span is 0): there is no file, and only the
    // stream has anything, while the page is open.
    const state = info.data?.known ? recordState(info.data) : "on";
    const recordOff = state !== "on";
    // Turning the record off deletes it: asked first.
    const [asking, setAsking] = useState(false);
    // The times offered are the ones the ring holds whole; the live view is five minutes, or the ring's reach where that is less.
    const TIMES = useMemo(() => timeChoices(capacity, !recordOff), [capacity, recordOff]);
    const live = liveSeconds(capacity, !recordOff);
    const [chosen, setTime] = useState("5m");
    const time = TIMES.some((t) => t.key === chosen) ? chosen : "5m";
    const span = TIMES.find((t) => t.key === time)!.span;

    const latest: HealthRecord | undefined = stream.records[stream.records.length - 1];
    // The node's clock where it is known: the axis ends at the node's "now".
    const nodeNow = () => (latest ? latest.time + 1 : Math.floor(Date.now() / 1000));
    const range = useHealthRange(present ? span : undefined, nodeNow);

    // A change the page did not make: the node says `recorder off` on the stream when the record is turned off, and
    // the first record after it is turned on or off says that the record was interrupted. Its word is read again.
    const reread = useReread();
    const saidOff = stream.notice === RECORDER_OFF;
    const interruptedAt = latest && latest.flags & FLAG.recorderWasOff ? latest.time : undefined;
    useEffect(() => {
        if (saidOff || interruptedAt !== undefined) reread();
    }, [saidOff, interruptedAt, reread]);

    const view = useMemo(() => {
        if (span === undefined) {
            const to = latest ? latest.time + 1 : Math.floor(Date.now() / 1000);
            const points = pointsOfRecords(stream.records.filter((r) => r.time >= to - live));
            return { points, seconds: 1, from: to - live, to };
        }
        if (!range.data) return { points: [], seconds: 1, from: 0, to: 1 };
        return {
            points: pointsOfBuckets(range.data.buckets, range.data.bucketSeconds),
            seconds: range.data.bucketSeconds,
            from: range.data.start,
            to: range.data.start + range.data.buckets.length * range.data.bucketSeconds,
        };
    }, [span, live, stream.records, latest, range.data]);

    const times = useMemo(() => view.points.map((p) => p.time), [view.points]);
    const breaks = useMemo(() => view.points.map((p) => p.interrupted === true), [view.points]);
    const drawn = (testId: string, title: string, unit: Metric["unit"], lines: Line[], note?: string, colors?: (number | string)[], mixed?: boolean) => (
        <TimeChart
            testId={testId}
            title={title}
            note={note}
            unit={unit}
            lines={lines}
            times={times}
            seconds={view.seconds}
            from={view.from}
            to={view.to}
            colors={colors}
            stale={span !== undefined && range.isFetching}
            breaks={breaks}
            mixed={mixed}
        />
    );
    const chart = (testId: string, title: string, metrics: Metric[], note?: string, colors?: (number | string)[]) =>
        drawn(testId, title, metrics[0].unit, metrics.map((m) => lineOf(m, view.points)), note, colors);
    const kinds = useMemo(() => operationKinds(view.points), [view.points]);
    const amplification = useMemo(() => writeAmplification(view.points), [view.points]);
    const reclaim = useMemo(() => (stream.segments ? reclaimOf(stream.segments.segments, rules) : undefined), [stream.segments, rules]);

    if (recorder.isLoading) return null;
    if (recorder.isError)
        return (
            <>
                <PageHeading title="Database health" />
                <Notice testId="health-error">The node did not answer: {(recorder.error as Error).message}</Notice>
            </>
        );
    if (recorder.data?.absent)
        return (
            <>
                <PageHeading title="Database health" />
                <Notice testId="health-absent">This node does not record health.</Notice>
            </>
        );

    if (info.isError)
        return (
            <>
                <PageHeading title="Database health" />
                <Notice testId="health-error">The node did not say what its health record is: {(info.error as Error).message}</Notice>
            </>
        );
    if (info.data && !info.data.known)
        return (
            <>
                <PageHeading title="Database health" />
                <Notice testId="health-unknown-version">
                    This page does not know this record version: the node's health record is version {info.data.version} with records of{" "}
                    {info.data.recordSize} bytes, and this page reads version {VERSION} with records of {RECORD_SIZE} bytes. Nothing of it is shown.
                </Notice>
            </>
        );

    const enabled = recorder.data?.absent === false && recorder.data.enabled;
    const memory = latest ? memoryTotal(latest) : undefined;
    const store = latest && !(latest.flags & FLAG.noStore) ? latest : undefined;
    const lag = store ? store.oldest_reader_lag : undefined;
    const machine = latest && !(latest.flags & FLAG.noMachine) ? latest : undefined;
    const parts: Part[] = latest ? MEMORY.map((m, i) => ({ key: m.key, label: m.label, value: m.of(latest) ?? 0, color: i + 1 })) : [];
    // A segment's size: the node's word; where it does not say, the store's size over its segments.
    const segmentSize = !rules.assumed ? rules.segmentSize : store && store.segments > 0 ? store.store_size / store.segments : undefined;
    const why = info.data?.known && info.data.assumed ? info.data.why : undefined;

    return (
        <div className="health-viz space-y-6" data-testid="health-page">
            {recorder.data?.absent === false && recorder.data.sample ? (
                <p
                    className="bg-foreground text-background rounded-md px-3 py-1.5 text-sm font-semibold"
                    role="status"
                    data-testid="health-sample"
                >
                    Sample data. These figures are made up by a stand-in for a node; they are not a node's.
                </p>
            ) : null}
            <PageHeading
                title="Database health"
                description="What the node's store, its process and its machine are doing, sampled once a second."
                actions={
                    <div className="flex items-center gap-2">
                        <Switch
                            id="health-recorder"
                            data-testid="health-recorder"
                            checked={enabled}
                            // (A node whose span is 0 keeps no record whatever this is set to: it answers 409.)
                            disabled={setRecorder.isPending || state === "none"}
                            onCheckedChange={(now) => (now ? setRecorder.mutate(true) : setAsking(true))}
                        />
                        <Label htmlFor="health-recorder" className="text-sm">
                            Recorder
                        </Label>
                    </div>
                }
            />

            <div className="space-y-2">
                {setRecorder.isError ? (
                    <Notice testId="health-recorder-error">The recorder was not changed: {(setRecorder.error as Error).message}</Notice>
                ) : null}
                {stream.status === "too-slow" ? (
                    <Notice testId="health-stream-lost">
                        The node closed the live stream because this page did not keep up with it. It is being opened again; the figures
                        below are the last received.
                    </Notice>
                ) : stream.status === "lost" ? (
                    <Notice testId="health-stream-lost">
                        The live stream is lost. It is being opened again; the figures below are the last received.
                    </Notice>
                ) : null}
                {setRecorder.data?.absent === false && !setRecorder.data.persisted ? <Notice testId="health-not-persisted">{NOT_PERSISTED}</Notice> : null}
                {state === "off" ? <Notice testId="health-record-off">The record is off: only what arrives while this page is open is shown</Notice> : null}
                {state === "none" ? <Notice testId="health-record-none">{NO_SPAN}</Notice> : null}
                {stream.notice && stream.notice !== RECORDER_OFF ? (
                    <Notice testId="health-notice">The node says: {stream.notice}</Notice>
                ) : null}
                {stream.status === "live" && stream.records.length === 0 ? (
                    <Notice testId="health-empty">No records yet. The first arrives within a second.</Notice>
                ) : null}
            </div>

            <AlertDialog open={asking} onOpenChange={setAsking}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle data-testid="health-turn-off-question">{turnOffQuestion(capacity)}</AlertDialogTitle>
                        <AlertDialogDescription>
                            The node removes the record's file. Turning the record on again starts a new and empty one.
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel data-testid="health-turn-off-cancel">Keep the record</AlertDialogCancel>
                        <AlertDialogAction variant="destructive" data-testid="health-turn-off-confirm" onClick={() => setRecorder.mutate(false)}>
                            Turn off and delete
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <Section title="Now">
                <div className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-6">
                    <Tile
                        testId="tile-head"
                        label="Head block"
                        value={latest ? (latest.flags & FLAG.noChain ? "no chain yet" : latest.head_block.toLocaleString("en-US")) : undefined}
                        detail={latest && !(latest.flags & FLAG.noChain) ? `irreversible ${latest.irreversible_block.toLocaleString("en-US")}` : undefined}
                    />
                    <Tile
                        testId="tile-store"
                        label="Store size"
                        value={store ? formatBytes(store.store_size) : undefined}
                        share={store && store.store_limit > 0 ? store.store_size / store.store_limit : undefined}
                        detail={
                            store
                                ? store.store_limit > 0
                                    ? `of ${formatBytes(store.store_limit)}, ${LIMIT_KIND[store.limit_kind] ?? "its limit"}; the bar is the part used${store.cannot_grow ? "; it could not grow" : ""}`
                                    : "no limit known"
                                : undefined
                        }
                    />
                    <Tile
                        testId="tile-reclaimable"
                        label="Reclaimable"
                        value={store ? formatBytes(store.reclaimable) : undefined}
                        detail={
                            store
                                ? reclaim
                                    ? reclaim.compactable
                                        ? `${formatBytes(reclaim.compactableBytes)} of it in ${reclaim.compactable.toLocaleString("en-US")} compactable ${reclaim.compactable === 1 ? "segment" : "segments"}; the rest is in segments the compactor will not take yet`
                                        : "none of it in a compactable segment: all of it is in segments the compactor will not take yet"
                                    : `${store.segments_compactable.toLocaleString("en-US")} compactable ${store.segments_compactable === 1 ? "segment" : "segments"}; the rest is in segments the compactor will not take yet`
                                : undefined
                        }
                    />
                    <Tile
                        testId="tile-reader-lag"
                        label="Oldest reader lag"
                        value={lag !== undefined ? formatCount(lag) : undefined}
                        detail={lag === 0 ? "no reader is behind" : "positions of the recycle queue a reader holds back"}
                    />
                    <Tile
                        testId="tile-amplification"
                        label="Write amplification"
                        value={amplification !== undefined ? `${amplification.toFixed(2)}×` : undefined}
                        detail={
                            amplification !== undefined
                                ? "bytes the store synced for each one that was not a copy by the compactor, over the time shown"
                                : "nothing synced beyond the compactor's copies in the time shown"
                        }
                    />
                    <Tile
                        testId="tile-memory"
                        label="Process memory"
                        value={memory !== undefined ? formatBytes(memory) : undefined}
                        detail={latest ? `${latest.threads} threads` : undefined}
                    />
                    <Tile
                        testId="tile-disk"
                        label="Disk free"
                        value={machine ? formatBytes(machine.volume_free) : undefined}
                        share={machine && machine.volume_size > 0 ? 1 - machine.volume_free / machine.volume_size : undefined}
                        detail={machine ? `of ${formatBytes(machine.volume_size)}; the bar is the part used` : undefined}
                    />
                    <Tile
                        testId="tile-machine"
                        label="Machine memory free"
                        value={machine ? formatBytes(machine.machine_memory_free_mib * 1048576) : undefined}
                        detail={machine ? `of ${formatBytes(machine.machine_memory_mib * 1048576)}; load ${(machine.load_x100 / 100).toFixed(2)} on ${machine.cpus} processors` : undefined}
                    />
                </div>
            </Section>

            <div className="flex flex-wrap items-center gap-2" role="group" aria-label="The time the charts show">
                <span className="text-muted-foreground text-xs">Charts show the last</span>
                {TIMES.map((t) => (
                    <button
                        key={t.key}
                        type="button"
                        data-testid={`health-time-${t.key}`}
                        aria-pressed={time === t.key}
                        onClick={() => setTime(t.key)}
                        className={`rounded-md border px-2.5 py-1 text-xs ${time === t.key ? "bg-primary text-primary-foreground border-transparent font-medium" : "hover:bg-muted"}`}
                    >
                        {t.label}
                    </button>
                ))}
                {recordOff ? null : (
                    <span className="text-muted-foreground text-xs" data-testid="health-reach">
                        The record goes back {reach(capacity)}
                        {info.data?.known && info.data.assumed ? " (assumed)" : ""}.
                    </span>
                )}
                <span className="text-muted-foreground text-xs" data-testid="health-time-note">
                    {span === undefined
                        ? "live, one record a second"
                        : range.isError
                          ? `The node did not give the range: ${(range.error as Error).message}`
                          : range.data
                            ? `each point is the mean of ${formatSeconds(range.data.bucketSeconds)}; the shading is the least to the greatest`
                            : "asking the node"}
                </span>
            </div>

            <Section title="Store">
                <div className="grid gap-3 lg:grid-cols-2">
                    {chart("chart-store-size", "Store size", [STORE_SIZE], "The segment file as mapped.")}
                    {chart(
                        "chart-reclaimable",
                        "Reclaimable",
                        [RECLAIMABLE],
                        `Bytes freed in segments that are not free. It includes freed space in segments the compactor will not take yet: it takes a read-only segment only once ${formatBytes(rules.compactAtFreed)} of it are freed.`,
                    )}
                    {chart(
                        "chart-segments",
                        "Segments by state",
                        SEGMENT_LINES.map((line) => line.metric),
                        "Prepared segments are empty ones the store keeps ready for its writers. Compactable ones are read-only segments freed down to the compactor's line.",
                        SEGMENT_LINES.map((line) => line.color),
                    )}
                    {/* A long pause, or a query that holds memory back, is a peak: over a range the main line is each interval's greatest, the mean beside it. */}
                    {drawn(
                        "chart-reader-lag",
                        "Oldest reader lag",
                        READER_LAG.unit,
                        peakLinesOf(READER_LAG, view.points),
                        "Space the store cannot reuse because a reader is still looking at it; 0 means no reader is behind.",
                        [1, "var(--viz-ink-2)"],
                        true,
                    )}
                </div>
                {stream.segments ? (
                    <SegmentMap testId="segment-map" segments={stream.segments.segments} segmentSize={segmentSize} rules={rules} why={why} time={stream.segments.time} />
                ) : null}
            </Section>

            <Section title="Activity">
                <div className="grid items-start gap-3 lg:grid-cols-2">
                    {chart("chart-operations", "Store operations", [OPERATIONS], "All kinds, by all sessions.")}
                    <Card className="gap-2 py-4" data-testid="activity-kinds">
                        <CardHeader className="px-4">
                            <CardTitle className="text-sm font-medium">Operations by kind</CardTitle>
                            <p className="text-muted-foreground mt-0.5 text-xs">A second, over the time shown; and the most in one {view.seconds > 1 ? "interval" : "second"}.</p>
                        </CardHeader>
                        <CardContent className="px-4">
                            {kinds.shown.length ? (
                                <KindBars testId="kind-bars" kinds={kinds.shown} />
                            ) : (
                                <p className="text-muted-foreground text-xs">No operations in this time.</p>
                            )}
                            {kinds.quiet.length ? (
                                <p className="text-muted-foreground mt-2 text-xs" data-testid="kinds-quiet">
                                    None in this time: {kinds.quiet.map((k) => k.label.toLowerCase()).join(", ")}.
                                </p>
                            ) : null}
                            {kinds.never.length ? (
                                <p className="text-muted-foreground mt-1 text-xs" data-testid="kinds-never">
                                    Never performed by this node's engine: {kinds.never.map((k) => k.label.toLowerCase()).join(", ")}.
                                </p>
                            ) : null}
                        </CardContent>
                    </Card>
                </div>
            </Section>

            <Section title="Process">
                <Card className="gap-2 py-4">
                    <CardHeader className="px-4">
                        <CardTitle className="text-sm font-medium">Process memory now</CardTitle>
                        <p className="text-muted-foreground mt-0.5 text-xs">
                            Resident memory by what it holds{memory !== undefined ? `: ${formatBytes(memory)} in all` : ""}.
                        </p>
                    </CardHeader>
                    <CardContent className="px-4">
                        {memory !== undefined ? (
                            <SplitBar testId="memory-split" parts={parts} total={memory} />
                        ) : (
                            <p className="text-muted-foreground text-xs">Not measured.</p>
                        )}
                    </CardContent>
                </Card>
                <div className="grid gap-3 lg:grid-cols-2">
                    {chart("chart-memory", "Process memory", MEMORY)}
                    {chart("chart-cpu", "Processor time", CPU, "100% is one processor busy for the whole second.")}
                    {chart("chart-disk", "Disk", DISK, "Bytes the process read from and wrote to storage, bytes the store synced, and bytes the compactor copied.")}
                    {chart("chart-page-faults", "Major page faults", [PAGE_FAULTS])}
                </div>
            </Section>

            <Section title="Chain">
                <div className="grid gap-3 lg:grid-cols-2">
                    {chart("chart-blocks", "Blocks applied", [BLOCKS])}
                    {chart("chart-transactions", "Transactions applied", [TRANSACTIONS])}
                    {chart("chart-worst-block", "Slowest block", [WORST_BLOCK], "The longest time to apply one block in the second.")}
                    {chart("chart-largest-block", "Largest block", [LARGEST_BLOCK], "The largest block applied in the second.")}
                </div>
            </Section>

            <p className="text-muted-foreground text-xs" data-testid="health-footer">
                {latest
                    ? `Latest record: ${new Date(latest.time * 1000).toLocaleTimeString()}, number ${formatCount(latest.seq)} since the node started.`
                    : "No record received."}
                {stream.dropped ? ` ${stream.dropped} frames or records could not be read.` : ""}
            </p>
        </div>
    );
};
