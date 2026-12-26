// @vitest-environment node
// THE CHECK OF A PROOF THAT A BLOCK HOLDS A TRANSACTION (inclusion-proof.ts), held to the worked examples every
// reader is held to: doc/consensus/vectors/inclusion-proof.json, which the node side's test writes with every value
// built by hand (the hashed list, the leaf, each node of the fold, the root, the block's id), and records that must
// be refused. A header is also held to doc/consensus/vectors/block-header-v2.json: headers of every shape as a node
// packs them, the bytes each is hashed as, its id, and bytes that are NOT a header.
//
// The files are read from the repository, not copied here: one that is missing fails this whole file.
//
// THE PROOFS' FILE WAS WRITTEN WITH HEADERS THAT HAVE NO `deploymentRoot`, which the header of every block has: as
// the file has them, each of its proofs is refused at "header", and one test below holds exactly that (`filed`).
// Every other test tries the file's records WITH A ROOT GIVEN TO EACH HEADER BY THE TEST (./inclusion-proof-rooted.ts
// says how, and what of a case moves: its header, its packed record and its block's id, and nothing else). When
// the file's own headers carry roots, `rooted` changes nothing and `filed` proves: that one test then turns over.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex, hexToBytes as unhex } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { BlockHeaderRecord, type InclusionProven, InclusionProofRecord, type InclusionRefused, type InclusionStep, TREE_LEAF_BYTES, TREE_NODE_BYTES, checkInclusionProof, pathOf, readHashedHeader } from "./inclusion-proof";
import { TEST_DEPLOYMENT_ROOT, blockIdByHand, headerWithRoot, rooted } from "./inclusion-proof-rooted";

type Fold = { level: number; index: number; side: "left" | "right"; other: string; value: string };
type Proves = {
    name: string;
    transactionId: string;
    blockId: string;
    packed: string;
    place: number;
    leaves: number;
    subjective: string[];
    siblings: string;
    proofHash: string;
    header: string;
    headerPrevious: string;
    headerBlockNum: number;
    headerTrxHash: string;
    subjectiveList: string;
    subjectiveHash: string;
    leaf: string;
    steps: Fold[];
    root: string;
    trxPreimage: string;
};
type Refused = { name: string; transactionId: string; blockId: string; packed: string };
type HeaderCase = { name: string; blockNum: number; members: { previous: string; trxHash: string }; header: string; hashed: string; id: string };
type HeaderRefused = { name: string; of: string; bytes: string };

const folder = resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors");
/** The proofs' file AS IT IS: headers with no root. */
const file = JSON.parse(readFileSync(resolve(folder, "inclusion-proof.json"), "utf8")) as { proves: Proves[]; refused: Refused[] };
/** Its cases with a root in each header (./inclusion-proof-rooted.ts): what the tests try, but for `filed`. */
const vectors = rooted(file);
const headers = JSON.parse(readFileSync(resolve(folder, "block-header-v2.json"), "utf8")) as { cases: HeaderCase[]; refused: HeaderRefused[] };

/** A case by its name; a file that has no such case fails the test that asks. */
const named = <T extends { name: string }>(cases: T[], name: string): T => {
    const found = cases.find((one) => one.name === name);
    if (!found) throw new Error(`the vector file has no case "${name}"`);
    return found;
};
const proves = (name: string) => named(vectors.proves, name);
/** A proof as the file has it: its header has no root. */
const filed = (name: string) => named(file.proves, name);

const PROVES = [
    "the only transaction of its block",
    "the second of two",
    "the middle of five (an odd number of leaves)",
    "the last of seven",
    "the first of nine (the longest path)",
    "the last of nine (a path of one hash)",
    "the only transaction, with both sections after it",
    "the fourth of six, with both sections after them",
    "place 37 of 40",
    "place 20 of 33 (just past a power of two)",
    "the last of 33 (a path of one hash)",
    "the first of 33 (the longest path)",
    "header with new producers, one with a finality key",
    "header with new producers of the BFT kind",
    "header with new producers and aggregateFinality",
    "header with deltaSet alone",
    "header with previousDelta and deltaSet",
    "header with newConsensus, previousDelta and deltaSet",
];

/**
 * THE STEP EACH OF THE FILE'S RECORDS IS REFUSED AT, found by running the check:
 *   trxHash   the record is a proof in form, and what it folds to is not under the header's trxHash. "another place":
 *             place 3 of 5 has a path of the same lengths as place 2 of 5 (32, 16, 32), so it is the fold that differs;
 *   path      the siblings are not the bytes the place asks for: place 2 of 6 leaves asks for 64 bytes (32, 16, 16)
 *             and the record has 80; a byte too few is 79 for 80;
 *   blockId   the record proves its transaction to be in A block, and that block is not the one expected: a header
 *             changed where neither `previous` nor `trxHash` is, is the header of another block over the same tree;
 *   header    the bytes are exactly a record, and its header is not the header that is hashed: it has authCode; or
 *             it is a byte longer or shorter (the record's last member runs to the end of the bytes, so a byte
 *             after the record is one more byte of the header);
 *   record    the bytes are not exactly the packing of a record: the older form, bytes between the parts, the
 *             parts out of order or past the end, a list packed another way, a part of a record, nothing.
 */
