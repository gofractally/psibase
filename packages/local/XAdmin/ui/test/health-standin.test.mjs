// The stand-in for a node's health routes (e2e/health-standin.mjs), held to
// the format's example files: what it sends the page in the browser test is
// then the format, and not a format of its own that only this UI reads.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

import { NEVER, SCENARIOS, encode, frame, healthStandIn, infoBody, layout, range, refusal, ring } from "../e2e/health-standin.mjs";
import { FLAG, decodeFrame, decodeRange, decodeRecord } from "../src/health/record.ts";
import { NEVER_PERFORMED } from "../src/health/series.ts";
import { ASSUMED, isCompactable } from "../src/health/store-rules.ts";

const at = (name) => new URL(`./fixtures/health/${name}`, import.meta.url);
const json = (name) => JSON.parse(fs.readFileSync(at(name), "utf8"));
const example = ring(new Uint8Array(fs.readFileSync(at("ring-small.bin"))));
const fields = layout();

test("every example range, byte for byte", () => {
    for (const c of json("range.json").cases) {
        const answer = range({ fields, recordOf: example.recordOf, capacity: example.capacity, from: c.from, to: c.to, points: c.points });
        assert.equal(Buffer.from(answer).toString("hex"), c.answerHex, c.note);
    }
});

test("the ranges the node refuses, in its words", () => {
    for (const c of json("range.json").refused) assert.equal(refusal(`from=${c.from}&to=${c.to}&points=${c.points}`), c.reason);
    assert.equal(refusal("from=1&to=2"), "from, to and points are required");
    assert.equal(refusal("from=1&to=2&points=x"), "points must be a whole number");
    assert.equal(refusal("from=1&from=1&to=2&points=1"), "from is given twice");
    assert.equal(refusal("from=1&to=2&points=1&x=1"), "Unknown parameter x");
    assert.equal(refusal("from=1&to=2&points=1"), undefined);
});

test("the frames, byte for byte", () => {
    const frames = json("frames.json").frames;
    const slot = (second) => Buffer.from(example.recordOf(second));
    assert.equal(frame.record(slot(1800000002)).toString("hex"), frames[0].hex);
    assert.equal(frame.backfill([slot(1800000002), slot(1800000003)]).toString("hex"), frames[1].hex);
    assert.equal(frame.backfill([]).toString("hex"), frames[2].hex);
    const s = frames[3];
    assert.equal(frame.segments(s.unixSeconds, s.segments.map((x) => ({ flags: x.flags, freed: x.freedBytes, age: x.ageSeconds }))).toString("hex"), s.hex);
    assert.equal(frame.notice(frames[4].text).toString("hex"), frames[4].hex);
    assert.equal(frame.notice(frames[5].text).toString("hex"), frames[5].hex);
});

test("its encoder writes the example records from their fields, byte for byte", () => {
    for (const slot of json("records.json").slots) {
        if (slot.checkStored !== slot.checkComputed) continue;
        assert.equal(Buffer.from(encode(fields, slot.fields)).toString("hex"), slot.hex, `slot ${slot.slot}`);
    }
});

const MIB = 1048576;
/** What a record should say of these segments, worked out here from the frame the page is sent. */
const told = (segments) => {
    const state = (x) => (x.flags & 16 ? "free" : x.flags & 8 ? "pending" : x.flags & 32 ? "prepared" : x.flags & 4 ? "active" : "read-only");
    const count = (name) => segments.filter((x) => state(x) === name).length;
    return {
        segments: segments.length,
        segments_free: count("free"),
        segments_active: count("active"),
        segments_read_only: count("read-only"),
        segments_pending: count("pending"),
        segments_queued: count("prepared"),
        segments_compactable: segments.filter((x) => isCompactable(x, ASSUMED)).length,
        reclaimable: segments.filter((x) => state(x) !== "free").reduce((sum, x) => sum + x.freed, 0),
        store_size: segments.length * 32 * MIB,
    };
};

