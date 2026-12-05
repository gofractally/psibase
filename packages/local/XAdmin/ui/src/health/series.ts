// WHAT THE HEALTH PAGE DRAWS, as numbers (gofractally/psibase#2396).
//
// The page has two sources with one shape (src/health/record.ts): the live
// records, one a second, and a range reduced by the node to a minimum, a
// maximum and a mean per interval. Both become `Point`s here, and every
// figure the page shows is a `Metric`: how it is read out of a record, and
// when a record does not have it (the record's flags say so; a figure that
// was not measured is absent, never drawn as 0).
//
// Nothing here draws or asks anything (test/health-series.test.mjs).
import { type Bucket, FLAG, type FieldName, type HealthRecord, OPERATION_KINDS, type OperationKind } from "./record.ts";
import { STATES, STATE_COLOR } from "./segment-states.ts";

export interface Point {
    /** The first second the point covers (unix seconds). */
    time: number;
    /** Seconds it covers: 1 for a live record. */
    seconds: number;
    /** Records behind it: 1 for a live record. */
    count: number;
    mean: HealthRecord;
    min: HealthRecord;
    max: HealthRecord;
    /**
     * The record was interrupted before this point, or within it (the
     * recorder was turned off or on, or the sampler rested): no line is
     * drawn to it from the point before.
     */
    interrupted?: boolean;
}

export const pointsOfRecords = (records: HealthRecord[]): Point[] =>
    records.map((record) => ({ time: record.time, seconds: 1, count: 1, mean: record, min: record, max: record, interrupted: (record.flags & FLAG.recorderWasOff) !== 0 }));

export const pointsOfBuckets = (buckets: Bucket[], bucketSeconds: number): Point[] =>
    buckets.flatMap((bucket) =>
        bucket.count > 0 && bucket.mean && bucket.min && bucket.max
            ? [
                  {
                      time: bucket.start,
                      seconds: bucketSeconds,
                      count: bucket.count,
                      mean: bucket.mean,
                      min: bucket.min,
                      max: bucket.max,
                      // (An interval's greatest has the flags of all its records.)
                      interrupted: (bucket.max.flags & FLAG.recorderWasOff) !== 0,
                  },
              ]
            : [],
    );

export type Unit = "bytes" | "bytes/s" | "count" | "/s" | "percent" | "ms" | "positions";

export interface Metric {
    key: string;
    label: string;
    unit: Unit;
    /** The figure in a record; nothing where the record does not have it. */
    of: (record: HealthRecord) => number | undefined;
    /**
     * Set where the figure is one field as it stands: the minimum and the
     * maximum of an interval are then that field's too, and can be drawn.
     */
    field?: FieldName;
}

const unless = (flag: number, read: (r: HealthRecord) => number) => (r: HealthRecord) =>
    r.flags & flag ? undefined : read(r);

const plain = (key: string, label: string, unit: Unit, field: FieldName, missing = 0): Metric => ({
    key,
    label,
    unit,
    field,
    of: missing ? unless(missing, (r) => r[field]) : (r) => r[field],
});

/** Process memory by kind, in the order it is always shown in. */
export const MEMORY: Metric[] = [
    plain("memory-database", "Database", "bytes", "memory_database", FLAG.noMemory),
    plain("memory-code", "Code", "bytes", "memory_code", FLAG.noMemory),
    plain("memory-data", "Data", "bytes", "memory_data", FLAG.noMemory),
    plain("memory-wasm-code", "Wasm code", "bytes", "memory_wasm_code", FLAG.noMemory),
    plain("memory-wasm-memory", "Wasm memory", "bytes", "memory_wasm_memory", FLAG.noMemory),
    // The rest of the process is mostly its own heap and the system's
    // libraries: named for what it is, not for not having been classified.
    plain("memory-rest", "Heap and system", "bytes", "memory_unclassified", FLAG.noMemory),
];

export const memoryTotal = (r: HealthRecord): number | undefined =>
    r.flags & FLAG.noMemory ? undefined : MEMORY.reduce((sum, m) => sum + (m.of(r) ?? 0), 0);

export const STORE_SIZE = plain("store-size", "Store size", "bytes", "store_size", FLAG.noStore);
export const RECLAIMABLE = plain("reclaimable", "Reclaimable", "bytes", "reclaimable", FLAG.noStore);
export const READER_LAG = plain("reader-lag", "Oldest reader lag", "positions", "oldest_reader_lag", FLAG.noStore);

