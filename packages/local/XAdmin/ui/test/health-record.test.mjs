// The admin pages' reading of the node's health record, frames and ranges
// (src/health/record.ts), against the format's own example files
// (doc/node-files/vectors/health on the integration line, copied to
// test/fixtures/health): every byte of them is read here.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";

import {
    BUCKET_SIZE,
    FLAG,
    LAYOUT,
    OPERATION_KINDS,
    RECORD_SIZE,
    checkOf,
    decodeFrame,
    decodeRange,
    decodeRecord,
    fieldsOf,
    rangePath,
} from "../src/health/record.ts";

const at = (name) => new URL(`./fixtures/health/${name}`, import.meta.url);
const json = (name) => JSON.parse(fs.readFileSync(at(name), "utf8"));
const hex = (text) => Uint8Array.from(Buffer.from(text, "hex"));
const ring = new Uint8Array(fs.readFileSync(at("ring-small.bin")));
const records = json("records.json");
const ranges = json("range.json");
const frames = json("frames.json").frames;

test("the layout is the format's: every field's name, offset and size, and how a range reduces it", () => {
    assert.deepEqual(
        LAYOUT.map(({ name, offset, size, reduce }) => ({ name, offset, size, reduce })),
        records.layout,
    );
    // The fields and the reserved bytes cover the record with no overlap; the last 28 bytes are reserved.
    let end = 0;
    for (const field of LAYOUT) {
        assert.equal(field.offset, end, field.name);
        end += field.size;
    }
    assert.equal(end, 356);
    assert.equal(OPERATION_KINDS.length, 25);
});

test("the ring's header is version 1 with records of 384 bytes", () => {
    assert.equal(Buffer.from(ring.subarray(0, 40)).toString("hex"), records.headerHex);
    assert.equal(Buffer.from(ring.subarray(0, 8)).toString("latin1"), "psihlth1");
    const v = new DataView(ring.buffer);
    assert.deepEqual([v.getUint16(8, true), v.getUint16(10, true), v.getUint32(12, true), v.getUint32(16, true)], [1, RECORD_SIZE, 4096, records.capacity]);
    assert.equal(ring.length, 4096 + records.capacity * RECORD_SIZE);
});

test("every slot of the example ring: its fields, its check, and whether it holds the record of its second", () => {
    for (const slot of records.slots) {
        const offset = 4096 + slot.slot * RECORD_SIZE;
        assert.equal(Buffer.from(ring.subarray(offset, offset + RECORD_SIZE)).toString("hex"), slot.hex, `slot ${slot.slot}: the file and the hex`);
        assert.deepEqual(fieldsOf(ring, offset), slot.fields, `slot ${slot.slot}: ${slot.note}`);
        assert.equal(checkOf(ring, offset), slot.checkComputed, `slot ${slot.slot}: the check`);
        const record = decodeRecord(ring, offset);
        // A slot holds the record of its second only if the record in it has that time and a right check.
        const isRecordOfSecond = record !== undefined && record.time === slot.second;
        assert.equal(isRecordOfSecond, slot.isRecordOfSecond, `slot ${slot.slot}: ${slot.note}`);
        if (slot.checkStored !== slot.checkComputed || slot.fields.time === 0) assert.equal(record, undefined, `slot ${slot.slot}: no record`);
    }
});

test("the check is a sum modulo 65536: 382 bytes of 255 give 31,874", () => {
    assert.equal(checkOf(new Uint8Array(RECORD_SIZE).fill(255)), 31874);
    assert.equal(checkOf(new Uint8Array(RECORD_SIZE)), 0);
    // An empty slot's check is right (0) and it is no record all the same.
    assert.equal(decodeRecord(new Uint8Array(RECORD_SIZE)), undefined);
});

test("the flags the example ring shows", () => {
    const flagsOf = (slot) => records.slots[slot].fields.flags;
    assert.equal(flagsOf(1), FLAG.first | FLAG.noChain);
    assert.equal(flagsOf(10), FLAG.recorderWasOff);
    assert.equal(flagsOf(11), FLAG.clockBack);
});

test("a frame of each type", () => {
    for (const example of frames) {
        const frame = decodeFrame(hex(example.hex));
        if (example.type === 1) {
            assert.equal(frame.type, "record");
            assert.deepEqual(frame.record, records.slots[2].fields);
        } else if (example.type === 2) {
            assert.equal(frame.type, "backfill");
            assert.equal(frame.records.length, example.count);
            assert.equal(frame.skipped, 0);
            assert.deepEqual(frame.records, [records.slots[2].fields, records.slots[3].fields].slice(0, example.count));
        } else if (example.type === 3) {
            assert.equal(frame.type, "segments");
            assert.equal(frame.time, example.unixSeconds);
            assert.deepEqual(
                frame.segments,
                // Freed bytes come to the 64 below: 63 bytes freed are 0.
                example.segments.map((s) => ({ flags: s.flags, freed: Math.floor(s.freedBytes / 64) * 64, age: s.ageSeconds })),
            );
        } else {
            assert.deepEqual(frame, { type: "notice", text: example.text });
        }
    }
});

