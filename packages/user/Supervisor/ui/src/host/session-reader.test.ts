// The session reader (session-reader.ts) against its rules: it answers what
// the legacy path wrote (records captured from a chain in four states), it
// writes nothing, and anything unexpected is no answer.
import { describe, expect, it } from "vitest";

import { SAFARI, stores, subtle, text, writer } from "./reader-test-stores";
import fixture from "./session-reader.fixture.json";
import { connectedAccountsOf, readSession } from "./session-reader";
import { openStore } from "./token-reader";

const CHAIN = "00000002FB957AC2042A1865BF8B492EBECBBEF8CF4927442928319D4203B57E";
const KEY = Buffer.alloc(32, 7).toString("base64url");
const [A, B] = fixture.users;

/** `ConnectedAccounts { accounts }` as psio writes it (the layout stated in session-reader.ts). */
const pssz = (names: string[]) => {
    const parts = names.map((n) => text.encode(n));
    const list = new Uint8Array(parts.reduce((sum, p) => sum + 4 + p.length, 0));
    const view = new DataView(list.buffer);
    let at = 4 * parts.length;
    parts.forEach((p, i) => {
        view.setUint32(4 * i, at, true);
        list.set(p, at);
        at += p.length;
    });
    const out = new Uint8Array(8 + list.length);
    new DataView(out.buffer).setUint32(0, 4, true);
    new DataView(out.buffer).setUint32(4, 4, true);
    out.set(list, 8);
    return out;
};
const words = (...values: number[]) => {
    const out = new Uint8Array(4 * values.length);
    values.forEach((v, i) => new DataView(out.buffer).setUint32(4 * i, v, true));
    return out;
};
const join = (...parts: Uint8Array[]) => Uint8Array.from(parts.flatMap((p) => [...p]));

/** A store as the legacy path leaves it for an app, with what a test changes. `null`: no such record. */
const made = async (change: { user?: Uint8Array | null; accounts?: Uint8Array | null; app?: string } = {}) => {
    const w = await writer(KEY);
    const app = change.app ?? "tokens2";
    const local: Record<string, string> = {};
    const un = await w.name(`${CHAIN}:non-trx:host:logged_in_user:${app}`);
    const an = await w.name(`${CHAIN}:non-trx:host:connected_accounts:${app}`);
    if (change.user !== null) local[un] = (await w.seal(`${CHAIN}:non-trx:host:logged_in_user:${app}`, change.user ?? text.encode("alice")))[1];
    if (change.accounts !== null)
        local[an] = (await w.seal(`${CHAIN}:non-trx:host:connected_accounts:${app}`, change.accounts ?? pssz(["alice", "bob"])))[1];
    return { local, un, an, w };
};
const why = async (run: Promise<{ ok: boolean; why?: string }>) => {
    const read = await run;
    expect(read.ok).toBe(false);
    return read.why;
};
const fixtureRead = (state: keyof typeof fixture.states) => {
    const s = stores({ local: fixture.states[state].local as Record<string, string>, clientKey: fixture.clientKey });
    return { ...s, read: readSession(fixture.app, fixture.chain, s.env) };
};

