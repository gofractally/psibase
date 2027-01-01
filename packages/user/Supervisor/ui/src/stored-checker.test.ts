// A RECORD'S CHECKER AS A CLAIM'S VERIFIER (./stored-checker.ts; gofractally/psibase#3275), held to the checkers the
// service's own answers carry: packages/system/AuthSig/test/vectors/record-pql.json (read, not copied), read with the
// record's one reader (the Vault page's, packages/user/Vault/ui/src/auth-record.ts, whose own cases are beside it).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { keysOf, recordOf } from "../../../Vault/ui/src/auth-record";
import { storedChecker } from "./stored-checker";

type Case = { account: string; record: null | { owner: { checker: string } }; answer: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[] };
const the = (account: string) => file.cases.find((c) => c.account === account)!;

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));

describe("a record's checker as a claim's verifier (./stored-checker.ts)", () => {
    it("is the 32 bytes the record answered, in order", () => {
        for (const account of ["alice", "carol", "dave", "erin"]) for (const one of keysOf(recordOf(bytesOf(the(account).answer))!)) expect(hex(storedChecker(one.checker)!), account).toBe(hex(one.checker));
    });
    it("a hash is never read from text, an account's name included: the file's checker of decimal digits as text gives nothing", () => {
        const digits = the("erin").record!.owner.checker;
        // (What the file's case is there for: a hash whose hex is decimal digits only.)
        expect(digits).toMatch(/^[0-9]+$/);
        expect([storedChecker(digits), storedChecker("verify-sig"), storedChecker(accountNumber("verify-sig"))]).toEqual([undefined, undefined, undefined]);
        expect(hex(storedChecker(bytesOf(digits))!)).toBe(digits);
    });
    it("what is not 32 bytes gives nothing, nor do 32 zero bytes, nor text, nor a number; EVERY OTHER 32 BYTES ARE A CHECKER, WHOLE, zero bytes at their beginning or not, and a copy of its own", () => {
        const hash = Uint8Array.from({ length: 32 }, (_, at) => at + 1);
        const digits = hex(hash);
        // (One byte short, one more, a hash's last eight bytes, the bytes as a plain list, the hash as text, an account's name and its number.)
        const nothing = [hash.subarray(1), Uint8Array.of(...hash, 33), hash.subarray(24), new Uint8Array(32), new Uint8Array(0), Array.from(hash), digits, "verify-sig", accountNumber("verify-sig"), undefined, null];
        expect(nothing.map(storedChecker)).toEqual(nothing.map(() => undefined));
        const zeroAtItsBeginning = Uint8Array.of(...new Uint8Array(8), ...hash.subarray(8));
        const zeroButTheLast = Uint8Array.of(...new Uint8Array(31), 1);
        expect([hash, zeroAtItsBeginning, zeroButTheLast].map((one) => hex(storedChecker(one)!))).toEqual([digits, `${"00".repeat(8)}${digits.slice(16)}`, `${"00".repeat(31)}01`]);
        const taken = storedChecker(hash)!;
        hash.fill(0);
        expect(hex(taken)).toBe(digits);
    });
});
