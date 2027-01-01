// THE VAULT'S OWN READ OF AN ACCOUNT'S RECORD (chain-record.ts), HELD TO THE SERVICE'S OWN BYTES, and how two
// writings of a public key are compared.
//
// The answers are those of packages/system/AuthSig/test/vectors/record-pql.json, read when the tests run (nothing of
// the file is copied here): each was written by the running service, and beside it the file states the record in
// plain members and the request of a reader that prepares its query once (`prepared.request`). A case of the file is
// taken by its name. What a status of the node's, or a request that does not arrive, comes to is played with those
// same bytes as the body.
//
// THE FILE HOLDS NO ANSWER THAT REFUSES, and none of a service whose record has other members: those two are made
// here as ../auth-record.test.ts makes them (the answer's first byte, and a reason's text after it).
//
// THIS IS THE ONE PLACE THAT HOLDS THE WIRE of the vault's read (the address, the request, the answer's bytes). The
// tests of the vault's pages stand in at `readRecord`.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, describe, expect, it, vi } from "vitest";

import { publicSpki } from "../keystore-codec";
import { publicKeyHex } from "../passkey/account-keys";
import { NotSignedIn, keyId, readEnded, readRecord, sameKey } from "./chain-record";

type PlainKey = { key: string; seq: number };
/** A case of the file, as far as this reader goes. `prepared.request`: the request of the text that names no account, for the case's account. */
type Case = { name: string; account: string; record: null | { state: string; owner: PlainKey; active: PlainKey }; answer: string; prepared: { request: string } };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[] };
/** The file's case of that name, word for word: the one there is. */
const the = (name: string): Case => {
    const found = file.cases.filter((c) => c.name === name);
    if (found.length !== 1) throw new Error(`the vector file has ${found.length} cases named "${name}"`);
    return found[0];
};
const WITH_KEYS = the("a record with an owner key and an active key");
const NO_RECORD = the("no record for the account");

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** The record as the vault's pages use it, in the file's plain members: a key is the hex of its DER bytes, a number a whole number of any size. */
const stated = (c: Case) => ({
    state: c.record!.state,
    owner: { key: c.record!.owner.key, seq: BigInt(c.record!.owner.seq) },
    active: { key: c.record!.active.key, seq: BigInt(c.record!.active.seq) },
});

