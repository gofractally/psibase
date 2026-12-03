// The direct reader (token-reader.ts) against its rules: it answers what the
// legacy path wrote, it writes nothing, and anything unexpected is no answer.
import { describe, expect, it } from "vitest";

import { SAFARI, stores, subtle, text, writer } from "./reader-test-stores";
import fixture from "./token-reader.fixture.json";
import { readIdentity } from "./token-reader";

const CHAIN = "00000002FB957AC2042A1865BF8B492EBECBBEF8CF4927442928319D4203B57E";
const KEY = Buffer.alloc(32, 7).toString("base64url");
const jwt = (sub: string) => `${Buffer.from('{"typ":"JWT"}').toString("base64url")}.${Buffer.from(JSON.stringify({ sub, aud: "psibase.localhost" })).toString("base64url")}.c2ln`;
/** A store as the legacy path leaves it for alice at tokens2, with what a test changes. */
const made = async (change: { user?: Uint8Array; token?: Uint8Array; tokenFor?: string; app?: string } = {}) => {
    const w = await writer(KEY);
    const userName = `${CHAIN}:non-trx:host:logged_in_user:${change.app ?? "tokens2"}`;
    const tokenName = `${CHAIN}:non-trx:host:query_tokens-${change.tokenFor ?? "alice"}:${change.app ?? "tokens2"}`;
    const [un, uv] = await w.seal(userName, change.user ?? text.encode("alice"));
    const [tn, tv] = await w.seal(tokenName, change.token ?? text.encode(jwt("alice")));
    return { local: { [un]: uv, [tn]: tv } as Record<string, string>, un, tn, w, userName, tokenName };
};
const why = async (run: Promise<{ ok: boolean; why?: string }>) => {
    const read = await run;
    expect(read.ok).toBe(false);
    return read.why;
};
const sha256 = async (s: string) => Buffer.from(await subtle.digest("SHA-256", text.encode(s))).toString("hex");

describe("the direct reader answers what the legacy path wrote", () => {
    it("opens a record written by the real legacy path (captured from a chain)", async () => {
        const { env } = stores({ local: fixture.local, clientKey: fixture.clientKey });
        const read = await readIdentity(fixture.app, fixture.user, fixture.chain, env);
        expect(read.ok).toBe(true);
        if (!read.ok) return;
        expect(read.identity.user).toBe(fixture.user);
        // The token itself is not in the repository's text: its length and digest are.
        expect(read.identity.token.length).toBe(fixture.tokenLength);
        expect(await sha256(read.identity.token)).toBe(fixture.tokenSha256);
        expect(Object.keys(read.identity).sort()).toEqual(["token", "user"]);
    });
    it("answers { user, token } for a store made the same way", async () => {
        const { local } = await made();
        const read = await readIdentity("tokens2", "alice", CHAIN, stores({ local, clientKey: KEY }).env);
        expect(read).toEqual({ ok: true, identity: { user: "alice", token: jwt("alice") } });
    });
});

describe("on WebKit the client key is read from the cookie the legacy path keeps it in", () => {
    it("answers { user, token } from the same records, and reads nothing but the cookie and two items (no IndexedDB, nothing set)", async () => {
        const { local } = await made();
        const { env, trace } = stores({ local, clientKey: undefined, noDatabase: true, userAgent: SAFARI, cookies: `a=b; __Host-HOSTDB-KEY=${KEY}; c=d` });
        expect(await readIdentity("tokens2", "alice", CHAIN, env)).toEqual({ ok: true, identity: { user: "alice", token: jwt("alice") } });
        expect(trace).toEqual(["lock hostdb-client-key shared", "cookie.read", "local.getItem", "local.getItem"]);
    });
    it("a cookie with another device's key opens nothing", async () => {
        const { local } = await made();
        const other = Buffer.alloc(32, 9).toString("base64url");
        const { env } = stores({ local, userAgent: SAFARI, cookies: `__Host-HOSTDB-KEY=${other}` });
        expect((await readIdentity("tokens2", "alice", CHAIN, env)).ok).toBe(false);
    });
    it("outside WebKit a cookie of that name is not read at all", async () => {
        const { local } = await made();
        const other = Buffer.alloc(32, 9).toString("base64url");
        const { env, trace } = stores({ local, clientKey: KEY, cookies: `__Host-HOSTDB-KEY=${other}` });
        expect((await readIdentity("tokens2", "alice", CHAIN, env)).ok).toBe(true);
        expect(trace).not.toContain("cookie.read");
    });
});

