// The stand-in for a node's health routes (e2e/health-standin.mjs), held to
// the format's example files: what it sends the page in the browser test is
// then the format, and not a format of its own that only this UI reads.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

import { HOLD, NEVER, checkOf, frame, healthStandIn, layout, range, refusal, ring } from "../e2e/health-standin.mjs";
import { decodeFrame, decodeRecord } from "../src/health/record.ts";
import { NEVER_PERFORMED } from "../src/health/series.ts";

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

test("its own records are the example's with the time, the number and the head block moved on, the kinds never performed at 0, and a right check", () => {
    let now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 1000 });
    const templates = node.templates();
    assert.equal(templates.length, 7);
    const started = now - 1000;
    for (const t of [started, started + 1, started + 299, now]) {
        const bytes = node.recordOf(t);
        assert.equal(checkOf(bytes), decodeRecord(bytes).check);
        const record = decodeRecord(bytes);
        const n = t - started;
        const from = templates[Math.floor(n / HOLD) % templates.length];
        assert.deepEqual(
            { ...record, check: 0 },
            { ...from, ...Object.fromEntries(NEVER.map((kind) => [kind, 0])), time: t, seq: n, head_block: 4000 + n, head_block_time: t - 1, worst_block_number: 4000 + n, irreversible_block: 3998 + n, flags: n === 0 ? 1 : 0, check: 0 },
        );
    }
    // The kinds it leaves at 0 are the ones the page says are never performed.
    assert.deepEqual([...NEVER].sort(), [...NEVER_PERFORMED].sort());
    // Before it started, after now, and in the hole of every ten minutes: no record.
    assert.equal(node.recordOf(started - 1), undefined);
    assert.equal(node.recordOf(now + 1), undefined);
    assert.equal(node.recordOf(started + 300), undefined);
    assert.equal(node.recordOf(started + 319), undefined);
    assert.notEqual(node.recordOf(started + 320), undefined);
    // Its segments are a frame the page reads.
    const read = decodeFrame(frame.segments(now, node.segments(now)));
    assert.equal(read.segments.length, 40);
    assert.equal(read.segments.filter((x) => x.flags & 16).length, 6);
});
