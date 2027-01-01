// THE RECOVERY REQUESTS THAT WAIT, BY THEIR IDS ALONE (./auth-requests.ts, ./queries/requests.graphql): this package's
// own prepared query of the auth service, held to `recovery.requests` of
// packages/system/AuthSig/test/vectors/record-pql.json (read, not copied). Its cases are of a chain of their own (the
// file's rule), asked by nobody. (The record's own query and reader are held to the same file in the Vault page:
// packages/user/Vault/ui/src/auth-record.test.ts.)
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { requestsOf, requestsRequest } from "./auth-requests";

/** A case of the query that asks an account's recovery requests alone: `ids` as stored, in their order; null: the account has no record. */
type RequestsCase = { name: string; account: string; ids: number[] | null; request: string; answer: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { recovery: { requests: { cases: RequestsCase[] } } };

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));

describe("the recovery requests that wait for an account, by their ids (`requestsRequest`, `requestsOf`)", () => {
    const { cases } = file.recovery.requests;
    const of = (account: string) => cases.find((c) => c.account === account)!;

    it("the file has the cases this reader is held to: no record, a record with none, two whose ids are not in a row", () => {
        expect(cases.map((c) => [c.account, c.ids])).toEqual([
            ["nobody", null],
            ["heidi", []],
            ["frank", [1, 3]],
        ]);
    });
    for (const c of cases)
        // (NO RECORD IS NOT `NONE WAIT`: the one reads as null, the other as a list of nothing.)
        it(`${c.name}: the request is the file's, byte for byte, and the file's answer reads as the ids it states, in their order`, () => {
            expect(hex(requestsRequest(c.account))).toBe(c.request);
            const read = requestsOf(bytesOf(c.answer));
            expect(read === null ? null : read.map((one) => one.id)).toEqual(c.ids);
        });
    it("what is no answer to the question is said, and is never 'none wait'", () => {
        const answer = bytesOf(of("frank").answer);
        expect(() => requestsOf(Uint8Array.of(1, ...new TextEncoder().encode("only for the account itself")))).toThrow(/^only for the account itself$/);
        expect(() => requestsOf(Uint8Array.of(2))).toThrow(/^the account's recovery requests have another form than this page was built for$/);
        for (const cut of [new Uint8Array(0), answer.subarray(0, 4), answer.subarray(0, answer.length - 3), new TextEncoder().encode('{"data":{"account":{"recoveryRequests":[]}}}')]) expect(() => requestsOf(cut), hex(cut).slice(0, 16)).toThrow();
    });
});
