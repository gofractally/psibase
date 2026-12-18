// THE BYTE VALUES OF A CALL AND OF ITS RESULT (src/messaging/client-plugin.ts): a `Uint8Array` among the arguments
// travels BESIDE the JSON as bytes, its place in the JSON holds its marker, and nothing makes it text or numbers.
import assert from "node:assert/strict";
import { test } from "node:test";
import vm from "node:vm";

const { CALL_BYTES_MAX, CALL_BYTES_MAX_VALUES, CLIENT_PLUGIN_REQUEST, isBeside, isClientPluginRequest, packBeside, transferOfBeside, unpackBeside } = await import("../src/messaging/client-plugin.ts");

const MARK = "00112233445566778899AABBCCDDEEFF";
const call = (more) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "call", id: 1, method: "m", args: "{}", ...more });

test("the sizes: at most 8 MiB together, at most 64 values", () => {
    assert.equal(CALL_BYTES_MAX, 8 * 1024 * 1024);
    assert.equal(CALL_BYTES_MAX_VALUES, 64);
});

test("packed: every Uint8Array is beside the JSON as the bytes it is, and its place holds its marker", () => {
    const image = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28]);
    const thumb = new Uint8Array(0);
    const { json, beside } = packBeside({ image, content_type: "image/png", more: [{ thumb }], n: 3 }, MARK);
    assert.equal(json, `{"image":"${MARK}00000000","content_type":"image/png","more":[{"thumb":"${MARK}00000001"}],"n":3}`);
    assert.equal(beside.marker, MARK);
    assert.equal(beside.bytes.length, 2);
    assert.ok(beside.bytes[0] instanceof Uint8Array && beside.bytes[1] instanceof Uint8Array);
    assert.deepEqual([...beside.bytes[0]], [0, 0xff, 0x80, 0xc3, 0x28]);
    assert.equal(beside.bytes[1].byteLength, 0);
    // No digit and no number of a byte value is in the text.
    assert.ok(!/255|FF80|ff80|\[0,/.test(json.replaceAll(MARK, "")), json);
    assert.equal(isBeside(beside), true);
});

test("packed: the bytes are a copy as they were (what the caller does with its array afterwards changes nothing), and of a view only its own part", () => {
    const whole = new Uint8Array([9, 9, 1, 2, 3, 9]);
    const part = whole.subarray(2, 5);
    const { beside } = packBeside({ part }, MARK);
    whole.fill(7);
    assert.deepEqual([...beside.bytes[0]], [1, 2, 3]);
    assert.equal(beside.bytes[0].buffer.byteLength, 3);
    assert.deepEqual(transferOfBeside(beside), [beside.bytes[0].buffer]);
});

test("packed: without a marker given, one of 32 upper-case hex digits is drawn, another each time", () => {
    const a = packBeside({ b: new Uint8Array(1) });
    const b = packBeside({ b: new Uint8Array(1) });
    assert.match(a.beside.marker, /^[0-9A-F]{32}$/);
    assert.notEqual(a.beside.marker, b.beside.marker);
    assert.equal(a.json, `{"b":"${a.beside.marker}00000000"}`);
});

test("packed: arguments with no byte value are their JSON as before, with nothing beside", () => {
    const args = { name: "a", list: [1, 2, { x: null }], text: "FF" };
    const { json, beside } = packBeside(args, MARK);
    assert.equal(json, JSON.stringify(args));
    assert.deepEqual(beside, { marker: MARK, bytes: [] });
});

test("packed: more than 8 MiB together, or more than 64 values, is refused in words", () => {
    const half = new Uint8Array(CALL_BYTES_MAX / 2);
    assert.equal(packBeside({ a: half, b: half }, MARK).beside.bytes.length, 2);
    assert.throws(() => packBeside({ a: half, b: half, c: new Uint8Array(1) }, MARK), /the byte values of a call are at most 8388608 bytes together \(8 MiB\)/);
    const many = Array.from({ length: CALL_BYTES_MAX_VALUES }, () => new Uint8Array(1));
    assert.equal(packBeside({ many }, MARK).beside.bytes.length, 64);
    assert.throws(() => packBeside({ many: [...many, new Uint8Array(1)] }, MARK), /a call holds at most 64 byte values/);
});