test("in every scenario a record agrees with the segments sent beside it, and has a right check", () => {
    let now = 1900000000;
    for (const scenario of SCENARIOS) {
        const node = healthStandIn({ now: () => now, history: 1000, scenario });
        for (const t of [now - 999, now - 650, now - 1, now]) {
            const bytes = node.recordOf(t);
            const record = decodeRecord(bytes);
            assert.ok(record, `${scenario}: a record with a right check`);
            assert.equal(record.time, t);
            assert.equal(record.seq, t - (now - 1000));
            const sent = decodeFrame(frame.segments(t, node.segments(t)));
            const expected = told(sent.segments);
            assert.deepEqual(Object.fromEntries(Object.keys(expected).map((k) => [k, record[k]])), expected, `${scenario} at ${t}`);
            // The kinds a node's engine never performs are 0, and they are the ones the page says are never performed.
            for (const kind of NEVER) assert.equal(record[kind], 0, `${scenario}: ${kind}`);
            assert.ok(record.op_cursor_lower_bound > record.op_cursor_value && record.op_cursor_value > record.op_txn_upsert && record.op_txn_upsert > record.op_txn_remove, `${scenario}: the order of the busiest kinds`);
            assert.equal(record.blocks_applied, 1);
        }
        assert.deepEqual([...NEVER].sort(), [...NEVER_PERFORMED].sort());
        // Before it started, after now, and in the hole of every ten minutes: no record.
        const started = now - 1000;
        assert.equal(node.recordOf(started - 1), undefined);
        assert.equal(node.recordOf(now + 1), undefined);
        assert.equal(node.recordOf(started + 300), undefined);
        assert.notEqual(node.recordOf(started + 320), undefined);
        // The first record after a start has the flag and no differences.
        const first = decodeRecord(node.recordOf(started));
        assert.deepEqual([first.flags, first.blocks_applied, first.op_cursor_lower_bound, first.cpu_user_us], [FLAG.first, 0, 0, 0]);
    }
});

test("a C++ node's figures: 704 MiB in 22 segments, nothing compactable but for a second in every four minutes", () => {
    let now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 1000, scenario: "cpp" });
    const started = now - 1000;
    const at = (n) => decodeRecord(node.recordOf(started + n));
    const quiet = at(100);
    assert.deepEqual(
        [quiet.store_size / MIB, quiet.segments, quiet.segments_read_only, quiet.segments_active, quiet.segments_queued, quiet.segments_free, quiet.segments_compactable],
        [704, 22, 9, 4, 8, 1, 0],
    );
    assert.ok(quiet.reclaimable > 140 * MIB && quiet.reclaimable < 180 * MIB, `reclaimable ${quiet.reclaimable / MIB} MiB`);
    // Every read-only segment is under the line: 11 to 16 MiB freed.
    for (const x of node.segments(started + 100).filter((x) => x.flags === 1)) assert.ok(x.freed >= 11 * MIB && x.freed < 16 * MIB);
    assert.deepEqual([quiet.memory_wasm_memory, quiet.memory_wasm_code], [0, 0]);
    // One crosses the line, is compactable for a second, and is then free.
    assert.deepEqual([at(199).segments_compactable, at(200).segments_compactable, at(201).segments_compactable], [0, 1, 0]);
    assert.deepEqual([at(201).segments_read_only, at(201).segments_free, at(240).segments_read_only, at(240).segments_free], [8, 2, 9, 1]);
    // A slowest block of about 2 ms, with one of about 12 ms now and then.
    const worst = Array.from({ length: 280 }, (_, n) => at(n + 1)?.worst_block_us).filter((v) => v);
    assert.ok(worst.filter((v) => v > 10000).length >= 1 && worst.filter((v) => v > 10000).length <= 20, "spikes");
    assert.ok(worst.filter((v) => v <= 2600).length > 240, "the usual");
});

