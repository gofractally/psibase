// The store's segments on the health page: one colour a state wherever it is
// drawn, the compactor's line, and the map's grouping
// (src/health/segment-states.ts, src/health/store-rules.ts).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

import { SEGMENT, decodeFrame } from "../src/health/record.ts";
import { MOST_BLOCKS, STATES, STATE_COLOR, groupSegments as group, groupSizeFor, stateOf } from "../src/health/segment-states.ts";
import { SEGMENT_LINES } from "../src/health/series.ts";
import { ASSUMED, isCompactable as over, isReadOnly, lineOf as line, reclaimOf as reclaim, rulesOf } from "../src/health/store-rules.ts";

const isCompactable = (segment, rules = ASSUMED) => over(segment, rules);
const lineOf = (segment, rules = ASSUMED) => line(segment, rules);
const reclaimOf = (segments, rules = ASSUMED) => reclaim(segments, rules);

const MIB = 1048576;
const groupSegments = (segments, size, rules) => group(segments, size, rules ?? ASSUMED);
const seg = (flags, freedMiB = 0, age = 0) => ({ flags, freed: freedMiB * MIB, age });

test("a state has one colour: the chart's line and the map's block take the same token", () => {
    // Read-only is blue and being written is orange, in both.
    assert.equal(STATE_COLOR["read-only"], "var(--series-1)");
    assert.equal(STATE_COLOR.active, "var(--series-2)");
    const line = (key) => SEGMENT_LINES.find((l) => l.metric.key === `segments-${key}`);
    for (const state of STATES) {
        assert.ok(line(state.key), `the chart has a line for ${state.key}`);
        assert.equal(line(state.key).color, STATE_COLOR[state.key], state.key);
        assert.equal(line(state.key).metric.field, state.field, state.key);
    }
    assert.equal(line("compactable").color, STATE_COLOR.compactable);
    // All segments together: a colour that is no state's.
    const all = SEGMENT_LINES.find((l) => l.metric.key === "segments");
    assert.equal(all.color, STATE_COLOR.all);
    const colors = Object.values(STATE_COLOR);
    assert.equal(new Set(colors).size, colors.length, "no two of them share a colour");
    assert.equal(SEGMENT_LINES.length, STATES.length + 2);
    // The colours are named in the stylesheet for both themes.
    const css = fs.readFileSync(new URL("../src/health/health.css", import.meta.url), "utf8");
    for (const color of colors) {
        const name = color.slice(4, -1);
        assert.equal(css.split(`${name}:`).length - 1, 2, `${name} is given once for each theme`);
    }
});

test("the store's word \"queued\" is shown as \"prepared\"", () => {
    const prepared = STATES.find((s) => s.bit === SEGMENT.queued);
    assert.equal(prepared.label, "Prepared (empty, ready for writers)");
    assert.equal(SEGMENT_LINES.find((l) => l.metric.field === "segments_queued").metric.label, "Prepared");
    assert.ok(!STATES.some((s) => /queued/i.test(s.label)));
});

test("a segment's state, from its bits", () => {
    assert.equal(stateOf(seg(SEGMENT.readOnly)), "read-only");
    assert.equal(stateOf(seg(SEGMENT.readOnly | SEGMENT.pinned)), "read-only");
    assert.equal(stateOf(seg(SEGMENT.readOnly | SEGMENT.pending)), "pending");
    assert.equal(stateOf(seg(SEGMENT.active)), "active");
    assert.equal(stateOf(seg(SEGMENT.queued)), "prepared");
    assert.equal(stateOf(seg(SEGMENT.free | SEGMENT.readOnly)), "free");
    assert.equal(stateOf(seg(0)), undefined);
});

test("the compactor's line: 16 MiB freed, 4 MiB for a pinned segment, and only read-only segments", () => {
    // Where the node does not say: 32 MiB a segment, 16 MiB and 4 MiB, marked as assumed.
    assert.deepEqual(ASSUMED, { segmentSize: 32 * MIB, compactAtFreed: 16 * MIB, compactAtFreedPinned: 4 * MIB, assumed: true });
    assert.equal(isCompactable(seg(SEGMENT.readOnly, 13)), false);
    assert.equal(isCompactable(seg(SEGMENT.readOnly, 15.99)), false);
    assert.equal(isCompactable(seg(SEGMENT.readOnly, 16)), true);
    assert.equal(isCompactable(seg(SEGMENT.readOnly | SEGMENT.pinned, 3.9)), false);
    assert.equal(isCompactable(seg(SEGMENT.readOnly | SEGMENT.pinned, 4)), true);
    assert.equal(lineOf(seg(SEGMENT.readOnly | SEGMENT.pinned)), 4 * MIB);
    // Emptied, being written, prepared and free segments are not the compactor's to take, whatever is freed in them.
    for (const flags of [SEGMENT.readOnly | SEGMENT.pending, SEGMENT.active, SEGMENT.queued, SEGMENT.free, SEGMENT.free | SEGMENT.readOnly]) {
        assert.equal(isReadOnly(seg(flags, 32)), false);
        assert.equal(isCompactable(seg(flags, 32)), false);
    }
});