/**
 * Segments over time: all of them, each state (in the states' own order and
 * colours, src/health/segment-states.ts), and the read-only ones that are
 * over the compactor's line.
 */
export const SEGMENT_LINES: { metric: Metric; color: string }[] = [
    { metric: plain("segments", "All", "count", "segments", FLAG.noStore), color: STATE_COLOR.all },
    ...STATES.map((state) => ({
        metric: plain(`segments-${state.key}`, state.key === "read-only" || state.key === "active" || state.key === "free" ? state.label : state.short[0].toUpperCase() + state.short.slice(1), "count", state.field, FLAG.noStore),
        color: STATE_COLOR[state.key],
    })),
    { metric: plain("segments-compactable", "Compactable", "count", "segments_compactable", FLAG.noStore), color: STATE_COLOR.compactable },
];

/** Processor time as a share of one processor: 100% is one processor busy for the whole second. */
export const CPU: Metric[] = [
    { key: "cpu-user", label: "User", unit: "percent", field: undefined, of: (r) => r.cpu_user_us / 10000 },
    { key: "cpu-system", label: "System", unit: "percent", field: undefined, of: (r) => r.cpu_system_us / 10000 },
];

export const DISK: Metric[] = [
    plain("disk-read", "Read", "bytes/s", "read_bytes", FLAG.noDiskIo),
    plain("disk-written", "Written", "bytes/s", "written_bytes", FLAG.noDiskIo),
    plain("store-written", "Synced by the store", "bytes/s", "store_written", FLAG.noStore),
    plain("store-compacted", "Copied by the compactor", "bytes/s", "store_compacted", FLAG.noStore),
];

export const PAGE_FAULTS = plain("page-faults", "Major page faults", "/s", "major_page_faults");
export const BLOCKS = plain("blocks", "Blocks applied", "/s", "blocks_applied");
export const TRANSACTIONS = plain("transactions", "Transactions applied", "/s", "transactions_applied");
export const WORST_BLOCK: Metric = {
    key: "worst-block",
    label: "Slowest block",
    unit: "ms",
    of: (r) => r.worst_block_us / 1000,
};
export const LARGEST_BLOCK = plain("largest-block", "Largest block", "bytes", "largest_block_bytes");

// ---------------------------------------------------------- store operations

export const OPERATION_LABELS: Record<OperationKind, string> = {
    op_cursor_get: "Cursor get",
    op_cursor_find: "Cursor find",
    op_cursor_lower_bound: "Cursor lower bound",
    op_cursor_upper_bound: "Cursor upper bound",
    op_cursor_seek: "Cursor seek",
    op_cursor_next: "Cursor next",
    op_cursor_prev: "Cursor previous",
    op_cursor_value: "Cursor value",
    op_cursor_value_size: "Cursor value size",
    op_cursor_count_keys: "Cursor count keys",
    op_cursor_key_info: "Cursor key info",
    op_txn_get: "Transaction get",
    op_txn_lower_bound: "Transaction lower bound",
    op_txn_upper_bound: "Transaction upper bound",
    op_txn_insert: "Transaction insert",
    op_txn_update: "Transaction update",
    op_txn_upsert: "Transaction upsert",
    op_txn_upsert_sorted: "Transaction upsert (sorted)",
    op_txn_remove: "Transaction remove",
    op_txn_remove_range_any: "Transaction remove range (any)",
    op_txn_remove_range_counted: "Transaction remove range (counted)",
    op_tree_upsert: "Tree upsert",
    op_tree_remove: "Tree remove",
    op_tree_remove_range_any: "Tree remove range (any)",
    op_tree_remove_range_counted: "Tree remove range (counted)",
};

/**
 * The kinds the engine a node uses never performs: their counts are always 0,
 * so they are named once below the chart and not drawn. (The store counts 25
 * kinds for every engine it has; the node's uses the other 14.)
 */
export const NEVER_PERFORMED: readonly OperationKind[] = [
    "op_cursor_key_info",
    "op_txn_lower_bound",
    "op_txn_upper_bound",
    "op_txn_insert",
    "op_txn_update",
    "op_txn_upsert_sorted",
    "op_txn_remove_range_any",
    "op_tree_upsert",
    "op_tree_remove",
    "op_tree_remove_range_any",
    "op_tree_remove_range_counted",
];