const REFUSED_AT: { [name: string]: InclusionStep } = {
    "one bit of the path changed": "trxHash",
    "another place": "trxHash",
    "what it was billed changed": "trxHash",
    "another number of leaves": "path",
    "another transaction's id": "trxHash",
    "another hash of the proofs": "trxHash",
    "one bit of the header changed": "blockId",
    "a byte too few in the path": "path",
    "the id of another block": "blockId",
    "a header that has authCode, an empty list": "header",
    "the older form: a length before the record": "record",
    "a byte between the fixed part and the first member": "record",
    "the path before the subjective data: offsets out of order": "record",
    "the header said to begin past the end": "record",
    "the subjective data's list with a byte between its offsets and its items": "record",
    "a byte after the record, which is one more byte of the header": "header",
    "cut one byte short": "header",
    "the fixed part alone": "record",
    "no bytes": "record",
};

/** What a check answered, in the file's form: bytes as hex, the members under the file's names. A refusal as it is. */
const shown = (answer: InclusionProven | InclusionRefused) =>
    answer.proven
        ? {
              proven: true,
              blockId: answer.blockId,
              place: answer.place,
              leaves: answer.leaves,
              subjective: answer.subjective.map(hex),
              siblings: answer.steps.map((step) => hex(step.other)).join(""),
              proofHash: hex(answer.proofHash),
              header: hex(answer.header),
              headerPrevious: answer.previous,
              headerBlockNum: answer.blockNum,
              headerTrxHash: hex(answer.trxHash),
              subjectiveList: hex(answer.subjectiveList),
              subjectiveHash: hex(answer.subjectiveHash),
              leaf: hex(answer.leaf),
              steps: answer.steps.map((step) => ({ level: step.level, index: step.index, side: step.side, other: hex(step.other), value: hex(step.value) })),
              root: hex(answer.root),
              trxPreimage: hex(answer.trxPreimage),
          }
        : answer;

/** The record of a case that proves, with some members changed, packed again. */
const changed = (name: string, change: Partial<psio.Infer<typeof InclusionProofRecord>>): Uint8Array =>
    InclusionProofRecord.encodeChecked({ ...InclusionProofRecord.decode(unhex(proves(name).packed)), ...change });
const idOf = (name: string) => unhex(proves(name).transactionId);

const AUTH_CODE = "the proof's header has authCode, which the bytes a block's id is the hash of never have";
const NO_ROOT = "the proof's header has no deploymentRoot, which the header of every block has";
const NOT_EXACT = "the proof's header is not exactly the packing of the header it holds";
const NOT_A_HEADER = "the proof's header is not a packed block header";

