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
import type { AppKeySaid } from "./app-keys";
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

/**
 * The doors with a key directory that takes text and answers `data` to every query, and a vault that says `vault`.
 * `asked`: what the vault was asked, as it was asked.
 */
const withDirectory = (data: unknown, vault: () => AppKeySaid) => {
    const asked: unknown[] = [];
    vi.stubGlobal("fetch", async (input: RequestInfo | URL) => (new URL(String(input)).pathname === "/graphql" ? new Response(JSON.stringify({ data })) : new Response("", { status: 404 })));
    const doors = rootsDoors(
        "c0ffee",
        async () => "a-token",
        async (request) => (asked.push(request), vault()),
        async () => ({ ok: false, code: "invalid-input", message: "not asked here" }),
    );
    return { doors, asked };
};
const says = (value: unknown) => (): AppKeySaid => ({ ok: true, value });

// Keys made up here (the doors compare bytes and never ask whether they are points).
const PLAIN = "02" + "5a".repeat(32);
const EXTENDED = "03" + "6b".repeat(64);
const FIRST = "03" + "7c".repeat(64);
const [ENC, SIG] = ["02" + "1d".repeat(64), "03" + "2e".repeat(64)];
/** `key` with its last byte another. */
const another = (key: string) => bytesOf(key).map((byte, at, all) => (at === all.length - 1 ? byte ^ 1 : byte));

describe("whether the directory's row holds THIS vault's key (`mine`, `rootsMine`): THE VAULT'S BYTES against the chain's hex", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("an app's row: the vault is asked for the key of the row's kind, and its bytes are the row's hex (of either case) or they are not", async () => {
        const rows = { myAppKeys: [{ app: "shop", kind: 1, key: PLAIN.toUpperCase() }, { app: "chat", kind: 2, key: EXTENDED }] };
        const plain = withDirectory(rows, says({ key: bytesOf(PLAIN) }));
        expect(await plain.doors.mine("erin", "shop")).toBe(true);
        expect(plain.asked).toEqual([{ op: "ks/app-pub", account: "erin", app: "shop", label: "enc" }]);
        const extended = withDirectory(rows, says({ key: bytesOf(EXTENDED) }));
        expect(await extended.doors.mine("erin", "chat")).toBe(true);
        expect(extended.asked).toEqual([{ op: "ks/app-xpub", account: "erin", app: "chat", label: "enc" }]);
        expect(await withDirectory(rows, says({ key: another(PLAIN) })).doors.mine("erin", "shop")).toBe(false);
        expect(await withDirectory(rows, says({ key: bytesOf(PLAIN).slice(0, -1) })).doors.mine("erin", "shop")).toBe(false);
        expect(await withDirectory({ myAppKeys: [{ app: "shop", kind: 1, key: "zz" }] }, says({ key: bytesOf(PLAIN) })).doors.mine("erin", "shop")).toBe(false);
    });

    it("the account's own row: the vault's first-contact key against the row's", async () => {
        const row = { account: { account: "erin", state: "first-contact", firstContact: FIRST } };
        const w = withDirectory(row, says({ firstContact: bytesOf(FIRST) }));
        expect(await w.doors.mine("erin", "")).toBe(true);
        expect(w.asked).toEqual([{ op: "ks/account-keys", account: "erin" }]);
        expect(await withDirectory(row, says({ firstContact: another(FIRST) })).doors.mine("erin", "")).toBe(false);
    });

    it("the older key roots: both of the vault's two against the pair the chain holds, each in its place", async () => {
        const pair = { roots: { account: "erin", state: "roots", roots: { encRoot: ENC.toUpperCase(), sigRoot: SIG } } };
        const w = withDirectory(pair, says({ enc: bytesOf(ENC), sig: bytesOf(SIG) }));
        expect(await w.doors.rootsMine("erin")).toBe(true);
        expect(w.asked).toEqual([{ op: "ks/roots", account: "erin" }]);
        expect(await withDirectory(pair, says({ enc: bytesOf(SIG), sig: bytesOf(ENC) })).doors.rootsMine("erin")).toBe(false);
        expect(await withDirectory(pair, says({ enc: bytesOf(ENC), sig: another(SIG) })).doors.rootsMine("erin")).toBe(false);
        expect(await withDirectory(pair, says({ enc: another(ENC), sig: bytesOf(SIG) })).doors.rootsMine("erin")).toBe(false);
    });

    const ROWS = { myAppKeys: [{ app: "shop", kind: 1, key: PLAIN }] };
    const ROW = { account: { account: "erin", state: "first-contact", firstContact: FIRST } };
    const PAIR = { roots: { account: "erin", state: "roots", roots: { encRoot: ENC, sigRoot: SIG } } };
    type Doors = ReturnType<typeof rootsDoors>;
    // FAULT CAUGHT, each row by its name: the vault's text is made bytes (the very hex of the row then is "the
    // vault's key"), or an answer that says no key is taken for one that says another.
    it.each([
        ["an app's key said as the hex of the row", ROWS, says({ key: PLAIN }), (doors) => doors.mine("erin", "shop")],
        ["an answer with no key in it", ROWS, says({}), (doors) => doors.mine("erin", "shop")],
        ["a locked vault", ROWS, () => ({ ok: false, code: "locked" }), (doors) => doors.mine("erin", "shop")],
        ["the first-contact key said as the hex of the row", ROW, says({ firstContact: FIRST }), (doors) => doors.mine("erin", "")],
        ["both roots said as the hex of the pair", PAIR, says({ enc: ENC, sig: SIG }), (doors) => doors.rootsMine("erin")],
        ["one of the two roots said as hex", PAIR, says({ enc: bytesOf(ENC), sig: SIG }), (doors) => doors.rootsMine("erin")],
        ["a vault that is not here, asked for the roots", PAIR, () => ({ ok: false, code: "not-here" }), (doors) => doors.rootsMine("erin")],
    ] as [string, unknown, () => AppKeySaid, (doors: Doors) => Promise<boolean | undefined>][])("IT CANNOT BE TOLD for %s: text is no key of the vault's, and no answer is no key", async (_what, data, vault, asks) => {
        expect(await asks(withDirectory(data, vault).doors)).toBeUndefined();
    });

    it("the vault is not asked where the directory has no row for the app, or no pair for the account", async () => {
        const absent = withDirectory(ROWS, says({ key: bytesOf(PLAIN) }));
        expect([await absent.doors.mine("erin", "notes"), absent.asked]).toEqual([undefined, []]);
        const none = withDirectory({ roots: { account: "erin", state: "no-roots", roots: null } }, says({ enc: bytesOf(ENC), sig: bytesOf(SIG) }));
        expect([await none.doors.rootsMine("erin"), none.asked]).toEqual([undefined, []]);
    });
});