export const PERFORMED: readonly OperationKind[] = OPERATION_KINDS.filter((kind) => !NEVER_PERFORMED.includes(kind));

export const operationsTotal = (r: HealthRecord): number | undefined =>
    r.flags & FLAG.noStore ? undefined : OPERATION_KINDS.reduce((sum, kind) => sum + r[kind], 0);

export const OPERATIONS: Metric = { key: "operations", label: "Store operations", unit: "/s", of: operationsTotal };

export interface KindRate {
    kind: OperationKind;
    label: string;
    /** Operations a second, over the points given. */
    rate: number;
    /** The most in one second (or one interval's mean). */
    peak: number;
}

/**
 * Operations a second by kind over the points, all 25 kinds, the busiest
 * first. Records without the store's figures are not seconds of no
 * operations: they are left out.
 */
export const operationRates = (points: Point[]): KindRate[] => {
    const usable = points.filter((p) => !(p.mean.flags & FLAG.noStore));
    const seconds = usable.reduce((sum, p) => sum + p.count, 0);
    return OPERATION_KINDS.map((kind) => ({
        kind,
        label: OPERATION_LABELS[kind],
        rate: seconds ? usable.reduce((sum, p) => sum + p.mean[kind] * p.count, 0) / seconds : 0,
        peak: usable.reduce((most, p) => Math.max(most, p.max[kind]), 0),
    })).sort((a, b) => b.rate - a.rate || OPERATION_KINDS.indexOf(a.kind) - OPERATION_KINDS.indexOf(b.kind));
};

/**
 * Write amplification over the points: bytes the store synced for each of
 * those bytes that was not a copy by the compactor. The compactor's copies
 * are a part of the bytes synced, but are counted when copied, not when
 * synced, so one record can have more copied than synced: the figure is of
 * the whole time, and there is none where nothing is left after the copies.
 */
export const writeAmplification = (points: Point[]): number | undefined => {
    const usable = points.filter((p) => !(p.mean.flags & FLAG.noStore));
    const written = usable.reduce((sum, p) => sum + p.mean.store_written * p.count, 0);
    const compacted = usable.reduce((sum, p) => sum + p.mean.store_compacted * p.count, 0);
    return written - compacted > 0 ? written / (written - compacted) : undefined;
};

/**
 * The kinds for the page: `shown`, the ones with any operation in the time;
 * `quiet`, kinds the engine performs that had none; `never`, the ones it
 * never performs. A kind that is "never performed" and was counted all the
 * same is shown: the count is what the node said.
 */
export const operationKinds = (points: Point[]) => {
    const rates = operationRates(points);
    const shown = rates.filter((r) => r.peak > 0 || r.rate > 0);
    const rest = rates.filter((r) => !shown.includes(r)).sort((a, b) => OPERATION_KINDS.indexOf(a.kind) - OPERATION_KINDS.indexOf(b.kind));
    return {
        shown,
        quiet: rest.filter((r) => !NEVER_PERFORMED.includes(r.kind)),
        never: rest.filter((r) => NEVER_PERFORMED.includes(r.kind)),
    };
};

// ------------------------------------------------------------------ a chart

export interface Line {
    key: string;
    label: string;
    /** One value per point; nothing where the point does not have the figure. */
    values: (number | undefined)[];
    /** The interval's least and greatest, where the points are intervals of a range. */
    low?: (number | undefined)[];
    high?: (number | undefined)[];
}

export const lineOf = (metric: Metric, points: Point[]): Line => {
    const banded = metric.field !== undefined && points.some((p) => p.count > 1);
    return {
        key: metric.key,
        label: metric.label,
        values: points.map((p) => metric.of(p.mean)),
        ...(banded
            ? { low: points.map((p) => metric.of(p.min)), high: points.map((p) => metric.of(p.max)) }
            : {}),
    };
};

/**
 * The stretches a line is drawn in, as indexes of its points. A new one
 * starts after a value that is missing, after seconds without a record, and
 * at a point the record was interrupted before: what lies between was not
 * recorded, and a line across it would say that it was.
 */