describe("a proof that a block holds a transaction: the worked examples", () => {
    it("the file has the cases this was written for, and a step is written down for each that must be refused", () => {
        expect({ proves: vectors.proves.map((one) => one.name), refused: vectors.refused.map((one) => one.name) }).toEqual({ proves: PROVES, refused: Object.keys(REFUSED_AT) });
    });

    it("AS THE FILE HAS THEM, each is refused at header for the root it has not: its header is an exact packing, with the id the file gives, of no block a node takes", () => {
        // (THIS TEST TURNS OVER when the file's headers carry roots: each then proves as the file has it.)
        const got = PROVES.map((name) => {
            const one = filed(name);
            const header = unhex(one.header);
            return {
                name,
                // (The record reads the header and packs it back the same, and its id by hand is the file's: nothing is wrong with the bytes.)
                packedAgain: hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(header))) === one.header,
                idByHand: blockIdByHand(header, one.headerBlockNum) === one.blockId,
                answer: checkInclusionProof(unhex(one.packed), unhex(one.transactionId), one.blockId),
            };
        });
        expect(got).toEqual(PROVES.map((name) => ({ name, packedAgain: true, idByHand: true, answer: { proven: false, step: "header", why: NO_ROOT } })));
    });

    it("the root the tests give moves a case's header, its packed record and its block's id, and nothing else of it", () => {
        for (const name of PROVES) {
            const { header, packed, blockId, ...kept } = proves(name);
            const { header: filedHeader, packed: filedPacked, blockId: filedId, ...was } = filed(name);
            expect(kept, name).toEqual(was);
            expect({ header: header === filedHeader, packed: packed === filedPacked, blockId: blockId === filedId }, name).toEqual({ header: false, packed: false, blockId: false });
            expect(hex(BlockHeaderRecord.decode(unhex(header)).deploymentRoot ?? new Uint8Array(0)), name).toBe(hex(TEST_DEPLOYMENT_ROOT));
            expect(blockId, name).toBe(blockIdByHand(unhex(header), kept.headerBlockNum));
        }
    });

    for (const name of PROVES) {
        it(`proves, every value on the way being the file's: ${name}`, () => {
            const { name: title, transactionId, packed, ...facts } = proves(name);
            expect(shown(checkInclusionProof(unhex(packed), unhex(transactionId), facts.blockId)), title).toEqual({ proven: true, ...facts });
        });
    }

    it("with no block to compare with, each says which block it is of", () => {
        for (const name of PROVES) {
            const one = proves(name);
            expect(checkInclusionProof(unhex(one.packed), unhex(one.transactionId)), name).toMatchObject({ proven: true, blockId: one.blockId, blockNum: one.headerBlockNum });
        }
    });

    for (const [name, step] of Object.entries(REFUSED_AT)) {
        it(`refuses at ${step}: ${name}`, () => {
            const one = named(vectors.refused, name);
            expect(checkInclusionProof(unhex(one.packed), unhex(one.transactionId), one.blockId)).toMatchObject({ proven: false, step });
        });
    }

    it("one bit of any byte of a record changed proves nothing", () => {
        const one = proves("the first of nine (the longest path)");
        const packed = unhex(one.packed);
        for (let at = 0; at < packed.length; ++at) {
            const other = Uint8Array.from(packed);
            other[at] ^= 0x10;
            expect(checkInclusionProof(other, unhex(one.transactionId), one.blockId).proven, `byte ${at}`).toBe(false);
        }
    });

    it("the place is proven: the same record at any other place, or of any other number of leaves, proves nothing", () => {
        const one = proves("the first of nine (the longest path)");
        for (let place = 0; place < 12; ++place)
            for (let leaves = 0; leaves < 12; ++leaves) {
                if (place === one.place && leaves === one.leaves) continue;
                expect(checkInclusionProof(changed(one.name, { place, leaves }), unhex(one.transactionId), one.blockId).proven, `${place} of ${leaves}`).toBe(false);
            }
    });
});

