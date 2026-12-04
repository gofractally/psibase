// What the node says of its record and its store (src/health/info.ts),
// against the format's example answers (test/fixtures/health/info.json).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

import { NotUnderstood } from "../src/lib/node-answers.ts";
import { ASSUMED_CAPACITY, assumedInfo, infoOf, liveSeconds, reach, recordState, timeChoices } from "../src/health/info.ts";
import { ASSUMED } from "../src/health/store-rules.ts";

const cases = JSON.parse(fs.readFileSync(new URL("./fixtures/health/info.json", import.meta.url), "utf8")).cases;

test("every example answer: the capacity and the store's sizes are the node's, none of them this page's", () => {
    for (const c of cases) {
        assert.deepEqual(
            infoOf(JSON.parse(c.body)),
            { known: true, capacity: c.capacity, rules: { segmentSize: c.segmentSize, compactAtFreed: c.compactThreshold, compactAtFreedPinned: c.compactThresholdPinned, assumed: false }, assumed: false, enabled: c.enabled, span: c.span },
            c.note,
        );
    }
    // (A size as a string of digits is read as a number is.)
    assert.equal(infoOf({ ...JSON.parse(cases[0].body), segmentSize: "33554432" }).rules.segmentSize, 33554432);
});

test("another version, or another record size: a record this page does not read", () => {
    const body = JSON.parse(cases[0].body);
    assert.deepEqual(infoOf({ ...body, version: 2 }), { known: false, version: 2, recordSize: 384 });
    assert.deepEqual(infoOf({ ...body, recordSize: 512 }), { known: false, version: 1, recordSize: 512 });
    assert.throws(() => infoOf({ version: 1 }), NotUnderstood);
    assert.throws(() => infoOf("The store's sizes are not known"), NotUnderstood);
});

test("where the node gives no word the sizes are assumed, and marked", () => {
    assert.deepEqual(assumedInfo("why"), { known: true, capacity: ASSUMED_CAPACITY, rules: ASSUMED, assumed: true, enabled: true, span: ASSUMED_CAPACITY, why: "why" });
    assert.equal(ASSUMED.assumed, true);
});

test("the times offered are the ones the ring holds whole", () => {
    const keys = (capacity) => timeChoices(capacity).map((c) => c.key);
    assert.deepEqual(keys(604800), ["5m", "1h", "24h", "7d"]);
    assert.deepEqual(keys(86400), ["5m", "1h", "24h"]);
    assert.deepEqual(keys(86399), ["5m", "1h"]);
    assert.deepEqual(keys(3600), ["5m", "1h"]);
    assert.deepEqual(keys(16), ["5m"]);
    assert.deepEqual(keys(2592000), ["5m", "1h", "24h", "7d", "30d"]);
    assert.deepEqual(keys(1209600), ["5m", "1h", "24h", "7d"]);
    for (const choice of timeChoices(2592000).slice(1)) assert.ok(choice.span <= 2592000);
});

test("how far back the record goes, in words", () => {
    assert.deepEqual([604800, 86400, 172800, 43200, 3600, 5400, 600, 16].map(reach), ["7 days", "1 day", "2 days", "12 hours", "1.0 hours", "1.5 hours", "10 minutes", "16 seconds"]);
});

test("on, turned off, or a node set to keep no record: told by the capacity, the setting and the span, read each time", () => {
    const by = (note) => infoOf(JSON.parse(cases.find((c) => c.note.startsWith(note)).body));
    assert.equal(recordState(by("a node with psitri's sizes")), "on");
    // Turned off: no ring (capacity 0), and the span that turning it on would make.
    const turnedOff = by("health-span = 86400, the recorder turned off");
    assert.deepEqual([recordState(turnedOff), turnedOff.capacity, turnedOff.span], ["off", 0, 86400]);
    // A span of 0: no `span` member, and nothing to turn on.
    const none = by("health-span = 0");
    assert.deepEqual([recordState(none), none.capacity, none.span], ["none", 0, 0]);
    // Where the node gives no word, a record is assumed.
    assert.equal(recordState(assumedInfo("why")), "on");
});

test("a record that is off: only the live view is offered, whatever the capacity says", () => {
    const off = infoOf(JSON.parse(cases[1].body));
    assert.equal(off.enabled, false);
    assert.deepEqual(timeChoices(off.capacity, off.enabled), [{ key: "5m", label: "5 minutes", span: undefined }]);
    assert.deepEqual(timeChoices(0, false), [{ key: "5m", label: "5 minutes", span: undefined }]);
    // With no record the live view is what the stream sends while the page is open: five minutes of it.
    assert.equal(liveSeconds(0, false), 300);
    assert.equal(liveSeconds(60, false), 300);
});

test("a record shorter than five minutes: the live view is what the ring holds, and is named for it", () => {
    assert.equal(liveSeconds(60, true), 60);
    assert.equal(liveSeconds(299, true), 299);
    assert.equal(liveSeconds(300, true), 300);
    assert.equal(liveSeconds(604800, true), 300);
    assert.deepEqual(timeChoices(60, true), [{ key: "5m", label: "60 seconds", span: undefined }]);
    assert.deepEqual(timeChoices(180, true), [{ key: "5m", label: "3 minutes", span: undefined }]);
    assert.deepEqual(timeChoices(300, true)[0], { key: "5m", label: "5 minutes", span: undefined });
});
