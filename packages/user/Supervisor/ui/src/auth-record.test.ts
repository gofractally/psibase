// THE READER OF AN ACCOUNT'S RECORD, HELD TO THE SERVICE'S OWN BYTES (./auth-record.ts; gofractally/psibase#3275).
// The cases are packages/system/AuthSig/test/vectors/record-pql.json (read, not copied): each answer there was
// written by the running service, and beside it the file states the record in plain members. The prepared query
// (./generated/record.pql, made by the build from ./queries/record.graphql) is the one the pages ship.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { type AuthRecord, type RecordKey, keysOf, recordOf, recordRequest, requestsOf, requestsRequest } from "./auth-record";
import { storedChecker } from "./stored-checker";

type PlainKey = { checker: string; key: string; seq: number };
type Case = { name: string; account: string; record: null | { owner: PlainKey; active: PlainKey; priorOwners: PlainKey[]; pending: null | { owner: PlainKey | null; active: PlainKey | null } }; request: string; answer: string };
/** A case of the query that asks an account's recovery requests alone: `ids` as stored, in their order; null: the account has no record. */
type RequestsCase = { name: string; account: string; ids: number[] | null; request: string; answer: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[]; recovery: { requests: { cases: RequestsCase[] } } };
const the = (account: string) => file.cases.find((c) => c.account === account)!;

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/**
 * HELD, NOT RED. The file's records still answer, beside each key, a checker of the width before the whole hash,
 * and the seam (./stored-checker.ts) takes 32 bytes and nothing shorter: that a record's checker goes through the
 * seam as it came cannot be shown from that file. Each such test is SKIPPED UNDER ITS OWN NAME, with this reason in
 * its name, and with what turns it back: THE FILE MADE AGAIN BY ITS MAKER, the service's own test
 * (packages/system/AuthSig/test/src/AuthSig-pql-test.cpp), which writes it from the running service; nobody writes
 * it by hand. The test is turned back in the commit that follows the file's.
 */
const HELD = "HELD: record-pql.json still holds checkers of eight bytes; turned back when its maker, AuthSig's test AuthSig-pql-test.cpp, has written the file again from the running service";
const held = (name: string, body: () => void) => it.skip(`${name} [${HELD}]`, body);

// The record in the file's plain members: an account as its name, bytes as hex, a time as RFC 3339.
const time = (seconds: bigint | null) => (seconds === null ? null : new Date(Number(seconds) * 1000).toISOString().replace(".000Z", "Z"));
const named = (account: { value: bigint } | null) => (account === null ? null : accountName(account.value));
const key = (one: RecordKey): PlainKey => ({ checker: hex(one.checker), key: hex(one.key), seq: Number(one.seq) });
const plain = (record: AuthRecord) => ({
    account: named(record.account),
    owner: key(record.owner),
    active: key(record.active),
    partner: named(record.partner),
    pauseSeconds: record.pauseSeconds,
    freezeSeconds: record.freezeSeconds,
    state: record.state,
    stateSince: time(record.stateSince),
    stateUntil: time(record.stateUntil),
    pending: record.pending && {
        kind: record.pending.kind,
        owner: record.pending.owner && key(record.pending.owner),
        active: record.pending.active && key(record.pending.active),
        partner: named(record.pending.partner),
        pauseSeconds: record.pending.pauseSeconds,
        freezeSeconds: record.pending.freezeSeconds,
        requested: time(record.pending.requested),
    },
    priorOwners: record.priorOwners.map((prior) => ({ ...key(prior), expires: time(prior.expires), paused: prior.paused })),
    nextRequestId: record.nextRequestId,
});