test("a frame that is cut short, has a record with a wrong check, or is of no known type", () => {
    const record = hex(frames[0].hex);
    assert.deepEqual(decodeFrame(record.subarray(0, 100)), { type: "unknown", code: 1 });
    const torn = record.slice();
    torn[101] ^= 1;
    assert.deepEqual(decodeFrame(torn), { type: "record", record: undefined });
    const backfill = hex(frames[1].hex);
    const one = backfill.slice();
    one[5 + RECORD_SIZE + 100] ^= 1;
    const read = decodeFrame(one);
    assert.equal(read.records.length, 1);
    assert.equal(read.skipped, 1);
    assert.deepEqual(decodeFrame(backfill.subarray(0, backfill.length - 1)), { type: "unknown", code: 2 });
    assert.deepEqual(decodeFrame(Uint8Array.of(9, 1, 2)), { type: "unknown", code: 9 });
    assert.deepEqual(decodeFrame(new Uint8Array(0)), { type: "unknown", code: undefined });
});

test("every example range: the header, each bucket's count, and its three records field by field", () => {
    const names = records.layout;
    for (const example of ranges.cases) {
        const answer = hex(example.answerHex);
        const range = decodeRange(answer);
        assert.equal(range.start, example.start, example.note);
        assert.equal(range.bucketSeconds, example.bucketSeconds, example.note);
        assert.equal(range.buckets.length, example.buckets, example.note);
        assert.deepEqual(range.buckets.map((b) => b.count), example.recordsPerBucket, example.note);
        assert.equal(answer.length, 16 + example.buckets * BUCKET_SIZE);
        range.buckets.forEach((bucket, i) => {
            assert.equal(bucket.start, example.start + i * example.bucketSeconds);
            const offset = 16 + i * BUCKET_SIZE + 8;
            if (bucket.count === 0) {
                assert.equal(bucket.mean, undefined);
                assert.ok(answer.subarray(offset, offset + 3 * RECORD_SIZE).every((b) => b === 0), "an empty bucket is zero bytes");
                return;
            }
            // The records the bucket covers, from the ring by the format's rule, reduced here as the format says.
            const inside = [];
            for (let t = bucket.start; t < bucket.start + example.bucketSeconds; ++t) {
                const slot = records.slots[t % records.capacity];
                if (slot.isRecordOfSecond && slot.second === t) inside.push(slot.fields);
            }
            assert.equal(inside.length, bucket.count);
            for (const { name, reduce } of names) {
                if (reduce === "Check") continue;
                const values = inside.map((r) => r[name]);
                const expected =
                    reduce === "Time"
                        ? [bucket.start, bucket.start, bucket.start]
                        : reduce === "FirstLast"
                          ? [values[0], values.at(-1), values.at(-1)]
                          : reduce === "Flags"
                            ? [values.reduce((a, b) => a & b), values.reduce((a, b) => a | b), values.reduce((a, b) => a | b)]
                            : reduce === "Last"
                              ? [values.at(-1), values.at(-1), values.at(-1)]
                              : reduce === "Zero"
                                ? [0, 0, 0]
                                : [Math.min(...values), Math.max(...values), Number(values.reduce((a, b) => a + BigInt(b), 0n) / BigInt(values.length))];
                assert.deepEqual([bucket.min[name], bucket.max[name], bucket.mean[name]], expected, `${example.note}: bucket ${i}, ${name}`);
            }
            for (const [n, which] of [bucket.min, bucket.max, bucket.mean].entries())
                assert.equal(which.check, checkOf(answer, offset + n * RECORD_SIZE), "each of the three has its own check");
        });
    }
});

test("a range's answer that is cut short is refused, not half read", () => {
    const answer = hex(ranges.cases[1].answerHex);
    assert.throws(() => decodeRange(answer.subarray(0, answer.length - 1)), /not the length/);
    assert.throws(() => decodeRange(answer.subarray(0, 8)), /cut short/);
});

test("a range's address: the three parameters, digits only", () => {
    assert.equal(rangePath(1800000000.9, 1800000016, 300), "/native/admin/health/range?from=1800000000&to=1800000016&points=300");
});