test("unpacked: each marker is the Uint8Array it names, as it came; every other text stays text", () => {
    const first = new Uint8Array([0, 0xff]);
    const second = new Uint8Array([7]);
    const json = `{"image":"${MARK}00000001","name":"${MARK}","hex":"00FF","list":["${MARK}00000000"],"lower":"${MARK.toLowerCase()}00000000"}`;
    const value = unpackBeside(json, { marker: MARK, bytes: [first, second] });
    assert.equal(value.image, second);
    assert.equal(value.list[0], first);
    assert.equal(value.name, MARK);
    assert.equal(value.hex, "00FF");
    assert.equal(value.lower, `${MARK.toLowerCase()}00000000`);
});

test("unpacked: a marker that names no value is refused", () => {
    assert.throws(() => unpackBeside(`"${MARK}00000001"`, { marker: MARK, bytes: [new Uint8Array(1)] }), /names a byte value that did not come with it/);
    assert.throws(() => unpackBeside(`"${MARK}0000000g"`, { marker: MARK, bytes: [new Uint8Array(1)] }), /names a byte value that did not come with it/);
});

test("carried: byte values are Uint8Array; text (hex, base64), a list of numbers, a buffer or another view is not", () => {
    assert.equal(isBeside({ marker: MARK, bytes: [] }), true);
    assert.equal(isBeside({ marker: MARK, bytes: [new Uint8Array([0, 255])] }), true);
    for (const bytes of ["00ff", "AP8=", [0, 255], new ArrayBuffer(2), new Uint16Array(1), { length: 2, byteLength: 2 }, null])
        assert.equal(isBeside({ marker: MARK, bytes: [bytes] }), false, String(bytes));
    assert.equal(isBeside({ marker: MARK, bytes: "00ff" }), false);
    assert.equal(isBeside({ marker: MARK }), false);
    assert.equal(isBeside(null), false);
});

test("carried: the marker is 32 upper-case hex digits", () => {
    for (const marker of ["", MARK.toLowerCase(), MARK.slice(1), `${MARK}0`, `${MARK.slice(0, 31)}G`, 5, undefined]) assert.equal(isBeside({ marker, bytes: [] }), false, String(marker));
});

test("carried: at most 8 MiB together and at most 64 values", () => {
    const half = new Uint8Array(CALL_BYTES_MAX / 2);
    assert.equal(isBeside({ marker: MARK, bytes: [half, half] }), true);
    assert.equal(isBeside({ marker: MARK, bytes: [half, half, new Uint8Array(1)] }), false);
    assert.equal(isBeside({ marker: MARK, bytes: [new Uint8Array(CALL_BYTES_MAX + 1)] }), false);
    const one = new Uint8Array(1);
    assert.equal(isBeside({ marker: MARK, bytes: Array(64).fill(one) }), true);
    assert.equal(isBeside({ marker: MARK, bytes: Array(65).fill(one) }), false);
});

test("carried: bytes made in another window are bytes", () => {
    const other = vm.runInNewContext("new Uint8Array([0, 255, 128])");
    assert.equal(isBeside({ marker: MARK, bytes: [other] }), true);
    assert.equal(packBeside({ other }, MARK).beside.bytes.length, 1);
});

test("a `call` is a request without anything beside (as before) or with byte values as they are carried", () => {
    assert.equal(call({}), true);
    assert.equal(call({ beside: { marker: MARK, bytes: [new Uint8Array([1])] } }), true);
    assert.equal(call({ beside: { marker: MARK, bytes: [[1]] } }), false);
    assert.equal(call({ beside: { marker: MARK, bytes: ["01"] } }), false);
    assert.equal(call({ beside: { marker: "x", bytes: [] } }), false);
    assert.equal(call({ beside: null }), false);
});