describe("the direct reader is read-only in fact", () => {
    it("reads two items and the key, under the writer's lock in shared mode, and does nothing else", async () => {
        const { env, trace } = stores({ local: fixture.local, clientKey: fixture.clientKey });
        expect((await readIdentity(fixture.app, fixture.user, fixture.chain, env)).ok).toBe(true);
        expect(trace).toEqual([
            "lock hostdb-client-key shared",
            "idb.open supervisor",
            "idb.transaction device-storage readonly",
            "idb.get HOSTDB-KEY",
            "idb.close",
            "local.getItem",
            "local.getItem",
        ]);
    });
    it("does not make the key store when there is none", async () => {
        const { env, trace } = stores({ local: fixture.local, clientKey: fixture.clientKey, noDatabase: true });
        expect(await why(readIdentity(fixture.app, fixture.user, fixture.chain, env))).toMatch(/no key store yet/);
        expect(trace).toContain("idb.abort-upgrade");
        expect(trace.some((t) => /createObjectStore|database-made|readwrite|put|delete/.test(t))).toBe(false);
        expect(trace.some((t) => t.startsWith("local."))).toBe(false);
    });
    it("keeps nothing between calls: a record that is gone is not answered from memory", async () => {
        const { local, tn } = await made();
        const s = stores({ local, clientKey: KEY });
        expect((await readIdentity("tokens2", "alice", CHAIN, s.env)).ok).toBe(true);
        delete local[tn];
        expect(await why(readIdentity("tokens2", "alice", CHAIN, s.env))).toMatch(/no record of a token/);
    });
    it("derives keys that cannot be exported", async () => {
        const derived: CryptoKey[] = [];
        const watching = new Proxy(subtle, {
            get: (target, property) =>
                property === "deriveKey"
                    ? async (...args: unknown[]) => {
                          const key = await (target.deriveKey as (...a: unknown[]) => Promise<CryptoKey>).apply(target, args);
                          derived.push(key);
                          return key;
                      }
                    : (target as any)[property].bind(target),
        });
        const { local } = await made();
        const { env } = stores({ local, clientKey: KEY });
        expect((await readIdentity("tokens2", "alice", CHAIN, { ...env, subtle: watching })).ok).toBe(true);
        expect(derived.map((k) => [k.algorithm.name, k.extractable, k.usages])).toEqual([
            ["HMAC", false, ["sign"]],
            ["AES-GCM", false, ["decrypt"]],
        ]);
        for (const key of derived) await expect(subtle.exportKey("raw", key)).rejects.toThrow();
    });
});

