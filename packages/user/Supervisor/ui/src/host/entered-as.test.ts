// Who an app is entered as when the key store's sealed record and the
// device's record are both there (entered-as.ts): the sealed record answers,
// a disagreement is said once and names no account, and nothing is repaired.
import { beforeEach, describe, expect, it } from "vitest";

import { accountFor } from "../sign-in/device";
import { behind, enteredAs, takeUpFor } from "./entered-as";
import { stores, text, writer } from "./reader-test-stores";
import { type SessionRead, readSession } from "./session-reader";

const CHAIN = "00000002FB957AC2042A1865BF8B492EBECBBEF8CF4927442928319D4203B57E";
const KEY = Buffer.alloc(32, 7).toString("base64url");
const DEVICE_RECORD = "psibase.accounts.v1";
const readable = (user: string | null): SessionRead => ({ ok: true, session: { user, accounts: [] }, names: undefined });
const unreadable: SessionRead = { ok: false, why: "a test" };

describe("who an app is entered as, from the sealed record and the device's", () => {
    const made = (device: Record<string, string | undefined>) => {
        const lines: string[] = [];
        const reads: string[] = [];
        const ask = enteredAs(
            (app) => (reads.push(app), device[app]),
            (line) => lines.push(line),
        );
        return { ask, lines, reads };
    };
    it("the sealed record is the answer when it can be read; the device's is read too", () => {
        const { ask, lines, reads } = made({ tokens: "alice" });
        expect(ask("tokens", readable("alice"))).toBe("alice");
        expect(reads).toEqual(["tokens"]);
        expect(lines).toEqual([]);
    });
    it("the device's record is the answer only where the sealed one cannot be read, and nothing is logged of it", () => {
        const { ask, lines } = made({ tokens: "bob", symbol: undefined, nft: "" });
        expect(ask("tokens", unreadable)).toBe("bob");
        expect(ask("symbol", unreadable)).toBe("");
        expect(ask("nft", unreadable)).toBe("");
        expect(lines).toEqual([]);
    });
    it("nobody in both (no record, a guest, no choice) is no disagreement", () => {
        const { ask, lines } = made({ tokens: "", symbol: undefined });
        expect(ask("tokens", readable(null))).toBe("");
        expect(ask("symbol", readable(null))).toBe("");
        expect(lines).toEqual([]);
    });
    it("a disagreement: the answer stays the sealed record's, and it is logged naming the app and NOT the accounts", () => {
        const { ask, lines } = made({ tokens: "bobaccount" });
        expect(ask("tokens", readable("aliceaccount"))).toBe("aliceaccount");
        expect(lines).toHaveLength(1);
        expect(lines[0]).toContain("tokens");
        expect(lines[0]).toMatch(/differ/);
        expect(lines[0]).not.toContain("aliceaccount");
        expect(lines[0]).not.toContain("bobaccount");
        // Also when one side is nobody.
        expect(ask("tokens", readable(null))).toBe("");
        expect(lines).toHaveLength(2);
        expect(lines[1]).not.toContain("bobaccount");
    });
    it("is logged ONCE per (app, pair of values): again for another pair, again for another app, never twice for the same", () => {
        const device: Record<string, string | undefined> = { tokens: "bob", symbol: "bob" };
        const { ask, lines } = made(device);
        for (let i = 0; i < 5; ++i) ask("tokens", readable("alice"));
        expect(lines).toHaveLength(1);
        ask("symbol", readable("alice"));
        expect(lines).toHaveLength(2);
        expect(lines[1]).toContain("symbol");
        device.tokens = "carol";
        ask("tokens", readable("alice"));
        ask("tokens", readable("alice"));
        expect(lines).toHaveLength(3);
        // The two agree for a while, then the first pair comes back: it was said already.
        device.tokens = "alice";
        ask("tokens", readable("alice"));
        device.tokens = "bob";
        ask("tokens", readable("alice"));
        expect(lines).toHaveLength(3);
    });
});

describe("a disagreement repairs nothing", () => {
    beforeEach(() => window.localStorage.clear());
    it("leaves both stores byte for byte: the sealed records and the device's record, with the real readers", async () => {
        // The key store says alice; the device's record says bob.
        const w = await writer(KEY);
        const sealed: Record<string, string> = {};
        for (const [bucket, value] of [
            ["logged_in_user", text.encode("alice")],
            ["connected_accounts", Uint8Array.from([4, 0, 0, 0, 4, 0, 0, 0])],
        ] as const) {
            const [name, stored] = await w.seal(`${CHAIN}:non-trx:host:${bucket}:tokens`, value);
            sealed[name] = stored;
        }
        const device = JSON.stringify({ accounts: [{ name: "alice" }, { name: "bob" }], current: "alice", apps: { tokens: "bob" } });
        window.localStorage.setItem(DEVICE_RECORD, device);
        const sealedBefore = JSON.stringify(sealed);
        const all = () => JSON.stringify(Object.keys(window.localStorage).map((k) => [k, window.localStorage.getItem(k)]));
        const deviceBefore = all();

        // (This store throws on anything but getItem, and records every use.)
        const { env, trace } = stores({ local: sealed, clientKey: KEY });
        const lines: string[] = [];
        const ask = enteredAs(accountFor, (line) => lines.push(line));
        for (let i = 0; i < 3; ++i) expect(ask("tokens", await readSession("tokens", CHAIN, env))).toBe("alice");

        expect(lines).toHaveLength(1);
        expect(lines[0]).not.toMatch(/alice|bob/);
        expect(JSON.stringify(sealed)).toBe(sealedBefore);
        expect(all()).toBe(deviceBefore);
        expect(window.localStorage.getItem(DEVICE_RECORD)).toBe(device);
        expect(trace.filter((t) => t.startsWith("local.")).every((t) => t === "local.getItem")).toBe(true);
        expect(trace.some((t) => /createObjectStore|database-made|readwrite|put|delete/.test(t))).toBe(false);
    });
});