describe("a proof that a block holds a transaction: what is refused, and where", () => {
    it("a place that is not among the leaves, though the path it would walk folds to the root; and no leaves at all", () => {
        // (The last of nine is joined to the tree by one node, and "place 9" would walk the same way. So would
        // place 2 of two and place 1 of one; and place 0 of no leaves has no node to walk.)
        const last = "the last of nine (a path of one hash)";
        const only = "the only transaction of its block";
        const cases: [string, { place?: number; leaves?: number }, string][] = [
            [last, { place: 9 }, "there is no place 9 among 9 leaves"],
            [last, { place: 4294967295 }, "there is no place 4294967295 among 9 leaves"],
            ["the second of two", { place: 2 }, "there is no place 2 among 2 leaves"],
            [only, { place: 1 }, "there is no place 1 among 1 leaves"],
            [only, { leaves: 0 }, "there is no place 0 among 0 leaves"],
        ];
        for (const [name, change, why] of cases) expect(checkInclusionProof(changed(name, change), idOf(name)), why).toEqual({ proven: false, step: "place", why });
    });

    it("one byte too many in the path, though the bytes before it are the path", () => {
        // (Place 2 of 5 is joined by a lone leaf, a node and a lone leaf.)
        const middle = "the middle of five (an odd number of leaves)";
        const siblings = Uint8Array.from([...unhex(proves(middle).siblings), 0]);
        expect(checkInclusionProof(changed(middle, { siblings }), idOf(middle))).toEqual({
            proven: false,
            step: "path",
            why: `the path of place 2 among 5 leaves is 3 hashes in ${2 * TREE_LEAF_BYTES + TREE_NODE_BYTES} bytes, and the proof has ${siblings.length} bytes`,
        });
    });

    it("as many leaves as 32 bits can say, with a short path: refused at once, for the hashes it has not", () => {
        const second = "the second of two";
        const has = unhex(proves(second).siblings).length;
        const began = performance.now();
        const answers = [0, 4294967294].map((place) => checkInclusionProof(changed(second, { place, leaves: 4294967295 }), idOf(second)));
        const took = performance.now() - began;
        expect(answers).toEqual([
            { proven: false, step: "path", why: `the path of place 0 among 4294967295 leaves is 32 hashes in ${TREE_LEAF_BYTES + 31 * TREE_NODE_BYTES} bytes, and the proof has ${has} bytes` },
            { proven: false, step: "path", why: `the path of place 4294967294 among 4294967295 leaves is 31 hashes in ${31 * TREE_NODE_BYTES} bytes, and the proof has ${has} bytes` },
        ]);
        expect(took).toBeLessThan(1000);
    });

    it("a byte after the record: it is a byte after the header, the record's last member, and that is no header", () => {
        // (A header with a member after its fixed part, and one with none.)
        for (const name of ["the first of nine (the longest path)", "the second of two"]) {
            const packed = Uint8Array.from([...unhex(proves(name).packed), 0]);
            expect(checkInclusionProof(packed, idOf(name)), name).toEqual({ proven: false, step: "header", why: NOT_A_HEADER });
        }
    });

    it("bytes that are no record: none, a few, a header alone", () => {
        const only = "the only transaction of its block";
        for (const packed of [new Uint8Array(0), Uint8Array.of(1, 2, 3), unhex(proves(only).header)])
            expect(checkInclusionProof(packed, idOf(only)), hex(packed)).toEqual({ proven: false, step: "record", why: "the bytes are not a packed proof" });
    });

    it("bytes that are not exactly the packing of a record, each with why: no record at all, or a record packed another way", () => {
        // (The record has no room for a later member, so "a member this reader does not know" is no byte string.)
        const NO_RECORD = "the bytes are not a packed proof";
        const why = (name: string) => {
            const one = named(vectors.refused, name);
            return checkInclusionProof(unhex(one.packed), unhex(one.transactionId), one.blockId);
        };
        expect(Object.fromEntries(Object.keys(REFUSED_AT).filter((name) => REFUSED_AT[name] === "record").map((name) => [name, why(name)]))).toEqual({
            "the older form: a length before the record": { proven: false, step: "record", why: NO_RECORD },
            "a byte between the fixed part and the first member": { proven: false, step: "record", why: NO_RECORD },
            "the path before the subjective data: offsets out of order": { proven: false, step: "record", why: NO_RECORD },
            "the header said to begin past the end": { proven: false, step: "record", why: NO_RECORD },
            "the subjective data's list with a byte between its offsets and its items": { proven: false, step: "record", why: NO_RECORD },
            "the fixed part alone": { proven: false, step: "record", why: NO_RECORD },
            "no bytes": { proven: false, step: "record", why: NO_RECORD },
        });
    });

    it("a proof that is handed in as something else than bytes", () => {
        const one = proves("the only transaction of its block");
        expect(checkInclusionProof(one.packed as unknown as Uint8Array, unhex(one.transactionId))).toEqual({ proven: false, step: "input", why: "the proof is not bytes" });
    });

    it("a transaction id that is not 32 bytes", () => {
        const only = "the only transaction of its block";
        const id = idOf(only);
        for (const other of [id.subarray(0, 31), Uint8Array.from([...id, 0]), new Uint8Array(0), hex(id) as unknown as Uint8Array])
            expect(checkInclusionProof(unhex(proves(only).packed), other), String(other.length)).toEqual({ proven: false, step: "input", why: "the transaction id is not 32 bytes" });
    });

    it("a block id to compare with that is not 64 hex digits; one in capitals is the same id", () => {
        const one = proves("the only transaction of its block");
        const [packed, id] = [unhex(one.packed), unhex(one.transactionId)];
        for (const other of [one.blockId.slice(1), `${one.blockId}0`, `${one.blockId.slice(1)}g`, "", null as unknown as string, unhex(one.blockId) as unknown as string])
            expect(checkInclusionProof(packed, id, other), String(other)).toEqual({ proven: false, step: "input", why: "the block id to compare with is not 64 hex digits" });
        expect(checkInclusionProof(packed, id, one.blockId.toUpperCase())).toMatchObject({ proven: true, blockId: one.blockId });
    });

    it("a header with the code of auth services: a header, and not the bytes a block's id is the hash of", () => {
        // (The same header but for authCode: without this refusal it would prove a block of another id.)
        for (const authCode of [[], [{ vmType: 0, vmVersion: 0, code: Uint8Array.of(1, 2, 3) }]]) {
            const first = "the first of nine (the longest path)";
            const header = BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(unhex(proves(first).header)), authCode });
            expect(checkInclusionProof(changed(first, { header }), idOf(first)), String(authCode.length)).toEqual({ proven: false, step: "header", why: AUTH_CODE });
        }
    });

    it("a header a reader that skips would take: two places more at the end of its fixed part, which hold nothing", () => {
        // (The node side's own test makes this form the same way. A reader that skips reads the same header from
        // it, so the path folds to its trxHash: without this refusal it would prove a block of another id.)
        // (The two places are `deltaSet`'s and `deploymentRoot`'s, both known to the record: a known place at the
        // end that holds nothing is no packed header at all. Before the record had `deploymentRoot` the fifth was a
        // place it did not know, and the form was refused as a header packed another way; that refusal is now held
        // by the SIXTH place, below.)
        const first = "the first of nine (the longest path)";
        // (The header as the file has it: three places, the last `previousDelta`'s.)
        const plain = unhex(filed(first).header);
        const fixed = new DataView(plain.buffer).getUint32(0, true);
        if (fixed !== 152 + 12) throw new Error("the case's header has not the three places this form is made from");
        const header = new Uint8Array(plain.length + 8);
        header.set(plain.subarray(0, 4 + fixed), 0);
        header.set(plain.subarray(4 + fixed), 4 + fixed + 8);
        const view = new DataView(header.buffer);
        for (const at of [0, 4 + 152, 4 + 156, 4 + 160]) view.setUint32(at, view.getUint32(at, true) + 8, true);
        for (const at of [4 + fixed, 4 + fixed + 4]) view.setUint32(at, header.length - 4, true);
        expect(checkInclusionProof(changed(first, { header }), idOf(first))).toEqual({ proven: false, step: "header", why: NOT_A_HEADER });
    });

    it("an input that fails when it is touched is refused, not thrown", () => {
        const only = "the only transaction of its block";
        const hostile = new Proxy(new Uint8Array(32), {
            get() {
                throw new Error("touched");
            },
        });
        expect(checkInclusionProof(unhex(proves(only).packed), hostile)).toEqual({ proven: false, step: "input", why: "the bytes could not be checked: touched" });
    });
});