test("a Rust node's: 256 MiB in 8 segments, none prepared, wasm code and a little wasm memory", () => {
    const node = healthStandIn({ now: () => 1900000000, history: 1000, scenario: "rust" });
    const r = decodeRecord(node.recordOf(1900000000 - 150));
    assert.deepEqual([r.store_size / MIB, r.segments, r.segments_queued, r.memory_wasm_code / MIB], [256, 8, 0, 50]);
    assert.ok(r.memory_wasm_memory > MIB && r.memory_wasm_memory < 3 * MIB);
    assert.ok(Math.abs(r.memory_database / MIB - 388) < 1 && Math.abs(r.memory_unclassified / MIB - 400) < 3);
    assert.ok(r.op_cursor_seek > 0);
});

test("the large stores: 3,200 and 200,000 segments, each a frame the page reads", () => {
    for (const [scenario, n] of [["large", 3200], ["huge", 200000]]) {
        const node = healthStandIn({ now: () => 1900000000, history: 10, scenario });
        const read = decodeFrame(frame.segments(1900000000, node.segments(1900000000)));
        assert.equal(read.segments.length, n);
        assert.equal(decodeRecord(node.recordOf(1900000000)).segments, n);
    }
});

test("a node with no chain: head 1, irreversible 1, no head time, and the flag", () => {
    const node = healthStandIn({ now: () => 1900000000, history: 10 });
    node.setNoChain(true);
    const r = decodeRecord(node.recordOf(1900000000));
    assert.deepEqual([r.flags & FLAG.noChain, r.head_block, r.irreversible_block, r.head_block_time, r.blocks_applied], [FLAG.noChain, 1, 1, 0, 0]);
});

test("the info route's answers, byte for byte", () => {
    for (const c of json("info.json").cases) assert.equal(infoBody(c), c.body, c.note);
});

test("a reader stuck for 45 seconds in every ten minutes: the lag climbs to 45 and is gone, and a range's greatest shows what its mean does not", () => {
    const now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 1000, scenario: "stuck" });
    const started = now - 1000;
    const lag = (n) => decodeRecord(node.recordOf(started + n)).oldest_reader_lag;
    assert.deepEqual([lag(60), lag(61), lag(82), lag(104), lag(105)], [1, 2, 23, 45, 0]);
    assert.ok([10, 59, 106, 250, 400].every((n) => lag(n) <= 2), "the usual, outside the stall");
    // The interval of 288 seconds that holds the stall.
    const answer = decodeRange(range({ fields, recordOf: node.recordOf, capacity: 604800, from: started, to: started + 288, points: 1 }));
    assert.equal(answer.buckets[0].max.oldest_reader_lag, 45);
    assert.ok(answer.buckets[0].mean.oldest_reader_lag < 5, `the mean: ${answer.buckets[0].mean.oldest_reader_lag}`);
    // No other scenario has a stall.
    const usual = healthStandIn({ now: () => now, history: 1000, scenario: "cpp" });
    assert.ok(decodeRecord(usual.recordOf(started + 104)).oldest_reader_lag <= 2);
});

test("a record that is off: the info says so, a range has no record, the backfill is empty, and records are still made", () => {
    const now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 1000, scenario: "off" });
    assert.equal(node.info(), '{"version":1,"recordSize":384,"capacity":0,"segmentSize":33554432,"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":false,"span":604800}');
    const answer = decodeRange(node.range(now - 3600, now, 300));
    assert.equal(answer.buckets.length, 300);
    assert.ok(answer.buckets.every((b) => b.count === 0));
    assert.deepEqual(node.backfill(now), []);
    // The stream's record of the second: the sampler runs whether or not a file is kept.
    assert.equal(decodeRecord(node.recordOf(now)).time, now);
    // The other scenarios keep their record.
    const usual = healthStandIn({ now: () => now, history: 1000, scenario: "cpp" });
    assert.equal(JSON.parse(usual.info()).enabled, true);
    assert.ok(decodeRange(usual.range(now - 3600, now, 300)).buckets.some((b) => b.count > 0));
    assert.ok(usual.backfill(now).length > 250);
});

