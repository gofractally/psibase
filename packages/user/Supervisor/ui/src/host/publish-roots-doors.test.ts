// The browser's side of the dock's door to an account's published keys (publish-roots-doors.ts): what it hands on of
// the account's record. THE CHECKER BESIDE THE KEY IS HANDED ON AS THE RECORD ANSWERED IT (gofractally/psibase#3275):
// its bytes. This side puts no checker of its own where the record gave none, so that nothing is signed for such
// a key (publish-roots.test.ts). The record's answers are the service's own bytes
// (packages/system/AuthSig/test/vectors/record-pql.json: read, not copied).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { sha256 } from "@noble/hashes/sha256";
import { afterEach, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../auth-record";
import { rootsDoors } from "./publish-roots-doors";

type Key = { checker: string; key: string };
const CASES = (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: { account: string; answer: string; record: { owner: Key; active: Key } | null }[] }).cases;
const the = (account: string) => CASES.find((c) => c.account === account)!;
const bytesOf = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const hexOf = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
/** A hash that is no checker's: made up here, of a text that is no code (SHA-256, as the hash of code is). */
const MADE_UP = hexOf(sha256(new TextEncoder().encode("a text that is no checker's code")));
/** What a record holds beside a key where it holds no hash: zeros, as many as a hash has bytes. */
const NONE = "0".repeat(MADE_UP.length);

/** The doors, with a node whose auth service answers `answer` (hex). `asked`: each request as it went out. */
const withAnswer = (answer: string, status = 200) => {
    const asked: unknown[][] = [];
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init: RequestInit) => {
        const url = new URL(String(input));
        asked.push([`${url.hostname.split(".")[0]} ${url.pathname}`, init.method, init.cache, init.headers, hexOf(init.body as Uint8Array)]);
        return new Response(bytesOf(answer), { status });
    });
    const doors = rootsDoors(
        "c0ffee",
        async () => "a-token",
        async () => ({ ok: false, code: "invalid-input", message: "not asked here" }),
        async () => ({ ok: false, code: "invalid-input", message: "not asked here" }),
    );
    return { doors, asked };
};
/** What the door handed on, with the checker's bytes as hex, and THE KEY'S BYTES as hex (a key handed on as text does not come out as the record's). */
const handed = async (w: ReturnType<typeof withAnswer>, account: string) => {
    const { checker, der } = await w.doors.activeKey(account);
    return { checker: checker instanceof Uint8Array ? hexOf(checker) : checker, der: hexOf(der) };
};

describe("the key an account signs with, as its record has it (`activeKey`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("asks the auth service's /pql for THE ACCOUNT'S record, now, with the token", async () => {
        const w = withAnswer(the("erin").answer);
        await w.doors.activeKey("erin");
        expect(w.asked).toEqual([["auth-sig /pql", "POST", "no-store", { "Content-Type": "application/x-pql", Authorization: "Bearer a-token" }, hexOf(recordRequest("erin"))]]);
    });

    it("THE KEY AND THE CHECKER ARE THE SIGNING KEY'S, as the record answered them: not the owner key's, where the two differ", async () => {
        const { active, owner } = the("erin").record!;
        expect([owner.checker === active.checker, owner.key === active.key]).toEqual([false, false]);
        expect(await handed(withAnswer(the("erin").answer), "erin")).toEqual({ checker: active.checker, der: active.key });
    });

    it("WHICHEVER HASH THE RECORD HOLDS THERE is handed on as its bytes: this side has no checker of its own", async () => {
        const { active } = the("erin").record!;
        // (The file's answer with the hash beside the signing key written over: once with another, made up here, once with none.)
        for (const other of [MADE_UP, NONE]) {
            expect(the("erin").answer.split(active.checker).length, "the hash is in the answer once").toBe(2);
            expect(await handed(withAnswer(the("erin").answer.replace(active.checker, other)), "erin"), other).toEqual({ checker: other, der: active.key });
        }
    });

    it("no record, a node that did not answer, and an answer that is none: the key could not be read, and nothing is handed on", async () => {
        const whole = the("erin").answer;
        const cases: [string, number][] = [[the("nobody").answer, 200], [whole, 503], [whole.slice(0, -2), 200], ["02", 200], [hexOf(new TextEncoder().encode('{"data":{"account":{"active":{"key":"00"}}}}')), 200]];
        for (const [answer, status] of cases) await expect(withAnswer(answer, status).doors.activeKey("erin"), `${status} ${answer.slice(0, 16)}`).rejects.toThrow(/the account's key could not be read/);
        // (The same door, the same account, the whole answer: read.)
        expect((await handed(withAnswer(whole), "erin")).der).toBe(the("erin").record!.active.key);
    });
});