describe("the session reader answers what the real legacy path wrote (captured from a chain)", () => {
    it("one account signed up at the app", async () => {
        const read = await fixtureRead("one").read;
        expect(read.ok && read.session).toEqual({ user: A, accounts: [A] });
    });
    it("a second account created and entered: it is the user, and both are connected, in the order they were", async () => {
        const read = await fixtureRead("two").read;
        expect(read.ok && read.session).toEqual({ user: B, accounts: [A, B] });
    });
    it("switched back to the first", async () => {
        const read = await fixtureRead("switched").read;
        expect(read.ok && read.session).toEqual({ user: A, accounts: [A, B] });
    });
    it("logged out of the app: nobody, and the accounts stay connected", async () => {
        const read = await fixtureRead("loggedOut").read;
        expect(read.ok && read.session).toEqual({ user: null, accounts: [A, B] });
        expect(Object.keys(fixture.states.loggedOut.local).length).toBe(1);
    });
    it("says the two records' stored names: the names the items have in the store", async () => {
        const read = await fixtureRead("two").read;
        expect(read.ok && read.names && Object.values(read.names).sort()).toEqual(Object.keys(fixture.states.two.local).sort());
    });
    it("holds no token: every token the capture had was retired at the node, and none is in the file", async () => {
        expect(fixture.retired.length).toBeGreaterThan(0);
        for (const t of fixture.retired) {
            expect(t.statusAfterLogout).toBe(401);
            expect(t.sha256).toMatch(/^[0-9a-f]{64}$/);
        }
        // Each state has only the two records session() reads; nothing in the file has a token's form.
        for (const state of Object.values(fixture.states)) expect(Object.keys(state.local).length).toBeLessThanOrEqual(2);
        const w = await writer(fixture.clientKey);
        const allowed = new Set([
            await w.name(`${fixture.chain}:non-trx:host:logged_in_user:${fixture.app}`),
            await w.name(`${fixture.chain}:non-trx:host:connected_accounts:${fixture.app}`),
        ]);
        for (const state of Object.values(fixture.states)) for (const name of Object.keys(state.local)) expect(allowed.has(name)).toBe(true);
        expect(JSON.stringify(fixture)).not.toMatch(/[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}/);
    });
});

