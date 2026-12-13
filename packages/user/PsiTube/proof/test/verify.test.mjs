import test from "node:test";
import assert from "node:assert/strict";
import { cidBytes, cidText, fileCid, rawCid, sha256 } from "../lib/cid.mjs";
import { blockAddress, cidOfAddress, isBlock, validateP2PSegment } from "../lib/verify.mjs";

const bytes = (n, seed) => Uint8Array.from({ length: n }, (_, i) => (i * 31 + seed) & 255);
const ORIGIN = "https://psitube.example";

test("a block is its id's, and one changed bit is not", async () => {
    const block = bytes(5000, 1);
    const cid = cidText(await rawCid(block));
    assert.equal(await isBlock(cid, block), true);
    assert.equal(await isBlock(cid, block.buffer), true, "an ArrayBuffer, as the library hands it");
    const wrong = block.slice();
    wrong[4999] ^= 1;
    assert.equal(await isBlock(cid, wrong), false);
    assert.equal(await isBlock(cid, block.subarray(0, 4999)), false, "a shorter one");
    assert.equal(await isBlock(cid, new Uint8Array(0)), false);
});

test("only a raw block's id is a segment's: a file's id is refused", async () => {
    const large = bytes(1048576 + 10, 2);
    const file = await fileCid(large);
    assert.equal(file[1], "a", "sanity: a dag-pb id as text begins bafy");
    assert.equal(await isBlock(file, large), false);
    assert.equal(await isBlock("not an id", large), false);
    // The case that only the codec decides: an id that says "a file's top block" (dag-pb) over the TRUE sha2-256
    // of these very bytes. (A file's real id, above, already differs in its digest, so it proves nothing of the codec.)
    const block = bytes(5000, 3);
    assert.equal(await isBlock(cidText(cidBytes(0x55, await sha256(block))), block), true);
    assert.equal(await isBlock(cidText(cidBytes(0x70, await sha256(block))), block), false);
});

test("an address names a block only under the one prefix, with nothing after", async () => {
    const cid = cidText(await rawCid(bytes(10, 3)));
    assert.equal(cidOfAddress(blockAddress(ORIGIN, cid)), cid);
    assert.equal(cidOfAddress(`${ORIGIN}/_block/${cid}?x=1`), null);
    assert.equal(cidOfAddress(`${ORIGIN}/_block/${cid}/more`), null);
    assert.equal(cidOfAddress(`${ORIGIN}/other/${cid}`), null);
    assert.equal(cidOfAddress(`${ORIGIN}/_block/${cid.toUpperCase()}`), null);
    assert.equal(cidOfAddress("nonsense"), null);
});

test("the library's hook: a peer's bytes pass only as the whole block of the address", async () => {
    const block = bytes(70000, 4);
    const other = bytes(70000, 5);
    const address = blockAddress(ORIGIN, cidText(await rawCid(block)));
    assert.equal(await validateP2PSegment(address, undefined, block.buffer), true);
    assert.equal(await validateP2PSegment(address, undefined, other.buffer), false, "another block of the same size");
    assert.equal(await validateP2PSegment(address, { start: 0, end: 69999 }, block.buffer), false, "a byte range is never a segment here");
    assert.equal(await validateP2PSegment(`${ORIGIN}/seg1.m4s`, undefined, block.buffer), false, "an address that names no id");
});