describe("the service's answers, read (`recordOf`)", () => {
    it("the file has the cases this reader is held to", () => {
        expect(file.cases.map((c) => c.account)).toEqual(["nobody", "alice", "carol", "dave", "erin"]);
    });
    for (const c of file.cases)
        it(`${c.name}: every member is the one the file states`, () => {
            const read = recordOf(bytesOf(c.answer));
            expect(read === null ? null : plain(read)).toEqual(c.record);
        });
    it("a checker is its bytes, as many as the file states, and a key its DER bytes, each its own (nothing shares the answer's memory)", () => {
        const answer = bytesOf(the("alice").answer);
        const { owner } = recordOf(answer)!;
        expect([owner.checker instanceof Uint8Array, owner.checker.length, owner.key instanceof Uint8Array, typeof owner.seq]).toEqual([true, the("alice").record!.owner.checker.length / 2, true, "bigint"]);
        answer.fill(0);
        expect(hex(owner.checker)).toBe(the("alice").record!.owner.checker);
    });
    it("what is no answer to the question is said, and is never 'no record'", () => {
        const answer = bytesOf(the("alice").answer);
        expect(() => recordOf(Uint8Array.of(1, ...new TextEncoder().encode("only for the account itself")))).toThrow(/^only for the account itself$/);
        expect(() => recordOf(Uint8Array.of(2))).toThrow(/^the account's record has another form than this page was built for$/);
        for (const cut of [new Uint8Array(0), answer.subarray(0, 4), answer.subarray(0, answer.length - 3), new TextEncoder().encode('{"data":{"account":null}}')]) expect(() => recordOf(cut), hex(cut).slice(0, 16)).toThrow();
    });
});

describe("every key the record holds (`keysOf`), each with the checker beside it", () => {
    const checkers = (account: string) => keysOf(recordOf(bytesOf(the(account).answer))!).map((one) => hex(one.checker));
    it("the owner key and the signing key", () => {
        const { record } = the("erin");
        expect(checkers("erin")).toEqual([record!.owner.checker, record!.active.checker]);
        expect(record!.owner.checker).not.toBe(record!.active.checker);
    });
    it("then the two keys of a change that waits", () => {
        const { record } = the("dave");
        expect(checkers("dave")).toEqual([record!.owner.checker, record!.active.checker, record!.pending!.owner!.checker, record!.pending!.active!.checker]);
        expect(record!.pending!.owner!.checker).not.toBe(record!.owner.checker);
    });
    it("then each owner key that was replaced, whatever checker it was stored with", () => {
        const { record } = the("carol");
        expect(checkers("carol")).toEqual([record!.owner.checker, record!.active.checker, ...record!.priorOwners.map((prior) => prior.checker)]);
        expect(record!.priorOwners.map((prior) => prior.checker === record!.owner.checker)).toEqual([false, true]);
    });
    it("the keys are the record's, in the same order", () => {
        const { record } = the("carol");
        expect(keysOf(recordOf(bytesOf(the("carol").answer))!).map(key)).toEqual([record!.owner, record!.active, ...record!.priorOwners].map(({ checker, key: der, seq }) => ({ checker, key: der, seq })));
    });
});

describe("a record's checker as a claim's verifier (./stored-checker.ts)", () => {
    held("is the 32 bytes the record answered, in order", () => {
        for (const account of ["alice", "carol", "dave", "erin"]) for (const one of keysOf(recordOf(bytesOf(the(account).answer))!)) expect(hex(storedChecker(one.checker)!), account).toBe(hex(one.checker));
    });
    held("a hash is never read from text, an account's name included: the file's checker of decimal digits as text gives nothing", () => {
        const digits = the("erin").record!.owner.checker;
        expect(digits).toBe("1234567890123456");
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

describe("the request (`recordRequest`)", () => {
    it("is of the schema the file's requests were compiled against, and names the account of the case and no other", () => {
        for (const c of file.cases) {
            const request = recordRequest(c.account);
            // (The first 8 bytes say what the query expects of the fields it uses.)
            expect(hex(request.subarray(0, 8)), c.name).toBe(c.request.slice(0, 16));
            expect(new DataView(request.buffer, request.byteOffset, request.length).getBigUint64(request.length - 8, true), c.name).toBe(accountNumber(c.account));
        }
        expect(hex(recordRequest("alice"))).not.toBe(hex(recordRequest("carol")));
    });
});

// THE RECOVERY REQUESTS THAT WAIT, BY THEIR IDS ALONE (./queries/requests.graphql): the second prepared query, held to
// `recovery.requests` of the same file. Its cases are of a chain of their own (the file's rule), asked by nobody.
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
