// @vitest-environment node
// THE CHECK OF A PROOF THAT A BLOCK HOLDS A TRANSACTION (inclusion-proof.ts), held to the worked examples every
// reader is held to: doc/consensus/vectors/inclusion-proof.json, which the node side's test writes with every value
// built by hand (the hashed list, the leaf, each node of the fold, the root, the block's id), and records that must
// be refused. A header is also held to doc/consensus/vectors/block-header-v2.json, by the names of its three lists:
// headers of every shape with NO `deploymentRoot` (bytes the record reads, with the members and the id the file
// gives, and headers of no block: the reader refuses each), headers WITH one (as every block's is: the reader takes
// each as it is hashed), and bytes that are NOT a header (those a reader that skips would read held apart).
//
// The files are read from the repository, not copied here: one that is missing fails this whole file.
//
// EVERY HEADER OF THE PROOFS' FILE HAS A `deploymentRoot`, as the header of every block has: the tests read the file's
// records as they are, and nothing here gives a header a root for them. WHAT A HEADER WITHOUT THE ROOT GETS is held
// from the same records with the root taken off (by the record's own packing in the first tests, and by hand in
// `headerOf`, further down): such a header is an exact packing with an id of its own, the header of no block a node
// takes, and the reader refuses every proof over it at "header".
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex, hexToBytes as unhex } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { BlockHeaderRecord, type InclusionProven, InclusionProofRecord, type InclusionRefused, type InclusionStep, TREE_LEAF_BYTES, TREE_NODE_BYTES, checkInclusionProof, pathOf, readHashedHeader } from "./inclusion-proof";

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
/** A header's members as block-header-v2.json writes them: a hash and packed bytes as hex, the producer by name, a number as a number, null for a member that is absent. */
type HeaderMembers = {
    previous: string;
    blockNum: number;
    timeSeconds: number;
    producer: string;
    term: number;
    commitNum: number;
    consensusState: string;
    trxHash: string;
    eventMerkleRoot: string;
    newConsensus: string | null;
    authCode: { vmType: number; vmVersion: number; code: string }[] | null;
    previousDelta: { id: string; size: number } | null;
    deltaSet: { through: number; id: string } | null;
    deploymentRoot: string | null;
};
type HeaderHas = { hasNewConsensus: boolean; hasAuthCode: boolean; hasPreviousDelta: boolean; hasDeltaSet: boolean; hasDeploymentRoot: boolean };
/** `use`: "codec" for a header with no root (bytes a record reads, of no block), "rule" for one with a root. `deploymentRoot` is written beside the members too in a case that has one. */
type HeaderCase = HeaderHas & { name: string; use: string; blockNum: number; members: HeaderMembers; header: string; hashed: string; id: string; deploymentRoot?: string };
/** `aReaderThatSkipsReadsIt`: whether a reader that skips places it does not know (psio's plain decode) reads the bytes, and then as the header `of`. */
type HeaderRefused = { name: string; of: string; bytes: string; aReaderThatSkipsReadsIt: boolean };

const folder = resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors");
/** The proofs' file AS IT IS: every header of it has a root. */
const vectors = JSON.parse(readFileSync(resolve(folder, "inclusion-proof.json"), "utf8")) as { proves: Proves[]; refused: Refused[] };
const headers = JSON.parse(readFileSync(resolve(folder, "block-header-v2.json"), "utf8")) as { cases: HeaderCase[]; deploymentCases: HeaderCase[]; refused: HeaderRefused[] };

/** A case by its name; a file that has no such case fails the test that asks. */
const named = <T extends { name: string }>(cases: T[], name: string): T => {
    const found = cases.find((one) => one.name === name);
    if (!found) throw new Error(`the vector file has no case "${name}"`);
    return found;
};
/** A proof as the file has it: its header has a root. */
const proves = (name: string) => named(vectors.proves, name);

/**
 * A block's id by the rule's text, with nothing of inclusion-proof.ts: the SHA-256 of the header's bytes, with the
 * block's number, high byte first, in place of its first four. 64 lower-case hex digits.
 */
const blockIdByHand = (header: Uint8Array, blockNum: number): string => {
    const id = Uint8Array.from(sha256(header));
    new DataView(id.buffer).setUint32(0, blockNum, false);
    return hex(id);
};
/** A root for the headers that are given one here, and for the forms that must be refused whatever root they have: the hash of these words, and of nothing a chain has. */
const ROOT = sha256(new TextEncoder().encode("deployment root"));
/** `header`, an exact packing, with its root taken off by the record's own packing: a member that is absent at the end has no place. */
const rootless = (header: Uint8Array): Uint8Array => BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(header), deploymentRoot: null });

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
 *             after the record is one more byte of the header); or it is not exactly the packing of the header it
 *             holds, though every hash of the proof holds and the block's id is of those very bytes (the last: one
 *             claim of its consensus record has a fixed part of 40);
 *   record    the bytes are not exactly the packing of a record: the older form, bytes between the parts, the
 *             parts out of order or past the end, a list packed another way, a part of a record, nothing.
 */