describe("whether the key store's record is behind the sign-in pages' (a second account made in the same browser)", () => {
    const sealed = (user: string | null): SessionRead => ({ ok: true, session: { user, accounts: [] }, names: undefined });
    const closed: SessionRead = { ok: false, why: "a test" };
    it("BEHIND: the device names an account for the app and the sealed record says AN EARLIER ACCOUNT, or nobody", () => {
        expect(behind("bob", sealed("alice"), false)).toBe(true);
        expect(behind("bob", sealed(null), false)).toBe(true);
        expect(behind("bob", sealed(""), false)).toBe(true);
    });
    it("not behind: the two agree; the device names nobody (logged out of the app, a guest); the sealed record cannot be read", () => {
        expect(behind("bob", sealed("bob"), false)).toBe(false);
        expect(behind(undefined, sealed("alice"), false)).toBe(false);
        expect(behind("", sealed("alice"), false)).toBe(false);
        expect(behind(undefined, sealed(null), false)).toBe(false);
        expect(behind("bob", closed, false)).toBe(false);
    });

    it("NEVER BEHIND FOR AN ACCOUNT THAT SIGNED OUT: the key store says nobody because the person left, and only the passkey brings them back", () => {
        expect(behind("bob", sealed(null), true)).toBe(false);
        expect(behind("bob", sealed(""), true)).toBe(false);
        expect(behind("bob", sealed("alice"), true)).toBe(false);
    });

    const taken = async (device: Record<string, string | undefined>, read: SessionRead | Error, again = false, app: string | null = "home", out: string[] = []) => {
        const calls: unknown[][] = [];
        const reads: string[] = [];
        await takeUpFor(
            async (...args) => void calls.push(args),
            "https://home.example",
            again,
            app ?? undefined,
            (of) => device[of],
            async (of) => {
                reads.push(of);
                if (read instanceof Error) throw read;
                return read;
            },
            (account) => out.includes(account),
        );
        return { calls, reads };
    };
    it("THE FRAME'S TAKING UP IS TOLD: behind, for the app of the origin, read as it is now", async () => {
        expect(await taken({ home: "bob" }, sealed("alice"))).toEqual({ calls: [["https://home.example", false, true]], reads: ["home"] });
        expect(await taken({ home: "bob", tokens: "carol" }, sealed("bob"), true)).toEqual({ calls: [["https://home.example", true, false]], reads: ["home"] });
        expect((await taken({ tokens: "bob" }, sealed("alice"))).calls).toEqual([["https://home.example", false, false]]);
        expect((await taken({ home: "bob" }, closed)).calls).toEqual([["https://home.example", false, false]]);
    });
    it("AFTER SIGN OUT NOTHING IS TAKEN UP FOR THE ACCOUNT: the device still names it for an app, the key store says nobody, and the frame is told NOT behind; another account of the browser is taken up as before", async () => {
        // (Home's Sign out as bob left the device's record naming bob for tokens, marked signed out.)
        expect((await taken({ home: "bob" }, sealed(null), false, "home", ["bob"])).calls).toEqual([["https://home.example", false, false]]);
        expect((await taken({ home: "bob" }, sealed("alice"), true, "home", ["bob"])).calls).toEqual([["https://home.example", true, false]]);
        // (alice signed out; bob, whom the device names for the app, did not.)
        expect((await taken({ home: "bob" }, sealed(null), false, "home", ["alice"])).calls).toEqual([["https://home.example", false, true]]);
    });
    it("an origin that is no app's: told not behind, and nothing is read", async () => {
        expect(await taken({ home: "bob" }, sealed("alice"), false, null)).toEqual({ calls: [["https://home.example", false, false]], reads: [] });
    });
    it("a reading or a taking up that fails resolves all the same; no seed: nothing is read", async () => {
        expect((await taken({ home: "bob" }, new Error("no store"))).calls).toEqual([]);
        await expect(takeUpFor(async () => Promise.reject(new Error("no")), "https://home.example", false, "home", () => "bob", async () => sealed("alice"), () => false)).resolves.toBeUndefined();
        let read = 0;
        await takeUpFor(undefined, "https://home.example", false, "home", () => "bob", async () => (++read, sealed("alice")), () => false);
        expect(read).toBe(0);
    });
});
