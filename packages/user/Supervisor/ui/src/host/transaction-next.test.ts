// THE NEXT FORM of a packed transaction as the browser host reads and writes it (transaction.ts), held to
// doc/consensus/vectors/signed-transaction.json: the file of doc/consensus/claims.md that both nodes' tests and the
// browser library read, written by a generator that packs by itself. Every header and every transaction of it.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { transactionBytes } from "@psibase/common-lib";

import { fromHex, toHex } from "./host";
import { type NextClaim, type NextTapos, type PackedAction, nextActionsOf, nextClaimsOf, nextTaposOf, packNextTransaction, packSignedTransaction, signedOf, transactionOfSigned } from "./transaction";

type HeaderCase = { expiration: string; flags: number; refBlockIndex: number; claimBudget: number; packed: string };
type TransactionCase = { name: string; tapos: Omit<HeaderCase, "packed">; transaction: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as {
    header: HeaderCase[];
    transactions: TransactionCase[];
    signedTransaction: { name: string; transaction: string; proofs: string[]; packed: string }[];
};

const taposOf = (t: Omit<HeaderCase, "packed">): NextTapos => ({ expiration: BigInt(t.expiration), flags: t.flags, refBlockIndex: t.refBlockIndex, claimBudget: t.claimBudget });
/** A 64-bit number from its 8 bytes as they are packed: least significant first. */
const number = (wire: string) => BigInt("0x" + wire.match(/../g)!.reverse().join(""));

const ALICE = number("00000000008f1709");
const TOKENS = number("00000000f46aa61f");
const CREDIT = number("000000000000483b");
const TRANSACT = number("000000b8f5f1d21f");
const LOGIN_SYS = number("000000801be8b212");
const credit: PackedAction = { sender: ALICE, service: TOKENS, method: CREDIT, data: fromHex("00017f80ff") };
// A secp256k1 key, claimed for the code whose id is the empty module's (code-id.json, the first id).
const key: NextClaim = {
    verifier: fromHex("93a44bbb96c75121"),
    data: fromHex("3036301006072a8648ce3d020106052b8104000a03220002207bba70bc66309baa582a6ac120fd52d68026c51f6326f8ccedcbd2c1b7eb82"),
};
// What each case of the file holds beside its header, as the generator builds it (the first is the worked example
// of claims.md). A case this table does not know is red where it is packed.
const HOLDS: Record<string, { actions: PackedAction[]; claims: NextClaim[] }> = {
    "one action, one claim, a recent block": { actions: [credit], claims: [key] },
    "the same transaction on a fork with another block 387": { actions: [credit], claims: [key] },
    "sequenced, an old block": { actions: [credit], claims: [key] },
    "two actions, two claims": {
        actions: [credit, { ...credit, data: new Uint8Array(0) }],
        claims: [key, { verifier: fromHex("191c49b64864b6ba"), data: fromHex("0102") }],
    },
    "no claim": { actions: [credit], claims: [] },
    // Its one action is `loginSys` of transact, with the data of the file's first loginData case (psibase.io, nonce 0x01020304).
    "a sign-in: it names no block": { actions: [{ sender: ALICE, service: TRANSACT, method: LOGIN_SYS, data: fromHex("080000000800000004030201707369626173652e696f") }], claims: [key] },
};

describe("the next form of a packed transaction (doc/consensus/claims.md)", () => {
    it("has the file's 13-byte header, with no heading, before its two offsets", () => {
        for (const c of file.header) {
            const packed = packNextTransaction([], taposOf(c));
            expect(toHex(packed), JSON.stringify(c)).toBe(`15000000${c.packed}1500000015000000`);
            expect(nextTaposOf(packed), JSON.stringify(c)).toEqual(taposOf(c));
        }
    });
    it("packs to the file's bytes: every transaction", () => {
        for (const c of file.transactions) expect(toHex(packNextTransaction(HOLDS[c.name].actions, taposOf(c.tapos), HOLDS[c.name].claims)), c.name).toBe(c.transaction);
    });
    it("is read from the file's bytes: the header, the actions, the claims", () => {
        for (const c of file.transactions) {
            const packed = fromHex(c.transaction);
            expect(nextTaposOf(packed), c.name).toEqual(taposOf(c.tapos));
            expect(nextActionsOf(packed), c.name).toEqual(HOLDS[c.name].actions);
            expect(nextClaimsOf(packed), c.name).toEqual(HOLDS[c.name].claims);
        }
    });
    it("is refused when the bytes are not one in its one form; the present form's are not", () => {
        const tx = fromHex(file.transactions[0].transaction);
        const u32 = (n: number) => Uint8Array.of(n & 0xff, (n >> 8) & 0xff, (n >> 16) & 0xff, n >>> 24);
        const notOne: Record<string, Uint8Array> = {
            nothing: new Uint8Array(0),
            "cut inside its fixed part": tx.subarray(0, 20),
            "cut inside its action": tx.subarray(0, 40),
            // The present form: a 15-byte header (4 bytes of the named block's id, no budget), so a fixed part of 23.
            "the present form": Uint8Array.from([...u32(23), ...tx.subarray(4, 12), 1, 2, 3, 4, ...tx.subarray(12, 15), ...u32(23), ...u32(64), ...tx.subarray(25)]),
            // A fixed part of 25: the three members, then 4 bytes of a member this reader does not know (a record may grow at its end).
            "a member this reader does not know": Uint8Array.from([...u32(25), ...tx.subarray(4, 17), ...u32(25), ...u32(66), ...u32(0), ...tx.subarray(25)]),
            // The same members, found by the same offsets, with one byte nobody reads between the fixed part and the actions.
            "a spare byte before the actions": Uint8Array.from([...tx.subarray(0, 17), ...u32(22), ...u32(63), 0xee, ...tx.subarray(25)]),
        };
        for (const [what, packed] of Object.entries(notOne)) expect(() => nextActionsOf(packed), what).toThrow(/not a packed transaction/);
    });
    it("refuses flags with a bit the chain refuses, written or read", () => {
        expect(() => packNextTransaction([], { expiration: 0n, flags: 4, refBlockIndex: 0, claimBudget: 0 })).toThrow(/flags/);
        expect(() => nextTaposOf(fromHex(`15000000${"00".repeat(8)}0400000000${"15000000".repeat(2)}`))).toThrow(/flags/);
    });
    it("does not pack a claim whose verifier is not 8 bytes", () => {
        expect(() => packNextTransaction([], undefined, [{ verifier: Uint8Array.of(1, 2, 3, 4, 5, 6, 7), data: new Uint8Array(0) }])).toThrow(/a claim's verifier is 8 bytes/);
    });
    it("rides in a signed transaction as it is: the outer record is unchanged and does not look inside", () => {
        for (const c of file.transactions) expect(toHex(transactionOfSigned(packSignedTransaction(fromHex(c.transaction), [Uint8Array.of(0xcc, 0xdd)]))), c.name).toBe(c.transaction);
    });
    it("the browser library's outer record is this host's, byte for byte: no proof, one, two, an empty proof", () => {
        // (The library packs by itself, for a page that has only it; this host packs through psio.)
        const tx = fromHex(file.transactions[0].transaction);
        const proofSets: Record<string, Uint8Array[]> = {
            "no proof": [],
            "one proof": [Uint8Array.of(0xcc, 0xdd)],
            "two proofs": [Uint8Array.of(0xcc, 0xdd), Uint8Array.of(1, 2, 3)],
            "an empty proof": [new Uint8Array(0)],
            "an empty proof between two": [Uint8Array.of(7), new Uint8Array(0), Uint8Array.of(8, 9)],
        };
        for (const [what, proofs] of Object.entries(proofSets)) expect(toHex(transactionBytes.packSignedTransaction(tx, proofs)), what).toBe(toHex(packSignedTransaction(tx, proofs)));
    });
    it("the outer record as this host packs it and reads it is the file's: every case of its list (no proof, one, two, an empty one, an empty one before another)", () => {
        for (const c of file.signedTransaction) {
            expect(toHex(packSignedTransaction(fromHex(c.transaction), c.proofs.map(fromHex))), c.name).toBe(c.packed);
            const read = signedOf(fromHex(c.packed));
            expect([toHex(read.transaction), read.proofs.map(toHex)], c.name).toEqual([c.transaction, c.proofs]);
        }
    });
});