/** The last of the file's `refused`, by its name there: a proof of another case whose header has, in its consensus record, one claim in the longer form that a transaction's reader takes. */
const LONGER_CLAIM_PROOF =
    "of the case `header with new producers, one with a finality key`: in the header's record one claim has a fixed part of 40 where a claim's is 36, and the id is of the header's bytes as they are given";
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
    [LONGER_CLAIM_PROOF]: "header",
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

    it("AS THE FILE HAS THEM, each header has a root of 32 bytes and is an exact packing with the id the file gives, and its proof is proven of that block", () => {
        const got = PROVES.map((name) => {
            const one = proves(name);
            const header = unhex(one.header);
            const answer = checkInclusionProof(unhex(one.packed), unhex(one.transactionId), one.blockId);
            return {
                name,
                rootBytes: BlockHeaderRecord.decode(header).deploymentRoot?.length,
                // (The record reads the header and packs it back the same, and its id by hand is the file's.)
                packedAgain: hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(header))) === one.header,
                idByHand: blockIdByHand(header, one.headerBlockNum) === one.blockId,
                answer: answer.proven ? { proven: true, blockId: answer.blockId } : answer,
            };
        });
        expect(got).toEqual(PROVES.map((name) => ({ name, rootBytes: 32, packedAgain: true, idByHand: true, answer: { proven: true, blockId: proves(name).blockId } })));
    });

    it("WITHOUT ITS ROOT each of those headers is the header of no block a node takes: an exact packing still, with an id of its own, and the proof over it is refused at header for the root it has not, with that id to compare with and with none", () => {
        const got = PROVES.map((name) => {
            const one = proves(name);
            const header = rootless(unhex(one.header));
            const id = blockIdByHand(header, one.headerBlockNum);
            return {
                name,
                // (Nothing is wrong with the bytes: the record reads them, with no root, and packs them back the same; their id is another block's.)
                hasRoot: BlockHeaderRecord.decode(header).deploymentRoot !== null,
                packedAgain: hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(header))) === hex(header),
                idIsTheFiles: id === one.blockId,
                againstItsOwnId: checkInclusionProof(changed(name, { header }), idOf(name), id),
                againstNoBlock: checkInclusionProof(changed(name, { header }), idOf(name)),
            };
        });
        const refused = { proven: false, step: "header", why: NO_ROOT };
        expect(got).toEqual(PROVES.map((name) => ({ name, hasRoot: false, packedAgain: true, idIsTheFiles: false, againstItsOwnId: refused, againstNoBlock: refused })));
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

    it("a header a reader that skips would read: places more at the end of its fixed part, up to a sixth, which hold nothing", () => {
        // (The node side's own test makes this form the same way. The sixth place is one no reader knows; the places
        // added before it are `deltaSet`'s and `deploymentRoot`'s, where the header has not got them.
        // block-header-v2.json has the form from a header of three places, as `sixPlacesLastThreeEmpty`, and from
        // one of five, as `sixthEmptyAfterDeploymentRoot`.)
        // A reader that skips reads the header the form was made from, the sixth place skipped. What refuses it is
        // that the record's own packing of what was read has fewer places: one header would have two byte strings,
        // and two hashes.
        // (With two places more on a header of three, both are places the record knows, and no reader reads the
        // bytes: that form is with the fifth place's refusals, below.)
        // THE FORM IS MADE FROM A HEADER HOWEVER MANY PLACES IT HAS: 6 - (its fixed part - 152) / 4 places are added.
        // The proofs' file's header has five, and three without its root. From a header with no root, the rule
        // stands behind this refusal (the header read has no root); from one with a root the comparison is the
        // only refusal, and without it the proof would be proven of a block of another id.
        const emptyPlacesUpToASixth = (plain: Uint8Array): Uint8Array => {
            const fixed = new DataView(plain.buffer, plain.byteOffset, plain.byteLength).getUint32(0, true);
            const has = (fixed - 152) / 4;
            // (A header of fewer than two places has no place for `authCode`, which holds a byte where it is absent
            // and not the last: that form is not made here.)
            if (!Number.isInteger(has) || has < 2 || has > 5) throw new Error(`the header has ${has} places, and this form is made from one of two to five`);
            const more = 6 - has;
            const header = new Uint8Array(plain.length + 4 * more);
            header.set(plain.subarray(0, 4 + fixed), 0);
            header.set(plain.subarray(4 + fixed), 4 + fixed + 4 * more);
            const view = new DataView(header.buffer);
            view.setUint32(0, fixed + 4 * more, true);
            for (let at = 4 + 152; at < 4 + fixed; at += 4) view.setUint32(at, view.getUint32(at, true) + 4 * more, true);
            for (let at = 4 + fixed; at < 4 + fixed + 4 * more; at += 4) view.setUint32(at, header.length - 4, true);
            return header;
        };
        // (Made so from the headers they name, the forms are the file's own bytes: from three places, and from five.)
        expect(Object.fromEntries(["sixPlacesLastThreeEmpty", "sixthEmptyAfterDeploymentRoot"].map((name) => [name, hex(emptyPlacesUpToASixth(unhex(named(headers.refused, name).of)))]))).toEqual({
            sixPlacesLastThreeEmpty: named(headers.refused, "sixPlacesLastThreeEmpty").bytes,
            sixthEmptyAfterDeploymentRoot: named(headers.refused, "sixthEmptyAfterDeploymentRoot").bytes,
        });
        const first = "the first of nine (the longest path)";
        // BOTH FORMS ARE TRIED OVER A PROOF: from its header as the proofs' file has it, with its root, and from that
        // header without its root.
        const from: [string, Uint8Array][] = [
            ["from the header as the file has it", unhex(proves(first).header)],
            ["from that header without its root", rootless(unhex(proves(first).header))],
        ];
        expect(from.map(([, plain]) => (new DataView(plain.buffer, plain.byteOffset, plain.byteLength).getUint32(0, true) - 152) / 4)).toEqual([5, 3]);
        const tried = Object.fromEntries(
            from.map(([which, plain]) => {
                const header = emptyPlacesUpToASixth(plain);
                return [
                    which,
                    {
                        // (psio's plain decode does read the header the form was made from: that is why it must be refused.)
                        aReaderThatSkipsReadsTheHeaderItWasMadeFrom: hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(header))) === hex(plain),
                        answer: checkInclusionProof(changed(first, { header }), idOf(first)),
                    },
                ];
            }),
        );
        const refusedSo = { aReaderThatSkipsReadsTheHeaderItWasMadeFrom: true, answer: { proven: false, step: "header", why: NOT_EXACT } };
        expect(tried).toEqual({ "from the header as the file has it": refusedSo, "from that header without its root": refusedSo });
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