test("a ring of 60 seconds: the info says 60, and the backfill and a range hold no more than the ring does", () => {
    const now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 1000, scenario: "minute" });
    assert.equal(JSON.parse(node.info()).capacity, 60);
    const sent = node.backfill(now).map((bytes) => decodeRecord(bytes).time);
    assert.equal(sent.length, 60);
    assert.deepEqual([sent[0], sent[59]], [now - 59, now]);
    // An hour asked of a ring of a minute is clipped to its last 60 seconds.
    const answer = decodeRange(node.range(now - 3600, now, 300));
    assert.deepEqual([answer.start, answer.bucketSeconds, answer.buckets.length], [now - 60, 1, 60]);
});

test("the recorder's setting, as the format's table has it: off removes the ring, on makes a new and empty one", () => {
    let now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 1000, scenario: "cpp" });
    const records = (answer) => decodeRange(answer).buckets.reduce((sum, b) => sum + b.count, 0);
    assert.deepEqual(node.put(true), { status: 200, body: '{"enabled":true}' });
    assert.ok(records(node.range(now - 600, now, 300)) > 500);
    // Off: the file is removed, and said to be. Its records are gone; the sampler goes on.
    assert.deepEqual(node.put(false), { status: 200, body: '{"enabled":false,"removed":true}' });
    assert.deepEqual(node.put(false), { status: 200, body: '{"enabled":false}' });
    assert.deepEqual([JSON.parse(node.info()).capacity, JSON.parse(node.info()).span, node.recorder()], [0, 604800, '{"enabled":false}']);
    assert.equal(records(node.range(now - 600, now, 300)), 0);
    assert.deepEqual(node.backfill(now), []);
    now += 1;
    // The first record after the change says that the record was interrupted, and has no differences.
    const after = decodeRecord(node.recordOf(now));
    assert.deepEqual([after.flags & FLAG.recorderWasOff, after.blocks_applied], [FLAG.recorderWasOff, 0]);
    now += 9;
    // On: a new ring, empty. What was removed does not come back; what is recorded from now on is kept.
    assert.deepEqual(node.put(true), { status: 200, body: '{"enabled":true}' });
    assert.deepEqual([JSON.parse(node.info()).capacity, "span" in JSON.parse(node.info()), node.recorder()], [604800, false, '{"enabled":true}']);
    now += 5;
    const kept = node.backfill(now).map((bytes) => decodeRecord(bytes));
    assert.deepEqual(kept.map((r) => r.time), [now - 4, now - 3, now - 2, now - 1, now]);
    assert.equal(kept[0].flags & FLAG.recorderWasOff, FLAG.recorderWasOff);
    assert.equal(records(node.range(now - 600, now + 1, 300)), 5);
});

test("a node whose span is 0 keeps no record and cannot be made to: 409 in the node's words", () => {
    const now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 1000, scenario: "nospan" });
    assert.equal(node.info(), '{"version":1,"recordSize":384,"capacity":0,"segmentSize":33554432,"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":false}');
    assert.equal(node.recorder(), '{"enabled":false}');
    assert.deepEqual(node.put(true), { status: 409, body: "health-span is 0: this node keeps no health record" });
    assert.deepEqual(node.put(false), { status: 200, body: '{"enabled":false}' });
    assert.deepEqual(node.backfill(now), []);
    assert.ok(decodeRange(node.range(now - 3600, now, 300)).buckets.every((b) => b.count === 0));
    assert.equal(decodeRecord(node.recordOf(now)).time, now);
});

test("a node that could not write its settings says so at the end of its answer", () => {
    const node = healthStandIn({ now: () => 1900000000, history: 1000, scenario: "cpp" });
    node.setPersisted(false);
    assert.deepEqual(node.put(false), { status: 200, body: '{"enabled":false,"removed":true,"persisted":false}' });
    assert.deepEqual(node.put(true), { status: 200, body: '{"enabled":true,"persisted":false}' });
    node.setPersisted(true);
    assert.deepEqual(node.put(true), { status: 200, body: '{"enabled":true}' });
});
