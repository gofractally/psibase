// @vitest-environment node
// THE SHARED LIBRARY'S READER OF A SIGNING HEAD
// (packages/user/CommonApi/common/packages/common-lib/src/signing-head.ts), held in this package's suite: the
// reader is the format library's, and the shared library's own tests run under plain `node`, which does not load
// that library's TypeScript. It is taken here as a page takes it: from the library's entry `./tapos`.
//
// What a node answers `GET /common/tapos/head` (doc/consensus/claims.md, section 8; gofractally/psibase#3481). THE
// HEADS OF TODAY are the vector file's (read, not copied). EVERY OTHER CASE IS PACKED HERE, by the format library's
// own writer, from a record this file declares for the case, apart from the reader's own declaration: a head that
// gained a member, and records that are no head. Where a case is a packing with an edit, its title says the edit.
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