/**
 * THE ONE OF block-header-v2.json's `refused` WHOSE PLACE MORE IS INSIDE THE HEADER: a producer's claim of
 * `newConsensus` with a fixed part of 40 where a claim's is 36. The header's own places are as many as those of the
 * header it was made from. A TRANSACTION's claim of that shape is taken by a node (signed-transaction.json,
 * `takenLonger`); a header is held to exactness with everything in it.
 */
const LONGER_CLAIM = "producersClaimWithALongerFixedPart";

describe("a block's header as it is hashed to the block's id (block-header-v2.json)", () => {
    // THE FILE'S THREE LISTS, each bound here by the names it has:
    //   cases            seven shapes with NO root (`use` "codec"): each is exactly a packed header with an id of its
    //                    own, which the record reads, and the header of no block: the reader refuses it for the root
    //                    it has not;
    //   deploymentCases  four WITH a root (`use` "rule"), as the header of every block has: the reader takes each as
    //                    it is hashed;
    //   refused          twenty-three byte strings that are NOT a header.
    const CASES = ["neither", "authCode", "previousDelta", "both", "newConsensus", "newConsensusAndPreviousDelta", "all"];
    const ROOTED = ["deploymentRoot-neither", "deploymentRoot-authCode", "deploymentRoot-previousDelta", "deploymentRoot-all"];
    /** TWELVE NO READER READS: a place the record knows that holds nothing at the end, or `deploymentRoot`'s place with bytes of another length than a hash's. */
    const NO_READER = [
        "fivePlacesDeltaSetAndDeploymentRootEmpty",
        "fourPlacesFourthEmpty",
        "deploymentRootOfOneByte",
        "deploymentRootOfFourBytes",
        "deploymentRootOfFiveBytes",
        "deploymentRootOf31Bytes",
        "deploymentRootOf33Bytes",
        "deploymentRootOfFourBytesAfterDeltaSet",
        "deploymentRootOfFiveBytesAfterDeltaSet",
        "deploymentRootOfOneByteAfterDeltaSet",
        "deploymentRootEmptyAfterDeltaSet",
        "onePlaceEmpty",
    ];
    /**
     * THE ELEVEN A READER THAT SKIPS WOULD READ (the file's `aReaderThatSkipsReadsIt`): ten have a sixth place, which
     * no reader knows, and the eleventh a place more in a producer's claim; a reader that skips it reads the header the
     * form was made from. One header would have two byte strings, and two hashes: what refuses them is that the
     * record's own packing of what was read is other bytes.
     */
    const A_READER_THAT_SKIPS_READS = [
        "sixPlacesLastThreeEmpty",
        "unknownSixthAfterAnEmptyFourth",
        "unknownSixthHoldsANumber",
        "unknownSixthHoldsBytes",
        "unknownSixthHoldsANumberAfterDeltaSet",
        "unknownSixthHoldsBytesAfterDeltaSet",
        "unknownSixthAfterDeltaSet",
        "sixthEmptyAfterDeltaSet",
        "unknownSixthAfterDeploymentRoot",
        "sixthEmptyAfterDeploymentRoot",
        LONGER_CLAIM,
    ];
    /** Of the eleven, the two made from a header WITH a root (`deploymentRoot-previousDelta`): the header a reader that skips reads from them is one the reader takes. */
    const MADE_FROM_A_ROOTED = ["unknownSixthAfterDeploymentRoot", "sixthEmptyAfterDeploymentRoot"];

    /** The bytes a header's optional place holds, BY HAND: from where the place says to where the next says (the last: to the end). */
    const heldBy = (header: Uint8Array, place: number): Uint8Array => {
        const view = new DataView(header.buffer, header.byteOffset, header.byteLength);
        const count = (view.getUint32(0, true) - 152) / 4;
        const begins = (i: number) => (i < count ? 4 + view.getUint32(4 + 152 + 4 * i, true) : header.length);
        return header.subarray(begins(place), begins(place + 1));
    };
    /**
     * What the record reads from a header, in the file's form. `newConsensus` is the bytes its place holds, found by
     * hand: the record reads it as a value, and that it reads ALL of those bytes is held by the exact packing.
     */
    const membersRead = (header: Uint8Array): HeaderMembers => {
        const read = BlockHeaderRecord.decode(header);
        return {
            previous: hex(read.previous),
            blockNum: read.blockNum,
            timeSeconds: read.time,
            producer: accountName(read.producer),
            term: read.term,
            commitNum: read.commitNum,
            consensusState: hex(read.consensusState),
            trxHash: hex(read.trxHash),
            eventMerkleRoot: hex(read.eventMerkleRoot),
            newConsensus: read.newConsensus === null ? null : hex(heldBy(header, 0)),
            authCode: read.authCode === null ? null : read.authCode.map((code) => ({ vmType: code.vmType, vmVersion: code.vmVersion, code: hex(code.code) })),
            previousDelta: read.previousDelta === null ? null : { id: hex(read.previousDelta.id), size: Number(read.previousDelta.size) },
            deltaSet: read.deltaSet === null ? null : { through: read.deltaSet.through, id: hex(read.deltaSet.id) },
            deploymentRoot: read.deploymentRoot === null ? null : hex(read.deploymentRoot),
        };
    };
    const hasOf = (members: HeaderMembers): HeaderHas => ({
        hasNewConsensus: members.newConsensus !== null,
        hasAuthCode: members.authCode !== null,
        hasPreviousDelta: members.previousDelta !== null,
        hasDeltaSet: members.deltaSet !== null,
        hasDeploymentRoot: members.deploymentRoot !== null,
    });
    /**
     * THE RECORD'S SIDE of a case (the codec): `header` packed again from what was read, the same without `authCode`
     * (what is hashed), the members read, which of the optional ones are there, and the id BY HAND of the bytes the
     * file says are hashed.
     */
    const byTheRecord = (one: HeaderCase) => {
        const header = unhex(one.header);
        const members = membersRead(header);
        return {
            header: hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(header))),
            hashed: hex(BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(header), authCode: null })),
            members,
            has: hasOf(members),
            id: blockIdByHand(unhex(one.hashed), one.blockNum),
        };
    };
    const asFiled = (one: HeaderCase) => ({
        header: one.header,
        hashed: one.hashed,
        members: one.members,
        has: { hasNewConsensus: one.hasNewConsensus, hasAuthCode: one.hasAuthCode, hasPreviousDelta: one.hasPreviousDelta, hasDeltaSet: one.hasDeltaSet, hasDeploymentRoot: one.hasDeploymentRoot },
        id: one.id,
    });
    /** What the reader answers for a header's bytes, a hash as hex. */
    const answered = (header: Uint8Array) => {
        const read = readHashedHeader(header);
        return "proven" in read ? read : { ...read, trxHash: hex(read.trxHash) };
    };
    const taken = (one: HeaderCase) => ({ blockNum: one.blockNum, blockId: one.id, previous: one.members.previous, trxHash: one.members.trxHash });

    it("the file has the three lists this was written for: seven with no root, four with one, twelve bytes no reader reads and eleven a reader that skips would", () => {
        expect({
            cases: headers.cases.map((one) => `${one.name}: ${one.use}`),
            deploymentCases: headers.deploymentCases.map((one) => `${one.name}: ${one.use}`),
            noReader: headers.refused.filter((one) => !one.aReaderThatSkipsReadsIt).map((one) => one.name).sort(),
            aReaderThatSkipsReads: headers.refused.filter((one) => one.aReaderThatSkipsReadsIt).map((one) => one.name).sort(),
        }).toEqual({
            cases: CASES.map((name) => `${name}: codec`),
            deploymentCases: ROOTED.map((name) => `${name}: rule`),
            noReader: [...NO_READER].sort(),
            aReaderThatSkipsReads: [...A_READER_THAT_SKIPS_READS].sort(),
        });
    });

    it("`cases`, none with a root: each is the record's exact packing, with the members and the id the file gives; and the reader refuses it for the root it has not", () => {
        for (const name of CASES) {
            const one = named(headers.cases, name);
            // THE RECORD: the bytes are exactly its packing, it reads the file's members, and the id by hand is the file's.
            expect(byTheRecord(one), name).toEqual(asFiled(one));
            expect(one.hasDeploymentRoot, name).toBe(false);
            // THE RULE: the header of every block has a root, and this one has none.
            expect(readHashedHeader(unhex(one.hashed)), name).toEqual({ proven: false, step: "header", why: NO_ROOT });
        }
    });

    it("`deploymentCases`, each with a root: the record reads the members the file gives, the id is the hash of exactly the bytes that are hashed, and the reader takes them; with `authCode` it is refused for `authCode`, not for the root", () => {
        for (const name of ROOTED) {
            const one = named(headers.deploymentCases, name);
            expect(byTheRecord(one), name).toEqual(asFiled(one));
            expect({ has: one.hasDeploymentRoot, root: one.members.deploymentRoot }, name).toEqual({ has: true, root: one.deploymentRoot });
            // THE READER: the bytes that are hashed are taken, under the file's id. The header as a block's row has
            // it is the same bytes where it has no `authCode`, and with `authCode` it is refused in those words.
            expect({ hashed: answered(unhex(one.hashed)), header: answered(unhex(one.header)) }, name).toEqual({
                hashed: taken(one),
                header: one.hasAuthCode ? { proven: false, step: "header", why: AUTH_CODE } : taken(one),
            });
        }
        // (Two of the four have `authCode`, and two have not: both answers above are asked for.)
        expect(ROOTED.filter((name) => named(headers.deploymentCases, name).hasAuthCode)).toEqual(["deploymentRoot-authCode", "deploymentRoot-all"]);
    });

    it("the shapes of `cases` with a root given here: its number, its id, the block before it and trxHash", () => {
        for (const name of CASES) {
            const one = named(headers.cases, name);
            const header = BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(unhex(one.hashed)), deploymentRoot: ROOT });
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

    it("`refused`: none of the twenty-three is a header. Twelve no reader reads; the eleven a reader that skips would read are refused for not being the packing of the header they hold", () => {
        // (Every one is refused for its bytes, before the rule is asked.)
        expect(Object.fromEntries(headers.refused.map((one) => [one.name, readHashedHeader(unhex(one.bytes))]))).toEqual({
            ...Object.fromEntries(NO_READER.map((name) => [name, { proven: false, step: "header", why: NOT_A_HEADER }])),
            ...Object.fromEntries(A_READER_THAT_SKIPS_READS.map((name) => [name, { proven: false, step: "header", why: NOT_EXACT }])),
        });
    });

    it("the eleven are the ones a reader that skips would take: psio's plain decode reads each, and reads the header it was made from; of the twelve it reads none", () => {
        const read = (bytes: Uint8Array) => (BlockHeaderRecord.validate(bytes).ok ? hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(bytes))) : "not read");
        expect(Object.fromEntries(headers.refused.map((one) => [one.name, read(unhex(one.bytes))]))).toEqual(
            Object.fromEntries(headers.refused.map((one) => [one.name, A_READER_THAT_SKIPS_READS.includes(one.name) ? one.of : "not read"])),
        );
    });

    it("the header each refused form was made from is a header's exact packing: the reader takes the one with a root, and refuses the others for the root they have not", () => {
        // (So of the eleven, the two made from `deploymentRoot-previousDelta` are bytes a reader that skips would read
        // AS A HEADER THE READER TAKES: for those two the comparison with the record's own packing is the only
        // refusal. Behind it, for the other nine, the rule stands: the header read from them has no root.)
        const rootedOf = named(headers.deploymentCases, "deploymentRoot-previousDelta");
        expect(Object.fromEntries(headers.refused.map((one) => [one.name, { exact: hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(unhex(one.of)))) === one.of, reader: answered(unhex(one.of)) }]))).toEqual(
            Object.fromEntries(headers.refused.map((one) => [one.name, { exact: true, reader: MADE_FROM_A_ROOTED.includes(one.name) ? taken(rootedOf) : { proven: false, step: "header", why: NO_ROOT } }])),
        );
        expect(MADE_FROM_A_ROOTED.map((name) => named(headers.refused, name).of)).toEqual([rootedOf.hashed, rootedOf.hashed]);
    });

    it("A PRODUCER'S CLAIM WITH A LONGER FIXED PART MAKES NO HEADER, the file's case by its name: it has the places of the header it was made from and four bytes more in `newConsensus`; and WITH A ROOT, where no rule stands behind the comparison, the reader still refuses it, though a reader that skips reads the header it was made from, which the reader takes", () => {
        const one = named(headers.refused, LONGER_CLAIM);
        const made = named(headers.cases, "newConsensus");
        const [of, bytes] = [unhex(one.of), unhex(one.bytes)];
        const placesOf = (header: Uint8Array) => (new DataView(header.buffer, header.byteOffset, header.byteLength).getUint32(0, true) - 152) / 4;
        // (The header has one place, `newConsensus`'s, and what it holds runs to the end.)
        const [plain, longer] = [heldBy(of, 0), heldBy(bytes, 0)];
        // WITH A ROOT, as the header of every block has, so that the rule of the root cannot be what refuses: the
        // header the form was made from, given a root by the record's own packing; and in it, BY HAND, the file's
        // longer `newConsensus` in place of its own, each of the four places after `newConsensus`'s saying four more.
        const rooted = BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(of), deploymentRoot: ROOT });
        const begins = 4 + new DataView(rooted.buffer, rooted.byteOffset, rooted.byteLength).getUint32(4 + 152, true);
        const form = Uint8Array.from([...rooted.subarray(0, begins), ...longer, ...rooted.subarray(begins + plain.length)]);
        const view = new DataView(form.buffer);
        for (let at = 4 + 152 + 4; at < 4 + 152 + 4 * 5; at += 4) view.setUint32(at, view.getUint32(at, true) + 4, true);
        const first = "the first of nine (the longest path)";
        expect({
            madeFrom: one.of,
            places: [placesOf(of), placesOf(bytes), placesOf(rooted), placesOf(form)],
            more: [bytes.length - of.length, longer.length - plain.length, form.length - rooted.length],
            theRootedHoldsTheSameConsensus: hex(rooted.subarray(begins, begins + plain.length)) === hex(plain),
            asTheFileHasIt: readHashedHeader(bytes),
            withARoot: answered(form),
            aReaderThatSkipsReads: BlockHeaderRecord.validate(form).ok ? hex(BlockHeaderRecord.encodeChecked(BlockHeaderRecord.decode(form))) : "not read",
            theHeaderItWasMadeFrom: answered(rooted),
            aProofOverIt: checkInclusionProof(changed(first, { header: form }), idOf(first)),
        }).toEqual({
            madeFrom: made.hashed,
            places: [1, 1, 5, 5],
            more: [4, 4, 4],
            theRootedHoldsTheSameConsensus: true,
            asTheFileHasIt: { proven: false, step: "header", why: NOT_EXACT },
            withARoot: { proven: false, step: "header", why: NOT_EXACT },
            aReaderThatSkipsReads: hex(rooted),
            theHeaderItWasMadeFrom: { blockNum: made.blockNum, blockId: blockIdByHand(rooted, made.blockNum), previous: made.members.previous, trxHash: made.members.trxHash },
            aProofOverIt: { proven: false, step: "header", why: NOT_EXACT },
        });
    });
});

