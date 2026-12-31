// The packed transaction as the browser host reads and writes it
// (transaction.ts): names and numbers, what is not one, and the outer
// record's one form, against the numbers the Rust types gave
// (transaction.fixture.json) and the transactions of
// doc/consensus/vectors/signed-transaction.json (read, not copied; every
// header and transaction of that file: transaction-vectors.test.ts).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { fromHex, toHex } from "./host";
import fixture from "./transaction.fixture.json";
import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber, actionsOf, claimsOf, madeOf, methodNumber, numbered, packSignedTransaction, packToSign, packTransaction, pushedOf, sentBy, signedOf, transactionOfSigned } from "./transaction";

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
        const packed = packTransaction(sentBy(action.sender, [numbered(action)]));
        const signed = packSignedTransaction(packed, [Uint8Array.of(0xcc, 0xdd)]);
        const [read] = actionsOf(transactionOfSigned(signed));
        expect(read.sender).toBe(0xec95e34669983b00n);
        expect(read.method).toBe(0x826c8b9bc5af4750n);
        expect(packTransaction([read])).toEqual(packed);
    });
    // THE FAULT: a name is numbered another way than the chain's codec numbers it (a capital kept; a number of this host's own).
    it("`numbered`, the one place that numbers an action's names: its two numbers by that codec, the method's whatever capitals it is written with, and its arguments as they are", () => {
        const data = Uint8Array.of(7, 8);
        expect(numbered({ service: "tokens", method: "setTokenConf", data })).toEqual({ service: accountNumber("tokens"), method: methodNumber("settokenconf"), data });
    });
    // THE FAULT: a text that is no name is numbered as something (0; a hash of the text; a sub-account) and goes on to be packed.
    it("`numbered` refuses in words a service that is no account's literal name (a capital; a numbered sub-account; the `#` text of a number; none), and a method that is no name, or none", () => {
        /** What numbering this action is refused with; "numbered": it was not refused. */
        const refused = (service: string, method: string) => {
            try {
                return numbered({ service, method, data: new Uint8Array(0) }) && "numbered";
            } catch (e) {
                return (e as Error).message;
            }
        };
        expect([refused("Tokens", "credit"), refused("tokens+255", "credit"), refused("#aaaaaaaaaaaaa", "credit"), refused("", "credit"), refused("tokens", "no way"), refused("tokens", "")]).toEqual([
            "not an account: Tokens",
            "not an account: tokens+255",
            "not an account: #aaaaaaaaaaaaa",
            "not an account: ",
            "Invalid method name",
            "Missing action method",
        ]);
    });
    // THE FAULT: an action is given another sender than the one signer; or a signer that is no account goes on as 0.
    it("`sentBy` gives every action the signer's one number, and refuses in words a signer that is no account", () => {
        const actions = [numbered({ service: "tokens", method: "credit", data: Uint8Array.of(1) }), numbered({ service: "symbol", method: "buy", data: Uint8Array.of(2) })];
        const refused = (() => {
            try {
                return sentBy("Not An Account", actions) && "sent";
            } catch (e) {
                return (e as Error).message;
            }
        })();
        expect([sentBy("alice", actions), refused]).toEqual([actions.map((a) => ({ sender: accountNumber("alice"), ...a })), "not an account: Not An Account"]);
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
});

// What the maker of transactions answers (packages/user/Supervisor/transaction-maker), as this host reads it. The
// answers are written here with the records of that crate, member for member; that they ARE the crate's bytes is
// held where the module itself answers (maker.test.ts, which needs the built module).
describe("the maker's answers, read strictly", () => {
    const hash = psio.fixedBytes(32);
    const members = { packed: psio.bytes, id: hash, signedHash: hash, sequence: psio.optional(psio.u32) };
    const MadeOrNot = psio.variant({ Made: psio.record("Made", members), Refused: psio.utf8 });
    const SignedOrNot = psio.variant({ Signed: psio.bytes, Refused: psio.utf8 });
    const MADE = { packed: Uint8Array.of(1, 0, 3), id: new Uint8Array(32).fill(0xaa), signedHash: new Uint8Array(32).fill(0xbb), sequence: 9 };

    it("an answer is what it says: a transaction with its sequence or with none, the record to push, or the maker's words", () => {
        expect(madeOf(MadeOrNot.encodeChecked({ type: "Made", value: MADE }))).toEqual({ ok: MADE });
        expect(madeOf(MadeOrNot.encodeChecked({ type: "Made", value: { ...MADE, sequence: null } }))).toEqual({ ok: { ...MADE, sequence: null } });
        expect(madeOf(MadeOrNot.encodeChecked({ type: "Refused", value: "no head to sign for" }))).toEqual({ refused: "no head to sign for" });
        expect(pushedOf(SignedOrNot.encodeChecked({ type: "Signed", value: Uint8Array.of(7, 0, 7) }))).toEqual({ ok: Uint8Array.of(7, 0, 7) });
        expect(pushedOf(SignedOrNot.encodeChecked({ type: "Refused", value: "not one record" }))).toEqual({ refused: "not one record" });
    });

    it("what is read is the reader's own copy: the answer's bytes written over afterwards change nothing that was read", () => {
        const made = MadeOrNot.encodeChecked({ type: "Made", value: MADE });
        const readMade = madeOf(made);
        made.fill(0xee);
        expect(readMade).toEqual({ ok: MADE });
        const signed = SignedOrNot.encodeChecked({ type: "Signed", value: Uint8Array.of(7, 0, 7) });
        const readSigned = pushedOf(signed);
        signed.fill(0xee);
        expect(readSigned).toEqual({ ok: Uint8Array.of(7, 0, 7) });
    });

    it("an answer with a member more than this reader knows is refused, though it reads as one", () => {
        const More = psio.variant({ Made: psio.record("Made", { ...members, more: psio.optional(psio.u32) }), Refused: psio.utf8 });
        // (The member absent: the very bytes of an answer that has no such member, and they are read.)
        expect(madeOf(More.encodeChecked({ type: "Made", value: { ...MADE, more: null } }))).toEqual({ ok: MADE });
        expect(() => madeOf(More.encodeChecked({ type: "Made", value: { ...MADE, more: 5 } }))).toThrow(/^not an answer of the transaction maker in its one form$/);
    });

    it("bytes that are no answer are refused: none, and an alternative there is not", () => {
        expect(() => madeOf(new Uint8Array(0))).toThrow(/^not an answer of the transaction maker$/);
        const third = psio.variant({ Signed: psio.bytes, Refused: psio.utf8, Third: psio.utf8 }).encodeChecked({ type: "Third", value: "x" });
        expect(() => pushedOf(third)).toThrow(/^not an answer of the transaction maker$/);
    });

    it("a claim whose verifier is not the 32 bytes of a hash is packed into no question", () => {
        const claim = (length: number) => [{ verifier: new Uint8Array(length), data: Uint8Array.of(1) }];
        expect(packToSign(Uint8Array.of(1), [], claim(32), null).length).toBeGreaterThan(32);
        for (const length of [31, 33]) expect(() => packToSign(Uint8Array.of(1), [], claim(length), null), `${length} bytes`).toThrow();
    });
});