describe("a block's header as it is hashed to the block's id (block-header-v2.json)", () => {
    const CASES = ["neither", "authCode", "previousDelta", "both", "newConsensus", "newConsensusAndPreviousDelta", "all"];

    it("of every shape the file has, none with a root: the record's exact packing, with the id the file gives; and refused by the rule for the root it has not", () => {
        for (const name of CASES) {
            const one = named(headers.cases, name);
            const hashed = unhex(one.hashed);
            // THE RECORD: the bytes are exactly its packing, and their id by hand is the file's.
            expect({ packedAgain: hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(hashed))), id: blockIdByHand(hashed, one.blockNum) }, name).toEqual({ packedAgain: one.hashed, id: one.id });
            // THE RULE: the header of every block has a root, and this one has none.
            expect(readHashedHeader(hashed), name).toEqual({ proven: false, step: "header", why: NO_ROOT });
        }
    });

    it("the same shapes with a root: its number, its id, the block before it and trxHash", () => {
        for (const name of CASES) {
            const one = named(headers.cases, name);
            const header = headerWithRoot(unhex(one.hashed));
            const read = readHashedHeader(header);
            expect("proven" in read ? read : { ...read, trxHash: hex(read.trxHash) }, name).toEqual({
                blockNum: one.blockNum,
                blockId: blockIdByHand(header, one.blockNum),
                previous: one.members.previous,
                trxHash: one.members.trxHash,
            });
        }
    });

    it("with the code of auth services, as a block's row has it, it is not taken", () => {
        for (const name of ["authCode", "both", "all"]) {
            const one = named(headers.cases, name);
            expect(readHashedHeader(unhex(one.header)), name).toEqual({ proven: false, step: "header", why: AUTH_CODE });
        }
    });

    it("bytes that are not exactly the packing of the header they hold are not a header; the header each was made from is one, once it has a root", () => {
        const REFUSED = [
            "fivePlacesFourthAndFifthEmpty",
            "fourPlacesFourthEmpty",
            "unknownFifthAfterAnEmptyFourth",
            "unknownFifthHoldsANumber",
            "unknownFifthHoldsBytes",
            "unknownFifthHoldsANumberAfterDeltaSet",
            "unknownFifthHoldsBytesAfterDeltaSet",
            "unknownFifthAfterDeltaSet",
            "fifthEmptyAfterDeltaSet",
            "onePlaceEmpty",
        ];
        for (const name of REFUSED) {
            const one = named(headers.refused, name);
            // (Refused for its bytes, before the rule is asked: each is no packed header at all to a record that
            // knows five places.)
            expect(readHashedHeader(unhex(one.bytes)), name).toEqual({ proven: false, step: "header", why: NOT_A_HEADER });
            expect(readHashedHeader(unhex(one.of)), `${name}: the header it was made from, as the file has it`).toEqual({ proven: false, step: "header", why: NO_ROOT });
            expect(readHashedHeader(headerWithRoot(unhex(one.of))), `${name}: the header it was made from, with a root`).toMatchObject({ blockId: expect.stringMatching(/^[0-9a-f]{64}$/) });
        }
    });
});