// THE READ FAILS CLOSED. Whatever the node answers that is not a record (or the service's plain "no record"),
// `readRecord` throws: the page then hands over nothing.
describe("reading the record through this host (`readRecord`)", () => {
    afterEach(() => vi.unstubAllGlobals());
    /** The node: what it answers a request, each time it is asked. */
    const answers = (make: () => Response | Promise<Response>) => {
        const fetched = vi.fn(async (..._: unknown[]) => make());
        vi.stubGlobal("fetch", fetched);
        return fetched;
    };
    const reply = (body: Uint8Array | string, status = 200) => new Response(body as BodyInit, { status });
    /** The bytes the service answered for an account with its two keys. */
    const good = () => bytesOf(WITH_KEYS.answer);
    /** The two answers the file holds none of. */
    const refuses = () => Uint8Array.of(1, ...new TextEncoder().encode("only for the account itself"));
    const otherDefinitions = () => Uint8Array.of(2);

    it("asks this host once, at /proxy/auth-sig/pql, with the request the file prepared for the account", async () => {
        const fetched = answers(() => reply(good()));
        await readRecord(WITH_KEYS.account);
        expect(fetched).toHaveBeenCalledTimes(1);
        const [url, init] = fetched.mock.calls[0] as [string, RequestInit];
        expect([url, init.method, new Headers(init.headers).get("Content-Type")]).toEqual(["/proxy/auth-sig/pql", "POST", "application/x-pql"]);
        expect(hex(init.body as Uint8Array)).toBe(WITH_KEYS.prepared.request);
    });
    for (const c of file.cases.filter((one) => one.record !== null))
        it(`${c.name}: the state and the two keys with their numbers, as the file states them`, async () => {
            answers(() => reply(bytesOf(c.answer)));
            expect(await readRecord(c.account)).toEqual(stated(c));
        });
    it("no record for the account: nothing, which is the one way \"no such account\" is said", async () => {
        answers(() => reply(bytesOf(NO_RECORD.answer)));
        expect(await readRecord(NO_RECORD.account)).toBeUndefined();
    });
    it("401 (the node does not know this browser): NotSignedIn", async () => {
        answers(() => reply("sign-in required", 401));
        await expect(readRecord(WITH_KEYS.account)).rejects.toBeInstanceOf(NotSignedIn);
    });
    it("401 with a record's bytes as its body is still a refusal", async () => {
        answers(() => reply(good(), 401));
        await expect(readRecord(WITH_KEYS.account)).rejects.toBeInstanceOf(NotSignedIn);
    });
    it.each([403, 404, 429, 500, 502, 503])("%i: not read, whether its body is a record's bytes or the bytes of \"no record\"", async (status) => {
        for (const body of [WITH_KEYS, NO_RECORD]) {
            answers(() => reply(bytesOf(body.answer), status));
            const failed = await readRecord(body.account).catch((e: unknown) => e);
            expect(failed, body.name).toBeInstanceOf(Error);
            expect(failed, body.name).not.toBeInstanceOf(NotSignedIn);
        }
    });
    it("the request does not arrive (the network fails, or it is aborted): not read", async () => {
        answers(() => Promise.reject(new TypeError("Failed to fetch")));
        await expect(readRecord(WITH_KEYS.account)).rejects.toThrow("Failed to fetch");
    });
    it("200 where the service refuses the question: not read, in the service's words", async () => {
        answers(() => reply(refuses()));
        await expect(readRecord(WITH_KEYS.account)).rejects.toThrow(/^only for the account itself$/);
    });
    it("200 from a service whose record has other members than this page was built for: not read", async () => {
        answers(() => reply(otherDefinitions()));
        await expect(readRecord(WITH_KEYS.account)).rejects.toThrow(/^the account's record has another form than this page was built for$/);
    });
    it.each<[string, () => Uint8Array | string]>([
        ["an empty body", () => new Uint8Array(0)],
        ["a record's bytes cut short after four", () => good().subarray(0, 4)],
        ["a record's bytes without their last three", () => good().subarray(0, good().length - 3)],
        ["a page of text", () => "<html>sign in</html>"],
        ["the text that once said \"no such account\"", () => '{"data":{"account":null}}'],
    ])("200 with %s: not read, and never \"no such account\"", async (_what, body) => {
        answers(() => reply(body()));
        expect(await readRecord(WITH_KEYS.account).catch((e: unknown) => e)).toBeInstanceOf(Error);
    });

    // HOW THE READ ENDED, for the pages that say what became of it (`readEnded`): a read that failed is one of two
    // things, and they are not the same thing to a person. The node REFUSED it (it does not know this browser), which
    // asking again does not mend; or it COULD NOT BE ASKED, which asking again may.
    it("HOW IT ENDED, a record: the record, and nothing of a failure", async () => {
        answers(() => reply(good()));
        expect(await readEnded(readRecord(WITH_KEYS.account))).toEqual({ chain: stated(WITH_KEYS) });
    });
    it("HOW IT ENDED, no record for the account: read, and no record; nothing of a failure", async () => {
        answers(() => reply(bytesOf(NO_RECORD.answer)));
        expect(await readEnded(readRecord(NO_RECORD.account))).toEqual({ chain: undefined });
    });
    it("HOW IT ENDED, 401: REFUSED, and no record, also where a record's bytes are its body", async () => {
        answers(() => reply(good(), 401));
        expect(await readEnded(readRecord(WITH_KEYS.account))).toEqual({ chain: undefined, failed: "refused" });
    });
    it.each<[string, () => Response | Promise<Response>]>([
        ["403", () => reply(good(), 403)],
        ["500", () => reply(good(), 500)],
        ["503", () => reply(good(), 503)],
        ["the request does not arrive", () => Promise.reject(new TypeError("Failed to fetch"))],
        ["200 where the service refuses the question", () => reply(refuses())],
        ["200 from a service whose record has other members", () => reply(otherDefinitions())],
        ["200 with a record's bytes without their last three", () => reply(good().subarray(0, good().length - 3))],
    ])("HOW IT ENDED, %s: IT COULD NOT BE ASKED, which is not a refusal; no record", async (_what, answer) => {
        answers(answer);
        expect(await readEnded(readRecord(WITH_KEYS.account))).toEqual({ chain: undefined, failed: "unread" });
    });
});

describe("two writings of a key", () => {
    const secret = new Uint8Array(32).fill(7);
    /** The key with its point compressed, and the same key with the point written in full: each the hex of DER bytes. */
    const short = publicKeyHex(secret);
    const whole = hex(publicSpki({ curve: "k1", secret }));
    it("are the same key whether its point is compressed or not", () => {
        expect(short).not.toBe(whole);
        expect(keyId(whole)).toBe(keyId(short));
        expect(sameKey(whole, short)).toBe(true);
    });
    it("are not, for another key or for something that is no key", () => {
        expect(sameKey(whole, publicKeyHex(new Uint8Array(32).fill(8)))).toBe(false);
        expect(sameKey(whole, "zz")).toBe(false);
        expect(sameKey("", short)).toBe(false);
    });
});
