// THE WALK'S OWN READER OF A PROOF (proof-reader.mjs), HELD TO THE CASES EVERY READER IS HELD TO:
// doc/consensus/vectors/inclusion-proof.json, which the node side writes (gofractally/psibase#3278). Every case of
// `proves` and every case of `refused`, whatever the file holds.
//
//     node --test proof-reader.test.mjs
//
// No browser, no node. Nothing here is the supervisor's (src/): the walk's reader is a second opinion, and this file
// is what makes it one that can be believed.
import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";

import { blockOf, bytesOf, changedMember, lookFor, membersOf, packedLength, planted, soughtOf } from "./proof-reader.mjs";

const FILE = new URL("../../../../../doc/consensus/vectors/inclusion-proof.json", import.meta.url);
const vectors = fs.existsSync(FILE) ? JSON.parse(fs.readFileSync(FILE, "utf8")) : { proves: [], refused: [] };

/** A case's proof as a node's JSON names its members (the file's letters are small). */
const membersIn = (c) => ({ place: c.place, leaves: c.leaves, subjective: c.subjective, siblings: c.siblings, proofHash: c.proofHash, header: c.header });
/** The same in capitals, as a node writes hex. */
const capitals = (proof) => ({ ...proof, subjective: proof.subjective.map((item) => item.toUpperCase()), siblings: proof.siblings.toUpperCase(), proofHash: proof.proofHash.toUpperCase(), header: proof.header.toUpperCase() });
/** How many bits differ between two hex strings of one length. */
const bitsBetween = (a, b) => {
    const [x, y] = [bytesOf(a), bytesOf(b)];
    let bits = 0;
    for (let i = 0; i < x.length; ++i) for (let d = x[i] ^ y[i]; d; d >>= 1) bits += d & 1;
    return bits;
};

test("the file has its cases (it comes with the node side's branch: doc/consensus/vectors/inclusion-proof.json)", () => {
    assert.ok(vectors.proves.length >= 18, `${vectors.proves.length} cases that prove`);
    assert.ok(vectors.refused.length >= 20, `${vectors.refused.length} cases that are refused`);
});

for (const c of vectors.proves) {
    test(`proves: ${c.name}`, async (t) => {
        const proof = membersIn(c);
        await t.test("the fold comes to the block's id, with every value on the way as the file has it", () => {
            const got = blockOf(proof, c.transactionId);
            assert.equal(got.refused, undefined, got.why);
            assert.equal(got.subjectiveList, c.subjectiveList);
            assert.equal(got.subjectiveHash, c.subjectiveHash);
            assert.equal(got.leaf, c.leaf);
            assert.deepEqual(got.steps, c.steps);
            assert.equal(got.root, c.root);
            assert.equal(got.trxPreimage, c.trxPreimage);
            assert.equal(got.headerPrevious, c.headerPrevious);
            assert.equal(got.headerTrxHash, c.headerTrxHash);
            assert.equal(got.blockNum, c.headerBlockNum);
            assert.equal(got.blockId, c.blockId);
        });
        await t.test("in capitals, as a node writes hex, it comes to the same id in small letters", () => {
            assert.equal(blockOf(capitals(proof), c.transactionId.toUpperCase()).blockId, c.blockId);
        });
        await t.test("the packed record gives the same members, and is as long as the members say", () => {
            assert.deepEqual(membersOf(c.packed), proof);
            assert.equal(packedLength(proof), c.packed.length / 2);
        });
        await t.test("with one bit changed (the path's first byte, or proofHash where there is no path) it is refused at trxHash", () => {
            for (const written of [proof, capitals(proof)]) {
                const change = changedMember(written);
                assert.equal(change.member, c.siblings === "" ? "proofHash" : "siblings");
                assert.equal(change.was, written[change.member]);
                assert.equal(bitsBetween(change.was, change.now), 1);
                // (the letters stay as they were written: one is put for the other in a node's text)
                assert.equal(change.now === change.now.toUpperCase(), change.was === change.was.toUpperCase());
                assert.equal(change.now === change.now.toLowerCase(), change.was === change.was.toLowerCase());
                assert.ok(change.says.includes(`${change.was.slice(0, 2)} -> ${change.now.slice(0, 2)}`), change.says);
                assert.equal(blockOf({ ...written, [change.member]: change.now }, c.transactionId).refused, "trxHash");
            }
        });
        await t.test("what is looked for in a page's answer: the header, proofHash, the path and each item, where 16 bytes and more", () => {
            const sought = new Map(soughtOf(capitals(proof)));
            assert.equal(sought.get("the header"), c.header);
            assert.equal(sought.get("proofHash"), c.proofHash);
            assert.equal(sought.get("the path (siblings)"), c.siblings === "" ? undefined : c.siblings);
            c.subjective.forEach((item, i) => assert.equal(sought.get(`subjective[${i}]`), item.length >= 32 ? item : undefined));
        });
    });
}

