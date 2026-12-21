// The direct reader (token-reader.ts) against its rules: it answers what the
// legacy path wrote, it writes nothing, and anything unexpected is no answer.
import { describe, expect, it, vi } from "vitest";

import { LATER, NOW, SAFARI, stores, subtle, text, writer } from "./reader-test-stores";
import vectors from "../../../../../../doc/consensus/vectors/account-names.json";
import fixture from "./token-reader.fixture.json";
import { type ReaderEnv, readIdentity, tokenOf } from "./token-reader";

const CHAIN = "00000002FB957AC2042A1865BF8B492EBECBBEF8CF4927442928319D4203B57E";
const KEY = Buffer.alloc(32, 7).toString("base64url");
const jwt = (sub: unknown, exp: unknown = LATER) =>
    `${Buffer.from('{"typ":"JWT"}').toString("base64url")}.${Buffer.from(JSON.stringify({ sub, aud: "psibase.localhost", exp })).toString("base64url")}.c2ln`;
/** A store as the legacy path leaves it for alice at tokens, with what a test changes. */
const made = async (change: { user?: Uint8Array; token?: Uint8Array; tokenFor?: string; app?: string } = {}) => {
    const w = await writer(KEY);
    const userName = `${CHAIN}:non-trx:host:logged_in_user:${change.app ?? "tokens"}`;
    const tokenName = `${CHAIN}:non-trx:host:query_tokens-${change.tokenFor ?? "alice"}:${change.app ?? "tokens"}`;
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
        const read = await readIdentity("tokens", "alice", CHAIN, stores({ local, clientKey: KEY }).env);
        expect(read).toEqual({ ok: true, identity: { user: "alice", token: jwt("alice") } });
    });
});

