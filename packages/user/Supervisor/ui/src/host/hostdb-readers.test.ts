// The two readers (session-reader.ts, token-reader.ts) with THE NODE as the
// source of the sealed records, as it will be once the team's PR #2134 is
// on this line: against the fake node (hostdb-fake.ts). THE RULE under
// test (gofractally/psibase#2376): "nobody" only where the node positively
// holds nothing for BOTH session records; a 401, any other status, a
// failure, a row not answered, a row that does not open: NO ANSWER. Never
// "nobody", never a user from before.
// On bytemaster/head the source is localStorage and none of this applies:
// the last block shows that path answers as it always did.
import { describe, expect, it, vi } from "vitest";

import { type FakeHostDb, fakeHostDb } from "./hostdb-fake";
import { type ReadRoute, nodeRows } from "./hostdb-rows";
import { LATER, stores, text, writer } from "./reader-test-stores";
import { readSession } from "./session-reader";
import { readStart } from "./start-reader";
import { type ReaderEnv, bareName, readIdentity } from "./token-reader";

const CHAIN = "00000002FB957AC2042A1865BF8B492EBECBBEF8CF4927442928319D4203B57E";
const KEY = Buffer.alloc(32, 7).toString("base64url");
const APP = "tokens";
const jwt = (sub: string) => `${Buffer.from('{"typ":"JWT"}').toString("base64url")}.${Buffer.from(JSON.stringify({ sub, exp: LATER })).toString("base64url")}.c2ln`;
/** `ConnectedAccounts { accounts }` as psio writes it (the layout stated in session-reader.ts). */
const pssz = (names: string[]) => {
    const parts = names.map((n) => text.encode(n));
    const out = new Uint8Array(8 + parts.reduce((sum, p) => sum + 4 + p.length, 0));
    const view = new DataView(out.buffer);
    view.setUint32(0, 4, true);
    view.setUint32(4, 4, true);
    let at = 4 * parts.length;
    parts.forEach((p, i) => {
        view.setUint32(8 + 4 * i, at, true);
        out.set(p, 8 + at);
        at += p.length;
    });
    return out;
};

type Records = { user?: Uint8Array; accounts?: Uint8Array; tokens?: Record<string, Uint8Array> };
/**
 * A browser the legacy path has started (client key, device cookie) and a
 * node that holds `records` for it, written as the legacy path will write
 * them there: names WITHOUT the chain id, values as raw sealed bytes.
 */
const world = async (records: Records | "never-seen", options: { route?: ReadRoute; clientKey?: unknown; minted?: boolean } = {}) => {
    const node = fakeHostDb();
    const browser = node.browser();
    if (options.minted !== false) await browser.mint();
    const w = await writer(KEY);
    const put = async (plain: string, value: Uint8Array, as = plain) => {
        const [name, sealed] = await w.seal(plain, value, as);
        node.put(browser.device()!, name, Buffer.from(sealed, "base64"));
        return name;
    };
    const names = {
        user: await w.name(bareName("logged_in_user", APP)),
        accounts: await w.name(bareName("connected_accounts", APP)),
        token: (user: string) => w.name(bareName(`query_tokens-${user}`, APP)),
    };
    if (records !== "never-seen") {
        // (A device the node knows: it holds something for it, if only another app's record.)
        await put(bareName("logged_in_user", "another-app"), text.encode("zed"));
        if (records.user) await put(bareName("logged_in_user", APP), records.user);
        if (records.accounts) await put(bareName("connected_accounts", APP), records.accounts);
        for (const [user, token] of Object.entries(records.tokens ?? {})) await put(bareName(`query_tokens-${user}`, APP), token);
    }
    node.seen.length = 0;
    const { env: base, trace } = stores({ local: {}, clientKey: "clientKey" in options ? options.clientKey : KEY });
    const env: ReaderEnv = { ...base, rows: nodeRows(browser.fetch, node.url, options.route) };
    return { node, browser, env, trace, names, put, w };
};
const SIGNED_IN: Records = { user: text.encode("alice"), accounts: pssz(["alice", "bob"]), tokens: { alice: text.encode(jwt("alice")) } };
const NOBODY = { ok: true, session: { user: null, accounts: [] } };
const reads = (node: FakeHostDb) => node.seen.filter((s) => s.path.startsWith("/kv/read")).length;
const unanswered = async (read: Promise<{ ok: boolean; why?: string }>) => {
    const answer = await read;
    expect(answer.ok, JSON.stringify(answer)).toBe(false);
    return (answer as { why: string }).why;
};