describe("the session reader is read-only in fact", () => {
    it("reads two items and the key, under the writer's lock in shared mode, and does nothing else", async () => {
        const { read, trace } = fixtureRead("two");
        expect((await read).ok).toBe(true);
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
    it("a record it cannot read is left as it is: nothing is written, removed or repaired", async () => {
        const m = await made({ accounts: words(8, 4) });
        const before = JSON.stringify(m.local);
        const { env, trace } = stores({ local: m.local, clientKey: KEY });
        expect(await why(readSession("tokens2", CHAIN, env))).toMatch(/another layout/);
        expect(JSON.stringify(m.local)).toBe(before);
        expect(trace.filter((t) => t.startsWith("local."))).toEqual(["local.getItem", "local.getItem"]);
        expect(trace.some((t) => /createObjectStore|database-made|readwrite|put|delete/.test(t))).toBe(false);
    });
    it("does not make the key store when there is none, and makes no key: nobody and no accounts, as the legacy path would find", async () => {
        const { env, trace } = stores({ local: {}, clientKey: undefined, noDatabase: true });
        expect(await readSession("tokens2", CHAIN, env)).toEqual({ ok: true, session: { user: null, accounts: [] }, names: undefined });
        expect(trace).toContain("idb.abort-upgrade");
        expect(trace.some((t) => /createObjectStore|database-made|readwrite|put|delete/.test(t))).toBe(false);
        expect(trace.some((t) => t.startsWith("local."))).toBe(false);
    });
    it("a key store with no key in it: the same, and no key is made", async () => {
        const { env, trace } = stores({ local: {}, clientKey: undefined });
        expect(await readSession("tokens2", CHAIN, env)).toEqual({ ok: true, session: { user: null, accounts: [] }, names: undefined });
        expect(trace.some((t) => /readwrite|put|delete/.test(t))).toBe(false);
    });
    it("keeps nothing between calls: what changed in the store is what the next call answers", async () => {
        const m = await made();
        const s = stores({ local: m.local, clientKey: KEY });
        expect(await readSession("tokens2", CHAIN, s.env)).toMatchObject({ ok: true, session: { user: "alice", accounts: ["alice", "bob"] } });
        delete m.local[m.un];
        expect(await readSession("tokens2", CHAIN, s.env)).toMatchObject({ ok: true, session: { user: null, accounts: ["alice", "bob"] } });
        m.local[m.an] = (await m.w.seal(`${CHAIN}:non-trx:host:connected_accounts:tokens2`, pssz(["bob"])))[1];
        expect(await readSession("tokens2", CHAIN, s.env)).toMatchObject({ ok: true, session: { user: null, accounts: ["bob"] } });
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
        const { env } = stores({ local: (await made()).local, clientKey: KEY });
        expect((await readSession("tokens2", CHAIN, { ...env, subtle: watching })).ok).toBe(true);
        expect(derived.map((k) => [k.algorithm.name, k.extractable, k.usages])).toEqual([
            ["HMAC", false, ["sign"]],
            ["AES-GCM", false, ["decrypt"]],
        ]);
    });
});

describe("the session reader answers each state of the store", () => {
    const session = async (change: Parameters<typeof made>[0], app = "tokens2") => {
        const read = await readSession(app, CHAIN, stores({ local: (await made(change)).local, clientKey: KEY }).env);
        return read.ok ? read.session : read.why;
    };
    it("no record at all: nobody, no accounts", async () => {
        expect(await session({ user: null, accounts: null })).toEqual({ user: null, accounts: [] });
    });
    it("a user and no list (the legacy call answers an empty list)", async () => {
        expect(await session({ accounts: null })).toEqual({ user: "alice", accounts: [] });
    });
    it("an empty list (the last account was disconnected)", async () => {
        expect(await session({ user: null, accounts: pssz([]) })).toEqual({ user: null, accounts: [] });
    });
    it("nothing of one app answers for another", async () => {
        expect(await session({}, "symbol")).toEqual({ user: null, accounts: [] });
    });
    it("another chain's records are not this chain's", async () => {
        const read = await readSession("tokens2", CHAIN.toLowerCase(), stores({ local: (await made()).local, clientKey: KEY }).env);
        expect(read.ok && read.session).toEqual({ user: null, accounts: [] });
    });
});

describe("the session reader fails closed", () => {
    const fails = async (options: Parameters<typeof stores>[0], pattern: RegExp, app = "tokens2", chain = CHAIN) => {
        const { env, trace } = stores(options);
        expect(await why(readSession(app, chain, env))).toMatch(pattern);
        return trace;
    };
    it("a WebKit browser whose cookie with the key is not seen: no answer, never \"nobody\" (it may be kept from a framed document)", async () => {
        expect(await fails({ local: (await made()).local, clientKey: KEY, userAgent: SAFARI, cookies: "" }, /sees no cookie/)).toEqual(["cookie.read"]);
        // Also with nothing stored: not "nobody", but no answer.
        expect(await fails({ local: {}, clientKey: undefined, noDatabase: true, userAgent: SAFARI, cookies: "x=y" }, /sees no cookie/)).toEqual(["cookie.read"]);
        // No document (a worker): nothing is touched.
        expect(await fails({ local: (await made()).local, clientKey: KEY, userAgent: SAFARI }, /no document/)).toEqual([]);
    });
    it("a WebKit browser with the key in its cookie: the session is answered from the same records, another app's too, with no IndexedDB", async () => {
        const local = { ...(await made()).local, ...(await made({ app: "shop", user: text.encode("bob"), accounts: pssz(["bob"]) })).local };
        const at = () => stores({ local, clientKey: undefined, noDatabase: true, userAgent: SAFARI, cookies: `__Host-HOSTDB-KEY=${KEY}` });
        const mine = at();
        const read = await readSession("tokens2", CHAIN, mine.env);
        expect(read.ok && read.session).toEqual({ user: "alice", accounts: ["alice", "bob"] });
        expect(mine.trace).toEqual(["cookie.read", "local.getItem", "local.getItem"]);
        const other = await readSession("shop", CHAIN, at().env);
        expect(other.ok && other.session).toEqual({ user: "bob", accounts: ["bob"] });
        // An app never entered on this device: nobody and no accounts (the key is there, the records are not).
        const never = await readSession("never", CHAIN, at().env);
        expect(never.ok && never.session).toEqual({ user: null, accounts: [] });
    });
    it("a WebKit browser with two cookies of the key's name, or one that is not 32 bytes: no answer, never \"nobody\"", async () => {
        const local = (await made()).local;
        await fails({ local, clientKey: undefined, noDatabase: true, userAgent: SAFARI, cookies: `__Host-HOSTDB-KEY=${KEY}; __Host-HOSTDB-KEY=${KEY}` }, /more than one cookie/);
        await fails({ local, clientKey: undefined, noDatabase: true, userAgent: SAFARI, cookies: "__Host-HOSTDB-KEY=AAAA" }, /not 32 bytes/);
    });
    it("a WebKit browser NOT RECOGNIZED as one: the cookie is not looked at; with no key store under this top-level page the answer is what the legacy path's would be there, nobody", async () => {
        const { env, trace } = stores({ local: (await made()).local, clientKey: undefined, noDatabase: true, cookies: `__Host-HOSTDB-KEY=${KEY}` });
        const read = await readSession("tokens2", CHAIN, env);
        expect(read.ok && read.session).toEqual({ user: null, accounts: [] });
        expect(trace).not.toContain("cookie.read");
    });
    it("no lock manager", async () => {
        expect(await fails({ local: (await made()).local, clientKey: KEY, locks: false }, /no lock manager/)).toEqual([]);
    });
    it("a key store of another version or layout", async () => {
        await fails({ local: (await made()).local, clientKey: KEY, version: 2 }, /another version/);
        await fails({ local: (await made()).local, clientKey: KEY, store: "something-else" }, /no such store/);
    });
    it("a client key of another length or form", async () => {
        const { local } = await made();
        await fails({ local, clientKey: Buffer.alloc(31, 7).toString("base64url") }, /not 32 bytes/);
        await fails({ local, clientKey: 7 }, /not 32 bytes/);
    });
    it("nothing to read for (no app, no chain)", async () => {
        const { local } = await made();
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "")).toEqual([]);
        expect(await fails({ local, clientKey: KEY }, /nothing to read for/, "tokens2", "")).toEqual([]);
    });
    it("a record that is not base64, is too short, or has one byte changed", async () => {
        for (const which of ["un", "an"] as const) {
            const a = await made();
            a.local[a[which]] = "not base64 !";
            await fails({ local: a.local, clientKey: KEY }, /does not open/);
            const b = await made();
            b.local[b[which]] = Buffer.alloc(27).toString("base64");
            await fails({ local: b.local, clientKey: KEY }, /does not open/);
            const c = await made();
            const bytes = Buffer.from(c.local[c[which]], "base64");
            bytes[bytes.length - 20] ^= 1;
            c.local[c[which]] = bytes.toString("base64");
            await fails({ local: c.local, clientKey: KEY }, /does not open/);
        }
    });
    it("a record moved under another name (another app's list is not this app's)", async () => {
        const m = await made();
        m.local[m.an] = (await m.w.seal(`${CHAIN}:non-trx:host:connected_accounts:symbol`, pssz(["mallory"])))[1];
        await fails({ local: m.local, clientKey: KEY }, /connected accounts does not open/);
        const n = await made();
        n.local[n.un] = (await n.w.seal(`${CHAIN}:non-trx:host:logged_in_user:symbol`, text.encode("mallory")))[1];
        await fails({ local: n.local, clientKey: KEY }, /entered as does not open/);
    });
    it("a user record that is not an account's name (never a partial answer: the list is not given either)", async () => {
        for (const user of [new Uint8Array([0xff, 0xfe]), text.encode("Alice Smith"), new Uint8Array(0), text.encode("elevenchars"), text.encode("a--b")])
            await fails({ local: (await made({ user })).local, clientKey: KEY }, /not an account's name/);
    });
    it("a list of another layout (never a partial list)", async () => {
        const bad: [string, Uint8Array][] = [
            ["nothing", new Uint8Array(0)],
            ["shorter than its header", words(4)],
            ["another fixed size (a member was added)", join(words(8, 8, 12), words(4), text.encode("alice"))],
            ["an offset that is not right after the fixed region", join(words(4, 8, 0, 4), text.encode("alice"))],
            ["a table of no entries before data", join(words(4, 4, 0), text.encode("alice"))],
            ["a table size that is not whole words", join(words(4, 4, 5), text.encode("alice"))],
            ["a table larger than the list", join(words(4, 4, 12), text.encode("al"))],
            ["a list shorter than one word", join(words(4, 4), new Uint8Array([4, 0]))],
            ["offsets that go back", join(words(4, 4, 12, 16, 14), text.encode("alicebob"))],
            ["an offset past the end", join(words(4, 4, 8, 99), text.encode("alicebob"))],
            ["a name that is not UTF-8", join(words(4, 4, 4), new Uint8Array([0xff, 0xfe]))],
            ["a name that is not an account's", join(words(4, 4, 4), text.encode("Alice Smith"))],
            ["an empty name among them", join(words(4, 4, 8, 13), text.encode("alice"))],
            ["a second name that is not an account's (the first is not answered alone)", pssz(["alice", "NOT ONE"])],
            ["bytes of a String alone (the token record's layout)", text.encode("alice")],
        ];
        for (const [what, bytes] of bad) {
            expect(connectedAccountsOf(bytes), what).toBeUndefined();
            if (bytes.length) await fails({ local: (await made({ accounts: bytes })).local, clientKey: KEY }, /another layout/);
        }
        expect(connectedAccountsOf(pssz(Array.from({ length: 1025 }, () => "a")))).toBeUndefined();
        // And what IS the layout reads back.
        expect(connectedAccountsOf(pssz([]))).toEqual([]);
        expect(connectedAccountsOf(pssz(["alice"]))).toEqual(["alice"]);
        expect(connectedAccountsOf(pssz(["alice", "bob", "carol-2"]))).toEqual(["alice", "bob", "carol-2"]);
        expect(Buffer.from(pssz(["capfhruf"])).toString("hex")).toBe("0400000004000000040000006361706668727566");
    });
    it("a store that throws", async () => {
        const { env } = stores({ local: (await made()).local, clientKey: KEY });
        const throwing = { ...env, local: { getItem: () => { throw new Error("storage refused"); } } };
        expect(await why(readSession("tokens2", CHAIN, throwing))).toMatch(/unexpected: storage refused/);
    });
});

describe("leftover sealed records in localStorage with NO client key", () => {
    // Records sealed under a key this device no longer has (the key store was
    // cleared, or was never made, and the items stayed): nothing here can
    // have been sealed under a key that exists, so the answer is "nobody",
    // and the leftovers are not this file's to remove.
    const leftover = async (options: { noDatabase?: boolean }) => {
        const { local } = await made();
        const before = JSON.stringify(local);
        const names = Object.keys(local);
        const { env, trace } = stores({ local, clientKey: undefined, ...options });
        expect(await readSession("tokens2", CHAIN, env)).toEqual({ ok: true, session: { user: null, accounts: [] }, names: undefined });
        // Byte for byte: the same items, in the same order, with the same text.
        expect(JSON.stringify(local)).toBe(before);
        expect(Object.keys(local)).toEqual(names);
        // Not even read (there is no key to name them by), and nothing made.
        expect(trace.some((t) => t.startsWith("local."))).toBe(false);
        expect(trace.some((t) => /createObjectStore|database-made|readwrite|put|delete/.test(t))).toBe(false);
    };
    it("a key store with no client key in it: { user: null, accounts: [] }, and the records are left byte for byte", async () => {
        await leftover({});
    });
    it("no key store at all: { user: null, accounts: [] }, the records are left byte for byte and no store is made", async () => {
        await leftover({ noDatabase: true });
    });
});

describe("`neverWritten` arises only from exactly \"no key store\" and \"a store of the expected form with no client key\"", () => {
    const opened = async (options: Parameters<typeof stores>[0]) => {
        // (A store of another form is thrown by `openStore`; its callers answer a throw as no answer. Both are "unavailable" here.)
        let o: Awaited<ReturnType<typeof openStore>>;
        try {
            o = await openStore(stores(options).env);
        } catch (e) {
            return `unavailable: ${(e as Error).message}`;
        }
        // And the session reader says the same of it: only `neverWritten` is answered as "nobody".
        const session = await readSession("tokens2", CHAIN, stores(options).env);
        expect(session.ok).toBe(o.ok || o.neverWritten === true);
        return o.ok ? "opened" : o.neverWritten ? "neverWritten" : `unavailable: ${o.why}`;
    };
    it("no key store: neverWritten", async () => {
        expect(await opened({ local: {}, clientKey: undefined, noDatabase: true })).toBe("neverWritten");
    });
    it("a store of the expected form (version, layout) with no client key: neverWritten", async () => {
        expect(await opened({ local: {}, clientKey: undefined })).toBe("neverWritten");
    });
    it("a store of another version stays unavailable, with or without a key in it", async () => {
        expect(await opened({ local: {}, clientKey: undefined, version: 2 })).toMatch(/^unavailable: .*another version/);
        expect(await opened({ local: {}, clientKey: KEY, version: 2 })).toMatch(/^unavailable: .*another version/);
        expect(await opened({ local: {}, clientKey: undefined, version: 0 })).toMatch(/^unavailable: .*another version/);
    });
    it("a store of another layout stays unavailable, with or without a key in it", async () => {
        expect(await opened({ local: {}, clientKey: undefined, store: "something-else" })).toMatch(/^unavailable: .*no such store/);
        expect(await opened({ local: {}, clientKey: KEY, store: "something-else" })).toMatch(/^unavailable: .*no such store/);
    });
    it("a client key of the wrong length or form stays unavailable (null, a number, an empty text, 31 and 33 bytes are not \"no key\")", async () => {
        for (const clientKey of [null, 0, 7, "", Buffer.alloc(31, 7).toString("base64url"), Buffer.alloc(33, 7).toString("base64url"), {}])
            expect(await opened({ local: {}, clientKey })).toMatch(/^unavailable: .*not 32 bytes/);
    });
    it("WebKit and no lock manager stay unavailable, also with no key store", async () => {
        expect(await opened({ local: {}, clientKey: undefined, noDatabase: true, userAgent: SAFARI })).toMatch(/^unavailable: /);
        expect(await opened({ local: {}, clientKey: undefined, noDatabase: true, locks: false })).toMatch(/^unavailable: /);
    });
    it("a record that exists and does not open stays unavailable: the session is not \"nobody\"", async () => {
        // Sealed under another client key than the device's: found under no name of this key's is "no record";
        // put under this key's name it is a record that does not open.
        const m = await made();
        const other = await writer(Buffer.alloc(32, 8).toString("base64url"));
        const [, sealedByOther] = await other.seal(`${CHAIN}:non-trx:host:logged_in_user:tokens2`, text.encode("alice"));
        const local = { ...m.local, [m.un]: sealedByOther };
        const read = await readSession("tokens2", CHAIN, stores({ local, clientKey: KEY }).env);
        expect(read).toEqual({ ok: false, why: "the record of who the app is entered as does not open" });
        const list = await readSession("tokens2", CHAIN, stores({ local: { ...m.local, [m.an]: "AAAA" }, clientKey: KEY }).env);
        expect(list).toEqual({ ok: false, why: "the record of the connected accounts does not open" });
    });
});