describe("a block's header with `deploymentRoot`: a fifth place after `deltaSet`, which holds a hash", () => {
    // The header of every block carries the root of the chain's deployment: a fifth optional member after `deltaSet`,
    // a SHA-256, in line. A reader whose record ends at `deltaSet` reads such a header, packs what it read back with
    // four places, and refuses every proof over it at "header".
    //
    // THE HEADERS HERE ARE MADE BY HAND from the file's own headers (which have no root: `filed`), as the packing's
    // rule says and with nothing of `BlockHeaderRecord` (`onePlaceMore`): what is held does not hang on what this
    // reader's record declares. The record's own packing is held to the same bytes, and so is the root the other
    // tests give the file's headers (./inclusion-proof-rooted.ts).
    const FIXED = 152;
    const NOTHING = new Uint8Array(0);
    const places = (header: Uint8Array) => (new DataView(header.buffer, header.byteOffset, header.byteLength).getUint32(0, true) - FIXED) / 4;
    /**
     * `plain` with ONE PLACE MORE at the end of its fixed part, which holds `held`. A place says where what it holds
     * begins, counted from after the four bytes that say how long the fixed part is, and it holds what lies from
     * there to where the next place's begins (the last: to the end). So the fixed part is four bytes longer, every
     * place it had says four more, the new place says where the old bytes ended, and `held` follows them.
     */
    const onePlaceMore = (plain: Uint8Array, held: Uint8Array): Uint8Array => {
        const fixed = FIXED + 4 * places(plain);
        const out = new Uint8Array(plain.length + 4 + held.length);
        out.set(plain.subarray(0, 4 + fixed), 0);
        out.set(plain.subarray(4 + fixed), 4 + fixed + 4);
        out.set(held, plain.length + 4);
        const view = new DataView(out.buffer);
        view.setUint32(0, fixed + 4, true);
        for (let at = 4 + FIXED; at < 4 + fixed; at += 4) view.setUint32(at, view.getUint32(at, true) + 4, true);
        view.setUint32(4 + fixed, plain.length, true);
        return out;
    };
    const ROOT = TEST_DEPLOYMENT_ROOT;
    /** The file's proofs whose header has four places: `deltaSet` is there, with and without what lies before it. */
    const FOUR = ["header with deltaSet alone", "header with previousDelta and deltaSet", "header with newConsensus, previousDelta and deltaSet"];
    /** One whose header has three: `previousDelta` is its last. */
    const THREE = "the first of nine (the longest path)";
    /** The header of a proof AS THE FILE HAS IT, which must have so many places. */
    const headerOf = (name: string, has: number): Uint8Array => {
        const plain = unhex(filed(name).header);
        if (places(plain) !== has) throw new Error(`the header of "${name}" has ${places(plain)} places, and this form is made from one of ${has}`);
        return plain;
    };
    /** The proof `name` over `header` in place of its own, with no block to compare with. */
    const over = (name: string, header: Uint8Array) => checkInclusionProof(changed(name, { header }), idOf(name));

    it("the form made by hand is the node side's own: each of the file's headers with places more is made so from the header it names", () => {
        // (The file's refused bytes have one place more than the header each was made from, or two with the first of
        // them holding nothing; what the last place holds is what follows the old bytes.)
        let made = 0;
        for (const one of headers.refused) {
            const [of, bytes] = [unhex(one.of), unhex(one.bytes)];
            const more = places(bytes) - places(of);
            if (more !== 1 && more !== 2) continue;
            const held = bytes.subarray(of.length + 4 * more);
            expect(hex(more === 1 ? onePlaceMore(of, held) : onePlaceMore(onePlaceMore(of, NOTHING), held)), one.name).toBe(one.bytes);
            ++made;
        }
        expect(made).toBe(headers.refused.length);
    });

    it("is read, its id is the hash of exactly those bytes, and the proof over it is proven", () => {
        for (const name of FOUR) {
            const one = filed(name);
            const header = onePlaceMore(headerOf(name, 4), ROOT);
            const blockId = blockIdByHand(header, one.headerBlockNum);
            const read = readHashedHeader(header);
            expect("proven" in read ? read : { ...read, trxHash: hex(read.trxHash) }, name).toEqual({ blockNum: one.headerBlockNum, blockId, previous: one.headerPrevious, trxHash: one.headerTrxHash });
            const answer = checkInclusionProof(changed(name, { header }), idOf(name), blockId);
            expect(answer.proven ? { blockId: answer.blockId, header: hex(answer.header), leaf: hex(answer.leaf), root: hex(answer.root) } : answer, name).toEqual({ blockId, header: hex(header), leaf: one.leaf, root: one.root });
        }
    });

    it("the record's own packing of that header is those bytes, the member it reads is the 32 bytes, and the root the other tests give the file's header is the same", () => {
        for (const name of FOUR) {
            const plain = headerOf(name, 4);
            const header = onePlaceMore(plain, ROOT);
            expect(hex(BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(plain), deploymentRoot: ROOT })), name).toBe(hex(header));
            expect(hex(BlockHeaderRecord.decode(header).deploymentRoot ?? NOTHING), name).toBe(hex(ROOT));
            expect(proves(name).header, name).toBe(hex(header));
        }
    });

    it("with `deltaSet` absent before it: the fourth place holds nothing, the fifth the hash, and the proof over it is proven", () => {
        const one = filed(THREE);
        const plain = headerOf(THREE, 3);
        const header = onePlaceMore(onePlaceMore(plain, NOTHING), ROOT);
        const blockId = blockIdByHand(header, one.headerBlockNum);
        const answer = checkInclusionProof(changed(THREE, { header }), idOf(THREE), blockId);
        expect(answer.proven ? { blockId: answer.blockId, header: hex(answer.header), root: hex(answer.root) } : answer).toEqual({ blockId, header: hex(header), root: one.root });
        expect(hex(BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(plain), deploymentRoot: ROOT }))).toBe(hex(header));
        expect(proves(THREE).header).toBe(hex(header));
    });

    /** What the check answers for each of `forms` (a name of FOUR and the header to try): every one in one comparison, so that a run shows all that differ. */
    const answers = (forms: [string, string, Uint8Array][]) => Object.fromEntries(forms.map(([name, what, header]) => [`${name}: ${what}`, over(name, header)]));
    const allRefused = (forms: [string, string, Uint8Array][], why: string) => Object.fromEntries(forms.map(([name, what]) => [`${name}: ${what}`, { proven: false, step: "header", why }]));

    it("a fifth place that is there and holds nothing is refused: the header without the member would have a second byte string", () => {
        // (A place the record knows, at the end, that holds nothing: psio's own check refuses the bytes, and the
        // comparison with the record's own packing stands behind it.)
        const forms = FOUR.map((name): [string, string, Uint8Array] => [name, "a fifth place that holds nothing", onePlaceMore(headerOf(name, 4), NOTHING)]);
        expect(answers(forms)).toEqual(allRefused(forms, NOT_A_HEADER));
    });

    it("a fifth place that holds another number of bytes than a hash's is refused: 1, 4, 5, 31 and 33", () => {
        const forms = FOUR.flatMap((name) =>
            [1, 4, 5, 31, 33].map((length): [string, string, Uint8Array] => [name, `a fifth place of ${length} bytes`, onePlaceMore(headerOf(name, 4), Uint8Array.from({ length }, (_, i) => i + 1))]),
        );
        expect(answers(forms)).toEqual(allRefused(forms, NOT_A_HEADER));
    });

    it("a sixth place is refused, whether it holds nothing, a byte or a hash", () => {
        // (A place the record does not know: psio reads the header and skips it, and what refuses it is that the
        // record's own packing of what was read has five places.)
        const forms = FOUR.flatMap((name) =>
            [NOTHING, Uint8Array.of(0x2a), ROOT].map((held): [string, string, Uint8Array] => [name, `a sixth place of ${held.length} bytes`, onePlaceMore(onePlaceMore(headerOf(name, 4), ROOT), held)]),
        );
        expect(answers(forms)).toEqual(allRefused(forms, NOT_EXACT));
    });
});