describe("the token's subject is the account's number as text (what the node writes), not the name the person is entered as", () => {
    // Rows of the file every coder reads (doc/consensus/vectors/account-names.json, written by rust/psibase_names):
    // a name whose number holds no spelling, and the text the node writes for that number.
    const textOf = (name: string) => vectors.names.find((row) => row.name === name && row.hashed)?.text ?? "";
    const LONG = "abcdefghijklmnopqrstuvwx";
    const OTHER = "zzzzzzzzzzzzzzzzzzzzzzzz";
    const entered = (user: string, sub: unknown) => made({ user: text.encode(user), tokenFor: user, token: text.encode(jwt(sub)) });
    const read = async (user: string, sub: unknown) => readIdentity("tokens", user, CHAIN, stores({ local: (await entered(user, sub)).local, clientKey: KEY }).env);

    it("an account whose number holds no spelling is answered with its token", async () => {
        expect(textOf(LONG)).toMatch(/^#[a-z2-7]{13}$/);
        expect(await read(LONG, textOf(LONG))).toEqual({ ok: true, identity: { user: LONG, token: jwt(textOf(LONG)) } });
    });
    it("another such account's token is not, nor is the text of a number that is no account's", async () => {
        expect(textOf(OTHER)).toMatch(/^#[a-z2-7]{13}$/);
        expect(textOf(OTHER)).not.toBe(textOf(LONG));
        expect(await why(read(LONG, textOf(OTHER)))).toMatch(/another account's/);
        expect(await why(read(LONG, "#" + "a".repeat(13)))).toMatch(/another account's/);
    });
    it("a subaccount of the account is another account", async () => {
        expect(await why(read("alice", "alice+1"))).toMatch(/another account's/);
        expect(await why(read(LONG, textOf(LONG) + "+1"))).toMatch(/another account's/);
    });
    it("two texts that are no account's are not the same account", () => {
        // (Neither has a number. The reader is given only account names; this is the rule itself.)
        const utf8 = (bytes: Uint8Array) => new TextDecoder().decode(bytes);
        expect(tokenOf(text.encode(jwt("Bob Jones")), "Alice Smith", utf8, NOW)).toEqual({ why: "the token is another account's" });
        expect(tokenOf(text.encode(jwt("alice")), "alice", utf8, NOW)).toEqual({ token: jwt("alice") });
    });
    it("a subject that is not text is refused as another account's, not as a fault of the reader", async () => {
        for (const sub of [5, null, ["alice"], { name: "alice" }, undefined]) expect(await why(read("alice", sub)), JSON.stringify(sub)).toMatch(/another account's/);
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
        expect((await readIdentity("tokens", "alice", CHAIN, s.env)).ok).toBe(true);
        delete local[tn];
        expect(await why(readIdentity("tokens", "alice", CHAIN, s.env))).toMatch(/no record of a token/);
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
        expect((await readIdentity("tokens", "alice", CHAIN, { ...env, subtle: watching })).ok).toBe(true);
        expect(derived.map((k) => [k.algorithm.name, k.extractable, k.usages])).toEqual([
            ["HMAC", false, ["sign"]],
            ["AES-GCM", false, ["decrypt"]],
        ]);
        for (const key of derived) await expect(subtle.exportKey("raw", key)).rejects.toThrow();
    });
});

describe("the direct reader fails closed", () => {
    const fails = async (options: Parameters<typeof stores>[0], pattern: RegExp, app = "tokens", user = "alice", chain = CHAIN) => {
        const { env, trace } = stores(options);
        expect(await why(readIdentity(app, user, chain, env))).toMatch(pattern);
        return trace;
    };
    it("no lock manager", async () => {
        const { local } = await made();
        const trace = await fails({ local, clientKey: KEY, locks: false }, /no lock manager/);
        expect(trace).toEqual([]);
    });
    it("a WebKit browser with no document or no key cookie (the key is in a cookie there, never IndexedDB)", async () => {
        const { local } = await made();
        expect(await fails({ local, clientKey: KEY, userAgent: SAFARI }, /not in IndexedDB/)).toEqual([]);
        const trace = await fails({ local, clientKey: KEY, userAgent: SAFARI, cookie: "a=1; __Host-OTHER=2" }, /not in this browser's cookie/);
        expect(trace).toEqual(["lock hostdb-client-key shared", "cookie.read"]);
        // The same name twice is not a key.
        await fails({ local, clientKey: KEY, userAgent: SAFARI, cookie: `__Host-HOSTDB-KEY=${KEY}; __Host-HOSTDB-KEY=${KEY}` }, /not in this browser's cookie/);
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
        const [, bobs] = await m.w.seal(`${CHAIN}:non-trx:host:query_tokens-bob:tokens`, text.encode(jwt("alice")));
        m.local[m.tn] = bobs;
        await fails({ local: m.local, clientKey: KEY }, /token does not open/);
    });
    it("a user that is not the one the frame's page is entered as", async () => {
        // The store says bob is at tokens and holds a token under alice's name too: alice is not answered.
        const m = await made({ user: text.encode("bob") });
        await fails({ local: m.local, clientKey: KEY }, /another account/);
    });
    it("an app that is not the frame's page's (nothing of one app answers for another)", async () => {
        const { local } = await made();
        await fails({ local, clientKey: KEY }, /no record/, "symbol");
    });
    it("another chain", async () => {
        const { local } = await made();
        await fails({ local, clientKey: KEY }, /no record/, "tokens", "alice", CHAIN.toLowerCase());
    });
    it("a user record that is not an account's name", async () => {
        await fails({ local: (await made({ user: new Uint8Array([0xff, 0xfe]) })).local, clientKey: KEY }, /not an account's name/);
        await fails({ local: (await made({ user: text.encode("Alice Smith") })).local, clientKey: KEY }, /not an account's name/);
        await fails({ local: (await made({ user: new Uint8Array(0) })).local, clientKey: KEY }, /not an account's name/);
        await fails({ local: (await made({ user: text.encode("a".repeat(25)) })).local, clientKey: KEY }, /not an account's name/);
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
    it("a token that has expired, is within the margin of its exp, or has no readable exp", async () => {
        const at = (exp: unknown) => made({ token: text.encode(jwt("alice", exp)) });
        await fails({ local: (await at(NOW / 1000 - 1)).local, clientKey: KEY }, /has expired/);
        await fails({ local: (await at(NOW / 1000 + 30)).local, clientKey: KEY }, /has expired/);
        await fails({ local: (await at(null)).local, clientKey: KEY }, /no readable exp/);
        await fails({ local: (await at(LATER + 0.5)).local, clientKey: KEY }, /no readable exp/);
        await fails({ local: (await at("+1e12")).local, clientKey: KEY }, /no readable exp/);
    });
    it("an exp written as TEXT is no exp, digits or not: the ONE form is a JSON number, as the node writes it", async () => {
        const at = (exp: unknown) => made({ token: text.encode(jwt("alice", exp)) });
        for (const exp of [String(LATER), ` ${LATER}`, `${LATER}.0`, ""]) await fails({ local: (await at(exp)).local, clientKey: KEY }, /no readable exp/);
        // (The same seconds as a number are the answer.)
        const { local } = await at(LATER);
        expect(await readIdentity("tokens", "alice", CHAIN, stores({ local, clientKey: KEY }).env)).toEqual({ ok: true, identity: { user: "alice", token: jwt("alice", LATER) } });
    });
    it("given no clock (as in a browser) the reader goes by the browser's own: the same stored token is the answer before its exp and no answer after it", async () => {
        const { local } = await made();
        vi.useFakeTimers({ toFake: ["Date"] });
        try {
            const read = (seconds: number) => {
                const env: ReaderEnv = stores({ local, clientKey: KEY }).env;
                delete env.now;
                vi.setSystemTime(seconds * 1000);
                return readIdentity("tokens", "alice", CHAIN, env);
            };
            expect(await read(LATER - 3600)).toEqual({ ok: true, identity: { user: "alice", token: jwt("alice") } });
            expect(await why(read(LATER + 1))).toMatch(/has expired/);
        } finally {
            vi.useRealTimers();
        }
    });
    it("nothing to read for (no app, nobody expected, no chain)", async () => {
        const { local } = await made();
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "")).toEqual([]);
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "tokens", "")).toEqual([]);
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "tokens", "alice", "")).toEqual([]);
    });
    it("a store that throws", async () => {
        const { local } = await made();
        const { env } = stores({ local, clientKey: KEY });
        const throwing = { ...env, local: { getItem: () => { throw new Error("storage refused"); } } };
        expect(await why(readIdentity("tokens", "alice", CHAIN, throwing))).toMatch(/unexpected: storage refused/);
    });
});
