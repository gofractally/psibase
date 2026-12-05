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
    READER_LAG,
    STORE_SIZE,
    WORST_BLOCK,
    axisSteps,
    formatBytes,
    formatCount,
    formatSeconds,
    formatValue,
    lineOf,
    memoryTotal,
    operationKinds,
    operationRates,
    operationsTotal,
    peakLinesOf,
    pointsOfBuckets,
    pointsOfRecords,
    writeAmplification,
    runsOf,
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

test("operations by kind: shown where there were any, named where there were none, and apart where the engine never performs them", () => {
    assert.equal(NEVER_PERFORMED.length, 11);
    assert.equal(PERFORMED.length, 14);
    // The example records count every kind, so the page shows every kind: what the node counted is what is shown.
    const every = operationKinds(pointsOfRecords([slots[2].fields, slots[3].fields]));
    assert.deepEqual([every.shown.length, every.quiet.length, every.never.length], [25, 0, 0]);
    // As a node: seven kinds counted, the rest 0.
    const live = { op_cursor_lower_bound: 160, op_cursor_upper_bound: 21, op_cursor_next: 58, op_cursor_prev: 9, op_cursor_value: 100, op_txn_upsert: 37, op_txn_remove: 3 };
    const asNode = { ...Object.fromEntries(Object.entries(record).map(([k, v]) => [k, k.startsWith("op_") ? 0 : v])), ...live };
    const kinds = operationKinds(pointsOfRecords([asNode, asNode]));
    assert.deepEqual(kinds.shown.map((k) => [k.kind, k.rate, k.peak]), [
        ["op_cursor_lower_bound", 160, 160],
        ["op_cursor_value", 100, 100],
        ["op_cursor_next", 58, 58],
        ["op_txn_upsert", 37, 37],
        ["op_cursor_upper_bound", 21, 21],
        ["op_cursor_prev", 9, 9],
        ["op_txn_remove", 3, 3],
    ]);
    assert.deepEqual(kinds.quiet.map((k) => k.kind), ["op_cursor_get", "op_cursor_find", "op_cursor_seek", "op_cursor_value_size", "op_cursor_count_keys", "op_txn_get", "op_txn_remove_range_counted"]);
    assert.deepEqual(kinds.never.map((k) => k.kind).sort(), [...NEVER_PERFORMED].sort());
    // No tree kind and no "remove range" is ever among the shown ones of a node.
    assert.ok(kinds.shown.every((k) => !k.kind.startsWith("op_tree_")));
    // Records without the store's figures do not count as seconds of no operations.
    assert.equal(operationRates(pointsOfRecords([asNode, { ...asNode, flags: FLAG.noStore }]))[0].rate, 160);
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

test("oldest reader lag: a range draws each interval's greatest first, with the mean second; live, the value of each second", () => {
    // A reader stuck for a few seconds of an interval: the mean hides it, the greatest does not.
    const lag = (n) => ({ ...record, flags: 0, oldest_reader_lag: n });
    const interval = (time, least, greatest, mean) => ({ time, seconds: 288, count: 288, min: lag(least), max: lag(greatest), mean: lag(mean) });
    const range = [interval(1800000000, 0, 2, 0), interval(1800000288, 0, 45, 3), interval(1800000576, 0, 1, 0)];
    const lines = peakLinesOf(READER_LAG, range);
    assert.deepEqual(lines.map((l) => [l.key, l.label, l.values]), [
        ["reader-lag-max", "Greatest", [2, 45, 1]],
        ["reader-lag-mean", "Mean", [0, 3, 0]],
    ]);
    // The readout's "least to greatest" is not said twice: the two lines are the figures.
    assert.ok(lines.every((l) => l.low === undefined && l.high === undefined));
    // Live: one line, the value of each second.
    const live = peakLinesOf(READER_LAG, pointsOfRecords([lag(0), lag(7), lag(8)]));
    assert.deepEqual(live.map((l) => [l.key, l.label, l.values]), [["reader-lag", "Oldest reader lag", [0, 7, 8]]]);
    // An interval without the store's figures has no lag, not a lag of 0.
    const without = { ...interval(1800000864, 0, 0, 0), max: { ...lag(0), flags: FLAG.noStore }, mean: { ...lag(0), flags: FLAG.noStore } };
    assert.deepEqual(peakLinesOf(READER_LAG, [...range, without]).map((l) => l.values[3]), [undefined, undefined]);
    // No point at all: the one line, empty.
    assert.deepEqual(peakLinesOf(READER_LAG, []).map((l) => l.values), [[]]);
});

test("a line is broken where records are missing, and at a record that says the record was interrupted, live and over a range", () => {
    const at = (time, flags = 0) => ({ ...record, time, flags });
    // Live: three seconds in a row, the second of them the first after the recorder was turned on or off.
    const live = pointsOfRecords([at(100), at(101, FLAG.recorderWasOff), at(102), at(105), at(106)]);
    assert.deepEqual(live.map((p) => p.interrupted), [false, true, false, false, false]);
    const values = live.map(() => 1);
    assert.deepEqual(runsOf(values, live, 1), [[0], [1, 2], [3, 4]]);
    // A value that was not measured is a gap too, as before.
    assert.deepEqual(runsOf([1, undefined, 1, 1, 1], pointsOfRecords([at(100), at(101), at(102), at(103), at(104)]), 1), [[0], [2, 3, 4]]);
    // A range: the flags of an interval's records are in its greatest and its mean; an interval that holds an interruption starts a new line.
    const bucket = (start, flags) => ({ start, count: 4, min: at(start), max: at(start, flags), mean: at(start, flags) });
    const range = pointsOfBuckets([bucket(1000, 0), bucket(1004, 0), bucket(1008, FLAG.recorderWasOff), bucket(1012, 0)], 4);
    assert.deepEqual(range.map((p) => p.interrupted), [false, false, true, false]);
    assert.deepEqual(runsOf(range.map(() => 1), range, 4), [[0, 1], [2, 3]]);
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

test("write amplification is of the whole time: synced over synced less the compactor's copies, and nothing where nothing is left", () => {
    const point = (store_written, store_compacted, count = 1, flags = 0) => {
        const mean = { flags, store_written, store_compacted };
        return { time: 0, seconds: count, count, mean, min: mean, max: mean };
    };
    // One second has more copied than synced (the copies are synced later): the sum is what counts.
    assert.equal(writeAmplification([point(100, 300), point(900, 200)]), 2);
    assert.equal(writeAmplification([point(400, 0)]), 1);
    // An interval's mean counts once for each of its records.
    assert.equal(writeAmplification([point(300, 100, 10), point(0, 100, 5)]), 2);
    // Records without the store's figures are left out.
    assert.equal(writeAmplification([point(400, 200), point(5000, 0, 1, FLAG.noStore)]), 2);
    assert.equal(writeAmplification([point(100, 100)]), undefined);
    assert.equal(writeAmplification([point(100, 300)]), undefined);
    assert.equal(writeAmplification([]), undefined);
});