describe("a proof that a block holds a transaction: every place of every small tree", () => {
    // The tree hashed PLAINLY, as the rule's text says it, with nothing of inclusion-proof.ts: over the leaves
    // [a, b), one leaf is that leaf; more, with k the largest power of two smaller than b - a, is the node of the
    // tree over [a, a+k) and the tree over [a+k, b), with level = log2(k) + 1 and index = a / 2^level.
    const le32 = (value: number) => Uint8Array.of(value & 255, (value >>> 8) & 255, (value >>> 16) & 255, value >>> 24);
    const all = (...parts: Uint8Array[]) => Uint8Array.from(parts.flatMap((part) => [...part]));
    const split = (count: number) => {
        let k = 1;
        let level = 1;
        while (k * 2 < count) {
            k *= 2;
            ++level;
        }
        return { k, level };
    };
    const tree = (previous: Uint8Array, leaves: Uint8Array[], a: number, b: number): Uint8Array => {
        if (b - a === 1) return leaves[a];
        const { k, level } = split(b - a);
        return sha256(all(Uint8Array.of(1), previous, le32(level), le32(Math.floor(a / 2 ** level)), tree(previous, leaves, a, a + k), tree(previous, leaves, a + k, b))).subarray(0, TREE_NODE_BYTES);
    };
    /** The other sides of leaf `place`, from the leaf up. */
    const others = (previous: Uint8Array, leaves: Uint8Array[], place: number): Uint8Array[] => {
        const down: Uint8Array[] = [];
        let [a, b] = [0, leaves.length];
        while (b - a > 1) {
            const { k } = split(b - a);
            if (place < a + k) {
                down.push(tree(previous, leaves, a + k, b));
                b = a + k;
            } else {
                down.push(tree(previous, leaves, a, a + k));
                a += k;
            }
        }
        return down.reverse();
    };

    it("is proven by its path and by no other leaf's, in trees of 1 to 40 leaves (the file has four places, of trees of 33 and of 40)", () => {
        const text = (words: string) => new TextEncoder().encode(words);
        const like = BlockHeaderRecord.decode(unhex(proves("the second of two").header));
        const proofHash = sha256(text("signatures"));
        for (let count = 1; count <= 40; ++count) {
            const previous = sha256(text(`before a block of ${count}`));
            const ids = Array.from({ length: count }, (_, i) => sha256(text(`transaction ${i} of ${count}`)));
            const subjective = ids.map((_, i) => (i % 3 === 1 ? [Uint8Array.of(i), new Uint8Array(0)] : [Uint8Array.of(i, 7)]));
            const leaves = ids.map((id, i) => sha256(all(Uint8Array.of(0), id, sha256(all(le32(subjective[i].length), ...subjective[i].flatMap((item) => [le32(item.length), item]))))));
            const root = tree(previous, leaves, 0, count);
            const blockNum = 0x0a0b0c00 + count;
            const header = BlockHeaderRecord.encodeChecked({ ...like, previous, blockNum, trxHash: sha256(all(root, proofHash)) });
            const blockId = hex(all(Uint8Array.of(0x0a, 0x0b, 0x0c, count), sha256(header).subarray(4)));
            for (let place = 0; place < count; ++place) {
                const packed = InclusionProofRecord.encodeChecked({ place, leaves: count, subjective: subjective[place], siblings: all(...others(previous, leaves, place)), proofHash, header });
                const answer = checkInclusionProof(packed, ids[place], blockId);
                expect(answer.proven ? { root: hex(answer.root), blockId: answer.blockId } : answer, `${place} of ${count}`).toEqual({ root: hex(root), blockId });
                // (Its neighbour's transaction is not proven by it.)
                if (count > 1) expect(checkInclusionProof(packed, ids[(place + 1) % count], blockId).proven, `${place} of ${count}, another leaf's id`).toBe(false);
            }
        }
    });
});

