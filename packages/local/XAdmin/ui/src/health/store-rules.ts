// WHAT THE STORE DOES BY RULE, as far as the health page has to know it
// (gofractally/psibase#2396).
//
// These are properties of the store, not judgements of its health: they say
// what the compactor will and will not take, so that the page can show freed
// space that is being left alone on purpose as exactly that.
//
// THE NODE SAYS THEM, where it can: `GET /native/admin/health/info`, read
// once when the page opens, gives the size of a segment and the two lines a
// read-only segment has to cross. A node that does not have that route
// (404) says nothing, and the page then goes by `ASSUMED`: the store's
// numbers as they were when this was written. Rules that are assumed are
// said to be, in the sentence under the segment map, because they are wrong
// the day the store changes them.
import { SEGMENT, type Segment } from "./record.ts";

const MIB = 1048576;

export interface StoreRules {
    /** Bytes in a segment. */
    segmentSize: number;
    /** A read-only segment is compacted once this much of it is freed. */
    compactAtFreed: number;
    /** The same line for a segment that is pinned in memory. */
    compactAtFreedPinned: number;
    /** Not the node's word: this page's assumption. */
    assumed: boolean;
}

/** ASSUMED: used only where the node does not say (no `/native/admin/health/info`). */
export const ASSUMED: StoreRules = {
    segmentSize: 32 * MIB,
    compactAtFreed: 16 * MIB,
    compactAtFreedPinned: 4 * MIB,
    assumed: true,
};

/** The node's answer to `GET /native/admin/health/info`, as far as the rules go. */
export const rulesOf = (info: { segmentSize: number; compactThreshold: number; compactThresholdPinned: number }): StoreRules => ({
    segmentSize: info.segmentSize,
    compactAtFreed: info.compactThreshold,
    compactAtFreedPinned: info.compactThresholdPinned,
    assumed: false,
});

/** Whether the segment's state is plainly "read-only": the only state the compactor takes segments from. */
export const isReadOnly = (segment: Segment) =>
    (segment.flags & SEGMENT.readOnly) !== 0 && !(segment.flags & (SEGMENT.free | SEGMENT.pending | SEGMENT.queued | SEGMENT.active));

/** The freed bytes from which the compactor takes this segment. */
export const lineOf = (segment: Segment, rules: StoreRules) =>
    segment.flags & SEGMENT.pinned ? rules.compactAtFreedPinned : rules.compactAtFreed;

/** A read-only segment with enough freed for the compactor to take it. */
export const isCompactable = (segment: Segment, rules: StoreRules) => isReadOnly(segment) && segment.freed >= lineOf(segment, rules);

export interface Reclaim {
    /** Segments over the line, and the bytes freed in them: what the compactor will take. */
    compactable: number;
    compactableBytes: number;
    /** Read-only segments under the line, and the bytes freed in them: left alone on purpose. */
    leftAlone: number;
    leftAloneBytes: number;
    /** Bytes freed in segments that are not read-only and not free (being written, emptied). */
    otherBytes: number;
}

export const reclaimOf = (segments: Segment[], rules: StoreRules): Reclaim => {
    const out: Reclaim = { compactable: 0, compactableBytes: 0, leftAlone: 0, leftAloneBytes: 0, otherBytes: 0 };
    for (const segment of segments) {
        if (segment.flags & SEGMENT.free) continue;
        if (isCompactable(segment, rules)) {
            out.compactable += 1;
            out.compactableBytes += segment.freed;
        } else if (isReadOnly(segment)) {
            out.leftAlone += 1;
            out.leftAloneBytes += segment.freed;
        } else out.otherBytes += segment.freed;
    }
    return out;
};
