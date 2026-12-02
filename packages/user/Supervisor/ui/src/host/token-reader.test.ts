// The direct reader (token-reader.ts) against its rules: it answers what the
// legacy path wrote, it writes nothing, and anything unexpected is no answer.
import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";

import fixture from "./token-reader.fixture.json";
import { type ReaderEnv, readIdentity } from "./token-reader";

const subtle = webcrypto.subtle as unknown as SubtleCrypto;
const text = new TextEncoder();
const CHROME = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const SAFARI = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15";

/** Everything that was done to the stores, by name. A test of "read-only" reads this. */
type Trace = string[];

/** The supervisor origin's storage as far as the reader may see it, recording every use. */
const stores = (options: {
    local: Record<string, string>;
    clientKey?: unknown;
    /** No database yet: the open is an upgrade from nothing. */
    noDatabase?: boolean;
    version?: number;
    store?: string;
    userAgent?: string;
    locks?: boolean;
}) => {
    const trace: Trace = [];
    const local = new Proxy(
        { getItem: (name: string) => (trace.push("local.getItem"), options.local[name] ?? null) },
        {
            get: (target, property) => {
                if (property === "getItem") return target.getItem;
                trace.push(`local.${String(property)}`);
                return () => {
                    throw new Error(`the reader used localStorage.${String(property)}`);
                };
            },
        },
    );
    const idb = {
        open: (name: string, version?: number) => {
            trace.push(`idb.open ${name}${version === undefined ? "" : ` v${version}`}`);
            const request: any = { result: undefined, transaction: undefined };
            const db = {
                version: options.version ?? 1,
                objectStoreNames: { contains: (s: string) => s === (options.store ?? "device-storage") },
                createObjectStore: (s: string) => trace.push(`idb.createObjectStore ${s}`),
                close: () => trace.push("idb.close"),
                transaction: (store: string, mode: string) => {
                    trace.push(`idb.transaction ${store} ${mode}`);
                    const tx: any = {};
                    const get: any = { result: undefined };
                    tx.objectStore = () => ({
                        get: (key: string) => {
                            trace.push(`idb.get ${key}`);
                            get.result = options.clientKey;
                            queueMicrotask(() => tx.oncomplete?.());
                            return get;
                        },
                        put: () => trace.push("idb.put"),
                        delete: () => trace.push("idb.delete"),
                    });
                    return tx;
                },
            };
            queueMicrotask(() => {
                if (options.noDatabase) {
                    let aborted = false;
                    request.result = db;
                    request.transaction = { abort: () => ((aborted = true), trace.push("idb.abort-upgrade")) };
                    request.onupgradeneeded?.();
                    // An aborted upgrade ends in an error and no database; one that is not aborted makes it.
                    if (aborted) request.onerror?.({ preventDefault: () => undefined });
                    else {
                        trace.push("idb.database-made");
                        request.onsuccess?.();
                    }
                    return;
                }
                request.result = db;
                request.onsuccess?.();
            });
            return request;
        },
    };
    const locks =
        options.locks === false
            ? undefined
            : {
                  request: async (name: string, o: { mode: string }, run: () => Promise<unknown>) => {
                      trace.push(`lock ${name} ${o.mode}`);
                      return run();
                  },
              };
    const env: ReaderEnv = { local, idb: idb as unknown as IDBFactory, locks, subtle, userAgent: options.userAgent ?? CHROME };
    return { env, trace };
};

// The legacy writer, as host:db seals a record (crypto.rs, encrypted.rs, aead.rs): for records this file makes itself.
const writer = async (clientKeyText: string) => {
    const base = await subtle.importKey("raw", Buffer.from(clientKeyText, "base64url"), "HKDF", false, ["deriveKey"]);
    const derive = (info: string, algorithm: any, usage: KeyUsage) =>
        subtle.deriveKey({ name: "HKDF", hash: "SHA-256", salt: new Uint8Array(0), info: text.encode(info) }, base, algorithm, false, [usage]);
    const hmac = await derive("host:db hmac-sha256", { name: "HMAC", hash: "SHA-256", length: 256 }, "sign");
    const aes = await derive("host:db aes-256-gcm", { name: "AES-GCM", length: 256 }, "encrypt");
    const name = async (plain: string) => Buffer.from(await subtle.sign("HMAC", hmac, text.encode(plain))).toString("hex");
    const seal = async (plain: string, value: Uint8Array, as = plain) => {
        const stored = await name(plain);
        const nonce = webcrypto.getRandomValues(new Uint8Array(12));
        const sealed = new Uint8Array(await subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: text.encode(await name(as)) }, aes, value as BufferSource));
        return [stored, Buffer.concat([nonce, sealed]).toString("base64")] as const;
    };
    return { name, seal };
};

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
    it("a WebKit browser (the key is in a cookie there)", async () => {
        const { local } = await made();
        expect(await fails({ local, clientKey: KEY, userAgent: SAFARI }, /not in IndexedDB/)).toEqual([]);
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
