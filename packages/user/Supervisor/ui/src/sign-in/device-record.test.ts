// THE ACCOUNT'S RECORD AS THE SIGN-IN PAGES READ IT (./device.ts `fetchRecord`; gofractally/psibase#3275): the record
// and the recovery requests that wait, each from the auth service's packed answer to its own prepared query (the bytes
// of packages/system/AuthSig/test/vectors/record-pql.json, read, not copied: each was written by the running
// service). The node is stood in for at `fetch`: what it is asked is logged, what it answers is the case's.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../../../../Vault/ui/src/auth-record";
import { requestsRequest } from "../auth-requests";
import { fetchRecord } from "./device";

type PlainKey = { checker: string; key: string; seq: number };
type Case = { account: string; answer: string; record: null | { owner: PlainKey; active: PlainKey; pending: null | { owner: PlainKey } } };
type RequestsCase = { account: string; ids: number[] | null; answer: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[]; recovery: { requests: { cases: RequestsCase[] } } };
const the = (account: string) => file.cases.find((c) => c.account === account)!;

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** A key as the pages hold one of the record: the file's key (hex of its DER bytes), its sequence, and the hash beside it as its bytes. */
const held = (one: PlainKey) => ({ key: one.key, seq: BigInt(one.seq), checker: bytesOf(one.checker) });
/**
 * The file's answer to the requests' question in the case whose stored ids are `ids` (null: no record). An answer
 * names no account, so the answer of that case's account stands for any account's whose requests are those.
 */
const waiting = (ids: number[] | null) => bytesOf(file.recovery.requests.cases.find((c) => JSON.stringify(c.ids) === JSON.stringify(ids))!.answer);

const ORIGIN = "https://auth-sig.example";
/** What the requests' question is answered (not given: the file's answer for a record with none). */
type Requests = { status?: number; answer?: Uint8Array };
/**
 * The node: the record's question answered with `answer` (`status` other than 200: not answered), the requests'
 * with `requests`. The two are told apart by what is asked (the requests' question for an account of the file's
 * cases is `requestsRequest` of it), not by their order. `asked`: each request as it left (address, method, content
 * type, who asks, body: bytes as hex, text as it is).
 */
const node = (answer: Uint8Array, status = 200, requests: Requests = {}) => {
    const asked: unknown[] = [];
    const forRequests = new Set(file.cases.map((c) => hex(requestsRequest(c.account))));
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init: { method: string; headers: Record<string, string>; body: Uint8Array | string }) => {
            const body = typeof init.body === "string" ? init.body : hex(init.body);
            asked.push([url, init.method, init.headers["Content-Type"], init.headers.Authorization, body]);
            // (Any other door: not this service's. A page that asks there is answered nothing it can read.)
            if (url !== `${ORIGIN}/pql`) return { ok: false, status: 404, arrayBuffer: async () => new ArrayBuffer(0), json: async () => ({}) };
            if (!forRequests.has(body)) return { ok: status === 200, status, arrayBuffer: async () => answer.slice().buffer };
            const said = requests.status ?? 200;
            return { ok: said === 200, status: said, arrayBuffer: async () => (requests.answer ?? waiting([])).slice().buffer };
        }),
    );
    return asked;
};
afterEach(() => vi.unstubAllGlobals());

describe("the two questions the pages ask for an account's record", () => {
    it("THE RECORD AND THE REQUESTS THAT WAIT, EACH BY ITS PREPARED QUERY at the service's `/pql`: each for the account asked, with the token of who asks; nothing is asked as text", async () => {
        const asked = node(bytesOf(the("dave").answer));
        await fetchRecord(ORIGIN, "dave", "t0k");
        expect(asked).toEqual([
            [`${ORIGIN}/pql`, "POST", "application/x-pql", "Bearer t0k", hex(recordRequest("dave"))],
            [`${ORIGIN}/pql`, "POST", "application/x-pql", "Bearer t0k", hex(requestsRequest("dave"))],
        ]);
    });

    it("with no token nobody is named: the service answers a record to anyone", async () => {
        const asked = node(bytesOf(the("alice").answer));
        await fetchRecord(ORIGIN, "alice");
        expect(asked.map((request) => (request as unknown[])[3])).toEqual([undefined, undefined]);
    });
});

