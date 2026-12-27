// The small rules of the way into an app (enter/): the note that an account
// was chosen, a request carried to the vault's own page with a checksum,
// what is handed through the node, and that no script here reads a cookie
// for any of it.
import fs from "node:fs";
import path from "node:path";

import { afterEach, describe, expect, it, vi } from "vitest";

import { put, take } from "../transit";
import { readChosen, stands } from "./chosen";
import { checked, isSigned, peek, signedTicket } from "./ticket";
import { fromB64Url, toB64Url } from "./transport";

const note = (n: object) => toB64Url(new TextEncoder().encode(JSON.stringify(n)));

describe("the note that an account was chosen for an app", () => {
    const now = 1_800_000_000_000;
    const good = { v: 1, app: "tokens", account: "alice", at: now - 5_000 };
    it("stands for that app and that account, for two minutes", () => {
        expect(stands(readChosen(note(good)), "tokens", "alice", now)).toBe(true);
        expect(stands(readChosen(note({ ...good, at: now - 120_000 })), "tokens", "alice", now)).toBe(true);
    });
    it("does not stand when it is absent, for another app, for another account, too old, or from the future", () => {
        expect(stands(readChosen(undefined), "tokens", "alice", now)).toBe(false);
        expect(stands(readChosen(note(good)), "exchange", "alice", now)).toBe(false);
        expect(stands(readChosen(note(good)), "tokens", "bob", now)).toBe(false);
        expect(stands(readChosen(note({ ...good, at: now - 120_001 })), "tokens", "alice", now)).toBe(false);
        expect(stands(readChosen(note({ ...good, at: now + 1 })), "tokens", "alice", now)).toBe(false);
    });
    it("is not read when it is not one", () => {
        expect(readChosen("")).toBeUndefined();
        expect(readChosen("not base64 !")).toBeUndefined();
        expect(readChosen(note({ ...good, v: 2 }))).toBeUndefined();
        expect(readChosen(note({ v: 1, app: "tokens", at: now }))).toBeUndefined();
        expect(readChosen(note({ v: 1, app: "tokens", account: "alice", at: "now" }))).toBeUndefined();
        expect(readChosen(toB64Url(new TextEncoder().encode("[1]")))).toBeUndefined();
    });
});

describe("a request to the vault's own page from a frame that keeps its storage apart", () => {
    const secret = new Uint8Array(32).fill(9);
    const asked = { kind: "export" as const, account: "alice", service: "btcwallet", seed: "bitcoin" };
    it("checks under the partition secret it was made with, and says what was asked", async () => {
        const ticket = await signedTicket(secret, asked);
        expect(isSigned(ticket)).toBe(true);
        expect(ticket).toMatch(/^p1\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]{43}$/);
        expect(peek(ticket)).toEqual(asked);
        expect(await checked(secret, ticket)).toEqual(asked);
    });
    it("does not check under another secret, once anything in it is changed, or past its five minutes", async () => {
        const now = 1_800_000_000_000;
        const ticket = await signedTicket(secret, asked, now);
        expect(await checked(new Uint8Array(32).fill(8), ticket, now)).toBeUndefined();
        const [mark, body, sum] = ticket.split(".");
        const other = toB64Url(new TextEncoder().encode(JSON.stringify({ ...asked, seed: "another", until: now + 300_000, nonce: "x" })));
        expect(await checked(secret, `${mark}.${other}.${sum}`, now)).toBeUndefined();
        // (One character in the middle of the sum is made another one: every bit of it is a bit of the sum.)
        expect(await checked(secret, `${mark}.${body}.${sum.slice(0, 20)}${sum[20] === "A" ? "B" : "A"}${sum.slice(21)}`, now)).toBeUndefined();
        expect(await checked(secret, ticket, now + 299_999)).toEqual(asked);
        expect(await checked(secret, ticket, now + 300_000)).toBeUndefined();
        expect(await checked(secret, "p1.x", now)).toBeUndefined();
        expect(isSigned("5f0c1d2e-0000-4000-8000-000000000000")).toBe(false);
    });
    it("is another ticket each time", async () => {
        expect(await signedTicket(secret, asked)).not.toBe(await signedTicket(secret, asked));
    });

    // ONE REQUEST HAS ONE TEXT. A ticket passes through an app's hands, and where it is kept or compared it is known
    // by its text (page.ts, go-mark.ts). Each of its two parts is base64url, and the last character of such a text
    // can carry bits that are part of no byte: a decoder drops them unasked, so several texts decode to the same
    // bytes. Only the text the maker writes checks.
    const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    /** Every other text of `part` that decodes to the same bytes: its last character with each other value of its `spare` bits. */
    const twinsOf = (part: string, spare: number) => {
        const last = ALPHABET.indexOf(part[part.length - 1]);
        expect(last % (1 << spare), "the maker writes the bits of no byte as zero").toBe(0);
        const twins = Array.from({ length: (1 << spare) - 1 }, (_, i) => part.slice(0, -1) + ALPHABET[last + i + 1]);
        for (const twin of twins) expect(fromB64Url(twin), "another text of the same bytes").toEqual(fromB64Url(part));
        return twins;
    };
    it("ANOTHER TEXT OF THE SAME SUM DOES NOT CHECK: the sum's last character carries four bits of the sum and two of no byte, and each of the three other texts that decode to the same 32 bytes is refused. The ticket as it was made checks", async () => {
        const now = 1_800_000_000_000;
        const ticket = await signedTicket(secret, asked, now);
        const [mark, body, sum] = ticket.split(".");
        const twins = twinsOf(sum, 2);
        expect(twins.length).toBe(3);
        const said: unknown[] = [];
        for (const twin of twins) said.push(await checked(secret, `${mark}.${body}.${twin}`, now));
        expect(said).toEqual([undefined, undefined, undefined]);
        expect(await checked(secret, ticket, now)).toEqual(asked);
    });
    for (const [account, spare] of [
        ["bob", 4],
        ["dave", 2],
    ] as const)
        it(`ANOTHER TEXT OF THE SAME BODY DOES NOT CHECK, under the sum of the ticket as it was made: a body whose last character carries ${spare} bits of no byte (the request of ${account}), each of its ${(1 << spare) - 1} other texts refused. The ticket as it was made checks`, async () => {
            const now = 1_800_000_000_000;
            const request = { ...asked, account };
            const ticket = await signedTicket(secret, request, now);
            const [mark, body, sum] = ticket.split(".");
            expect(body.length % 4, "how many characters the body's last group has").toBe(spare === 4 ? 2 : 3);
            const twins = twinsOf(body, spare);
            const said: unknown[] = [];
            for (const twin of twins) said.push(await checked(secret, `${mark}.${twin}.${sum}`, now));
            expect(said).toEqual(twins.map(() => undefined));
            expect(await checked(secret, ticket, now)).toEqual(request);
        });
});