export const runsOf = (values: (number | undefined)[], points: { time: number; interrupted?: boolean }[], seconds: number): number[][] => {
    const runs: number[][] = [];
    let run: number[] = [];
    for (let i = 0; i < points.length; ++i) {
        const gap = i > 0 && (points[i].time - points[i - 1].time > seconds * 1.5 || points[i].interrupted === true);
        if (values[i] === undefined || gap) {
            if (run.length) runs.push(run);
            run = [];
        }
        if (values[i] !== undefined) run.push(i);
    }
    if (run.length) runs.push(run);
    return runs;
};

/**
 * A figure whose trouble is its peak (the oldest reader's lag: a reader
 * that is stuck for a few seconds is lost in an interval's mean). Over a
 * range: each interval's greatest first, as the main line, and the mean
 * second. Live, a point is one record: the one line, the value of each
 * second. The lines carry no least-to-greatest of their own; they are it.
 */
export const peakLinesOf = (metric: Metric, points: Point[]): Line[] =>
    points.some((p) => p.count > 1)
        ? [
              { key: `${metric.key}-max`, label: "Greatest", values: points.map((p) => metric.of(p.max)) },
              { key: `${metric.key}-mean`, label: "Mean", values: points.map((p) => metric.of(p.mean)) },
          ]
        : [{ key: metric.key, label: metric.label, values: points.map((p) => metric.of(p.mean)) }];

/** Round steps for an axis from 0 up to at least `most`: the step, and the top. */
export const axisSteps = (most: number, unit: Unit, wanted = 4): { step: number; top: number } => {
    if (!(most > 0)) return { step: 1, top: unit === "percent" ? 100 : 1 };
    const binary = unit === "bytes" || unit === "bytes/s";
    const rough = most / wanted;
    let step: number;
    if (binary) {
        // 1, 2, 4, 8, … so that the labels are whole KiB, MiB, GiB.
        step = Math.pow(2, Math.ceil(Math.log2(rough)));
    } else {
        const magnitude = Math.pow(10, Math.floor(Math.log10(rough)));
        const lead = rough / magnitude;
        step = (lead <= 1 ? 1 : lead <= 2 ? 2 : lead <= 5 ? 5 : 10) * magnitude;
        if (unit === "count" || unit === "/s" || unit === "positions") step = Math.max(1, step);
    }
    return { step, top: Math.ceil(most / step) * step };
};

// --------------------------------------------------------------- in words

const BINARY = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];

export const formatBytes = (bytes: number): string => {
    let value = bytes;
    let unit = 0;
    while (value >= 1024 && unit < BINARY.length - 1) {
        value /= 1024;
        unit += 1;
    }
    const digits = unit === 0 || value >= 100 || Number.isInteger(value) ? 0 : value >= 10 ? 1 : 2;
    return `${value.toFixed(digits)} ${BINARY[unit]}`;
};

export const formatCount = (n: number): string => {
    if (n >= 1e9) return `${(n / 1e9).toFixed(n >= 1e10 ? 0 : 1)}B`;
    if (n >= 1e6) return `${(n / 1e6).toFixed(n >= 1e7 ? 0 : 1)}M`;
    if (n >= 1e4) return `${(n / 1e3).toFixed(n >= 1e5 ? 0 : 1)}K`;
    if (Number.isInteger(n)) return n.toLocaleString("en-US");
    return n >= 100 ? n.toFixed(0) : n >= 10 ? n.toFixed(1) : n.toFixed(2);
};

export const formatValue = (value: number, unit: Unit): string => {
    switch (unit) {
        case "bytes":
            return formatBytes(value);
        case "bytes/s":
            return `${formatBytes(value)}/s`;
        case "percent":
            return `${value >= 100 || Number.isInteger(value) ? value.toFixed(0) : value.toFixed(1)}%`;
        case "ms":
            return value >= 1000 ? `${(value / 1000).toFixed(2)} s` : `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ms`;
        case "/s":
            return `${formatCount(value)}/s`;
        default:
            return formatCount(value);
    }
};

export const formatSeconds = (seconds: number): string => {
    if (seconds < 120) return `${seconds} s`;
    if (seconds < 7200) return `${Math.round(seconds / 60)} min`;
    if (seconds < 172800) return `${Math.round(seconds / 3600)} h`;
    return `${Math.round(seconds / 86400)} days`;
};
