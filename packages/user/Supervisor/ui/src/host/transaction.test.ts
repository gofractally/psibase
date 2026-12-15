// The packed transaction as the browser host reads and writes it
// (transaction.ts), against bytes the Rust types packed.
import { describe, expect, it } from "vitest";

import { fromHex, toHex } from "./host";
import fixture from "./transaction.fixture.json";
import * as psio from "../../../../../../external/psio/js/src/index";
import { NO_ARGUMENTS, accountNumber, actionsOf, methodNumber, packSignedTransaction, packTransaction, signedOf, transactionOfSigned, transferOf } from "./transaction";

const n = (name: string) => accountNumber(name)!;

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
        expect(read.sender).toBe(0x866c01c5bde3a700n);
        expect(read.method).toBe(0x9211fa51b4e6693an);
        expect(packTransaction([read])).toEqual(packed);
    });
    it("is read from the bytes the Rust types packed: every action, in order", () => {
        const actions = actionsOf(fromHex(fixture.tx));
        expect(actions.map((a) => [a.sender, a.service, a.method])).toEqual([
            [n("alice"), n("tokens"), methodNumber("transfer")],
            [n("alice"), n("vserver"), methodNumber("refresh_res")],
            [n("alice"), n("symbol"), methodNumber("create")],
        ]);
        expect(toHex(actions[0].data)).toBe(fixture.transfer);
        expect(toHex(actions[1].data)).toBe(fixture.unit);
        expect([...actions[2].data]).toEqual([9, 8, 7]);
    });
    it("is packed to the same bytes as the Rust types pack (no claims)", () => {
        expect(toHex(packTransaction([{ sender: "alice", service: "tokens", method: "burn", data: new Uint8Array(0) }]))).toBe(fixture.tx_min);
        // And with a tapos, what it packs is read back as the same actions.
        const actions = actionsOf(fromHex(fixture.tx));
        const again = packTransaction(actions, { expiration: 1_800_000_000n, refBlockSuffix: 7, flags: 0, refBlockIndex: 3 });
        expect(actionsOf(again)).toEqual(actions);
    });
    it("is found inside a packed signed transaction: the bytes that were hashed", () => {
        expect(toHex(transactionOfSigned(fromHex(fixture.signed)))).toBe(fixture.tx);
        expect(toHex(packSignedTransaction(fromHex(fixture.tx), [Uint8Array.of(0xcc, 0xdd)]))).toBe(fixture.signed);
    });
    it("is refused when the bytes are not one: cut short, or something else", () => {
        const tx = fromHex(fixture.tx);
        expect(() => actionsOf(tx.subarray(0, tx.length - 3))).toThrow();
        expect(() => actionsOf(tx.subarray(0, 40))).toThrow();
        // (A byte more is another transaction, not this one misread: the last member ends where the bytes end.)
        expect(actionsOf(Uint8Array.from([...tx, 0]))).toEqual(actionsOf(tx));
        expect(() => actionsOf(new Uint8Array(0))).toThrow();
        expect(() => actionsOf(fromHex(fixture.signed))).toThrow();
        expect(() => transactionOfSigned(tx)).toThrow();
    });
    it("a signed transaction is refused when it carries SUBJECTIVE DATA, whatever it holds (even an empty list)", () => {
        const tx = fromHex(fixture.tx);
        const proofs = [Uint8Array.of(0xcc, 0xdd)];
        // The same record as transaction.ts reads, written here with the member this host never packs.
        const Written = psio.record("SignedTransaction", { transaction: psio.bytes, proofs: psio.list(psio.bytes), subjectiveData: psio.optional(psio.list(psio.bytes)) });
        // (Absent: the very bytes `packSignedTransaction` gives, and they are read.)
        expect(toHex(Written.encodeChecked({ transaction: tx, proofs, subjectiveData: null }))).toBe(fixture.signed);
        expect(signedOf(fromHex(fixture.signed)).proofs).toEqual(proofs);
        for (const subjectiveData of [[Uint8Array.of(7)], [new Uint8Array(0)], []]) {
            const bytes = Written.encodeChecked({ transaction: tx, proofs, subjectiveData });
            expect(() => signedOf(bytes)).toThrow("a signed transaction with subjective data");
            expect(() => transactionOfSigned(bytes)).toThrow("a signed transaction with subjective data");
        }
    });
    it("a signed transaction is refused when its OUTER RECORD is not in its one form: a slot for the absent member, an unknown member, spare bytes", () => {
        // The canonical bytes: [u32 the fixed part's size = 8][offset of the transaction][offset of the proofs][the two members].
        const signed = fromHex(fixture.signed);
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
        expect(toHex(signedOf(inside).transaction)).toBe(fixture.tx + "eeee");
    });
    it("no arguments are the one byte the Rust side packs", () => {
        expect(toHex(NO_ARGUMENTS)).toBe(fixture.unit);
    });
});

describe("tokens's transfer arguments", () => {
    it("are read from the bytes the Rust types packed", () => {
        expect(transferOf(fromHex(fixture.transfer))).toEqual({
            token: 1,
            from: { trustee: n("alice"), beneficiary: n("alice"), kind: 0, tag: "" },
            to: { trustee: n("vserver"), beneficiary: n("alice"), kind: 31, tag: "" },
            amount: 801n,
            memo: "Refilling resource buffer",
            data: new Uint8Array(0),
            flags: 0,
            terms: 0,
        });
        expect(transferOf(fromHex(fixture.transfer_big))).toMatchObject({ amount: 2n ** 64n - 2n, memo: "", from: { trustee: n("bob-2") } });
        expect(transferOf(fromHex(fixture.transfer_data))).toMatchObject({
            to: { kind: 16, tag: "00112233445566778899aabbccddeeff" },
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
        expect(transferOf(fromHex(fixture.tx))).toBeUndefined();
    });
});