describe("the record the pages hold, from the service's bytes", () => {
    it("an account in its usual state: its two keys, each with its sequence and what the record answered for its checker; its partner by name; its delays; nothing that waits", async () => {
        const { record } = the("alice");
        node(bytesOf(the("alice").answer));
        expect(await fetchRecord(ORIGIN, "alice")).toEqual({
            account: "alice",
            owner: held(record!.owner),
            active: held(record!.active),
            partner: "bob",
            state: "normal",
            stateUntil: undefined,
            pauseSeconds: 86400,
            freezeSeconds: 604800,
            pending: undefined,
            recoveryRequests: [],
        });
    });

    it("THE HASH BESIDE EACH KEY IS THAT KEY'S: an owner key stored with another hash than the signing key's keeps its own, whole", async () => {
        const { record } = the("erin");
        // (What the case is in the file for: the hashes beside its two keys differ.)
        expect(record!.owner.checker, "the hashes beside erin's two keys in the file").not.toBe(record!.active.checker);
        node(bytesOf(the("erin").answer));
        const read = (await fetchRecord(ORIGIN, "erin"))!;
        // (Each as the file's record has it beside that key, whole: no value of this test's own.)
        expect([hex(read.owner.checker as Uint8Array), hex(read.active.checker as Uint8Array)]).toEqual([record!.owner.checker, record!.active.checker]);
        expect([read.owner, read.active]).toEqual([held(record!.owner), held(record!.active)]);
    });

    it("a paused account with a change of its owner keys that waits: the state, the moment it ends (the answer's seconds as a date), and the new owner key with ITS hash", async () => {
        const { record } = the("dave");
        node(bytesOf(the("dave").answer));
        const read = (await fetchRecord(ORIGIN, "dave"))!;
        expect([read.state, read.stateUntil?.toISOString()]).toEqual(["paused", "2100-01-01T00:00:00.000Z"]);
        // (In the file its hash is another than those beside the two keys the record holds now.)
        expect(read.pending).toEqual({ kind: "ownerKeys", owner: held(record!.pending!.owner), partner: undefined, pauseSeconds: undefined, freezeSeconds: undefined });
    });

    it("the recovery requests that wait are the second query's, beside the record: their ids as stored, in their order, and nothing else of them", async () => {
        node(bytesOf(the("alice").answer), 200, { answer: waiting([1, 3]) });
        expect((await fetchRecord(ORIGIN, "alice"))!.recoveryRequests).toEqual([{ id: 1 }, { id: 3 }]);
    });
});

describe("no record, and no answer", () => {
    it("AN ACCOUNT THE SERVICE HOLDS NO RECORD OF is nothing: no key-controlled account of that name", async () => {
        node(bytesOf(the("nobody").answer), 200, { answer: waiting(null) });
        expect(await fetchRecord(ORIGIN, "nobody")).toBeUndefined();
    });

    it("A RECORD WHOSE REQUESTS WERE ANSWERED 'NO RECORD' IS NOT A RECORD WITH NONE: the two answers disagree, and the account was not read", async () => {
        node(bytesOf(the("alice").answer), 200, { answer: waiting(null) });
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^Could not read the account\.$/);
    });

    it("A QUESTION THE NODE DID NOT ANSWER IS NEVER 'NO ACCOUNT' NOR 'NONE WAIT': either one not answered is said in the pages' sentence", async () => {
        const whole = bytesOf(the("alice").answer);
        node(whole, 503);
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^Could not read the account\.$/);
        node(whole, 200, { status: 503 });
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^Could not read the account\.$/);
        // (The same world answers: the sentence above was the failed question's, not the stand-in's.)
        node(whole);
        expect((await fetchRecord(ORIGIN, "alice"))!.account).toBe("alice");
    });

    it("what the service refuses is said in its words, and bytes that are no answer to the question are an error, for either question: neither is 'no account' nor 'none wait'", async () => {
        const whole = bytesOf(the("alice").answer);
        const refusal = Uint8Array.of(1, ...new TextEncoder().encode("only for the account itself"));
        node(refusal);
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^only for the account itself$/);
        node(whole, 200, { answer: refusal });
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^only for the account itself$/);
        for (const answer of [new Uint8Array(0), Uint8Array.of(2), whole.subarray(0, whole.length - 3), new TextEncoder().encode('{"data":{"account":null}}')]) {
            node(answer);
            await expect(fetchRecord(ORIGIN, "alice"), hex(answer).slice(0, 16)).rejects.toThrow();
        }
        const two = waiting([1, 3]);
        for (const answer of [new Uint8Array(0), Uint8Array.of(2), two.subarray(0, two.length - 3), new TextEncoder().encode('{"data":{"account":{"recoveryRequests":[]}}}')]) {
            node(whole, 200, { answer });
            await expect(fetchRecord(ORIGIN, "alice"), `the requests: ${hex(answer).slice(0, 16)}`).rejects.toThrow();
        }
    });
});
