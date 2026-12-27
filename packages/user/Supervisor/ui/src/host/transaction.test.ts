// The packed transaction as the browser host reads and writes it
// (transaction.ts): names and numbers, what is not one, the outer record's
// one form, and the arguments it reads, against bytes the Rust types packed
// (transaction.fixture.json: numbers and arguments) and the transactions of
// doc/consensus/vectors/signed-transaction.json (read, not copied; every
// header and transaction of that file: transaction-vectors.test.ts).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { fromHex, toHex } from "./host";
import fixture from "./transaction.fixture.json";
import * as psio from "../../../../../../external/psio/js/src/index";
import { NO_ARGUMENTS, accountNumber, actionsOf, claimsOf, methodNumber, packSignedTransaction, packTransaction, signedOf, transactionOfSigned, transferOf } from "./transaction";

const n = (name: string) => accountNumber(name)!;
/** A transaction of the vector file, and the same in a signed transaction with one proof. */
const ONE_PROOF = (
    JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as {
        signedTransaction: { name: string; transaction: string; proofs: string[]; packed: string }[];
    }
).signedTransaction.find((c) => c.name === "one proof of 64 bytes")!;
const TX = ONE_PROOF.transaction;
const SIGNED = ONE_PROOF.packed;

describe("a packed transaction", () => {
    it("names accounts and methods by the chain's numbers", () => {
        for (const [name, number] of Object.entries(fixture.accounts)) expect(accountNumber(name)).toBe(BigInt(number));
        for (const [name, number] of Object.entries(fixture.methods)) expect(methodNumber(name)).toBe(BigInt(number));
        for (const name of ["", "Alice", "a/b", "x".repeat(25), "-a", "a-", "a--b"]) expect(accountNumber(name)).toBeUndefined();
    });
    it("preserves tagged account and method IDs together in a packed signed transaction", () => {
        const action = { sender: "abcdefghijklmnopqrstuvwx", service: "tokens", method: "x".repeat(256), data: Uint8Array.of(7) };
        const packed = packTransaction([action]);
        const signed = packSignedTransaction(packed, [Uint8Array.of(0xcc, 0xdd)]);
        const [read] = actionsOf(transactionOfSigned(signed));
        expect(read.data.buffer).toBe(signed.buffer);
        expect(read.sender).toBe(0xec95e34669983b00n);
        expect(read.method).toBe(0x826c8b9bc5af4750n);
        expect(packTransaction([read])).toEqual(packed);
    });
    it("is refused when the bytes are not one: cut short past its last member, or a signed transaction", () => {
        const tx = fromHex(TX);
        // Its last member is its one claim's bytes; the cut goes past them, into the claim's fixed part. (Cut INSIDE
        // them it would be another transaction, with a shorter claim: the last member ends where the bytes end.)
        const notOne: Record<string, Uint8Array> = {
            "cut into its claim's fixed part": tx.subarray(0, tx.length - claimsOf(tx)[0].data.length - 3),
            "a signed transaction": fromHex(SIGNED),
        };
        for (const [what, bytes] of Object.entries(notOne)) expect(() => actionsOf(bytes), what).toThrow(/not a packed transaction/);
    });
    it("and a transaction is not a signed transaction", () => {
        expect(() => transactionOfSigned(fromHex(TX))).toThrow(/not a packed signed transaction/);
    });
    it("a signed transaction is refused when it carries SUBJECTIVE DATA, whatever it holds (even an empty list)", () => {
        const tx = fromHex(TX);
        const proofs = ONE_PROOF.proofs.map(fromHex);
        // The same record as transaction.ts reads, written here with the member this host never packs.
        const Written = psio.record("SignedTransaction", { transaction: psio.bytes, proofs: psio.list(psio.bytes), subjectiveData: psio.optional(psio.list(psio.bytes)) });
        // (Absent: the very bytes `packSignedTransaction` gives, and they are read.)
        expect(toHex(Written.encodeChecked({ transaction: tx, proofs, subjectiveData: null }))).toBe(SIGNED);
        expect(signedOf(fromHex(SIGNED)).proofs).toEqual(proofs);
        for (const subjectiveData of [[Uint8Array.of(7)], [new Uint8Array(0)], []]) {
            const bytes = Written.encodeChecked({ transaction: tx, proofs, subjectiveData });
            expect(() => signedOf(bytes)).toThrow("a signed transaction with subjective data");
            expect(() => transactionOfSigned(bytes)).toThrow("a signed transaction with subjective data");
        }
    });
    it("a signed transaction is refused when its OUTER RECORD is not in its one form: a slot for the absent member, an unknown member, spare bytes", () => {
        // The canonical bytes: [u32 the fixed part's size = 8][offset of the transaction][offset of the proofs][the two members].
        const signed = fromHex(SIGNED);
        const u32 = (v: number) => {
            const out = new Uint8Array(4);
            new DataView(out.buffer).setUint32(0, v, true);
            return out;
        };
        const at = (offset: number) => new DataView(signed.buffer, signed.byteOffset).getUint32(offset, true);
        const cat = (...parts: Uint8Array[]) => Uint8Array.from(parts.flatMap((part) => [...part]));
        const members = signed.subarray(12);
        expect(at(0)).toBe(8);
        const end = (fixed: number) => fixed + members.length;
        const notOne: [string, Uint8Array][] = [
            // A third slot that says "absent" in each way a writer might: the trailing absent member is never written.
            ["a slot for the absent member, zero", cat(u32(12), u32(at(4) + 4), u32(at(8) + 4), u32(0), members)],
            ["a slot for the absent member, one", cat(u32(12), u32(at(4) + 4), u32(at(8) + 4), u32(1), members)],
            ["a slot for the absent member, at the end", cat(u32(12), u32(at(4) + 4), u32(at(8) + 4), u32(end(12)), members)],
            ["a slot for the absent member, a zero byte", cat(u32(12), u32(at(4) + 4), u32(at(8) + 4), u32(end(12)), members, Uint8Array.of(0))],
            // A member this reader does not know, after an absent one.
            ["an unknown member, empty", cat(u32(16), u32(at(4) + 8), u32(at(8) + 8), u32(end(16)), u32(end(16)), members)],
            ["an unknown member, with bytes", cat(u32(16), u32(at(4) + 8), u32(at(8) + 8), u32(end(16)), u32(end(16)), members, Uint8Array.of(0xbe, 0xef))],
            // Bytes between the fixed part and the first member.
            ["spare bytes before the members", cat(u32(8), u32(at(4) + 4), u32(at(8) + 4), u32(0xdeadbeef), members)],
        ];
        for (const [what, bytes] of notOne) expect(() => signedOf(bytes), what).toThrow(/not a packed signed transaction/);
        // (Bytes after the last member are not spare: the last member ends where the bytes end, so they are
        // another proof list, and what is read is what is there. The door compares it with what was checked.)
        expect(signedOf(cat(signed, Uint8Array.of(0))).proofs).not.toEqual(signedOf(signed).proofs);
        // And bytes between the two members are the transaction's own, which is read strictly in its turn.
        const inside = cat(u32(8), u32(at(4)), u32(at(8) + 2), signed.subarray(12, 4 + at(8)), Uint8Array.of(0xee, 0xee), signed.subarray(4 + at(8)));
        expect(toHex(signedOf(inside).transaction)).toBe(TX + "eeee");
    });
    it("no arguments are the one byte the Rust side packs", () => {
        expect(toHex(NO_ARGUMENTS)).toBe(fixture.unit);
    });
});

