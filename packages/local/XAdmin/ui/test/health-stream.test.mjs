// The admin pages' keeping of the live health stream (src/health/stream.ts),
// against sockets and timers made here and frames from the format's example
// files and the stand-in (e2e/health-standin.mjs).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

import { frame, healthStandIn } from "../e2e/health-standin.mjs";
import { FLAG } from "../src/health/record.ts";
import { healthStream, withRecord } from "../src/health/stream.ts";

const frames = JSON.parse(fs.readFileSync(new URL("./fixtures/health/frames.json", import.meta.url), "utf8")).frames;
const hex = (text) => Uint8Array.from(Buffer.from(text, "hex")).buffer;

/** Sockets the test answers, and timers it runs. */
const world = () => {
    const sockets = [];
    const timers = [];
    let changes = 0;
    let now = 1_000_000;
    const stream = healthStream({
        open: () => {
            const socket = { closed: false, close: () => (socket.closed = true) };
            sockets.push(socket);
            return socket;
        },
        onChange: () => (changes += 1),
        keepSeconds: 10,
        now: () => now,
        setTimer: (run, ms) => {
            const timer = { run, ms };
            timers.push(timer);
            return timer;
        },
        clearTimer: (timer) => timers.splice(timers.indexOf(timer), 1),
    });
    return {
        stream,
        sockets,
        timers,
        changes: () => changes,
        last: () => sockets.at(-1),
        /** Runs the one timer that waits, and says how long it was set for. */
        wait: () => {
            assert.equal(timers.length, 1, "one attempt is due");
            const [timer] = timers.splice(0, 1);
            now += timer.ms;
            timer.run();
            return timer.ms;
        },
    };
};

test("backfill, segments, a notice, records: what the page then holds", () => {
    const w = world();
    assert.equal(w.stream.state().status, "stopped");
    w.stream.start();
    assert.equal(w.stream.state().status, "connecting");
    assert.equal(w.last().binaryType, "arraybuffer");
    w.last().onopen({});
    assert.equal(w.stream.state().status, "live");
    assert.equal(w.stream.state().everLive, false);
    w.last().onmessage({ data: hex(frames[1].hex) });
    assert.deepEqual(w.stream.state().records.map((r) => r.time), [1800000002, 1800000003]);
    assert.equal(w.stream.state().everLive, true);
    w.last().onmessage({ data: hex(frames[3].hex) });
    assert.equal(w.stream.state().segments.time, 1800000012);
    assert.equal(w.stream.state().segments.segments.length, 5);
    w.last().onmessage({ data: hex(frames[4].hex) });
    assert.equal(w.stream.state().notice, "recorder off");
    // The record sent again is one record, not two; a record ends "recorder off".
    w.last().onmessage({ data: hex(frames[0].hex) });
    assert.deepEqual(w.stream.state().records.map((r) => r.time), [1800000002, 1800000003]);
    assert.equal(w.stream.state().notice, undefined);
    // A write error is not ended by a record: the node sends the record all the same.
    w.last().onmessage({ data: hex(frames[5].hex) });
    w.last().onmessage({ data: hex(frames[0].hex) });
    assert.equal(w.stream.state().notice, "write error: No space left on device (os error 28)");
    assert.equal(w.stream.state().dropped, 0);
});

test("what cannot be read is counted and the stream goes on", () => {
    const w = world();
    w.stream.start();
    const torn = new Uint8Array(hex(frames[0].hex));
    torn[200] ^= 1;
    w.last().onmessage({ data: torn.buffer });
    w.last().onmessage({ data: Uint8Array.of(9).buffer });
    w.last().onmessage({ data: "text" });
    assert.equal(w.stream.state().dropped, 3);
    assert.equal(w.stream.state().records.length, 0);
    w.last().onmessage({ data: hex(frames[0].hex) });
    assert.equal(w.stream.state().records.length, 1);
});