describe("the direct reader fails closed", () => {
    const fails = async (options: Parameters<typeof stores>[0], pattern: RegExp, app = "tokens2", user = "alice", chain = CHAIN) => {
        const { env, trace } = stores(options);
        expect(await why(readIdentity(app, user, chain, env))).toMatch(pattern);
        return trace;
    };
    it("no lock manager", async () => {
        const { local } = await made();
        const trace = await fails({ local, clientKey: KEY, locks: false }, /no lock manager/);
        expect(trace).toEqual([]);
    });
    it("a WebKit browser whose cookie with the key is not seen (absent, or kept from a framed document): IndexedDB is not asked", async () => {
        const { local } = await made();
        // A key in IndexedDB is not the device's key on WebKit: the legacy path keeps none there.
        expect(await fails({ local, clientKey: KEY, userAgent: SAFARI, cookies: "" }, /sees no cookie/)).toEqual(["lock hostdb-client-key shared", "cookie.read"]);
        expect(await fails({ local, clientKey: KEY, userAgent: SAFARI, cookies: `other=1; __Host-OTHER=${KEY}` }, /sees no cookie/)).toEqual(["lock hostdb-client-key shared", "cookie.read"]);
        // No document to read a cookie from (a worker): nothing is touched.
        expect(await fails({ local, clientKey: KEY, userAgent: SAFARI }, /no document/)).toEqual([]);
    });
    it("a WebKit browser whose cookie is not 32 bytes of base64url", async () => {
        const { local } = await made();
        for (const value of ["", "AAAA", `${KEY}=`, `${KEY}A`, "not base64 at all!"])
            await fails({ local, clientKey: KEY, userAgent: SAFARI, cookies: `__Host-HOSTDB-KEY=${value}` }, /not 32 bytes/);
    });
    it("a key store of another version", async () => {
        const { local } = await made();
        await fails({ local, clientKey: KEY, version: 2 }, /another version/);
    });
    it("a key store of another layout", async () => {
        const { local } = await made();
        await fails({ local, clientKey: KEY, store: "something-else" }, /no such store/);
    });
    it("no client key", async () => {
        const { local } = await made();
        await fails({ local, clientKey: undefined }, /no client key/);
    });
    it("a client key of another length or form", async () => {
        const { local } = await made();
        await fails({ local, clientKey: Buffer.alloc(31, 7).toString("base64url") }, /not 32 bytes/);
        await fails({ local, clientKey: Buffer.alloc(33, 7).toString("base64url") }, /not 32 bytes/);
        await fails({ local, clientKey: Buffer.alloc(32, 255).toString("base64") }, /not 32 bytes/);
        await fails({ local, clientKey: 7 }, /not 32 bytes/);
    });
    it("another client key (nothing is found under its names)", async () => {
        const { local } = await made();
        await fails({ local, clientKey: Buffer.alloc(32, 8).toString("base64url") }, /no record/);
    });
    it("no record of who the app is entered as", async () => {
        const { local, un } = await made();
        delete local[un];
        await fails({ local, clientKey: KEY }, /no record of who/);
    });
    it("no record of a token (never a user without a token)", async () => {
        const { local, tn } = await made();
        delete local[tn];
        await fails({ local, clientKey: KEY }, /no record of a token/);
    });
    it("a record that is not base64, or too short to be one", async () => {
        const a = await made();
        a.local[a.tn] = "not base64 !";
        await fails({ local: a.local, clientKey: KEY }, /token does not open/);
        const b = await made();
        b.local[b.un] = Buffer.alloc(27).toString("base64");
        await fails({ local: b.local, clientKey: KEY }, /entered as does not open/);
    });
    it("a record with one byte changed (AES-GCM refuses it)", async () => {
        for (const which of ["un", "tn"] as const) {
            const m = await made();
            const bytes = Buffer.from(m.local[m[which]], "base64");
            bytes[bytes.length - 20] ^= 1;
            m.local[m[which]] = bytes.toString("base64");
            await fails({ local: m.local, clientKey: KEY }, /does not open/);
        }
    });
    it("a record moved under another name (the name is the associated data)", async () => {
        // bob's token, valid in itself, put where alice's is looked for.
        const m = await made();
        const [, bobs] = await m.w.seal(`${CHAIN}:non-trx:host:query_tokens-bob:tokens2`, text.encode(jwt("alice")));
        m.local[m.tn] = bobs;
        await fails({ local: m.local, clientKey: KEY }, /token does not open/);
    });
    it("a user that is not the one the frame's page is entered as", async () => {
        // The store says bob is at tokens2 and holds a token under alice's name too: alice is not answered.
        const m = await made({ user: text.encode("bob") });
        await fails({ local: m.local, clientKey: KEY }, /another account/);
    });
    it("an app that is not the frame's page's (nothing of one app answers for another)", async () => {
        const { local } = await made();
        await fails({ local, clientKey: KEY }, /no record/, "symbol");
    });
    it("another chain", async () => {
        const { local } = await made();
        await fails({ local, clientKey: KEY }, /no record/, "tokens2", "alice", CHAIN.toLowerCase());
    });
    it("a user record that is not an account's name", async () => {
        await fails({ local: (await made({ user: new Uint8Array([0xff, 0xfe]) })).local, clientKey: KEY }, /not an account's name/);
        await fails({ local: (await made({ user: text.encode("Alice Smith") })).local, clientKey: KEY }, /not an account's name/);
        await fails({ local: (await made({ user: new Uint8Array(0) })).local, clientKey: KEY }, /not an account's name/);
        await fails({ local: (await made({ user: text.encode("elevenchars") })).local, clientKey: KEY }, /not an account's name/);
        await fails({ local: (await made({ user: text.encode("a--b") })).local, clientKey: KEY }, /not an account's name/);
    });
    it("a token record of another layout (a length before the text, bytes that are not text, nothing)", async () => {
        const token = text.encode(jwt("alice"));
        const prefixed = new Uint8Array(4 + token.length);
        new DataView(prefixed.buffer).setUint32(0, token.length, true);
        prefixed.set(token, 4);
        await fails({ local: (await made({ token: prefixed })).local, clientKey: KEY }, /not a token/);
        await fails({ local: (await made({ token: new Uint8Array([0xff, 0xfe, 0x2e]) })).local, clientKey: KEY }, /not a token/);
        await fails({ local: (await made({ token: new Uint8Array(0) })).local, clientKey: KEY }, /not a token/);
        await fails({ local: (await made({ token: text.encode("a.b") })).local, clientKey: KEY }, /not a token/);
    });
    it("a token that names another account, or whose body cannot be read", async () => {
        await fails({ local: (await made({ token: text.encode(jwt("bob")) })).local, clientKey: KEY }, /another account's/);
        await fails({ local: (await made({ token: text.encode("aaaa.bm90IGpzb24.cccc") })).local, clientKey: KEY }, /cannot be read|another account's/);
    });
    it("nothing to read for (no app, nobody expected, no chain)", async () => {
        const { local } = await made();
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "")).toEqual([]);
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "tokens2", "")).toEqual([]);
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "tokens2", "alice", "")).toEqual([]);
    });
    it("a store that throws", async () => {
        const { local } = await made();
        const { env } = stores({ local, clientKey: KEY });
        const throwing = { ...env, local: { getItem: () => { throw new Error("storage refused"); } } };
        expect(await why(readIdentity("tokens2", "alice", CHAIN, throwing))).toMatch(/unexpected: storage refused/);
    });
});
