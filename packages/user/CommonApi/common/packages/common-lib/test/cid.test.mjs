// Content ids (src/cid.ts): the ids the IPFS tools and the chain's own
// Files compute, from the empty file to a tree of several chunks, whatever
// pieces the bytes come in; and the one way of writing an id as text.
// The vectors are test/data/cid-vectors.json (from Files' own).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const { CHUNK, FileId, LINKS, cidBytes, cidFromText, cidText, fileCid, fileTop, rawCid, sha256 } = await import("../src/cid.ts");

const { vectors } = JSON.parse(readFileSync(new URL("./data/cid-vectors.json", import.meta.url), "utf8"));

const pattern = (size) => {
    const out = new Uint8Array(size);
    for (let i = 0; i < size; i++) out[i] = Math.imul(i, 2654435761) >>> 24;
    return out;
};
const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

test("the profile's numbers", () => {
    assert.equal(CHUNK, 1048576);
    assert.equal(LINKS, 1024);
});

test("the ids are the ones the IPFS tools compute, from the empty file to several chunks", async () => {
    assert.ok(vectors.length >= 8);
    assert.deepEqual(vectors.map((v) => v.size), [0, 1, 1000, 1048575, 1048576, 1048577, 2097152, 5242881]);
    for (const v of vectors) {
        const bytes = pattern(v.size);
        assert.equal(hex(await sha256(bytes)), v.sha256, `${v.size} bytes: the pattern`);
        assert.equal(await fileCid(bytes), v.cid, `${v.size} bytes`);
    }
});

test("a file of at most one chunk is that chunk, raw; a larger one is a tree", async () => {
    for (const v of vectors) {
        const id = cidFromText(v.cid);
        assert.equal(id[1], v.size <= CHUNK ? 0x55 : 0x70, `${v.size} bytes`);
        if (v.size <= CHUNK) assert.equal(cidText(await rawCid(pattern(v.size))), v.cid);
    }
});

test("an id does not depend on the pieces the bytes come in", async () => {
    const v = vectors.find((v) => v.size === 5242881);
    const bytes = pattern(v.size);
    for (const piece of [1048576, 65536, 1048577, 999983, 5242881]) {
        const id = new FileId();
        for (let at = 0; at < bytes.length; at += piece) await id.add(bytes.subarray(at, at + piece));
        assert.equal(await id.finish(), v.cid, `pieces of ${piece}`);
        assert.equal(id.size, v.size);
    }
    // One byte at a time, across the edge of a chunk.
    const edge = vectors.find((v) => v.size === 1048577);
    const id = new FileId();
    await id.add(pattern(edge.size).subarray(0, 1048570));
    for (let at = 1048570; at < edge.size; at++) await id.add(pattern(edge.size).subarray(at, at + 1));
    assert.equal(await id.finish(), edge.cid);
});

test("the top block of a file kept in parts has the file's id", async () => {
    for (const v of vectors.filter((v) => v.size > CHUNK)) {
        const bytes = pattern(v.size);
        const parts = [];
        for (let at = 0; at < bytes.length; at += CHUNK) parts.push(await rawCid(bytes.subarray(at, at + CHUNK)));
        const top = await fileTop(parts, v.size);
        assert.equal(cidText(top.cid), v.cid, `${v.size} bytes`);
        assert.equal(cidText(cidBytes(0x70, await sha256(top.block))), v.cid);
    }
    // One part is the file itself: no top block.
    assert.equal(await fileTop([await rawCid(pattern(10))], 10), null);
});

test("an id is read back from text, and only from the one way of writing one", () => {
    const text = vectors[1].cid;
    const bytes = cidFromText(text);
    assert.equal(bytes.length, 36);
    assert.deepEqual(Array.from(bytes.subarray(0, 4)), [1, 0x55, 0x12, 32]);
    assert.equal(hex(bytes.subarray(4)), vectors[1].sha256);
    assert.equal(cidText(bytes), text);
    assert.equal(text.length, 59);
    for (const not of ["", text.toUpperCase(), text.slice(1), `${text}a`, `c${text.slice(1)}`, text.replace(/.$/, "1"), "bafy"])
        assert.equal(cidFromText(not), null, not);
});