test("only the last minutes are kept, by the newest record's time", () => {
    let now = 1900000000;
    const node = healthStandIn({ now: () => now, history: 100 });
    const w = world();
    w.stream.start();
    for (let t = now - 30; t <= now; ++t) // (A view of bytes is read as an ArrayBuffer is.)
        w.last().onmessage({ data: frame.record(Buffer.from(node.recordOf(t))) });
    const held = w.stream.state().records.map((r) => r.time);
    assert.equal(held.length, 10);
    assert.deepEqual([held[0], held.at(-1)], [now - 9, now]);
});

test("a record out of order takes its place; one that says the clock went back replaces what is at or after it", () => {
    const r = (time, flags = 0) => ({ time, flags });
    assert.deepEqual(withRecord([r(1), r(3)], r(2)).map((x) => x.time), [1, 2, 3]);
    assert.deepEqual(withRecord([r(1), r(2), r(3)], r(2, 64)).map((x) => [x.time, x.flags]), [[1, 0], [2, 64], [3, 0]]);
    assert.deepEqual(withRecord([r(1), r(2), r(3), r(4)], r(2, FLAG.clockBack)).map((x) => [x.time, x.flags]), [[1, 0], [2, FLAG.clockBack]]);
    assert.deepEqual(withRecord([], r(5)).map((x) => x.time), [5]);
});

test("lost: opened again after 1 s, 2 s, 4 s … 30 s at most; a frame makes the next loss a first one", () => {
    const w = world();
    w.stream.start();
    w.last().onmessage({ data: hex(frames[4].hex) });
    w.last().onclose({ code: 1006, reason: "" });
    assert.equal(w.stream.state().status, "lost");
    assert.equal(w.stream.state().retryAt, 1_001_000);
    // What was received is kept while it is lost.
    const waits = [];
    for (let i = 0; i < 7; ++i) {
        waits.push(w.wait());
        assert.equal(w.stream.state().status, "connecting");
        // A notice holds for the connection it came on.
        assert.equal(w.stream.state().notice, undefined);
        w.last().onclose({ code: 1006, reason: "" });
    }
    assert.deepEqual(waits, [1000, 2000, 4000, 8000, 16000, 30000, 30000]);
    assert.equal(w.wait(), 30000);
    w.last().onopen({});
    w.last().onmessage({ data: hex(frames[2].hex) });
    assert.equal(w.stream.state().status, "live");
    w.last().onclose({ code: 1006, reason: "" });
    assert.equal(w.wait(), 1000);
    assert.equal(w.sockets.length, 10);
});

test("closed by the node as too slow: said so, and opened again", () => {
    const w = world();
    w.stream.start();
    w.last().onmessage({ data: hex(frames[1].hex) });
    w.last().onclose({ code: 1008, reason: "too slow" });
    assert.equal(w.stream.state().status, "too-slow");
    assert.equal(w.stream.state().records.length, 2);
    // Another 1008 is a loss like any other.
    w.wait();
    w.last().onclose({ code: 1008, reason: "Policy" });
    assert.equal(w.stream.state().status, "lost");
});

test("stopped: the socket is closed, no attempt stays due, and a late event of the old socket changes nothing", () => {
    const w = world();
    w.stream.start();
    const first = w.last();
    first.onclose({ code: 1006, reason: "" });
    assert.equal(w.timers.length, 1);
    w.stream.stop();
    assert.equal(w.timers.length, 0);
    assert.equal(w.stream.state().status, "stopped");
    w.stream.start();
    const second = w.last();
    w.stream.stop();
    assert.equal(second.closed, true);
    const before = w.changes();
    second.onmessage({ data: hex(frames[0].hex) });
    second.onclose({ code: 1000, reason: "" });
    assert.equal(w.changes(), before);
    assert.equal(w.timers.length, 0);
    // A socket that cannot be made is a loss.
    const broken = healthStream({ open: () => { throw new Error("no"); }, setTimer: () => 1, clearTimer: () => undefined });
    broken.start();
    assert.equal(broken.state().status, "lost");
});
