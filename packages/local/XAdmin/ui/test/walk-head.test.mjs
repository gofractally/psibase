// THE WALKS' OWN READER OF THE CHAIN'S SIGNING HEAD (e2e/production-walk.mjs,
// `signingHeadOf`). What `GET /common/tapos/head` answers is 67 packed bytes
// (doc/consensus/claims.md, section 8), which the walks cut by hand, as a
// program that is not the page would. The walks themselves need a node and
// a browser; this holds only their reader, to the heads of the vector file.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { signingHeadOf } from "../e2e/production-walk.mjs";

const FILE_HEADS = JSON.parse(readFileSync(new URL("../../../../../doc/consensus/vectors/signed-transaction.json", import.meta.url), "utf8")).signingHead;
assert.ok(FILE_HEADS.length > 0, "the vector file has no case of a signing head");

/** An answer as the walk's `ask` gives it: its bytes, and the same as text. */
const reply = (bytes) => ({ status: 200, bytes, text: bytes.toString() });

for (const c of FILE_HEADS)
    test(`the walk reads the head a node answers: ${c.name}`, () => {
        // (The faults: a member cut at another place; the time taken for milliseconds; the id cut short.)
        assert.deepEqual(signingHeadOf(reply(Buffer.from(c.packed, "hex"))), {
            headNum: c.headNum,
            headTime: Number(c.headTime),
            refBlockIndex: c.refBlockIndex,
            refBlockNum: c.refBlockNum,
            refBlockId: c.refBlockId,
            isFinal: c.isFinal,
        });
    });

const PACKED = Buffer.from(FILE_HEADS[0].packed, "hex");
for (const [what, bytes] of [
    ["a byte short", PACKED.subarray(0, 66)],
    ["with a byte after it", Buffer.concat([PACKED, Buffer.of(0)])],
    ["whose first byte is not the size of the rest", Buffer.concat([Buffer.of(65), PACKED.subarray(1)])],
    ["JSON, as the answer was before", Buffer.from('{"refBlockIndex":7,"time":"2027-01-15T08:00:00Z","refBlockNum":7,"headNum":7}')],
])
    test(`an answer that is not those bytes (${what}) fails the walk's step, in words`, () => {
        // (The fault: bytes of another length, or text, cut as if they were a head.)
        assert.throws(() => signingHeadOf(reply(bytes)), /^Error: the chain's head is not the 67 packed bytes: /);
    });
