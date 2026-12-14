// WHAT A VIDEO'S INIT SAYS OF ITS TURN (src/turn.mjs), without a browser. What a browser then SHOWS is walked in
// test/page.mjs (three browsers) and test/real.mjs (the real player).
import assert from "node:assert/strict";
import test from "node:test";
import { PROBE, turnOf } from "../src/turn.mjs";

const box = (type, ...parts) => {
    const body = Buffer.concat(parts);
    const head = Buffer.alloc(8);
    head.writeUInt32BE(8 + body.length);
    head.write(type, 4, "latin1");
    return Buffer.concat([head, body]);
};
const one = 65536;
/** A track's header: `version` 0 or 1, the matrix's first two rows, the size (0 by 0: the sound). */
const tkhd = (version, [a, b, c, d], width, height) => {
    const body = Buffer.alloc((version === 1 ? 96 : 84));
    body[0] = version;
    const matrix = version === 1 ? 52 : 40;
    [a, b, 0, c, d, 0, 0, 0, 0x40000000].forEach((n, i) => body.writeInt32BE(n, matrix + 4 * i));
    body.writeUInt32BE(width * one, matrix + 36);
    body.writeUInt32BE(height * one, matrix + 40);
    return box("tkhd", body);
};
const init = (...tracks) => new Uint8Array(Buffer.concat([box("ftyp", Buffer.from("isom0000")), box("moov", box("mvhd", Buffer.alloc(100)), ...tracks.map((header) => box("trak", header, box("mdia", Buffer.alloc(20)))))]));
const SOUND = tkhd(0, [one, 0, 0, one], 0, 0);
const TURNS = { 0: [one, 0, 0, one], 90: [0, one, -one, 0], 180: [-one, 0, 0, -one], 270: [0, -one, one, 0] };

// THE FAULTS: a turn read as another (the picture turned the wrong way or twice); the sound's header read for the
// pictures'; the longer header read at the shorter one's places; a mirror or a slant "turned"; bytes past the end read.
test("the turn an init says, in each of the four, in either kind of header, the sound before or after", () => {
    for (const [turn, matrix] of Object.entries(TURNS)) {
        for (const version of [0, 1]) {
            assert.equal(turnOf(init(tkhd(version, matrix, 640, 360))), Number(turn), `turn ${turn}, header version ${version}`);
            assert.equal(turnOf(init(SOUND, tkhd(version, matrix, 640, 360))), Number(turn), "the sound's track first");
            assert.equal(turnOf(init(tkhd(version, matrix, 640, 360), SOUND)), Number(turn), "the sound's track last");
        }
    }
});

test("what is none of the four turns is not turned, and a broken init is read as saying nothing", () => {
    assert.equal(turnOf(init(tkhd(0, [-one, 0, 0, one], 640, 360))), 0, "a mirrored picture");
    assert.equal(turnOf(init(tkhd(0, [46341, 46341, -46341, 46341], 640, 360))), 0, "a slant of 45 degrees");
    assert.equal(turnOf(init(tkhd(0, [0, 2 * one, -one, 0], 640, 360))), 0, "a quarter turn that also stretches");
    assert.equal(turnOf(init(SOUND)), 0, "no pictures");
    assert.equal(turnOf(new Uint8Array(0)), 0);
    const whole = init(tkhd(0, TURNS[90], 640, 360));
    for (let length = 0; length < whole.length; length++) assert.equal(turnOf(whole.subarray(0, length)), 0, `cut short at ${length}`);
    // A HEADER THAT ENDS IN THE MIDDLE OF ITS MATRIX, and after it bytes that would finish a quarter turn: not read.
    const half = Buffer.alloc(52);
    half.writeInt32BE(one, 44);
    const rest = Buffer.alloc(32);
    [-one, 0, 0, 0, 0, 0x40000000].forEach((n, i) => rest.writeInt32BE(n, 4 * i));
    rest.writeUInt32BE(640 * one, 24);
    rest.writeUInt32BE(360 * one, 28);
    assert.equal(turnOf(new Uint8Array(Buffer.concat([box("moov", box("trak", box("tkhd", half), rest))]))), 0, "a header cut short");
    // A box that says it is longer than its parent is not gone into.
    const long = Buffer.from(whole);
    long.writeUInt32BE(long.readUInt32BE(long.indexOf("tkhd") - 4) + 200, long.indexOf("tkhd") - 4);
    assert.equal(turnOf(new Uint8Array(long)), 0);
});

test("the clip the browser is asked with says a quarter turn and is 64 by 32", () => {
    const bytes = Uint8Array.from(atob(PROBE.bytes), (c) => c.charCodeAt(0));
    assert.equal(bytes.length, 2571);
    assert.ok([90, 270].includes(turnOf(bytes)));
    const at = Buffer.from(bytes).indexOf("tkhd") + 4 + 40 + 36;
    assert.deepEqual([Buffer.from(bytes).readUInt32BE(at) / one, Buffer.from(bytes).readUInt32BE(at + 4) / one], [PROBE.wide, PROBE.high]);
    assert.notEqual(PROBE.wide, PROBE.high);
});