describe("tokens's transfer arguments", () => {
    it("are read from the bytes the Rust types packed", () => {
        expect(transferOf(fromHex(fixture.transfer))).toEqual({
            token: 1,
            from: { trustee: n("alice"), beneficiary: n("alice"), kind: 0, tag: 0n },
            to: { trustee: n("vserver"), beneficiary: n("alice"), kind: 31, tag: 0n },
            amount: 801n,
            memo: "Refilling resource buffer",
            data: new Uint8Array(0),
            flags: 0,
            terms: 0,
        });
        expect(transferOf(fromHex(fixture.transfer_big))).toMatchObject({ amount: 2n ** 64n - 2n, memo: "", from: { trustee: n("bob-2") } });
        expect(transferOf(fromHex(fixture.transfer_data))).toMatchObject({
            to: { kind: 16, tag: 0x0011223344556677n },
            data: Uint8Array.of(1, 2),
            flags: 1,
            memo: "m",
        });
    });
    it("are refused when they are not exactly those: cut short, other bytes", () => {
        const t = fromHex(fixture.transfer);
        expect(transferOf(t.subarray(0, t.length - 1))).toBeUndefined();
        // (A byte more is another transfer, one that carries data: the last member ends where the bytes end.)
        expect(transferOf(Uint8Array.from([...t, 0]))?.data).toEqual(Uint8Array.of(0));
        expect(transferOf(t.subarray(0, 30))).toBeUndefined();
        expect(transferOf(new Uint8Array(0))).toBeUndefined();
        expect(transferOf(Uint8Array.of(0))).toBeUndefined();
        expect(transferOf(fromHex(TX))).toBeUndefined();
    });
});
