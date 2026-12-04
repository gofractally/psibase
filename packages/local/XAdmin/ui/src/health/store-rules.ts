// WHAT THE STORE DOES BY RULE, as far as the health page has to know it
// (gofractally/psibase#2396).
//
// These are properties of the store, not judgements of its health: they say
// what the compactor will and will not take, so that the page can show freed
// space that is being left alone on purpose as exactly that.
//
// THE NODE DOES NOT SEND THEM. The health record and the stream's segments
// (doc/node-files/health-ring.md, version 1) carry each segment's freed bytes
// and the count of compactable segments, but neither the line a segment has
// to cross nor the size of a segment. They are written here, once, as the
// store has them today; if the store changes them, this file is wrong until
// it is changed too. (Asked for: the two lines and the segment size in the
// record or the segments frame.)
import { SEGMENT, type Segment } from "./record.ts";

const MIB = 1048576;

export const STORE_RULES = {
    /** A read-only segment is compacted once this much of it is freed. */
    compactAtFreed: 16 * MIB,
    /** The same line for a segment that is pinned in memory. */
    compactAtFreedPinned: 4 * MIB,
} as const;

/** Whether the segment's state is plainly "read-only": the only state the compactor takes segments from. */
export const isReadOnly = (segment: Segment) =>
    (segment.flags & SEGMENT.readOnly) !== 0 && !(segment.flags & (SEGMENT.free | SEGMENT.pending | SEGMENT.queued | SEGMENT.active));

/** The freed bytes from which the compactor takes this segment. */
export const lineOf = (segment: Segment) =>
    segment.flags & SEGMENT.pinned ? STORE_RULES.compactAtFreedPinned : STORE_RULES.compactAtFreed;

/** A read-only segment with enough freed for the compactor to take it. */
export const isCompactable = (segment: Segment) => isReadOnly(segment) && segment.freed >= lineOf(segment);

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

export const reclaimOf = (segments: Segment[]): Reclaim => {
    const out: Reclaim = { compactable: 0, compactableBytes: 0, leftAlone: 0, leftAloneBytes: 0, otherBytes: 0 };
    for (const segment of segments) {
        if (segment.flags & SEGMENT.free) continue;
        if (isCompactable(segment)) {
            out.compactable += 1;
            out.compactableBytes += segment.freed;
        } else if (isReadOnly(segment)) {
            out.leftAlone += 1;
            out.leftAloneBytes += segment.freed;
        } else out.otherBytes += segment.freed;
    }
    return out;
};