test("what is reclaimable, by whether the compactor will take it", () => {
    const segments = [seg(SEGMENT.readOnly, 13), seg(SEGMENT.readOnly, 12), seg(SEGMENT.readOnly, 20), seg(SEGMENT.active, 9), seg(SEGMENT.readOnly | SEGMENT.pending, 32), seg(SEGMENT.queued), seg(SEGMENT.free, 32)];
    assert.deepEqual(reclaimOf(segments), { compactable: 1, compactableBytes: 20 * MIB, leftAlone: 2, leftAloneBytes: 25 * MIB, otherBytes: 41 * MIB });
    assert.deepEqual(reclaimOf([]), { compactable: 0, compactableBytes: 0, leftAlone: 0, leftAloneBytes: 0, otherBytes: 0 });
});

test("how many segments a block stands for: one while they fit, then 8, 16, 32 and on by twos", () => {
    assert.equal(MOST_BLOCKS, 256);
    assert.deepEqual(
        [1, 22, 256, 257, 2048, 2049, 3200, 4096, 4097, 8192, 8193, 200000, 1048576, 4000000].map(groupSizeFor),
        [1, 1, 1, 8, 8, 16, 16, 16, 32, 32, 64, 1024, 4096, 16384],
    );
    for (const n of [1, 300, 3200, 200000, 1048576, 5000000]) assert.ok(Math.ceil(n / groupSizeFor(n)) <= MOST_BLOCKS);
});

test("a block: its segments by state, what is freed in those in use, and how many are over the line", () => {
    const segments = [
        seg(SEGMENT.readOnly, 13, 700),
        seg(SEGMENT.readOnly, 20, 900),
        seg(SEGMENT.readOnly | SEGMENT.pinned, 5, 100),
        seg(SEGMENT.active, 9, 3),
        seg(SEGMENT.readOnly | SEGMENT.pending, 32, 12),
        // A prepared segment is empty: what the store last counted for it (here: all of it freed) does not count.
        seg(SEGMENT.queued, 32, 9000),
        // A free segment keeps what the store last said of it: neither its freed bytes nor its age counts.
        seg(SEGMENT.free, 32, 5000),
        seg(0, 1),
        seg(SEGMENT.readOnly, 2, 50),
    ];
    const [first, last] = groupSegments(segments, 8);
    assert.deepEqual(first, {
        first: 0,
        count: 8,
        states: { "read-only": 3, active: 1, pending: 1, prepared: 1, free: 1 },
        other: 1,
        freed: 80 * MIB,
        inUse: 6,
        readOnly: 3,
        compactable: 2,
        pinned: 1,
        oldest: 900,
    });
    assert.deepEqual([last.first, last.count, last.states["read-only"], last.freed, last.compactable], [8, 1, 1, 2 * MIB, 0]);
    assert.equal(groupSegments(segments, 1).length, 9);
    assert.equal(groupSegments([], 8).length, 0);
    // The example frame's five segments.
    const frames = JSON.parse(fs.readFileSync(new URL("./fixtures/health/frames.json", import.meta.url), "utf8")).frames;
    const sent = decodeFrame(Uint8Array.from(Buffer.from(frames[3].hex, "hex"))).segments;
    assert.deepEqual(sent.map(stateOf), ["read-only", "active", "pending", "free", "prepared"]);
    const [all] = groupSegments(sent, 8);
    // (In use: the read-only, the active and the emptied one; not the free one, nor the prepared one, which is empty.)
    assert.deepEqual([all.count, all.inUse, all.readOnly, all.compactable], [5, 3, 1, 0]);
});

test("the node's word on its store's rules is used where it gives it, and is not marked as assumed", () => {
    const said = rulesOf({ version: 1, recordSize: 384, capacity: 604800, segmentSize: 64 * MIB, compactThreshold: 24 * MIB, compactThresholdPinned: 6 * MIB, enabled: true });
    assert.deepEqual(said, { segmentSize: 64 * MIB, compactAtFreed: 24 * MIB, compactAtFreedPinned: 6 * MIB, assumed: false });
    assert.equal(isCompactable(seg(SEGMENT.readOnly, 20), said), false);
    assert.equal(isCompactable(seg(SEGMENT.readOnly, 20)), true);
    assert.equal(isCompactable(seg(SEGMENT.readOnly, 24), said), true);
    assert.equal(isCompactable(seg(SEGMENT.readOnly | SEGMENT.pinned, 5), said), false);
    assert.equal(reclaimOf([seg(SEGMENT.readOnly, 20), seg(SEGMENT.readOnly, 30)], said).compactable, 1);
    assert.equal(groupSegments([seg(SEGMENT.readOnly, 20), seg(SEGMENT.readOnly, 30)], 8, said)[0].compactable, 1);
});
