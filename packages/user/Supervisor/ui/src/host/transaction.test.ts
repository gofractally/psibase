// The packed transaction as the browser host reads and writes it
// (transaction.ts), against bytes the Rust types packed.
import { describe, expect, it } from "vitest";

import { fromHex, toHex } from "./host";
import fixture from "./transaction.fixture.json";
import { NO_ARGUMENTS, accountNumber, actionsOf, methodNumber, packSignedTransaction, packTransaction, transactionOfSigned, transferOf } from "./transaction";

const n = (name: string) => accountNumber(name)!;

describe("a packed transaction", () => {
    it("names accounts and methods by the chain's numbers", () => {
        for (const [name, number] of Object.entries(fixture.accounts)) expect(accountNumber(name)).toBe(BigInt(number));
        for (const [name, number] of Object.entries(fixture.methods)) expect(methodNumber(name)).toBe(BigInt(number));
        for (const name of ["", "Alice", "a/b", "x".repeat(11), "-a", "a-", "a--b"]) expect(accountNumber(name)).toBeUndefined();
    });
    it("is read from the bytes the Rust types packed: every action, in order", () => {
        const actions = actionsOf(fromHex(fixture.tx));
        expect(actions.map((a) => [a.sender, a.service, a.method])).toEqual([
            [n("alice"), n("tokens2"), methodNumber("transfer")],
            [n("alice"), n("vserver"), methodNumber("refresh_res")],
            [n("alice"), n("symbol"), methodNumber("create")],
        ]);
        expect(toHex(actions[0].data)).toBe(fixture.transfer);
        expect(toHex(actions[1].data)).toBe(fixture.unit);
        expect([...actions[2].data]).toEqual([9, 8, 7]);
    });
    it("is packed to the same bytes as the Rust types pack (no claims)", () => {
        expect(toHex(packTransaction([{ sender: "alice", service: "tokens2", method: "burn", data: new Uint8Array(0) }]))).toBe(fixture.tx_min);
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
    it("no arguments are the one byte the Rust side packs", () => {
        expect(toHex(NO_ARGUMENTS)).toBe(fixture.unit);
    });
});

describe("tokens2's transfer arguments", () => {
    it("are read from the bytes the Rust types packed", () => {
        expect(transferOf(fromHex(fixture.transfer))).toEqual({
            token: 1,
            from: { trustee: n("alice"), beneficiary: n("alice"), kind: 0, tag: "" },
            to: { trustee: n("vserver"), beneficiary: n("alice"), kind: 2, tag: "" },
            amount: 801n,
            memo: "Refilling resource buffer",
            data: new Uint8Array(0),
            requireAck: false,
        });
        expect(transferOf(fromHex(fixture.transfer_big))).toMatchObject({ amount: 2n ** 64n - 2n, memo: "", from: { trustee: n("bob-2") } });
        expect(transferOf(fromHex(fixture.transfer_data))).toMatchObject({
            to: { kind: 16, tag: "00112233445566778899aabbccddeeff" },
            data: Uint8Array.of(1, 2),
            requireAck: true,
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