/**
 * WHERE THIS READER REFUSES EACH CASE OF `refused`, held to the block id the case names ("record": the bytes are not
 * exactly the packing of a proof; "blockId": the fold holds and the block is another). A case this list does not
 * name (the file gains cases) must still not prove, but for the one of `TAKEN_HERE` below.
 * "a header that has authCode", "a byte after the record" and "cut one byte short" are refused HERE only as another
 * block: this reader does not unpack the header (proof-reader.mjs says so), and the header's bytes are other bytes.
 */
const REFUSED_AT = {
    "one bit of the path changed": "trxHash",
    "another place": "trxHash",
    "what it was billed changed": "trxHash",
    "another number of leaves": "path",
    "another transaction's id": "trxHash",
    "another hash of the proofs": "trxHash",
    "one bit of the header changed": "blockId",
    "a byte too few in the path": "path",
    "the id of another block": "blockId",
    "a header that has authCode, an empty list": "blockId",
    "the older form: a length before the record": "record",
    "a byte between the fixed part and the first member": "record",
    "the path before the subjective data: offsets out of order": "record",
    "the header said to begin past the end": "record",
    "the subjective data's list with a byte between its offsets and its items": "record",
    "a byte after the record, which is one more byte of the header": "blockId",
    "cut one byte short": "blockId",
    "the fixed part alone": "record",
    "no bytes": "record",
};
/**
 * THE ONE CASE OF `refused` THIS READER TAKES, with why. Its header is not exactly a header's packing (one claim of
 * its consensus record has the longer form that a transaction's reader takes); every hash of the proof holds, and the
 * block the case names is the id of the header's bytes as they are given. ONLY A HEADER'S EXACTNESS REFUSES IT, and
 * this reader does not unpack a header: it is the fold, held to the id that is named (proof-reader.mjs says so).
 * THE SUPERVISOR'S CHECK REFUSES IT AT `header` (src/host/inclusion-proof.test.ts `REFUSED_AT`, and
 * src/host/signed-proof.test.ts `RECORDS`). Held here as "proves", so that a change of this reader is seen either way.
 */
const TAKEN_HERE = {
    "of the case `header with new producers, one with a finality key`: in the header's record one claim has a fixed part of 40 where a claim's is 36, and the id is of the header's bytes as they are given":
        "the header is not unpacked here, and the id named is of its bytes as given: the supervisor's check refuses it at `header`",
};
/** What this reader makes of a packed case, held to the block the case names: "proves", or where it is refused. */
const shown = (c) => {
    const proof = membersOf(c.packed);
    if (!proof) return "record";
    const got = blockOf(proof, c.transactionId);
    if (got.refused) return got.refused;
    return got.blockId === c.blockId.toLowerCase() ? "proves" : "blockId";
};

test("every case that proves is one this way of holding a packed case calls proven", () => {
    for (const c of vectors.proves) assert.equal(shown(c), "proves", c.name);
});

for (const c of vectors.refused) {
    if (TAKEN_HERE[c.name] !== undefined) {
        test(`taken by this reader, and refused by the supervisor's check: ${c.name}`, () => {
            assert.equal(shown(c), "proves", TAKEN_HERE[c.name]);
        });
        continue;
    }
    test(`refused: ${c.name}`, () => {
        const at = shown(c);
        assert.notEqual(at, "proves");
        if (REFUSED_AT[c.name] !== undefined) assert.equal(at, REFUSED_AT[c.name]);
    });
}

test("JSON that is not a proof's is refused as that, and nothing throws", () => {
    const c = vectors.proves[2];
    const proof = membersIn(c);
    assert.equal(blockOf(proof, c.transactionId.slice(2)).refused, "members");
    assert.equal(blockOf(undefined, c.transactionId).refused, "members");
    assert.equal(blockOf({ ...proof, place: String(proof.place) }, c.transactionId).refused, "members");
    assert.equal(blockOf({ ...proof, subjective: proof.subjective[0] }, c.transactionId).refused, "members");
    assert.equal(blockOf({ ...proof, subjective: [`${proof.subjective[0]}0`] }, c.transactionId).refused, "members");
    assert.equal(blockOf({ ...proof, siblings: `${proof.siblings.slice(2)}zz` }, c.transactionId).refused, "members");
    assert.equal(blockOf({ ...proof, proofHash: proof.proofHash.slice(2) }, c.transactionId).refused, "members");
    assert.equal(blockOf({ ...proof, header: undefined }, c.transactionId).refused, "members");
    assert.equal(blockOf({ ...proof, header: proof.header.slice(0, 200) }, c.transactionId).refused, "header");
    assert.equal(blockOf({ ...proof, place: proof.leaves }, c.transactionId).refused, "place");
    assert.equal(changedMember({ ...proof, siblings: "", proofHash: undefined }), undefined);
    assert.equal(packedLength({ ...proof, header: "0" }), undefined);
    assert.equal(membersOf("zz"), undefined);
});

