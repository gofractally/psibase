// What the health page draws, as numbers (src/health/series.ts), from the
// format's example records.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

import { FLAG, OPERATION_KINDS, decodeRange } from "../src/health/record.ts";
import {
    CPU,
    MEMORY,
    NEVER_PERFORMED,
    PERFORMED,
    STORE_SIZE,
    WORST_BLOCK,
    axisSteps,
    formatBytes,
    formatCount,
    formatSeconds,
    formatValue,
    lineOf,
    memoryTotal,
    operationRates,
    operationsTotal,
    pointsOfBuckets,
    pointsOfRecords,
} from "../src/health/series.ts";
import { THRESHOLDS, judge } from "../src/health/thresholds.ts";

const json = (name) => JSON.parse(fs.readFileSync(new URL(`./fixtures/health/${name}`, import.meta.url), "utf8"));
const slots = json("records.json").slots;
const record = slots[2].fields;

test("the figures of an example record", () => {
    assert.equal(STORE_SIZE.of(record), 301989888);
    assert.equal(formatValue(STORE_SIZE.of(record), "bytes"), "288 MiB");
    assert.deepEqual(MEMORY.map((m) => [m.label, m.of(record)]), [
        ["Database", 314580992],
        ["Code", 10485760],
        ["Data", 2129920],
        ["Wasm code", 50333696],
        ["Wasm memory", 67108864],
        ["Heap and system", 366985216],
    ]);
    assert.equal(memoryTotal(record), 811624448);
    assert.deepEqual(CPU.map((m) => m.of(record)), [62.0002, 8.2]);
    assert.equal(WORST_BLOCK.of(record), 1.074);
    assert.equal(operationsTotal(record), OPERATION_KINDS.reduce((sum, kind) => sum + record[kind], 0));
});

test("a figure that was not measured is absent, not 0", () => {
    assert.equal(STORE_SIZE.of({ ...record, flags: FLAG.noStore }), undefined);
    assert.equal(operationsTotal({ ...record, flags: FLAG.noStore }), undefined);
    assert.equal(memoryTotal({ ...record, flags: FLAG.noMemory }), undefined);
    assert.equal(MEMORY[0].of({ ...record, flags: FLAG.noMemory }), undefined);
    // The first record without a chain has its memory and its store all the same.
    assert.notEqual(memoryTotal(slots[1].fields), undefined);
});

test("eleven kinds are never performed by the node's engine; the other fourteen are shown", () => {
    assert.equal(NEVER_PERFORMED.length, 11);
    assert.equal(PERFORMED.length, 14);
    const points = pointsOfRecords([slots[2].fields, slots[3].fields]);
    const rates = operationRates(points);
    // The example records count every kind, so the page shows every kind: the note that some never are would be wrong.
    assert.equal(rates.length, 25);
    const quiet = pointsOfRecords([Object.fromEntries(Object.entries(record).map(([k, v]) => [k, NEVER_PERFORMED.includes(k) ? 0 : v]))]);
    const shown = operationRates(quiet);
    assert.equal(shown.length, 14);
    assert.ok(shown.every((r, i) => i === 0 || shown[i - 1].rate >= r.rate), "the busiest first");
    assert.equal(shown[0].kind, "op_txn_remove_range_counted");
    assert.equal(shown[0].rate, 126);
    // Records without the store's figures do not count as seconds of no operations.
    assert.equal(operationRates(pointsOfRecords([record, { ...record, flags: FLAG.noStore }]))[0].rate, 150);
});

test("a range's buckets are points with a least and a greatest; an empty bucket is no point", () => {
    const c = json("range.json").cases[1];
    const range = decodeRange(Uint8Array.from(Buffer.from(c.answerHex, "hex")));
    const points = pointsOfBuckets(range.buckets, range.bucketSeconds);
    assert.deepEqual(points.map((p) => [p.time, p.seconds, p.count]), [[1800000000, 4, 3], [1800000004, 4, 2], [1800000008, 4, 3], [1800000012, 4, 2]]);
    const line = lineOf(STORE_SIZE, points);
    assert.ok(line.low && line.high);
    line.values.forEach((v, i) => assert.ok(line.low[i] <= v && v <= line.high[i]));
    // A figure made of two fields has no least and greatest of its own.
    assert.equal(lineOf(CPU[0], points).low, undefined);
    assert.equal(lineOf(STORE_SIZE, pointsOfRecords([record])).low, undefined);
    const none = json("range.json").cases[2];
    const empty = decodeRange(Uint8Array.from(Buffer.from(none.answerHex, "hex")));
    assert.deepEqual(pointsOfBuckets(empty.buckets, empty.bucketSeconds), []);
});

test("an axis has round steps: whole binary units for bytes, 1-2-5 for the rest", () => {
    assert.deepEqual(axisSteps(301989888, "bytes"), { step: 134217728, top: 402653184 });
    assert.deepEqual(axisSteps(70.2, "percent"), { step: 20, top: 80 });
    assert.deepEqual(axisSteps(2, "/s"), { step: 1, top: 2 });
    assert.deepEqual(axisSteps(0, "/s"), { step: 1, top: 1 });
    assert.deepEqual(axisSteps(0, "percent"), { step: 1, top: 100 });
    assert.deepEqual(axisSteps(12000, "/s"), { step: 5000, top: 15000 });
});

test("numbers in words", () => {
    assert.equal(formatBytes(0), "0 B");
    assert.equal(formatBytes(1023), "1023 B");
    assert.equal(formatBytes(1536), "1.50 KiB");
    assert.equal(formatBytes(68719476736), "64 GiB");
    assert.equal(formatBytes(644244570112), "600 GiB");
    assert.equal(formatBytes(42143040), "40.2 MiB");
    assert.equal(formatCount(4002), "4,002");
    assert.equal(formatCount(12000), "12.0K");
    assert.equal(formatCount(1.5), "1.50");
    assert.equal(formatValue(62.0002, "percent"), "62.0%");
    assert.equal(formatValue(1.074, "ms"), "1.1 ms");
    assert.equal(formatValue(524288, "bytes/s"), "512 KiB/s");
    assert.equal(formatSeconds(69), "69 s");
    assert.equal(formatSeconds(288), "5 min");
    assert.equal(formatSeconds(2016), "34 min");
});

test("no threshold is decided: nothing is judged", () => {
    assert.equal(THRESHOLDS.length, 0);
    assert.deepEqual(judge(record), []);
});
