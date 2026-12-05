// THE STORE'S SEGMENTS BY STATE: one set of names and colours, and the map's
// grouping (gofractally/psibase#2396).
//
// A state has ONE colour wherever it is drawn: in the chart of segments over
// time and in the segment map. The colours are named here and nowhere else;
// both drawings take them from `STATE_COLOR` (test/health-segments.test.mjs
// holds them to it).
//
// The map does not draw a cell per segment: a store of 100 GiB has 3,200
// segments and the largest has over a million. A block stands for a run of
// consecutive segments, as many as keep the map to a few rows, and shows the
// mix of states in its run.
//
// Nothing here draws anything.
import { type FieldName, SEGMENT, type Segment } from "./record.ts";
import { type StoreRules, isCompactable, isReadOnly } from "./store-rules.ts";

export type StateKey = "read-only" | "active" | "pending" | "prepared" | "free";

/** The states in the order they are always listed and stacked in. */
export const STATES: readonly { key: StateKey; label: string; short: string; bit: number; field: FieldName }[] = [
    { key: "read-only", label: "Read-only", short: "read-only", bit: SEGMENT.readOnly, field: "segments_read_only" },
    { key: "active", label: "Being written", short: "being written", bit: SEGMENT.active, field: "segments_active" },
    { key: "pending", label: "Emptied, waiting for readers", short: "emptied", bit: SEGMENT.pending, field: "segments_pending" },
    // The store's own word is "queued": an empty segment kept ready for the next writer that needs one.
    { key: "prepared", label: "Prepared (empty, ready for writers)", short: "prepared", bit: SEGMENT.queued, field: "segments_queued" },
    { key: "free", label: "Free", short: "free", bit: SEGMENT.free, field: "segments_free" },
];

/**
 * The colour of each state, of "compactable" (read-only segments over the
 * compactor's line: a count beside the states, and the outline of a block
 * that holds one), and of all segments together, which is no state's.
 */
export const STATE_COLOR: Record<StateKey | "compactable" | "all", string> = {
    "read-only": "var(--series-1)",
    active: "var(--series-2)",
    pending: "var(--series-3)",
    prepared: "var(--series-4)",
    compactable: "var(--series-5)",
    free: "var(--viz-free)",
    all: "var(--viz-ink)",
};

/** A segment's state: free before emptied before prepared before being written before read-only, as its bits say. */
export const stateOf = (segment: Segment): StateKey | undefined => {
    const f = segment.flags;
    if (f & SEGMENT.free) return "free";
    if (f & SEGMENT.pending) return "pending";
    if (f & SEGMENT.queued) return "prepared";
    if (f & SEGMENT.active) return "active";
    if (f & SEGMENT.readOnly) return "read-only";
    return undefined;
};

/** The most blocks the map draws. */
export const MOST_BLOCKS = 256;

/** Segments a block stands for: 1, 8, 16, 32 and on by twos, the fewest that keep the map to `MOST_BLOCKS` blocks. */
export const groupSizeFor = (segments: number): number => {
    if (segments <= MOST_BLOCKS) return 1;
    let size = 8;
    while (Math.ceil(segments / size) > MOST_BLOCKS) size *= 2;
    return size;
};

export interface Block {
    /** The first segment's number, and how many segments (the last block may have fewer). */
    first: number;
    count: number;
    /** Segments in each state; `other`: no state given. */
    states: Record<StateKey, number>;
    other: number;
    /** Bytes freed in its segments that hold data (not free, not prepared). */
    freed: number;
    /** Its segments that hold data: what `freed` is a part of. */
    inUse: number;
    /** Read-only segments in it, and those of them freed down to the compactor's line. */
    readOnly: number;
    compactable: number;
    pinned: number;
    /** The oldest age among its segments that are not free (seconds). */
    oldest: number;
}

export const groupSegments = (segments: Segment[], size: number, rules: StoreRules): Block[] => {
    const blocks: Block[] = [];
    for (let first = 0; first < segments.length; first += size) {
        const block: Block = {
            first,
            count: Math.min(size, segments.length - first),
            states: { "read-only": 0, active: 0, pending: 0, prepared: 0, free: 0 },
            other: 0,
            freed: 0,
            inUse: 0,
            readOnly: 0,
            compactable: 0,
            pinned: 0,
            oldest: 0,
        };
        for (let i = first; i < first + block.count; ++i) {
            const segment = segments[i];
            const state = stateOf(segment);
            if (state) block.states[state] += 1;
            else block.other += 1;
            if (segment.flags & SEGMENT.pinned) block.pinned += 1;
            // A free segment's freed bytes and age are left over from before it was freed, and
            // so are those of a prepared one: it is empty, kept ready for a writer, and the
            // store has not reset what it last counted for it. (Drawn with them, a prepared
            // segment was shaded as freed from top to bottom: a colour of no state.)
            if (state === "free" || state === "prepared") continue;
            block.inUse += 1;
            block.freed += segment.freed;
            if (segment.age > block.oldest) block.oldest = segment.age;
            if (isReadOnly(segment)) {
                block.readOnly += 1;
                if (isCompactable(segment, rules)) block.compactable += 1;
            }
        }
        blocks.push(block);
    }
    return blocks;
};