describe("a block's header with `deploymentRoot`: a fifth place after `deltaSet`, which holds a hash", () => {
    // The header of every block carries the root of the chain's deployment: a fifth optional member after `deltaSet`,
    // a SHA-256, in line. A reader whose record ends at `deltaSet` reads such a header, packs what it read back with
    // four places, and refuses every proof over it at "header".
    //
    // THE HEADERS HERE ARE MADE BY HAND from the proofs' file's own headers WITHOUT THEIR ROOT (`headerOf`: the root
    // taken off by hand), as the packing's rule says and with nothing of `BlockHeaderRecord` (`onePlaceMore`): what
    // is held does not hang on what this reader's record declares. The record's own packing is held to the same
    // bytes, and so is the file's own header of the same proof.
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
    /** `header` without its LAST place and what that holds, by hand: `onePlaceMore` the other way round. */
    const onePlaceLess = (header: Uint8Array): Uint8Array => {
        const fixed = FIXED + 4 * places(header);
        // (The last place lies in the last four bytes of the fixed part; what it holds runs to the end.)
        const lastBegins = 4 + new DataView(header.buffer, header.byteOffset, header.byteLength).getUint32(fixed, true);
        const out = new Uint8Array(lastBegins - 4);
        out.set(header.subarray(0, fixed), 0);
        out.set(header.subarray(4 + fixed, lastBegins), fixed);
        const view = new DataView(out.buffer);
        view.setUint32(0, fixed - 4, true);
        for (let at = 4 + FIXED; at < fixed; at += 4) view.setUint32(at, view.getUint32(at, true) - 4, true);
        return out;
    };
    /**
     * A HEADER WITHOUT ITS ROOT, by hand, which must then have `has` places: the header as it is where it has fewer
     * than five places; and where it has five, the fifth taken off, and after it every place that then holds
     * nothing at the end (a member that is absent at the end has no place).
     */
    const withoutRoot = (header: Uint8Array, has: number, of: string): Uint8Array => {
        const holdsNothingAtTheEnd = (h: Uint8Array) => 4 + new DataView(h.buffer, h.byteOffset, h.byteLength).getUint32(FIXED + 4 * places(h), true) === h.length;
        let plain = header;
        if (places(plain) === 5) {
            plain = onePlaceLess(plain);
            while (places(plain) > has && holdsNothingAtTheEnd(plain)) plain = onePlaceLess(plain);
        }
        if (places(plain) !== has) throw new Error(`the header of ${of} has ${places(plain)} places without its root, and this form is made from one of ${has}`);
        return plain;
    };
    /** THE ROOT IN THE FILE'S HEADER of a proof: the header's last 32 bytes, by hand. */
    const rootOf = (name: string) => unhex(proves(name).header).subarray(-32);
    /** The file's proofs whose header has four places without its root: `deltaSet` is there, with and without what lies before it. */
    const FOUR = ["header with deltaSet alone", "header with previousDelta and deltaSet", "header with newConsensus, previousDelta and deltaSet"];
    /** One whose header has three: `previousDelta` is its last. */
    const THREE = "the first of nine (the longest path)";
    /** The header of a proof of the file WITHOUT ITS ROOT, taken off by hand (`withoutRoot`), which must then have so many places. */
    const headerOf = (name: string, has: number): Uint8Array => withoutRoot(unhex(proves(name).header), has, `"${name}"`);
    /** The proof `name` over `header` in place of its own, with no block to compare with. */
    const over = (name: string, header: Uint8Array) => checkInclusionProof(changed(name, { header }), idOf(name));

    it("the form made by hand is the node side's own: each of the file's headers with places more is made so from the header it names", () => {
        // (The file's refused bytes have one, two or three places more than the header each was made from, all but
        // the last of them holding nothing; what the last place holds is what follows the old bytes.)
        // (All of them but the one whose place more is in a producer's claim, which has the header's own places as
        // they were: that one is held by its name, above.)
        const withPlacesMore = headers.refused.filter((one) => one.name !== LONGER_CLAIM);
        let made = 0;
        for (const one of withPlacesMore) {
            const [of, bytes] = [unhex(one.of), unhex(one.bytes)];
            const more = places(bytes) - places(of);
            if (more < 1 || more > 3) continue;
            const held = bytes.subarray(of.length + 4 * more);
            let form = of;
            for (let empty = 1; empty < more; ++empty) form = onePlaceMore(form, NOTHING);
            expect(hex(onePlaceMore(form, held)), one.name).toBe(one.bytes);
            ++made;
        }
        expect([made, withPlacesMore.length]).toEqual([headers.refused.length - 1, headers.refused.length - 1]);
        // (And all three numbers of places are among them.)
        expect([...new Set(withPlacesMore.map((one) => places(unhex(one.bytes)) - places(unhex(one.of))))].sort()).toEqual([1, 2, 3]);
    });

    it("a place is taken off by hand as it is put on: the node side's forms of one place more give the header each names, and its header with a root gives its header without", () => {
        const oneMore = headers.refused.filter((one) => places(unhex(one.bytes)) - places(unhex(one.of)) === 1);
        expect(oneMore.length).toBeGreaterThan(0);
        expect(Object.fromEntries(oneMore.map((one) => [one.name, hex(onePlaceLess(unhex(one.bytes)))]))).toEqual(Object.fromEntries(oneMore.map((one) => [one.name, one.of])));
        // (`deploymentRoot-previousDelta` is `previousDelta` with a root: five places, the fourth holding nothing.)
        expect(hex(withoutRoot(unhex(named(headers.deploymentCases, "deploymentRoot-previousDelta").hashed), 3, "the case"))).toBe(named(headers.cases, "previousDelta").hashed);
        // (And the file's header of each proof used below, its root taken off by hand, is that header packed by the record with no root.)
        expect(Object.fromEntries([...FOUR, THREE].map((name) => [name, hex(headerOf(name, name === THREE ? 3 : 4))]))).toEqual(
            Object.fromEntries([...FOUR, THREE].map((name) => [name, hex(rootless(unhex(proves(name).header)))])),
        );
    });

    it("is read, its id is the hash of exactly those bytes, and the proof over it is proven", () => {
        for (const name of FOUR) {
            const one = proves(name);
            const header = onePlaceMore(headerOf(name, 4), rootOf(name));
            const blockId = blockIdByHand(header, one.headerBlockNum);
            const read = readHashedHeader(header);
            expect("proven" in read ? read : { ...read, trxHash: hex(read.trxHash) }, name).toEqual({ blockNum: one.headerBlockNum, blockId, previous: one.headerPrevious, trxHash: one.headerTrxHash });
            const answer = checkInclusionProof(changed(name, { header }), idOf(name), blockId);
            expect(answer.proven ? { blockId: answer.blockId, header: hex(answer.header), leaf: hex(answer.leaf), root: hex(answer.root) } : answer, name).toEqual({ blockId, header: hex(header), leaf: one.leaf, root: one.root });
        }
    });

    it("the record's own packing of that header is those bytes, the member it reads is the 32 bytes, and the header made so by hand is the file's own", () => {
        for (const name of FOUR) {
            const plain = headerOf(name, 4);
            const root = rootOf(name);
            const header = onePlaceMore(plain, root);
            expect(hex(BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(plain), deploymentRoot: root })), name).toBe(hex(header));
            expect(hex(BlockHeaderRecord.decode(header).deploymentRoot ?? NOTHING), name).toBe(hex(root));
            expect(proves(name).header, name).toBe(hex(header));
        }
    });

    it("with `deltaSet` absent before it: the fourth place holds nothing, the fifth the hash, and the proof over it is proven", () => {
        const one = proves(THREE);
        const plain = headerOf(THREE, 3);
        const header = onePlaceMore(onePlaceMore(plain, NOTHING), rootOf(THREE));
        const blockId = blockIdByHand(header, one.headerBlockNum);
        const answer = checkInclusionProof(changed(THREE, { header }), idOf(THREE), blockId);
        expect(answer.proven ? { blockId: answer.blockId, header: hex(answer.header), root: hex(answer.root) } : answer).toEqual({ blockId, header: hex(header), root: one.root });
        expect(hex(BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(plain), deploymentRoot: rootOf(THREE) }))).toBe(hex(header));
        expect(proves(THREE).header).toBe(hex(header));
    });

    /** What the check answers for each of `forms` (a name of FOUR and the header to try): every one in one comparison, so that a run shows all that differ. */
    const answers = (forms: [string, string, Uint8Array][]) => Object.fromEntries(forms.map(([name, what, header]) => [`${name}: ${what}`, over(name, header)]));
    const allRefused = (forms: [string, string, Uint8Array][], why: string) => Object.fromEntries(forms.map(([name, what]) => [`${name}: ${what}`, { proven: false, step: "header", why }]));

    it("a fifth place that is there and holds nothing is refused, after `deltaSet` and after a fourth place that holds nothing too: the header without the member would have a second byte string", () => {
        // (A place the record knows, at the end, that holds nothing: psio's own check refuses the bytes, and the
        // comparison with the record's own packing stands behind it. No reader reads these bytes, one that skips
        // neither: the last of the forms, two empty places more, was the form such a reader took while the record
        // ended at `deltaSet`.)
        const forms = FOUR.map((name): [string, string, Uint8Array] => [name, "a fifth place that holds nothing", onePlaceMore(headerOf(name, 4), NOTHING)]);
        forms.push([THREE, "a fourth and a fifth place that hold nothing", onePlaceMore(onePlaceMore(headerOf(THREE, 3), NOTHING), NOTHING)]);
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
