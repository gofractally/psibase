// A packed transaction as the browser host reads and writes it (transaction.ts), held to
// doc/consensus/vectors/signed-transaction.json: the file of doc/consensus/claims.md that both nodes' tests and the
// browser library read, written by a generator that packs by itself. Every header and every transaction of it, and
// every shape of a claim it holds: `claim` (packed and read), `refused` (no reader takes it) and `takenLonger` (a
// node takes it; this reader, which reads what a key is asked to sign, does not).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { transactionBytes } from "@psibase/common-lib";

import { fromHex, toHex } from "./host";
import { type PackedAction, type PackedClaim, type Tapos, actionsOf, claimsOf, packSignedTransaction, packTransaction, signedOf, taposOf, transactionOfSigned } from "./transaction";

type HeaderCase = { expiration: string; flags: number; refBlockIndex: number; claimBudget: number; packed: string };
type TransactionCase = { name: string; tapos: Omit<HeaderCase, "packed">; transaction: string };
/** A claim by itself: the hash of its code, its bytes, and the two packed in the plain form. */
type ClaimCase = { name: string; verifier: string; rawData: string; packed: string };
/** A claim with a longer fixed part, which a node takes: what it reads there, the bytes it drops, the same claim in the plain form, and a transaction that holds the longer one. */
type LongerCase = ClaimCase & { dropped: string; plain: string; transaction: string };
/** A transaction with a claim no reader takes, and the signed transaction that carries it. */
type RefusedCase = { name: string; transaction: string; proofs: string[]; packed: string; why: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as {
    header: HeaderCase[];
    claim: ClaimCase[];
    takenLonger: LongerCase[];
    transactions: TransactionCase[];
    signedTransaction: { name: string; transaction: string; proofs: string[]; packed: string }[];
    refused: RefusedCase[];
};
/** The case of a list that has this name; a name the file does not hold is red here. */
const named = <T extends { name: string }>(cases: T[], name: string): T => {
    const one = cases.find((c) => c.name === name);
    if (!one) throw new Error(`the file holds no case named "${name}"`);
    return one;
};

const headerOf = (t: Omit<HeaderCase, "packed">): Tapos => ({ expiration: BigInt(t.expiration), flags: t.flags, refBlockIndex: t.refBlockIndex, claimBudget: t.claimBudget });
/** A 64-bit number from its bytes as they are packed: least significant first. */
const number = (wire: string) => BigInt("0x" + wire.match(/../g)!.reverse().join(""));

const ALICE = number("00000000008f1709");
const TOKENS = number("00000000f46aa61f");
const CREDIT = number("000000000000483b");
const TRANSACT = number("000000b8f5f1d21f");
const LOGIN_SYS = number("000000801be8b212");
const credit: PackedAction = { sender: ALICE, service: TOKENS, method: CREDIT, data: fromHex("00017f80ff") };
/** A claim of the file's `claim` as this host holds one: the hash of its code, all 32 bytes, and its bytes. */
const claimOf = (c: ClaimCase): PackedClaim => ({ verifier: fromHex(c.verifier), data: fromHex(c.rawData) });
// A secp256k1 key's claim: the hash of the code that checks it, and the key.
const KEYS_CLAIM = named(file.claim, "a key's claim");
const key: PackedClaim = claimOf(KEYS_CLAIM);
// What each case of the file holds beside its header, as the generator builds it (the first is the worked example
// of claims.md). A case this table does not know is red where it is packed.
const HOLDS: Record<string, { actions: PackedAction[]; claims: PackedClaim[] }> = {
    "one action, one claim, a recent block": { actions: [credit], claims: [key] },
    "the same transaction on a fork with another block 387": { actions: [credit], claims: [key] },
    "sequenced, an old block": { actions: [credit], claims: [key] },
    "two actions, two claims": {
        actions: [credit, { ...credit, data: new Uint8Array(0) }],
        // (The second claim names the code of the file's claim "no rawData", and carries two bytes.)
        claims: [key, { ...claimOf(named(file.claim, "no rawData")), data: fromHex("0102") }],
    },
    "no claim": { actions: [credit], claims: [] },
    // Its one action is `loginSys` of transact, with the data of the file's first loginData case (psibase.io, nonce 0x01020304).
    "a sign-in: it names no block": { actions: [{ sender: ALICE, service: TRANSACT, method: LOGIN_SYS, data: fromHex("080000000800000004030201707369626173652e696f") }], claims: [key] },
};

describe("a packed transaction (doc/consensus/claims.md)", () => {
    it("has the file's 13-byte header, with no heading, before its two offsets", () => {
        for (const c of file.header) {
            const packed = packTransaction([], headerOf(c));
            expect(toHex(packed), JSON.stringify(c)).toBe(`15000000${c.packed}1500000015000000`);
            expect(taposOf(packed), JSON.stringify(c)).toEqual(headerOf(c));
        }
    });
    it("packs to the file's bytes: every transaction", () => {
        for (const c of file.transactions) expect(toHex(packTransaction(HOLDS[c.name].actions, headerOf(c.tapos), HOLDS[c.name].claims)), c.name).toBe(c.transaction);
    });
    it("is read from the file's bytes: the header, the actions, the claims", () => {
        for (const c of file.transactions) {
            const packed = fromHex(c.transaction);
            expect(taposOf(packed), c.name).toEqual(headerOf(c.tapos));
            expect(actionsOf(packed), c.name).toEqual(HOLDS[c.name].actions);
            expect(claimsOf(packed), c.name).toEqual(HOLDS[c.name].claims);
        }
    });
    it("is refused when the bytes are not one in its one form; the form that left is not", () => {
        const tx = fromHex(file.transactions[0].transaction);
        const u32 = (n: number) => Uint8Array.of(n & 0xff, (n >> 8) & 0xff, (n >> 16) & 0xff, n >>> 24);
        const notOne: Record<string, Uint8Array> = {
            nothing: new Uint8Array(0),
            "cut inside its fixed part": tx.subarray(0, 20),
            "cut inside its action": tx.subarray(0, 40),
            // The form that left: a 15-byte header (4 bytes of the named block's id, no budget), so a fixed part of 23.
            "the form that left": Uint8Array.from([...u32(23), ...tx.subarray(4, 12), 1, 2, 3, 4, ...tx.subarray(12, 15), ...u32(23), ...u32(64), ...tx.subarray(25)]),
            // A fixed part of 25: the three members, then 4 bytes of a member this reader does not know (a record may grow at its end).
            "a member this reader does not know": Uint8Array.from([...u32(25), ...tx.subarray(4, 17), ...u32(25), ...u32(66), ...u32(0), ...tx.subarray(25)]),
            // The same members, found by the same offsets, with one byte nobody reads between the fixed part and the actions.
            "a spare byte before the actions": Uint8Array.from([...tx.subarray(0, 17), ...u32(22), ...u32(63), 0xee, ...tx.subarray(25)]),
        };
        for (const [what, packed] of Object.entries(notOne)) expect(() => actionsOf(packed), what).toThrow(/not a packed transaction/);
    });
});

// ---- a claim alone, and what this reader does with each shape of one ----
//
// The file's shaped cases are made of ONE transaction: the header and the action of its first case, then the claims.
// With one claim, the claim's own bytes are the last of the transaction, after the 4-byte place of the one member of
// the list. THIS READER IS A SIGNER'S SIDE: what it reads is what a key is asked to sign, so it takes the plain form
// only, which is the one form `packTransaction` writes.
describe("a claim names its code by the 32 bytes of that code's hash (the file's `claim`, `refused`, `takenLonger`)", () => {
    const FIRST = named(file.transactions, "one action, one claim, a recent block");
    const shaped = headerOf(FIRST.tapos);
    /** The shaped transaction up to its one claim's own bytes. */
    const BEFORE_THE_CLAIM = FIRST.transaction.slice(0, -KEYS_CLAIM.packed.length);
    /** What this reader says of bytes that are no transaction at all, and of bytes that are read but are not what it would write. */
    const NOT_ONE = /^not a packed transaction$/;
    const NOT_PLAIN = /^not a packed transaction in its one form$/;

    it("A CLAIM PACKS TO THE FILE'S BYTES AND IS READ BACK FROM THEM, its verifier all 32 bytes; every case of `claim` (a hash whose first eight bytes are zero and the 32 zero bytes are two of them: both are packed and read as they stand)", () => {
        for (const c of file.claim) {
            const packed = toHex(packTransaction([credit], shaped, [claimOf(c)]));
            expect(packed, c.name).toBe(BEFORE_THE_CLAIM + c.packed);
            expect(claimsOf(fromHex(packed)).map((read) => [toHex(read.verifier), toHex(read.data)]), c.name).toEqual([[c.verifier, c.rawData]]);
        }
    });
    it("THE PACKER WRITES NO VERIFIER THAT IS NOT 32 BYTES: the first eight of a hash (the form that left), one byte short, one more, none, and what is no bytes", () => {
        const whole = fromHex(KEYS_CLAIM.verifier);
        const notAHash: unknown[] = [whole.subarray(0, 8), whole.subarray(0, 31), Uint8Array.of(...whole, 0), new Uint8Array(0), 0x2151c796bb4ba493n, KEYS_CLAIM.verifier, undefined];
        for (const verifier of notAHash)
            expect(() => packTransaction([credit], shaped, [{ ...key, verifier } as PackedClaim]), String(verifier)).toThrow(/^a claim's verifier is the 32 bytes of its code's hash$/);
    });
    it("A TRANSACTION WITH A CLAIM NO READER TAKES IS REFUSED, the form before the whole hash among them: every case of `refused`; the outer record that carried it is read, and does not look inside", () => {
        for (const c of file.refused) {
            const packed = fromHex(c.transaction);
            expect(() => claimsOf(packed), c.name).toThrow(NOT_ONE);
            expect(() => actionsOf(packed), c.name).toThrow(NOT_ONE);
            expect(() => taposOf(packed), c.name).toThrow(NOT_ONE);
            const outer = signedOf(fromHex(c.packed));
            expect([toHex(outer.transaction), outer.proofs.map(toHex)], c.name).toEqual([c.transaction, c.proofs]);
        }
    });
    it("A CLAIM WITH A LONGER FIXED PART, WHICH A NODE TAKES, IS REFUSED HERE, and the same claim in the plain form is taken: every case of `takenLonger`", () => {
        for (const c of file.takenLonger) {
            // (The case is of one claim, the last bytes of its transaction; the rest of it is the shaped transaction's.)
            const longer = fromHex(c.transaction);
            expect(() => claimsOf(longer), c.name).toThrow(NOT_PLAIN);
            expect(() => actionsOf(longer), c.name).toThrow(NOT_PLAIN);
            expect(() => taposOf(longer), c.name).toThrow(NOT_PLAIN);
            // The claim a node reads there, in the plain form: the same transaction but for the claim's own bytes.
            const plain = toHex(packTransaction([credit], shaped, [claimOf(c)]));
            expect(plain, c.name).toBe(BEFORE_THE_CLAIM + c.plain);
            expect(claimsOf(fromHex(plain)).map((read) => [toHex(read.verifier), toHex(read.data)]), c.name).toEqual([[c.verifier, c.rawData]]);
        }
    });
});

describe("a packed transaction's flags, and the signed transaction that carries it", () => {
    it("refuses flags with a bit the chain refuses, written or read", () => {
        expect(() => packTransaction([], { expiration: 0n, flags: 4, refBlockIndex: 0, claimBudget: 0 })).toThrow(/flags/);
        expect(() => taposOf(fromHex(`15000000${"00".repeat(8)}0400000000${"15000000".repeat(2)}`))).toThrow(/flags/);
    });
    it("rides in a signed transaction as it is: the outer record does not look inside", () => {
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
