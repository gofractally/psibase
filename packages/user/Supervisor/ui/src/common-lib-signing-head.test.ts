// @vitest-environment node
// THE SHARED LIBRARY'S READER OF A SIGNING HEAD
// (packages/user/CommonApi/common/packages/common-lib/src/signing-head.ts), held in this package's suite: the
// reader is the format library's, and the shared library's own tests run under plain `node`, which does not load
// that library's TypeScript. It is taken here as a page takes it: from the library's entry `./tapos`.
//
// What a node answers `GET /common/tapos/head` (doc/consensus/claims.md, section 8; gofractally/psibase#3481). THE
// HEADS OF TODAY are the vector file's (read, not copied). THIS FILE'S OWN CASES ARE PACKED HERE, by the format
// library's own writer, from a record this file declares for the case, apart from the reader's own declaration: a
// head that gained a member, and records that are no head. Where a case is a packing with an edit, its title says
// the edit. THE SHARED CASES of a head that gained a member (doc/consensus/vectors/signing-head.json, written on
// the node's side by its own packer, and read by every side's reader) are read at the end, EACH BY ITS NAME.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { readSigningHead } from "@psibase/common-lib/tapos";

import { bool, fixedBytes, i64, optional, record, u8, u32, u64 } from "../../../../../external/psio/js/src/index";

type HeadCase = {
    name: string;
    packed: string;
    headNum: number;
    headTime: string;
    refBlockIndex: number;
    refBlockNum: number;
    refBlockId: string;
    isFinal: boolean;
    claimGasLimit: string;
    claimGasSetup: string;
};
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: HeadCase[] };
const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const headOf = (c: HeadCase) => ({
    headNum: c.headNum,
    headTime: BigInt(c.headTime),
    refBlockIndex: c.refBlockIndex,
    refBlockNum: c.refBlockNum,
    refBlockId: fromHex(c.refBlockId),
    isFinal: c.isFinal,
    claimGasLimit: BigInt(c.claimGasLimit),
    claimGasSetup: BigInt(c.claimGasSetup),
});
/** The file's first head: 390 at 1,800,000,000, which names block 387 by the index 3. */
const PACKED = fromHex(file.signingHead[0].packed);
const HEAD = headOf(file.signingHead[0]);

/** The members of a head of today, in the order the node packs them (`psibase::SigningHead`). */
const today = { headNum: u32, headTime: i64, refBlockIndex: u8, refBlockNum: u32, refBlockId: fixedBytes(32), isFinal: bool, claimGasLimit: u64, claimGasSetup: u64 };
const Today = record("SigningHead", today);
/** A head that gained one member after the eight, as a record gains one: an optional. */
const Grown = record("SigningHead", { ...today, added: optional(u32) });
/** A record with a number after the eight members: four bytes IN ITS FIXED PART, which are the place of nothing. */
const NotOffsets = record("SigningHead", { ...today, more: u32 });
/** The number both hold: its four bytes are 9, 9, 9, 9. */
const NINES = 0x09090909;
/** A head without its last member. */
const Lacking = record("SigningHead", { headNum: u32, headTime: i64, refBlockIndex: u8, refBlockNum: u32, refBlockId: fixedBytes(32), isFinal: bool, claimGasLimit: u64 });
/** A head whose final mark is a number. */
const Marked = record("SigningHead", { ...today, isFinal: u8 });

/** What reading `bytes` threw, as text (the error's name and its words); or that it was read. */
const refusal = (bytes: Uint8Array): string => {
    try {
        readSigningHead(bytes);
    } catch (e) {
        return String(e);
    }
    return "it was read as a head";
};
const NOT_ONE = "Error: not a packed signing head";

describe("a head of today", () => {
    for (const c of file.signingHead)
        it(`the vector file's head is read, every member: ${c.name}`, () => {
            expect(readSigningHead(fromHex(c.packed))).toStrictEqual(headOf(c));
        });
    it("this file's own packing of a head of today is the vector file's bytes", () => {
        expect(Today.encodeChecked(HEAD)).toStrictEqual(PACKED);
    });
});

describe("a head that gained a member, and a record with more in its fixed part that is no member's place", () => {
    it("an added member is present: the head is read, its known members as they are, and nothing of the added one", () => {
        const packed = Grown.encodeChecked({ ...HEAD, added: NINES });
        // One slot more in the fixed part (67 where a head of today says 66); the slot holds the place where the
        // fixed part ends, 67; the member's four bytes come after the fixed part.
        expect(Array.from(packed)).toStrictEqual([67, ...PACKED.subarray(1), 67, 9, 9, 9, 9]);
        expect(readSigningHead(packed)).toStrictEqual(HEAD);
    });
    it("an added member is absent: the packing is a head of today, byte for byte, and is read", () => {
        const packed = Grown.encodeChecked({ ...HEAD, added: null });
        expect(packed).toStrictEqual(PACKED);
        expect(readSigningHead(packed)).toStrictEqual(HEAD);
    });
    it("four bytes more in the fixed part that are not offsets: no head", () => {
        const packed = NotOffsets.encodeChecked({ ...HEAD, more: NINES });
        // The fixed part says 70, and its last four bytes are the number's.
        expect(Array.from(packed)).toStrictEqual([70, ...PACKED.subarray(1), 9, 9, 9, 9]);
        expect(refusal(packed)).toBe(NOT_ONE);
    });
});