// THE SEARCH FOR A PROOF IN WHAT A PAGE IS GIVEN (`lookFor`), which the walk runs in the page by its text. Held here,
// as the same text made a function again: what it uses from outside itself would be missing here as it is there.
const asInPage = (fn) => new Function(`return (${fn});`)();
const [look, put] = [asInPage(lookFor), asInPage(planted)];

test("the search finds a proof put in an answer, in every form and at every depth it is put", () => {
    const c = vectors.proves[2];
    const sought = soughtOf(membersIn(c));
    const size = c.packed.length / 2;
    const { answer, wheres } = put(sought, size);
    const looked = look(answer, sought, size, "");
    assert.equal(wheres.length, 7);
    for (const where of wheres) assert.ok(looked.found.some((line) => line.startsWith(`${where} `)), `nothing found at ${where}: ${JSON.stringify(looked.found)}`);
    // (each form by its own name, and the length by itself where no content is the proof's)
    assert.ok(looked.found.includes("answer.rows[0].words holds the header (hex in a text)"));
    assert.ok(looked.found.includes("answer.rows[1].deep.deeper[0] holds the header (bytes)"));
    assert.ok(looked.found.includes("answer.rows[2].listed holds the header (a list of numbers)"));
    assert.ok(looked.found.includes("answer.rows[3].characters holds the header (characters that are bytes)"));
    assert.ok(looked.found.includes(`answer.rows[4].whole is bytes as long as the packed proof (${size} bytes)`));
    assert.ok(looked.found.includes("answer.rows[5].<name> holds the header (hex in a text)"));
    assert.ok(looked.found.includes("answer.rows[6].buffer holds the header (bytes)"));
    assert.equal(looked.found.length, 7, JSON.stringify(looked.found));
});

test("the search finds nothing in a row as it rightly leaves, and counts every member it looked at", () => {
    const c = vectors.proves[2];
    const sought = soughtOf(membersIn(c));
    const size = c.packed.length / 2;
    // (the transaction's own bytes, here as long as the packed proof: the one byte string of that length a row is given)
    const own = "ab".repeat(size);
    const row = { id: c.transactionId, answer: { block: { number: c.headerBlockNum, id: c.blockId } }, proven: { is: "proven", block: { number: c.headerBlockNum, id: c.blockId }, at: 1 }, bytes: own, words: "w".repeat(size) };
    // (17: the answer, `rows`, the row, its 5 members, the 3 under `answer` and the 5 under `proven`, and `more`)
    assert.deepEqual(look({ rows: [row], more: false }, sought, size, own), { members: 17, found: [] });
    // the same row with one more byte string of that length, which is not the transaction's
    assert.deepEqual(look({ rows: [{ ...row, other: "cd".repeat(size) }], more: false }, sought, size, own).found, [`answer.rows[0].other is hex in a text as long as the packed proof (${size} bytes)`]);
    // characters that are not plain text, as many as the packed proof has bytes
    assert.deepEqual(look({ text: "\u0001".repeat(size) }, sought, size, own).found, [`answer.text is characters that are bytes as long as the packed proof (${size} bytes)`]);
});

test("the search looks into a Map and a Set, says what it cannot look into, and ends on a value that holds itself", () => {
    const c = vectors.proves[2];
    const sought = soughtOf(membersIn(c));
    const header = Uint8Array.from(bytesOf(c.header));
    assert.deepEqual(look(new Map([["k", new Set([header])]]), sought, 0, "").found, ["answer<0>[1]<0> holds the header (bytes)"]);
    assert.deepEqual(look({ file: new Blob([header]) }, sought, 0, "").found, [`answer.file is a Blob of ${header.length} bytes, which this search cannot look into`]);
    const ring = { name: "ring" };
    ring.self = ring;
    assert.deepEqual(look(ring, sought, 0, ""), { members: 3, found: [] });
    // a part of a member is not looked for by itself: half the header is not the header
    assert.deepEqual(look({ half: c.header.slice(0, c.header.length / 2) }, sought, 0, "").found, []);
});