describe("the nodes over a leaf (pathOf), where no tree can be built to try it: the edge of 32 bits", () => {
    // Worked by hand from the rule's text, from the leaf up: [level, index, the side the leaf's own value is on, the
    // bytes of the other side]. (The worked examples the node side writes for these places are held to the same.)
    type Up = [number, number, "left" | "right", number][];
    const up = (place: number, leaves: number): Up | undefined => pathOf(place, leaves)?.map((step) => [step.level, step.index, step.left ? "left" : "right", step.other]);

    it("place 37 of 40, the last of 33, the last of 2^31 + 1, the last and the first of 2^32 - 1", () => {
        expect({
            "37 of 40": up(37, 40),
            "32 of 33": up(32, 33),
            "2^31 of 2^31 + 1": up(2 ** 31, 2 ** 31 + 1),
            "2^32 - 2 of 2^32 - 1": up(2 ** 32 - 2, 2 ** 32 - 1),
            "0 of 2^32 - 1": up(0, 2 ** 32 - 1),
        }).toEqual({
            // [36, 38) under [36, 40) under [32, 40) under [0, 40)
            "37 of 40": [
                [1, 18, "right", TREE_LEAF_BYTES],
                [2, 9, "left", TREE_NODE_BYTES],
                [3, 4, "right", TREE_NODE_BYTES],
                [6, 0, "right", TREE_NODE_BYTES],
            ],
            // (a lone leaf beside a full tree of 32: one node, at the top)
            "32 of 33": [[6, 0, "right", TREE_NODE_BYTES]],
            "2^31 of 2^31 + 1": [[32, 0, "right", TREE_NODE_BYTES]],
            // (31 nodes, levels 2 to 32, each the last of its level: index 2^(32 - level) - 1)
            "2^32 - 2 of 2^32 - 1": Array.from({ length: 31 }, (_, i) => [i + 2, 2 ** (30 - i) - 1, "right", TREE_NODE_BYTES]),
            // (32 nodes, levels 1 to 32, each the first of its level; the lowest has a lone leaf beside it)
            "0 of 2^32 - 1": [[1, 0, "left", TREE_LEAF_BYTES], ...Array.from({ length: 31 }, (_, i) => [i + 2, 0, "left", TREE_NODE_BYTES])],
        });
    });

    it("no such place: not among the leaves, no leaves, more leaves than 32 bits say, not a whole number", () => {
        expect([pathOf(40, 40), pathOf(0, 0), pathOf(2 ** 32 - 1, 2 ** 32 - 1), pathOf(0, 2 ** 32), pathOf(-1, 4), pathOf(1.5, 4), pathOf(0, Number.NaN)]).toEqual(Array.from({ length: 7 }, () => undefined));
    });
});