describe("bytes that are no head are refused, in the reader's one sentence", () => {
    const rows: [string, Uint8Array][] = [
        ["nothing", new Uint8Array(0)],
        ["a head of today cut one byte short", PACKED.subarray(0, 66)],
        [
            "a head packed without its last member",
            Lacking.encodeChecked({
                headNum: HEAD.headNum,
                headTime: HEAD.headTime,
                refBlockIndex: HEAD.refBlockIndex,
                refBlockNum: HEAD.refBlockNum,
                refBlockId: HEAD.refBlockId,
                isFinal: HEAD.isFinal,
                claimGasLimit: HEAD.claimGasLimit,
            }),
        ],
        ["a fixed part that ends inside the last member (an edit of a head of today: its first byte says 65)", Uint8Array.from([65, ...PACKED.subarray(1)])],
        ["a fixed part that ends beyond the bytes (an edit of a head of today: its first byte says 67)", Uint8Array.from([67, ...PACKED.subarray(1)])],
        ["a final mark that is neither 0 nor 1 (packed as the number 2)", Marked.encodeChecked({ ...HEAD, isFinal: 2 })],
        ["a byte after a head of today that no slot of it leads to (an edit: one byte appended)", Uint8Array.from([...PACKED, 0])],
        ["a byte after the four that are no offsets (an edit: one byte appended)", Uint8Array.from([...NotOffsets.encodeChecked({ ...HEAD, more: NINES }), 0])],
        ["a JSON text, as the head was answered in the form that left", new TextEncoder().encode('{"refBlockIndex":3,"refBlockSuffix":1,"time":"2027-01-15T08:00:00Z"}')],
    ];
    for (const [what, bytes] of rows)
        it(`no head: ${what}`, () => {
            expect(refusal(bytes)).toBe(NOT_ONE);
        });
});

describe("a head that contradicts itself is refused, in words of its own", () => {
    it("an index that does not name its block under its own head", () => {
        // Under the head 390 the index 4 names block 388, and the head says 387.
        expect(refusal(Today.encodeChecked({ ...HEAD, refBlockIndex: 4 }))).toBe("Error: a signing head whose index does not name its block");
    });
    // A block's id begins with its number, most significant byte first: 387 is 00 00 01 83.
    const idBeginning = (...four: number[]) => Uint8Array.from([...four, ...HEAD.refBlockId.subarray(4)]);
    const rows: [string, Uint8Array][] = [
        ["another block's in its last byte (388)", idBeginning(0, 0, 1, 0x84)],
        ["another block's in its first byte", idBeginning(1, 0, 1, 0x83)],
    ];
    for (const [what, refBlockId] of rows)
        it(`an id that does not begin with its block's number: ${what}`, () => {
            expect(refusal(Today.encodeChecked({ ...HEAD, refBlockId }))).toBe("Error: a signing head whose block's id does not begin with its number");
        });
});

// THE SHARED CASES. What each holds is this file's row for its NAME; the cases file's own word for the outcome must
// be the row's, and the names in the file must be the rows' and no other: a case that is added, renamed or turned
// on another side is a failure here until it has a row, and never passes unread.
describe("the shared cases of a head that gained a member, each by its name (doc/consensus/vectors/signing-head.json)", () => {
    type SharedCase = Partial<HeadCase> & { name: string; packed: string; outcome: string };
    const shared = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../doc/consensus/vectors/signing-head.json"), "utf8")) as { cases: SharedCase[] };
    /** The file's one case of that name. */
    const named = (name: string): SharedCase => {
        const found = shared.cases.filter((c) => c.name === name);
        if (found.length !== 1) throw new Error(`the cases file holds ${found.length} case(s) named "${name}"`);
        return found[0];
    };
    const READ = ["an added member is present", "an added member is absent"];
    const REFUSED = ["four bytes more in the fixed part that are not offsets"];

    it("the file's cases are the ones that have a row here, and no other", () => {
        expect(shared.cases.map((c) => c.name).sort()).toStrictEqual([...READ, ...REFUSED].sort());
    });
    for (const name of READ)
        it(`${name}: the file says accepted, and the head is read, its eight members as the case gives them and nothing of the added one`, () => {
            const c = named(name);
            expect(c.outcome).toBe("accepted");
            expect(readSigningHead(fromHex(c.packed))).toStrictEqual(headOf(c as HeadCase));
        });
    for (const name of REFUSED)
        it(`${name}: the file says refused, and the bytes are no head`, () => {
            const c = named(name);
            expect(c.outcome).toBe("refused");
            expect(refusal(fromHex(c.packed))).toBe(NOT_ONE);
        });
});
