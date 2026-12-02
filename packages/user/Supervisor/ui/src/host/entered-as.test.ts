// Who an app is entered as when the key store's sealed record and the
// device's record are both there (entered-as.ts): the sealed record answers,
// a disagreement is said once and names no account, and nothing is repaired.
import { beforeEach, describe, expect, it } from "vitest";

import { accountFor } from "../sign-in/device";
import { enteredAs } from "./entered-as";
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
        const { ask, lines, reads } = made({ tokens2: "alice" });
        expect(ask("tokens2", readable("alice"))).toBe("alice");
        expect(reads).toEqual(["tokens2"]);
        expect(lines).toEqual([]);
    });
    it("the device's record is the answer only where the sealed one cannot be read, and nothing is logged of it", () => {
        const { ask, lines } = made({ tokens2: "bob", symbol: undefined, nft: "" });
        expect(ask("tokens2", unreadable)).toBe("bob");
        expect(ask("symbol", unreadable)).toBe("");
        expect(ask("nft", unreadable)).toBe("");
        expect(lines).toEqual([]);
    });
    it("nobody in both (no record, a guest, no choice) is no disagreement", () => {
        const { ask, lines } = made({ tokens2: "", symbol: undefined });
        expect(ask("tokens2", readable(null))).toBe("");
        expect(ask("symbol", readable(null))).toBe("");
        expect(lines).toEqual([]);
    });
    it("a disagreement: the answer stays the sealed record's, and it is logged naming the app and NOT the accounts", () => {
        const { ask, lines } = made({ tokens2: "bobaccount" });
        expect(ask("tokens2", readable("aliceaccount"))).toBe("aliceaccount");
        expect(lines).toHaveLength(1);
        expect(lines[0]).toContain("tokens2");
        expect(lines[0]).toMatch(/differ/);
        expect(lines[0]).not.toContain("aliceaccount");
        expect(lines[0]).not.toContain("bobaccount");
        // Also when one side is nobody.
        expect(ask("tokens2", readable(null))).toBe("");
        expect(lines).toHaveLength(2);
        expect(lines[1]).not.toContain("bobaccount");
    });
    it("is logged ONCE per (app, pair of values): again for another pair, again for another app, never twice for the same", () => {
        const device: Record<string, string | undefined> = { tokens2: "bob", symbol: "bob" };
        const { ask, lines } = made(device);
        for (let i = 0; i < 5; ++i) ask("tokens2", readable("alice"));
        expect(lines).toHaveLength(1);
        ask("symbol", readable("alice"));
        expect(lines).toHaveLength(2);
        expect(lines[1]).toContain("symbol");
        device.tokens2 = "carol";
        ask("tokens2", readable("alice"));
        ask("tokens2", readable("alice"));
        expect(lines).toHaveLength(3);
        // The two agree for a while, then the first pair comes back: it was said already.
        device.tokens2 = "alice";
        ask("tokens2", readable("alice"));
        device.tokens2 = "bob";
        ask("tokens2", readable("alice"));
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
            const [name, stored] = await w.seal(`${CHAIN}:non-trx:host:${bucket}:tokens2`, value);
            sealed[name] = stored;
        }
        const device = JSON.stringify({ accounts: [{ name: "alice" }, { name: "bob" }], current: "alice", apps: { tokens2: "bob" } });
        window.localStorage.setItem(DEVICE_RECORD, device);
        const sealedBefore = JSON.stringify(sealed);
        const all = () => JSON.stringify(Object.keys(window.localStorage).map((k) => [k, window.localStorage.getItem(k)]));
        const deviceBefore = all();

        // (This store throws on anything but getItem, and records every use.)
        const { env, trace } = stores({ local: sealed, clientKey: KEY });
        const lines: string[] = [];
        const ask = enteredAs(accountFor, (line) => lines.push(line));
        for (let i = 0; i < 3; ++i) expect(ask("tokens2", await readSession("tokens2", CHAIN, env))).toBe("alice");

        expect(lines).toHaveLength(1);
        expect(lines[0]).not.toMatch(/alice|bob/);
        expect(JSON.stringify(sealed)).toBe(sealedBefore);
        expect(all()).toBe(deviceBefore);
        expect(window.localStorage.getItem(DEVICE_RECORD)).toBe(device);
        expect(trace.filter((t) => t.startsWith("local.")).every((t) => t === "local.getItem")).toBe(true);
        expect(trace.some((t) => /createObjectStore|database-made|readwrite|put|delete/.test(t))).toBe(false);
    });
});