describe("the session reader with the records on the node", () => {
    it("both records held (200 + 200): the user and the accounts, in ONE request, localStorage never touched", async () => {
        const { node, env, trace, names } = await world(SIGNED_IN);
        expect(await readSession(APP, "", env)).toEqual({ ok: true, session: { user: "alice", accounts: ["alice", "bob"] }, names: { user: names.user, accounts: names.accounts } });
        expect(node.seen.map((s) => [s.method, s.preflighted, s.status])).toEqual([["GET", false, 200]]);
        expect(trace.filter((t) => t.startsWith("local."))).toEqual([]);
    });
    it("the names asked for carry NO chain id (whatever chain id the caller passes)", async () => {
        const { node, env, names } = await world(SIGNED_IN);
        await readSession(APP, CHAIN, env);
        expect(node.seen[0].path).toBe(`/kv/read?k=${names.user},${names.accounts}`);
    });
    it("one held, one positively absent under a known device (200 + 404): an answer", async () => {
        const a = await world({ user: text.encode("alice") });
        expect(await readSession(APP, "", a.env)).toMatchObject({ ok: true, session: { user: "alice", accounts: [] } });
        const b = await world({ accounts: pssz(["bob"]) });
        expect(await readSession(APP, "", b.env)).toMatchObject({ ok: true, session: { user: null, accounts: ["bob"] } });
    });
    it("both positively absent under a known device (404 + 404): nobody", async () => {
        const { node, browser, env } = await world({});
        expect(node.knows(browser.device())).toBe(true);
        expect(await readSession(APP, "", env)).toMatchObject(NOBODY);
    });
    it("a device the node has never seen (`device: new`): nobody, and the read leaves it unseen", async () => {
        const { node, browser, env } = await world("never-seen");
        expect(await readSession(APP, "", env)).toMatchObject(NOBODY);
        expect(node.knows(browser.device())).toBe(false);
    });
    it("401 (the node was shown no device): NO ANSWER, never nobody", async () => {
        const { env } = await world("never-seen", { minted: false });
        expect(await unanswered(readSession(APP, "", env))).toBe("the node does not know this device");
    });
    it.each([400, 403, 404, 409, 429, 500, 502, 503])("status %i: NO ANSWER", async (status) => {
        for (const records of [SIGNED_IN, {}, "never-seen"] as const) {
            const { node, env } = await world(records);
            node.fail(status);
            expect(await unanswered(readSession(APP, "", env))).toBe(`the node answered ${status}`);
        }
    });
    it("the request fails: NO ANSWER", async () => {
        const { node, env } = await world(SIGNED_IN);
        node.fail("network");
        expect(await unanswered(readSession(APP, "", env))).toMatch(/could not be asked/);
    });
    it("a signed-in user is never answered nobody, and never from before: answer, failure, answer", async () => {
        const { node, env } = await world(SIGNED_IN);
        expect(await readSession(APP, "", env)).toMatchObject({ ok: true, session: { user: "alice" } });
        node.fail(500);
        expect((await readSession(APP, "", env)).ok).toBe(false);
        expect(await readSession(APP, "", env)).toMatchObject({ ok: true, session: { user: "alice" } });
    });
    it("a row that does not open (another key's, a changed byte, moved from another name, too short): NO ANSWER", async () => {
        for (const which of ["user", "accounts"] as const) {
            const other = await writer(Buffer.alloc(32, 8).toString("base64url"));
            const { node, browser, env, names, w } = await world(SIGNED_IN);
            const device = browser.device()!;
            const good = node.rowsOf(device).get(names[which])!;
            const cases: Uint8Array[] = [
                Buffer.from((await other.seal(bareName("logged_in_user", APP), text.encode("alice")))[1], "base64"),
                Uint8Array.from(good, (b, i) => (i === good.length - 1 ? b ^ 1 : b)),
                Buffer.from((await w.seal(bareName("logged_in_user", "another"), text.encode("alice")))[1], "base64"),
                good.subarray(0, 20),
                new Uint8Array(0),
            ];
            for (const sealed of cases) {
                node.put(device, names[which], sealed);
                expect(await unanswered(readSession(APP, "", env))).toMatch(/does not open/);
            }
        }
    });
    it("a row of another layout or content: NO ANSWER", async () => {
        const a = await world({ user: text.encode("Not An Account"), accounts: pssz([]) });
        expect(await unanswered(readSession(APP, "", a.env))).toMatch(/not an account's name/);
        const b = await world({ user: text.encode("alice"), accounts: Uint8Array.from([8, 0, 0, 0, 4, 0, 0, 0]) });
        expect(await unanswered(readSession(APP, "", b.env))).toMatch(/another layout/);
    });
    it("a row the answer deferred: NO ANSWER, though the other row was held", async () => {
        // (That the node defers rows past its answer's bound is hostdb-rows.test.ts's; here: what the reader does with one.)
        const { env } = await world(SIGNED_IN);
        const rows = env.rows!;
        const deferring: ReaderEnv = {
            ...env,
            rows: {
                kind: "node",
                read: async (keys) => {
                    const read = await rows.read(keys);
                    return read.ok ? { ...read, rows: read.rows.map((row, i) => (i === 1 ? { state: "unanswered", why: "deferred: the answer's size bound was reached" } : row)) } : read;
                },
            },
        };
        expect(await unanswered(readSession(APP, "", deferring))).toMatch(/connected accounts were not answered: deferred/);
        const tokenDeferred: ReaderEnv = {
            ...env,
            rows: { kind: "node", read: async (keys) => ({ ok: true, device: "known", rows: keys.map((_, i) => (i === 0 ? { state: "absent" } : { state: "unanswered", why: "deferred" })) }) },
        };
        expect((await readSession(APP, "", tokenDeferred)).ok).toBe(false);
    });
    it("the plain GET routes: a 404 is NO ANSWER (it is what a node that never saw the device answers too)", async () => {
        const a = await world({}, { route: "plain-get" });
        expect(await unanswered(readSession(APP, "", a.env))).toMatch(/does not say that the node knows this device/);
        const b = await world("never-seen", { route: "plain-get" });
        expect((await readSession(APP, "", b.env)).ok).toBe(false);
        const c = await world({ user: text.encode("alice") }, { route: "plain-get" });
        expect((await readSession(APP, "", c.env)).ok).toBe(false);
        // Both held: that is an answer on any route.
        const d = await world(SIGNED_IN, { route: "plain-get" });
        expect(await readSession(APP, "", d.env)).toMatchObject({ ok: true, session: { user: "alice", accounts: ["alice", "bob"] } });
    });
    it("no client key in this browser: NO ANSWER, and the node is not asked (no name can be made)", async () => {
        for (const options of [{ clientKey: undefined }, { clientKey: undefined, minted: false }]) {
            const { node, env } = await world("never-seen", options);
            expect(await unanswered(readSession(APP, "", env))).toBe("no client key");
            expect(node.seen).toEqual([]);
        }
        const noDatabase = stores({ local: {}, noDatabase: true });
        const node = fakeHostDb();
        expect(await unanswered(readSession(APP, "", { ...noDatabase.env, rows: nodeRows(node.browser().fetch, node.url) }))).toBe("there is no key store yet");
    });
    it("the reader itself never mints a device, writes a row or sends anything but the read", async () => {
        for (const records of [SIGNED_IN, {}, "never-seen"] as const) {
            const { node, env } = await world(records);
            await readSession(APP, "", env);
            await readIdentity(APP, "alice", "", env);
            await readStart(APP, "alice", "", env);
            expect(node.seen.every((s) => s.method === "GET" && s.path.startsWith("/kv/read?k=") && !s.preflighted)).toBe(true);
        }
        const fresh = await world("never-seen", { minted: false });
        await readSession(APP, "", fresh.env);
        expect(fresh.browser.jar.size).toBe(0);
    });
});

describe("the light start (the legacy path's own two steps, given to the reader, never made by it)", () => {
    it("401: started once, read once more; a device the node then knows nothing of is nobody", async () => {
        const { node, browser, env } = await world("never-seen", { minted: false });
        let started = 0;
        const start = async () => {
            ++started;
            await browser.mint();
        };
        expect(await readSession(APP, "", { ...env, start })).toMatchObject(NOBODY);
        expect(started).toBe(1);
        expect(node.seen.map((s) => [s.method, s.path.split("?")[0], s.status])).toEqual([
            ["GET", "/kv/read", 401],
            ["POST", "/kv/device", 204],
            ["GET", "/kv/read", 200],
        ]);
    });
    it("no client key: started once (the key is the legacy path's to make), then asked", async () => {
        const node = fakeHostDb();
        const browser = node.browser();
        const options: Parameters<typeof stores>[0] = { local: {}, clientKey: undefined };
        const { env } = stores(options);
        let started = 0;
        const start = async () => {
            ++started;
            options.clientKey = KEY;
            await browser.mint();
        };
        expect(await readSession(APP, "", { ...env, rows: nodeRows(browser.fetch, node.url), start })).toMatchObject(NOBODY);
        expect(started).toBe(1);
    });
    it("a start that does not help, or fails: NO ANSWER, and it is not run twice", async () => {
        const { env } = await world("never-seen", { minted: false });
        let started = 0;
        expect(await unanswered(readSession(APP, "", { ...env, start: async () => void ++started }))).toBe("the node does not know this device");
        expect(started).toBe(1);
        const failing = async () => {
            throw new Error("the device could not be minted");
        };
        expect(await unanswered(readSession(APP, "", { ...env, start: failing }))).toMatch(/could not be minted/);
    });
    it("is not run for any other failure (500, a row that does not open), nor where the records are this browser's", async () => {
        const { node, env } = await world(SIGNED_IN);
        let started = 0;
        const start = async () => void ++started;
        node.fail(500);
        expect((await readSession(APP, "", { ...env, start })).ok).toBe(false);
        const local = stores({ local: {}, clientKey: undefined });
        expect(await readSession(APP, CHAIN, { ...local.env, start })).toMatchObject(NOBODY);
        expect(started).toBe(0);
    });
});

describe("the token reader with the records on the node: never a user without a token", () => {
    it("both records held: the user and the token, one request", async () => {
        const { node, env } = await world(SIGNED_IN);
        expect(await readIdentity(APP, "alice", "", env)).toEqual({ ok: true, identity: { user: "alice", token: jwt("alice") } });
        expect(reads(node)).toBe(1);
    });
    it("no answer for: a record absent (known device or new), 401, a status, a failure, a deferred row", async () => {
        expect(await unanswered(readIdentity(APP, "alice", "", (await world({ user: text.encode("alice") })).env))).toBe("no record of a token");
        expect(await unanswered(readIdentity(APP, "alice", "", (await world({ tokens: SIGNED_IN.tokens })).env))).toBe("no record of who the app is entered as");
        expect((await readIdentity(APP, "alice", "", (await world("never-seen")).env)).ok).toBe(false);
        expect(await unanswered(readIdentity(APP, "alice", "", (await world("never-seen", { minted: false })).env))).toBe("the node does not know this device");
        for (const fault of [403, 500, "network"] as const) {
            const { node, env } = await world(SIGNED_IN);
            node.fail(fault);
            expect((await readIdentity(APP, "alice", "", env)).ok).toBe(false);
        }
        const plain = await world({ user: text.encode("alice") }, { route: "plain-get" });
        expect(await unanswered(readIdentity(APP, "alice", "", plain.env))).toMatch(/the token was not answered/);
    });
    it("no answer for: another user entered, a token row for another user, a token that does not open or is not a token", async () => {
        expect(await unanswered(readIdentity(APP, "bob", "", (await world({ ...SIGNED_IN, tokens: { bob: text.encode(jwt("bob")) } })).env))).toBe("the app is entered as another account");
        expect(await unanswered(readIdentity(APP, "alice", "", (await world({ ...SIGNED_IN, tokens: { alice: text.encode(jwt("bob")) } })).env))).toBe("the token is another account's");
        expect(await unanswered(readIdentity(APP, "alice", "", (await world({ ...SIGNED_IN, tokens: { alice: text.encode("not a token") } })).env))).toBe("the record of the token is not a token");
        // bob's token record put under the name of alice's: it does not open there.
        const moved = await world(SIGNED_IN);
        const sealed = Buffer.from((await moved.w.seal(bareName("query_tokens-bob", APP), text.encode(jwt("alice"))))[1], "base64");
        moved.node.put(moved.browser.device()!, await moved.names.token("alice"), sealed);
        expect(await unanswered(readIdentity(APP, "alice", "", moved.env))).toBe("the record of the token does not open");
    });
});

describe("a page's start in one read (`readStart`)", () => {
    it("the guess is right: session and token in ONE request of three rows", async () => {
        const { node, env, names } = await world(SIGNED_IN);
        expect(await readStart(APP, "alice", "", env)).toEqual({
            ok: true,
            session: { user: "alice", accounts: ["alice", "bob"] },
            identity: { user: "alice", token: jwt("alice") },
            waves: 1,
        });
        expect(node.seen.map((s) => s.path)).toEqual([`/kv/read?k=${names.user},${names.accounts},${await names.token("alice")}`]);
    });
    it("the guess is wrong, absent or not a name: TWO waves, and the answer is who the sealed record names, never the guess", async () => {
        for (const guess of ["bob", undefined, "Not A Name"]) {
            const { node, env, names } = await world({ ...SIGNED_IN, tokens: { alice: text.encode(jwt("alice")), bob: text.encode(jwt("bob")) } });
            expect(await readStart(APP, guess, "", env)).toMatchObject({ ok: true, session: { user: "alice" }, identity: { user: "alice", token: jwt("alice") }, waves: 2 });
            expect(reads(node)).toBe(2);
            expect(node.seen[1].path).toBe(`/kv/read?k=${await names.token("alice")}`);
        }
    });
    it("nobody entered (known device or new): nobody, one wave, no token whatever the guess's row holds", async () => {
        const a = await world({ tokens: { alice: text.encode(jwt("alice")) } });
        expect(await readStart(APP, "alice", "", a.env)).toEqual({ ok: true, session: { user: null, accounts: [] }, identity: undefined, waves: 1 });
        const b = await world("never-seen");
        expect(await readStart(APP, undefined, "", b.env)).toEqual({ ok: true, session: { user: null, accounts: [] }, identity: undefined, waves: 1 });
    });
    it("a user whose token record is positively absent: the session, and no identity (as the legacy path answers a user without a token)", async () => {
        const { env } = await world({ user: text.encode("alice") });
        expect(await readStart(APP, "alice", "", env)).toEqual({ ok: true, session: { user: "alice", accounts: [] }, identity: undefined, waves: 1 });
        expect(await readStart(APP, undefined, "", env)).toMatchObject({ ok: true, identity: undefined, waves: 2 });
    });
    it("NO ANSWER AT ALL, not a user without a token: the token's row does not open, is another's, or was not answered", async () => {
        const other = await world({ ...SIGNED_IN, tokens: { alice: text.encode(jwt("bob")) } });
        expect(await unanswered(readStart(APP, "alice", "", other.env))).toBe("the token is another account's");
        const broken = await world(SIGNED_IN);
        broken.node.put(broken.browser.device()!, await broken.names.token("alice"), new Uint8Array(40));
        expect(await unanswered(readStart(APP, "alice", "", broken.env))).toBe("the record of the token does not open");
        expect(await unanswered(readStart(APP, undefined, "", broken.env))).toBe("the record of the token does not open");
        const plain = await world({ user: text.encode("alice"), accounts: pssz(["alice"]) }, { route: "plain-get" });
        expect((await readStart(APP, "alice", "", plain.env)).ok).toBe(false);
    });
    it("NO ANSWER: 401, a status or a failure in the first wave or in the second", async () => {
        expect((await readStart(APP, "alice", "", (await world("never-seen", { minted: false })).env)).ok).toBe(false);
        for (const faults of [[500], ["network"], [200, 500], [200, "network"]] as const) {
            const { node, env } = await world(SIGNED_IN);
            if (faults.length === 1) node.fail(faults[0]);
            else {
                // The first wave answers; the second meets the fault.
                const rows = env.rows!;
                let n = 0;
                env.rows = { kind: "node", read: (keys) => (++n === 2 && node.fail(faults[1]), rows.read(keys)) };
            }
            expect((await readStart(APP, faults.length === 1 ? "alice" : "bob", "", env)).ok, JSON.stringify(faults)).toBe(false);
        }
    });
    it("THE TOKEN'S exp IS HELD TO THE CLOCK THE READER IS GIVEN: past it, or within the margin before it, is NO ANSWER, in one wave or in two; before the margin it is the answer", async () => {
        /** The start read with the clock at `seconds` (the stored token's exp is LATER). */
        const at = async (seconds: number, guess: string | undefined) => {
            const { env } = await world(SIGNED_IN);
            env.now = () => seconds * 1000;
            return readStart(APP, guess, "", env);
        };
        expect(await unanswered(at(LATER + 1, "alice"))).toBe("the token has expired");
        expect(await unanswered(at(LATER + 1, undefined))).toBe("the token has expired");
        expect(await unanswered(at(LATER - 30, "alice"))).toBe("the token has expired");
        expect(await at(LATER - 31, "alice")).toMatchObject({ ok: true, identity: { user: "alice", token: jwt("alice") }, waves: 1 });
    });
    it("given no clock the reader goes by the browser's own: the same stored token is the answer before its exp and NO ANSWER after it", async () => {
        vi.useFakeTimers({ toFake: ["Date"] });
        try {
            const at = async (seconds: number) => {
                const { env } = await world(SIGNED_IN);
                delete env.now;
                vi.setSystemTime(seconds * 1000);
                return readStart(APP, "alice", "", env);
            };
            expect(await at(LATER - 3600)).toMatchObject({ ok: true, identity: { user: "alice", token: jwt("alice") } });
            expect(await unanswered(at(LATER + 1))).toBe("the token has expired");
        } finally {
            vi.useRealTimers();
        }
    });
});

describe("on this line the source is localStorage, and it answers as it always did", () => {
    it("a key and no record IS nobody there; no key is nobody there; names carry the chain id", async () => {
        const withKey = stores({ local: {}, clientKey: KEY });
        expect(await readSession(APP, CHAIN, withKey.env)).toMatchObject(NOBODY);
        expect(withKey.trace.filter((t) => t === "local.getItem").length).toBe(2);
        const noKey = stores({ local: {}, clientKey: undefined });
        expect(await readSession(APP, CHAIN, noKey.env)).toEqual({ ok: true, session: { user: null, accounts: [] }, names: undefined });
        // A record sealed under the node's form of the name is NOT found by the local reader, and the other way about.
        const w = await writer(KEY);
        const [bare, bareValue] = await w.seal(bareName("logged_in_user", APP), text.encode("alice"));
        expect(await readSession(APP, CHAIN, stores({ local: { [bare]: bareValue }, clientKey: KEY }).env)).toMatchObject(NOBODY);
        const [chained, chainedValue] = await w.seal(`${CHAIN}:${bareName("logged_in_user", APP)}`, text.encode("alice"));
        expect(await readSession(APP, CHAIN, stores({ local: { [chained]: chainedValue }, clientKey: KEY }).env)).toMatchObject({ ok: true, session: { user: "alice" } });
        expect(chained).not.toBe(bare);
    });
    it("the chain id is required there, and not on the node", async () => {
        expect((await readSession(APP, "", stores({ local: {}, clientKey: KEY }).env)).ok).toBe(false);
        expect((await readIdentity(APP, "alice", "", stores({ local: {}, clientKey: KEY }).env)).ok).toBe(false);
    });
});
