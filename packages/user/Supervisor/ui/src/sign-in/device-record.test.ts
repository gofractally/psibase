// THE ACCOUNT'S RECORD AS THE SIGN-IN PAGES READ IT (./device.ts `fetchRecord`; gofractally/psibase#3275): the record
// from the auth service's packed answer (the bytes of packages/system/AuthSig/test/vectors/record-pql.json, read, not
// copied: each was written by the running service), the recovery requests that wait from its text query. The node is
// stood in for at `fetch`: what it is asked is logged, what it answers is the case's.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../auth-record";
import { fetchRecord } from "./device";

type PlainKey = { checker: string; key: string; seq: number };
type Case = { account: string; answer: string; record: null | { owner: PlainKey; active: PlainKey; pending: null | { owner: PlainKey } } };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[] };
const the = (account: string) => file.cases.find((c) => c.account === account)!;

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** A key as the pages hold one of the record: the file's key (hex of its DER bytes), its sequence, and the id's 8 bytes. */
const held = (one: PlainKey) => ({ key: one.key, seq: BigInt(one.seq), checker: bytesOf(one.checker) });

const ORIGIN = "https://auth-sig.example";
/** What the text query answers for the requests that wait (not given: none wait). */
type Requests = { status?: number; body?: unknown };
/**
 * The node: the record's question answered with `answer` (`status` other than 200: not answered), the requests'
 * with `requests`. `asked`: each request as it left (address, method, content type, who asks, body: bytes as hex).
 */
const node = (answer: Uint8Array, status = 200, requests: Requests = {}) => {
    const asked: unknown[] = [];
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init: { method: string; headers: Record<string, string>; body: Uint8Array | string }) => {
            asked.push([url, init.method, init.headers["Content-Type"], init.headers.Authorization, typeof init.body === "string" ? init.body : hex(init.body)]);
            if (url === `${ORIGIN}/pql`) return { ok: status === 200, status, arrayBuffer: async () => answer.slice().buffer };
            const said = requests.status ?? 200;
            return { ok: said === 200, status: said, json: async () => requests.body ?? { data: { account: { recoveryRequests: [] } } } };
        }),
    );
    return asked;
};
afterEach(() => vi.unstubAllGlobals());

describe("the two questions the pages ask for an account's record", () => {
    it("THE RECORD BY THE PREPARED QUERY at the service's `/pql`, the requests that wait by text at its `/graphql`: each for the account asked, with the token of who asks", async () => {
        const asked = node(bytesOf(the("dave").answer));
        await fetchRecord(ORIGIN, "dave", "t0k");
        expect(asked).toEqual([
            [`${ORIGIN}/pql`, "POST", "application/x-pql", "Bearer t0k", hex(recordRequest("dave"))],
            [`${ORIGIN}/graphql`, "POST", "application/graphql", "Bearer t0k", '{ account(name: "dave") { recoveryRequests { id owner { key seq } active { key seq } } } }'],
        ]);
    });

    it("with no token nobody is named: the service answers a record to anyone", async () => {
        const asked = node(bytesOf(the("alice").answer));
        await fetchRecord(ORIGIN, "alice");
        expect(asked.map((request) => (request as unknown[])[3])).toEqual([undefined, undefined]);
    });
});

describe("the record the pages hold, from the service's bytes", () => {
    it("an account in its usual state: its two keys, each with its sequence and the 8 bytes of its checker's id; its partner by name; its delays; nothing that waits", async () => {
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

    it("THE ID BESIDE EACH KEY IS THAT KEY'S: an owner key stored with another id than the signing key's keeps its own", async () => {
        const { record } = the("erin");
        node(bytesOf(the("erin").answer));
        const read = (await fetchRecord(ORIGIN, "erin"))!;
        expect([hex(read.owner.checker as Uint8Array), hex(read.active.checker as Uint8Array)]).toEqual(["1234567890123456", "98a79e4eef215b72"]);
        expect([read.owner, read.active]).toEqual([held(record!.owner), held(record!.active)]);
    });

    it("a paused account with a change of its owner keys that waits: the state, the moment it ends (the answer's seconds as a date), and the new owner key with ITS id", async () => {
        const { record } = the("dave");
        node(bytesOf(the("dave").answer));
        const read = (await fetchRecord(ORIGIN, "dave"))!;
        expect([read.state, read.stateUntil?.toISOString()]).toEqual(["paused", "2100-01-01T00:00:00.000Z"]);
        // (Its id is 191c49b64864b6ba in the file, another than the two keys the record holds now.)
        expect(read.pending).toEqual({ kind: "ownerKeys", owner: held(record!.pending!.owner), partner: undefined, pauseSeconds: undefined, freezeSeconds: undefined });
    });

    it("the recovery requests that wait are the text query's, beside the record: their keys as written, their sequences as numbers, and no checker", async () => {
        const waits = [{ id: 3, owner: { key: "aa01", seq: "9" }, active: { key: "bb02", seq: 10 } }];
        node(bytesOf(the("alice").answer), 200, { body: { data: { account: { recoveryRequests: waits } } } });
        expect((await fetchRecord(ORIGIN, "alice"))!.recoveryRequests).toEqual([{ id: 3, owner: { key: "aa01", seq: 9n }, active: { key: "bb02", seq: 10n } }]);
    });
});

describe("no record, and no answer", () => {
    it("AN ACCOUNT THE SERVICE HOLDS NO RECORD OF is nothing: no key-controlled account of that name", async () => {
        node(bytesOf(the("nobody").answer), 200, { body: { data: { account: null } } });
        expect(await fetchRecord(ORIGIN, "nobody")).toBeUndefined();
    });

    it("A QUESTION THE NODE DID NOT ANSWER IS NEVER 'NO ACCOUNT': either one not answered is said in the pages' sentence", async () => {
        const whole = bytesOf(the("alice").answer);
        node(whole, 503);
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^Could not read the account\.$/);
        node(whole, 200, { status: 503 });
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^Could not read the account\.$/);
        // (The same world answers: the sentence above was the failed question's, not the stand-in's.)
        node(whole);
        expect((await fetchRecord(ORIGIN, "alice"))!.account).toBe("alice");
    });

    it("what the service refuses is said in its words, and bytes that are no answer to the question are an error: neither is 'no account'", async () => {
        const whole = bytesOf(the("alice").answer);
        node(Uint8Array.of(1, ...new TextEncoder().encode("only for the account itself")));
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^only for the account itself$/);
        node(whole, 200, { body: { errors: [{ message: "no such field" }] } });
        await expect(fetchRecord(ORIGIN, "alice")).rejects.toThrow(/^no such field$/);
        for (const answer of [new Uint8Array(0), Uint8Array.of(2), whole.subarray(0, whole.length - 3), new TextEncoder().encode('{"data":{"account":null}}')]) {
            node(answer);
            await expect(fetchRecord(ORIGIN, "alice"), hex(answer).slice(0, 16)).rejects.toThrow();
        }
    });
});