describe("what is handed through the node (transit.ts)", () => {
    afterEach(() => vi.unstubAllGlobals());
    it("is put under its slot on this host, and taken once by a request with no body", async () => {
        const asked: [string, RequestInit][] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
            asked.push([url, init]);
            return init.method === "PUT" ? new Response(null, { status: 204 }) : new Response("abc.DEF_123-x", { status: 200 });
        });
        await put("key", "abc.DEF_123-x");
        expect(await take("key")).toBe("abc.DEF_123-x");
        expect(asked.map(([url, init]) => `${init.method} ${url}`)).toEqual(["PUT /common/transit/key", "POST /common/transit/key/take"]);
        expect(asked[0][1].body).toBe("abc.DEF_123-x");
        expect(asked[1][1].body).toBeUndefined();
        expect(asked.every(([, init]) => init.credentials === "same-origin")).toBe(true);
    });
    it("is nothing when there is none (404), when the node refuses or fails, or when the request does not arrive", async () => {
        for (const status of [404, 403, 500]) {
            vi.stubGlobal("fetch", async () => new Response("x", { status }));
            expect(await take("key")).toBeUndefined();
        }
        vi.stubGlobal("fetch", async () => Promise.reject(new TypeError("Failed to fetch")));
        expect(await take("key")).toBeUndefined();
        vi.stubGlobal("fetch", async () => new Response("not a value!", { status: 200 }));
        expect(await take("key")).toBeUndefined();
    });
    it("is not put when it is not a value the node carries, or when the node did not keep it", async () => {
        const fetched = vi.fn(async () => new Response(null, { status: 204 }));
        vi.stubGlobal("fetch", fetched);
        await expect(put("key", "")).rejects.toThrow();
        await expect(put("key", "with space")).rejects.toThrow();
        await expect(put("key", "a".repeat(2049))).rejects.toThrow();
        expect(fetched).not.toHaveBeenCalled();
        vi.stubGlobal("fetch", async () => new Response("no", { status: 403 }));
        await expect(put("key", "abc")).rejects.toThrow(/403/);
    });
});

describe("the vault's code and cookies", () => {
    const src = path.resolve(__dirname, "..");
    const files = (dir: string): string[] =>
        fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(path.join(dir, e.name)) : e.name.endsWith(".ts") && !e.name.endsWith(".test.ts") ? [path.join(dir, e.name)] : []));
    it("ONE FILE OF THE VAULT NAMES `document.cookie` (enter/epoch.ts), for the two things the vault keeps there: an account's epoch, and the secret of a hold of what a passkey unlocked. No other script reads or writes a cookie, and nothing names the node's transit cookie", () => {
        const all = files(src);
        expect(all.length).toBeGreaterThan(20);
        const withCookie = all.filter((f) => /document\s*\.\s*cookie|cookieStore/.test(fs.readFileSync(f, "utf8"))).map((f) => path.relative(src, f));
        expect(withCookie).toEqual(["enter/epoch.ts"]);
        const epoch = fs.readFileSync(path.join(src, "enter/epoch.ts"), "utf8");
        expect(epoch).toMatch(/__Host-VE-/);
        expect(epoch).toMatch(/__Host-VH-/);
        for (const f of all) {
            const code = fs
                .readFileSync(f, "utf8")
                .split("\n")
                .filter((line) => !line.trim().startsWith("//") && !line.trim().startsWith("*"))
                .join("\n");
            expect(code, path.relative(src, f)).not.toMatch(/__Host-TRANSIT|vault-key|vault-chosen/);
        }
    });
    it("ONE FILE STANDS IN FOR THE HOST'S COOKIES IN THE VAULT'S TESTS (browser.testkit.ts, whose own test holds that its jar takes a cookie out as a browser does): no other file, test or not, declares a `cookie` setter of its own. A test may put the jar's document in the browser's place; one that read a cookie's write itself took no cookie out, and a sign-out's tests held on it whatever the sign-out removed", () => {
        const every = (dir: string): string[] => fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? every(path.join(dir, e.name)) : e.name.endsWith(".ts") ? [path.join(dir, e.name)] : []));
        const all = every(src);
        expect(all.filter((f) => f.endsWith(".test.ts")).length).toBeGreaterThan(20);
        const withSetter = all.filter((f) => /\bset\s+cookie\s*\(|defineProperty\s*\([^)]*cookie/.test(fs.readFileSync(f, "utf8"))).map((f) => path.relative(src, f));
        expect(withSetter).toEqual(["browser.testkit.ts"]);
    });
});
