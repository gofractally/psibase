// The browser's side of the dock's door to an account's published keys (publish-roots-doors.ts): what it hands on of
// the account's record. THE CHECKER BESIDE THE KEY IS HANDED ON AS THE RECORD ANSWERED IT (gofractally/psibase#3275):
// its bytes. This side puts no checker of its own where the record gave none, so that nothing is signed for such
// a key (publish-roots.test.ts). The record's answers are the service's own bytes
// (packages/system/AuthSig/test/vectors/record-pql.json: read, not copied).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { sha256 } from "@noble/hashes/sha256";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../../../../Vault/ui/src/auth-record";
import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { ACCOUNT_MARK, MARKS_TABLE, MARK_FOR_MS, MAX_ACTIONS, OTHER_PASSKEY, PENDING, PUBLISHED, type PublishKind, Publications, REMOVED, ROOTS_MARK_KEY, accountFailedKey, markBytes, markKey, removedMark, rootsFailedKey } from "./publications";
import { keyRowsFailed } from "./publish-roots";
import { rootsDoors } from "./publish-roots-doors";
import { setFold } from "./signed-log";
import { HOST_OWN_APP, HOST_TABLES_DB, HOST_TABLES_ROWS } from "./storage-keys";
import { MAX_PAGE, type TableStore, createTableStore, indexedDbBackend } from "./tables";
import { KEY_EXTENDED, KEY_PLAIN, PUBLISH_ACCOUNT_METHOD, PUBLISH_APP_KEY_METHOD, SET_ROOTS_METHOD, accountNumber, packPublishAppKey } from "./transaction";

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

// THE DEVICE'S MARKS, AS THE DOORS KEEP AND READ THEM: the host's own rows of the table store, kept under a name no
// account can have (storage-keys.ts `HOST_OWN_APP`), so no app's table call names them. On the tests' fake of
// IndexedDB (idb-fake.ts), with the host's own publications (publications.ts) over the same store.
describe("the device's marks of published keys (`hold`, `release`, `held`, `others`, `markFor`, `rootsMarked`)", () => {
    afterEach(() => vi.unstubAllGlobals());
    let made = 0;
    /**
     * A device, and the doors on a chain of its own: the doors keep one backend an account and chain for as long as
     * their module lives, so each test names another chain. `again`: other doors on that chain, as the frame makes
     * them at each request of the dock's. `opens`: how often the database was opened. `store`: the host's own table
     * store for an account on that chain. `fake`: the device's IndexedDB itself (idb-fake.ts).
     */
    const device = () => {
        const fake = fakeIndexedDb();
        const open = vi.spyOn(fake.idb, "open");
        vi.stubGlobal("indexedDB", fake.idb);
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const chain = `c0ffee0${++made}`;
        const unasked = async (): Promise<AppKeySaid> => ({ ok: false, code: "invalid-input", message: "not asked here" });
        const again = () => rootsDoors(chain, async () => undefined, unasked, unasked);
        return { doors: again(), again, opens: () => open.mock.calls.length, store: (account: string) => createTableStore(account, indexedDbBackend(chain, account)), fake };
    };
    /** What a list answered, and how many rows' values were read for it (the fake copies a value each time one is read). */
    const read = async <T>(list: () => Promise<T>): Promise<[T, number]> => {
        const copied = vi.spyOn(globalThis, "structuredClone");
        try {
            const listed = await list();
            return [listed, copied.mock.calls.filter(([value]) => value instanceof Uint8Array).length];
        } finally {
            copied.mockRestore();
        }
    };

    it("the hold the door writes is the mark the host reads, and the marks the host writes are the ones the doors list", async () => {
        const d = device();
        // The host's publications for alice over the device's store: a vault that says its keys and roots, and a
        // directory that holds, for the account, for the app and for the older roots, keys this vault does not make.
        const publications = new Publications({
            user: "alice",
            appKeys: async (request: AppKeyRequest): Promise<AppKeySaid> =>
                request.op === "ks/account-keys" ? { ok: true, value: { firstContact: bytesOf(FIRST) } }
                : request.op === "ks/app-pub" ? { ok: true, value: { key: bytesOf(PLAIN) } }
                : request.op === "ks/app-xpub" ? { ok: true, value: { key: bytesOf(EXTENDED) } }
                : request.op === "ks/roots" ? { ok: true, value: { enc: bytesOf(ENC), sig: bytesOf(SIG) } }
                : { ok: false, code: "invalid-input" },
            query: async (_service, query) =>
                JSON.stringify(query.includes("roots(account:")
                    ? { data: { roots: { account: "alice", state: "roots", roots: { encRoot: hexOf(another(ENC)), sigRoot: SIG } } } }
                    : { data: { keysOf: [{ account: "alice", state: "keys", kind: KEY_PLAIN, key: hexOf(another(PLAIN)), firstContact: hexOf(another(FIRST)) }] } }),
            tables: d.store("alice"),
            now: () => 1_000_000,
        });
        // THE PERSON'S REMOVE, as the door writes it: the host answers the app `removed` and makes no answer to an
        // ask about its key; the door lists it.
        await d.doors.hold("alice", "shop");
        const held = [await publications.answerKind("shop"), await publications.asked("shop", KEY_PLAIN), await d.doors.held("alice"), await d.doors.others("alice"), await d.doors.rootsMarked("alice")];
        // LIFTED: the app's ask goes on to the directory, whose rows hold other keys; the host marks both, and the
        // doors list both, the account's own first.
        await d.doors.release("alice", "shop");
        const lifted = [await publications.asked("shop", KEY_PLAIN), await d.doors.held("alice"), await d.doors.others("alice"), await d.doors.rootsMarked("alice")];
        // THE OLDER ROOTS of another passkey, marked by the host at the account's next transaction (nothing is added).
        const roots = [(await publications.suffix("shop", 1, true)).actions, await d.doors.rootsMarked("alice")];
        expect([held, lifted, roots]).toEqual([["held", REMOVED, ["shop"], [], false], [OTHER_PASSKEY, [], [ACCOUNT_MARK, "shop"], false], [[], true]]);
    });

    // A FAILED READ OF A MARK IS NOT "NO MARK" (publications.ts `markAt`). While the device's marks cannot be read, the
    // host cannot tell an app whose key the person removed from one that was never published: `app_publish` fails as
    // the store's own failure, and a transaction goes as it was, with no row added AND WITH NOTHING SAID: whether a
    // publication was due is not known then. The store's words go to the log. THE APP'S WISH IS KEPT all the same,
    // and meets its mark where that is next read (publications.ts `asked`, `unmet`); a wish that was queued before
    // the ask failed stays what it was.
    /**
     * The host's publications for alice over `tables`. The vault says its keys and roots. THE DIRECTORY HOLDS THIS
     * VAULT'S KEY for the account and its older roots, and NO ROW FOR AN APP: an app that asks is queued, and its row
     * rides its next transaction. `vault`: what the vault was asked. `waited`: what was said of a publication that
     * did not ride ("<why> <app>"; why "": one rides now). `unadded`: the log's lines of a transaction that was given
     * nothing for a failure's sake. `added`: the methods a transaction of `app`'s page is given to carry.
     * `world`: what a test changes. `firstContact`: the key the directory holds for the account. `other`: the words
     * in which the host's own telling of a key that is not this device's fails, where it is to fail. `key`: the key
     * the directory holds for an app, of the plain kind, where it is to hold one. `locked`: the vault does not say
     * its keys (its word: `locked`), for as long as that is set. `noRoots`: the directory holds no pair of older
     * roots for the account, where that is set. `now`: the host's clock, in milliseconds.
     */
    const hostOver = (tables: Pick<TableStore, "get" | "apply">) => {
        const vault: string[] = [];
        const waited: string[] = [];
        const unadded: string[] = [];
        const world: { firstContact: string; other?: string; key?: string; locked?: boolean; noRoots?: boolean; now: number } = { firstContact: FIRST, now: 1_000_000 };
        const publications = new Publications({
            user: "alice",
            appKeys: async (request: AppKeyRequest): Promise<AppKeySaid> => {
                vault.push(request.op);
                if (world.locked) return { ok: false, code: "locked" };
                return request.op === "ks/account-keys" ? { ok: true, value: { firstContact: bytesOf(FIRST) } }
                    : request.op === "ks/app-pub" ? { ok: true, value: { key: bytesOf(PLAIN) } }
                    : request.op === "ks/app-xpub" ? { ok: true, value: { key: bytesOf(EXTENDED) } }
                    : request.op === "ks/roots" ? { ok: true, value: { enc: bytesOf(ENC), sig: bytesOf(SIG) } }
                    : { ok: false, code: "invalid-input" };
            },
            query: async (_service, query) =>
                JSON.stringify(query.includes("roots(account:")
                    ? { data: { roots: world.noRoots ? { account: "alice", state: "no-roots", roots: null } : { account: "alice", state: "roots", roots: { encRoot: ENC, sigRoot: SIG } } } }
                    : { data: { keysOf: [{ account: "alice", state: "first-contact", kind: world.key === undefined ? 0 : KEY_PLAIN, key: world.key ?? "", firstContact: world.firstContact }] } }),
            tables,
            now: () => world.now,
            other: () => {
                if (world.other !== undefined) throw new Error(world.other);
            },
            waits: (why, app) => void waited.push(`${why} ${app}`),
            log: (line) => void (line.startsWith("publication: nothing added") && unadded.push(line)),
        });
        return { publications, vault, waited, unadded, world, added: async (app: string) => (await publications.suffix(app, 1, true)).actions.map((action) => action.method) };
    };
    /** The log's line of a transaction that was given nothing because a mark could not be read, in the store's `words`. */
    const unreadLine = (words: unknown) => `publication: nothing added (a mark could not be read: ${String(words)})`;
    /** How a call ended: its answer, or its failure's words. */
    const ended = (call: Promise<unknown>) => call.then((answer) => ["answered", answer], (e: Error) => ["failed", e.message]);

    /**
     * A device whose HOST'S OPEN OF THE TABLES IS HELD UP: a database as version 1 had it, and a connection to it
     * that has not closed. `h`: the host's publications over it. `words`: the store's own words for it (a read of
     * the app's mark through another store of the device). `opens`: the other connection closes, and the store opens.
     */
    const heldUp = async () => {
        const d = device();
        const old = await new Promise<IDBDatabase>((resolve, reject) => {
            const open = d.fake.idb.open(HOST_TABLES_DB, 1);
            open.onupgradeneeded = () => open.result.createObjectStore(HOST_TABLES_ROWS);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => resolve(open.result);
        });
        const letGo = d.fake.holdUp(HOST_TABLES_DB);
        const h = hostOver(d.store("alice"));
        const words = await ended(d.store("alice").get(HOST_OWN_APP, MARKS_TABLE, markKey("shop")));
        const opens = async () => {
            old.close();
            letGo();
            // (Turns of the microtask queue, which is all the fake answers on: no clock.)
            for (let i = 0; i < 100; ++i) await Promise.resolve();
        };
        return { d, h, words, opens };
    };

    it("WHILE THE TABLES' OPEN IS HELD UP, `app_publish` fails as the store's own failure and nobody is asked; a transaction then carries no row and nothing is said of it (the store's words are logged). THE WISH IS KEPT: once the store opens, the app's row rides its next transaction, with no second ask", async () => {
        const { h, words, opens } = await heldUp();
        const asked = await ended(h.publications.asked("shop", KEY_PLAIN));
        const meanwhile = [await h.added("shop"), [...h.vault], [...h.waited], [...h.unadded]];
        await opens();
        expect([words, asked, meanwhile, await h.added("shop")]).toEqual([
            ["failed", expect.stringMatching(/what the apps saved on this device could not be opened/)],
            words,
            [[], [], [], [unreadLine(words[1])]],
            [PUBLISH_APP_KEY_METHOD],
        ]);
    });

    it("THE KEPT WISH MEETS ITS MARK AT THE APP'S NEXT TRANSACTION, read then. The person removed the key once the store opened: no row rides, then and after, nor once the hold is lifted, as for an app whose ask was answered `removed`; asked again, the row is queued and rides", async () => {
        const { d, h, words, opens } = await heldUp();
        const asked = await ended(h.publications.asked("shop", KEY_PLAIN));
        await opens();
        await d.doors.hold("alice", "shop");
        const removed = [await h.added("shop"), await h.added("shop")];
        await d.doors.release("alice", "shop");
        const lifted = [await h.added("shop"), await h.publications.asked("shop", KEY_PLAIN), await h.added("shop")];
        expect([asked, removed, lifted]).toEqual([words, [[], []], [[], PENDING, [PUBLISH_APP_KEY_METHOD]]]);
    });

    // WHAT A KEPT WISH IS ONCE IT MEETS ITS MARK: what a wish is that `app_publish` met with that mark. Met at the
    // app's next transaction or at its plugin's next ask, whichever reads the mark first. DROPPED where the person
    // removed the key, where the row holds another passkey's key, and where it holds this device's own: once such a
    // mark is gone, nothing rides until the app asks again. KEPT QUEUED, and not added, where two transactions
    // running were refused with it: once that mark is gone, the row rides.
    // (THE LAST MEMBER: its plugin's next ask does at that mark the same with a wish kept as with none. At a removal
    // an ask drops whatever was queued, and after two refusals it queues what is asked for: those two rows hold no
    // rule of a kept wish, and stand under a title of their own.)
    const KINDS: [string, Uint8Array, number, boolean, boolean][] = [
        ["removed by the person", removedMark(1_000_000), REMOVED, false, true],
        ["another passkey's key", markBytes({ what: "other", at: 1_000_000 }), OTHER_PASSKEY, false, false],
        ["this device's own key, published", markBytes({ what: "same", kind: KEY_PLAIN, at: 1_000_000 }), PUBLISHED, false, false],
        ["refused twice running, not yet due again", markBytes({ what: "failed", at: 1_000_000 }), PENDING, true, true],
    ];
    /** What reads the app's mark while it is there, in their order: a transaction of the app's, or its plugin's ask. */
    type Reads = ("transaction" | "ask")[];
    type Met = [string, Reads, Uint8Array, number, boolean];
    /**
     * An ask that fails while the app's mark `kept` is there and cannot be read. Then the mark is read (`reads`): a
     * transaction carries no row, and an ask answers `answer`. Then the mark is gone, and the app's row rides its
     * next transaction or (`stays` false) does not.
     */
    const met = async (reads: Reads, kept: Uint8Array, answer: number, stays: boolean) => {
        const d = device();
        const store = d.store("alice");
        const WORDS = "the tables of this test could not be read";
        let unread = true;
        const h = hostOver({ get: (...read) => (unread ? Promise.reject(new Error(WORDS)) : store.get(...read)), apply: (...write) => store.apply(...write) });
        const row = (value: Uint8Array | null) => store.apply(HOST_OWN_APP, [{ table: MARKS_TABLE, key: markKey("shop"), value, check: false, expect: null }]);
        // The mark is there, and cannot be read: the ask fails. Then it can.
        await row(kept);
        const asked = await ended(h.publications.asked("shop", KEY_PLAIN));
        unread = false;
        const there: unknown[] = [];
        for (const read of reads) there.push(read === "ask" ? await h.publications.asked("shop", KEY_PLAIN) : await h.added("shop"));
        await row(null);
        expect([asked, there, await h.added("shop")]).toEqual([["failed", WORDS], reads.map((read) => (read === "ask" ? answer : [])), stays ? [PUBLISH_APP_KEY_METHOD] : []]);
    };
    it.each(KINDS.map(([mark, kept, answer, stays]): Met => [mark, ["transaction", "transaction"], kept, answer, stays]))(
        "A WISH KEPT WHILE THE APP'S MARK COULD NOT BE READ, and the mark says: %s. Met by the app's next transaction: no row rides while the mark is there, and once it is gone what a wish met with that mark does",
        (_mark, ...row) => met(...row),
    );
    // MET BY ITS PLUGIN'S NEXT ASK, the wish is dropped by that ask where the mark says another passkey's key or this
    // device's own. NO TRANSACTION COMES BETWEEN THE ASK AND THE MARK'S GOING: one would read the mark too and drop
    // the wish itself, and what the ask left of the wish would not show.
    it.each(KINDS.filter(([, , , , alike]) => !alike).map(([mark, kept, answer, stays]): Met => [mark, ["ask"], kept, answer, stays]))(
        "A WISH KEPT WHILE THE APP'S MARK COULD NOT BE READ, and the mark says: %s. Met by its plugin's next ask, WHICH DROPS IT: the ask is answered as one at that mark is, and once the mark is gone no row rides, though no transaction read the mark",
        (_mark, ...row) => met(...row),
    );
    it.each(KINDS.filter(([, , , , alike]) => alike).map(([mark, kept, answer, stays]): Met => [mark, ["ask", "transaction"], kept, answer, stays]))(
        "AN ASK THAT FAILED WHILE THE APP'S MARK COULD NOT BE READ, and the mark says: %s. THEN ITS PLUGIN'S NEXT ASK READS THE MARK AND DOES WHAT AN ASK DOES AT THAT MARK, WISH KEPT OR NOT: removed, it is answered so and no row rides, then or once the hold is lifted; refused twice, it is answered PENDING, and the row is not added while the mark lasts and rides once it is gone",
        (_mark, ...row) => met(...row),
    );

    it("A MARK THAT IS THERE AND CANNOT BE READ: the row of an app the person removed after it was queued does not ride and nothing is said of it, `app_publish` fails in the store's words, and nobody is asked, ALSO WHERE ONLY THE APP'S MARK CANNOT BE READ; read again, the removal holds; and a refusal of the chain's is still taken while the marks cannot be read", async () => {
        const d = device();
        const store = d.store("alice");
        // The host's tables, whose reads of the keys `unread` names fail in these words (a store that cannot be read just now).
        const WORDS = "the tables of this test could not be read";
        let unread: (key: Uint8Array) => boolean = () => false;
        const h = hostOver({ get: (...read) => (unread(read[2]) ? Promise.reject(new Error(WORDS)) : store.get(...read)), apply: (...write) => store.apply(...write) });
        // The app asks while it is free to, and its row is queued. THEN THE PERSON REMOVES IT: the door writes the
        // mark, and the host learns of it only by reading that mark, at the app's next ask or its next transaction.
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        await d.doors.hold("alice", "shop");
        h.vault.length = 0;
        // NO MARK CAN BE READ.
        unread = () => true;
        const none = [await h.added("shop"), await ended(h.publications.asked("shop", KEY_PLAIN)), [...h.vault], [...h.waited], [...h.unadded]];
        // ONLY THE APP'S OWN MARK CANNOT (the account's, read before it, can): the same end.
        h.unadded.length = 0;
        unread = (key) => String(key) === String(markKey("shop"));
        const one = [await h.added("shop"), await ended(h.publications.asked("shop", KEY_PLAIN)), [...h.vault], [...h.waited], [...h.unadded]];
        unread = () => false;
        const read = [await h.added("shop"), await h.publications.asked("shop", KEY_PLAIN), await h.added("shop")];
        // (The hold lifted: the row is queued again and rides. THE CHAIN REFUSES THAT TRANSACTION while the marks
        // cannot be read: that is taken with no failure of its own, so the transaction's failure is the one handed on.)
        await d.doors.release("alice", "shop");
        const again = await h.publications.asked("shop", KEY_PLAIN);
        const carried = await h.publications.suffix("shop", 1, true);
        unread = () => true;
        const refusal = await ended(h.publications.failed(carried, "chain: the transaction was refused"));
        const silent = [[], ["failed", WORDS], [], [], [unreadLine(WORDS)]];
        expect([queued, none, one, read, [again, carried.actions.map((action) => action.method)], refusal]).toEqual([
            PENDING,
            silent,
            silent,
            [[], REMOVED, []],
            [PENDING, [PUBLISH_APP_KEY_METHOD]],
            ["answered", undefined],
        ]);
    });

    // A WISH THAT WAS ALREADY QUEUED WHEN AN ASK FAILED IS NOT A KEPT ONE (publications.ts `asked`). It met its mark
    // when it was queued, and the failed ask changes nothing of it: it stays queued, of the kind it was queued with,
    // and what drops a kept wish where its mark is next read does not drop it.
    /**
     * `hostOver` a device's store whose reads of the marks `marks.unread` names fail in `words`. `askFails`: the app's
     * plugin asks for `kind` WHILE NO MARK CAN BE READ, and how that call ended; after it every mark can be read.
     */
    const overUnread = () => {
        const d = device();
        const store = d.store("alice");
        const words = "the tables of this test could not be read";
        const marks: { unread: (key: Uint8Array) => boolean } = { unread: () => false };
        const h = hostOver({ get: (...read) => (marks.unread(read[2]) ? Promise.reject(new Error(words)) : store.get(...read)), apply: (...write) => store.apply(...write) });
        const askFails = async (kind: PublishKind = KEY_PLAIN) => {
            marks.unread = () => true;
            const how = await ended(h.publications.asked("shop", kind));
            marks.unread = () => false;
            return how;
        };
        return { d, h, words, marks, askFails };
    };

    it("A WISH QUEUED BEFORE THE PERSON'S REMOVE, AND AN ASK THAT FAILS WHILE THE KEY IS HELD: the wish stays queued. A transaction that reads the removal carries no row; ONCE THE PERSON LETS THE APP PUBLISH AGAIN, ITS NEXT TRANSACTION CARRIES THE ROW, with no ask between", async () => {
        const { d, h, words, askFails } = overUnread();
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        await d.doors.hold("alice", "shop");
        const failed = await askFails();
        const held = await h.added("shop");
        // ("Publish again": the hold is lifted, and that press queues nothing.)
        await d.doors.release("alice", "shop");
        expect([queued, failed, held, await h.added("shop")]).toEqual([PENDING, ["failed", words], [], [PUBLISH_APP_KEY_METHOD]]);
    });

    it("A WISH QUEUED BEFORE AN ASK FAILED, AND A VAULT THAT THEN DOES NOT SAY ITS KEYS: the next ask is answered PENDING from the list, with no vault asked, and the wish is still queued: the app's next transaction, with the vault saying its keys again, carries the row", async () => {
        const { h, words, askFails } = overUnread();
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        const failed = await askFails();
        h.world.locked = true;
        h.vault.length = 0;
        const asked = [await h.publications.asked("shop", KEY_PLAIN), [...h.vault]];
        h.world.locked = false;
        expect([queued, failed, asked, await h.added("shop")]).toEqual([PENDING, ["failed", words], [PENDING, []], [PUBLISH_APP_KEY_METHOD]]);
    });

    it("A ROW THAT RIDES A TRANSACTION, AND AN ASK THAT FAILS MEANWHILE: the wish stays queued. The next ask is answered PENDING; THAT TRANSACTION DOES NOT APPLY, AND THE APP'S NEXT TRANSACTION CARRIES THE ROW AGAIN", async () => {
        const { h, words, askFails } = overUnread();
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        const carried = await h.publications.suffix("shop", 1, true);
        const failed = await askFails();
        const asked = await h.publications.asked("shop", KEY_PLAIN);
        // (No refusal of the chain's: nothing is left off the transaction that follows.)
        await h.publications.failed(carried, "host: not sent");
        expect([queued, carried.actions.map((action) => action.method), failed, asked, await h.added("shop")]).toEqual([PENDING, [PUBLISH_APP_KEY_METHOD], ["failed", words], PENDING, [PUBLISH_APP_KEY_METHOD]]);
    });

    it("A WISH QUEUED OF ONE KIND, AND AN ASK FOR THE OTHER KIND THAT FAILS: the app's next transaction carries THE KEY OF THE KIND THAT WAS QUEUED, as that kind", async () => {
        const { h, words, askFails } = overUnread();
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        const failed = await askFails(KEY_EXTENDED);
        // (The action's own bytes: the app, the kind and the key, as the host packs them.)
        const carried = (await h.publications.suffix("shop", 1, true)).actions.map((action) => hexOf(action.data));
        expect([queued, failed, carried]).toEqual([PENDING, ["failed", words], [hexOf(packPublishAppKey(accountNumber("shop")!, KEY_PLAIN, bytesOf(PLAIN)))]]);
    });

    it("A WISH QUEUED OF ONE KIND, AND AN ASK FOR THE OTHER KIND THAT FAILS LATER IN ITS CALL (the app's mark is read, the account's, read after it, is not): the wish keeps its kind, and the app's next transaction carries the key that was queued, as that kind", async () => {
        const { h, words, marks } = overUnread();
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        // (An ask for the other kind is not answered from the list: it goes on to the directory, and the account's
        // mark is read before what the directory holds is marked.)
        marks.unread = (key) => String(key) === String(markKey(ACCOUNT_MARK));
        const failed = await ended(h.publications.asked("shop", KEY_EXTENDED));
        marks.unread = () => false;
        const carried = (await h.publications.suffix("shop", 1, true)).actions.map((action) => hexOf(action.data));
        expect([queued, failed, carried]).toEqual([PENDING, ["failed", words], [hexOf(packPublishAppKey(accountNumber("shop")!, KEY_PLAIN, bytesOf(PLAIN)))]]);
    });

    it("A KEPT WISH IS NOT A QUEUED ONE: asked again while the app's own mark can be read and the account's, read after it, cannot, THE ASK FAILS AND THE WISH IS KEPT AGAIN: the app's row rides its next transaction, with no third ask", async () => {
        const { h, words, marks, askFails } = overUnread();
        // No mark can be read: the ask fails, and the wish is kept (none was queued).
        const first = await askFails();
        // The app's mark is read (there is none), and the wish meets it. The account's, read later in the call, fails.
        marks.unread = (key) => String(key) === String(markKey(ACCOUNT_MARK));
        const second = await ended(h.publications.asked("shop", KEY_PLAIN));
        marks.unread = () => false;
        expect([first, second, await h.added("shop")]).toEqual([["failed", words], ["failed", words], [PUBLISH_APP_KEY_METHOD]]);
    });

    it("THE SILENCE IS OF AN UNREAD MARK, NOT OF EVERY FAILURE: with another reason said before it (no room), a transaction whose marks cannot be read says nothing, neither `failed` nor that one waits or rides; another failure of a transaction's publication is said (`failed`), once; and the next transaction that carries a row says that one rides", async () => {
        const d = device();
        const store = d.store("alice");
        const WORDS = "the tables of this test could not be read";
        let unread = false;
        const h = hostOver({ get: (...read) => (unread ? Promise.reject(new Error(WORDS)) : store.get(...read)), apply: (...write) => store.apply(...write) });
        // A REASON THAT IS NOT `failed`, SAID FIRST: a transaction that has no room for another action.
        const full = [(await h.publications.suffix("shop", MAX_ACTIONS, true)).actions, [...h.waited]];
        // THEN THE MARKS CANNOT BE READ: nothing is said, neither that one waits nor that one rides. (A reason is
        // said once and not again while it stands: said as `failed` here, it would be another than the one said
        // before, and would be said. After `failed` it could not be told from silence.)
        unread = true;
        const silent = [await h.added("shop"), [...h.waited], [...h.unadded]];
        // A FAILURE THAT IS NO MARK'S READ IS SAID, once: the directory holds for the account a key this vault does
        // not make, and the host's own telling of that fails. (A vault that does not answer is not such a failure:
        // it is said in the vault's own word.)
        unread = false;
        h.world.firstContact = hexOf(another(FIRST));
        h.world.other = "the host could not tell it";
        const failed = [await h.added("shop"), [...h.waited], h.unadded.slice(1), await h.added("shop"), [...h.waited]];
        // The app asks and its row rides. THAT is said, once.
        const rides = [await h.publications.asked("shop", KEY_PLAIN), await h.added("shop"), [...h.waited], await h.added("shop"), [...h.waited]];
        expect([full, silent, failed, rides]).toEqual([
            [[], ["no-room shop"]],
            [[], ["no-room shop"], [unreadLine(WORDS)]],
            [[], ["no-room shop", "failed shop"], ["publication: nothing added (the host could not tell it)"], [], ["no-room shop", "failed shop"]],
            [PENDING, [PUBLISH_APP_KEY_METHOD], ["no-room shop", "failed shop", " shop"], [], ["no-room shop", "failed shop", " shop"]],
        ]);
    });

    // `app_publish` READS A MARK LATER IN ITS CALL TOO, once the directory has answered: the account's, and then the
    // app's again, each before what the directory holds is marked. A READ THAT FAILS THERE KEEPS THE WISH as one that
    // fails at the start does, and the wish meets its mark at the next asking.
    const ONE_UNREAD = "one read of the tables of this test failed";
    /**
     * `hostOver` a device's store, of which ONE READ FAILS in `ONE_UNREAD`: the `nth` read of the mark kept under
     * `key` (the key's text). `written`: every row the host wrote, as "<the key's text> <the mark's bytes>".
     */
    const oneUnread = (key: string, nth: number) => {
        const store = device().store("alice");
        const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);
        const written: string[] = [];
        let reads = 0;
        const h = hostOver({
            get: (...read) => (text(read[2]) === key && ++reads === nth ? Promise.reject(new Error(ONE_UNREAD)) : store.get(...read)),
            apply: (...write) => (written.push(...write[1].map((row) => `${text(row.key)} ${row.value ? hexOf(row.value) : "none"}`)), store.apply(...write)),
        });
        return { ...h, written };
    };
    // (The marks the host writes here: the row holds this device's key. The account's, the app's, the older roots'.)
    const ACCOUNT_SAME = `row: ${hexOf(markBytes({ what: "same", kind: 0, at: 1_000_000 }))}`;
    const APP_SAME = `row:shop ${hexOf(markBytes({ what: "same", kind: KEY_PLAIN, at: 1_000_000 }))}`;
    const ROOTS_SAME = `older-roots ${hexOf(markBytes({ what: "same", kind: 0, at: 1_000_000 }))}`;
    type Later = [string, string, string | undefined, string, number, boolean, string[], unknown, string[]];
    /**
     * An ask whose `nth` read of the mark under `unread` fails, the directory holding `key` for the app (none: no
     * row): how it ended, and the marks written before that (`marked`). Then the app's next transaction or (`asks`)
     * its plugin's next ask: what it carried or answered (`answer`), and the marks it wrote (`then`).
     */
    const later = async (key: string | undefined, unread: string, nth: number, asks: boolean, marked: string[], answer: unknown, then: string[]) => {
        const h = oneUnread(unread, nth);
        h.world.key = key;
        const failed = [await ended(h.publications.asked("shop", KEY_PLAIN)), [...h.written]];
        h.written.length = 0;
        const next = [asks ? await h.publications.asked("shop", KEY_PLAIN) : await h.added("shop"), [...h.written]];
        expect([failed, next]).toEqual([[["failed", ONE_UNREAD], marked], [answer, then]]);
    };
    it.each([
        // THE ACCOUNT'S MARK, the first the call reads after the app's: nothing was marked before it. The directory
        // has no row for the app: the kept wish's row rides.
        ["the account's, before anything is marked", "the app's next transaction", undefined, "row:", 1, false, [], [PUBLISH_APP_KEY_METHOD], [ACCOUNT_SAME, ROOTS_SAME]],
        // THE APP'S MARK, READ AGAIN (its first read, at the start, found none): the account's was marked before it.
        // The directory holds this device's key for the app: the kept wish's row is marked as that, and none rides.
        ["the app's, read again once the account's is marked", "the app's next transaction", PLAIN, "row:shop", 2, false, [ACCOUNT_SAME], [], [ACCOUNT_SAME, APP_SAME, ROOTS_SAME]],
    ] as Later[])(
        "`app_publish` WHOSE LATER READ OF A MARK FAILS (%s) fails in the store's words AND KEEPS THE WISH: %s has it meet its mark, and the app's row is marked or rides ONCE",
        (_road, _by, ...row) => later(...row),
    );
    // ITS PLUGIN'S NEXT ASK, on the same two roads. An ask queues or marks the app's row with no wish kept too, so
    // these rows do not show that the wish was kept. What they hold: THE KEPT WISH IS NOT ANSWERED FROM THE LIST
    // (PENDING, with nothing read). It meets its mark at that ask, which goes on to the directory as a first ask does.
    it.each([
        ["the account's, before anything is marked", "its plugin's next ask", undefined, "row:", 1, true, [], PENDING, [ACCOUNT_SAME]],
        ["the app's, read again once the account's is marked", "its plugin's next ask", PLAIN, "row:shop", 2, true, [ACCOUNT_SAME], PUBLISHED, [ACCOUNT_SAME, APP_SAME]],
    ] as Later[])(
        "`app_publish` WHOSE LATER READ OF A MARK FAILS (%s) fails in the store's words; %s IS ANSWERED AS A FIRST ASK IS, NOT FROM THE LIST: what the directory holds is read and marked, and the answer is PENDING where it has no row for the app and PUBLISHED where it holds this device's key",
        (_road, _by, ...row) => later(...row),
    );

    it("`app_publish` THAT FAILS LATER IN ITS CALL FOR ANOTHER REASON THAN A MARK'S READ keeps no wish, as before: the app's next transaction carries no row of its", async () => {
        const d = device();
        const h = hostOver(d.store("alice"));
        // (The directory holds for the account a key this vault does not make, and the host's own telling of that fails.)
        h.world.firstContact = hexOf(another(FIRST));
        h.world.other = "the host could not tell it";
        expect([await ended(h.publications.asked("shop", KEY_PLAIN)), await h.added("shop")]).toEqual([["failed", "the host could not tell it"], []]);
    });

    // A MARK IS READ AGAIN LATER IN A TRANSACTION'S CALL: the account's, once the directory has answered, before
    // what the directory holds is marked. A read that fails THERE is the same case as one that fails at the start.
    it.each([
        ["this vault's own key", FIRST],
        ["a key this vault does not make", hexOf(another(FIRST))],
    ])("A MARK THAT IS READ AT THE START AND CANNOT BE READ LATER IN THE CALL (the directory holds %s for the account): nothing is added and NOTHING IS SAID, and the store's words are logged as a mark's", async (_holds, firstContact) => {
        const d = device();
        const store = d.store("alice");
        const WORDS = "the tables of this test could not be read";
        // (The account's mark: read at the start, and its SECOND read fails.)
        let reads = 0;
        const h = hostOver({ get: (...read) => (String(read[2]) === String(markKey(ACCOUNT_MARK)) && ++reads === 2 ? Promise.reject(new Error(WORDS)) : store.get(...read)), apply: (...write) => store.apply(...write) });
        h.world.firstContact = firstContact;
        expect([await h.added("shop"), reads, h.waited, h.unadded]).toEqual([[], 2, [], [unreadLine(WORDS)]]);
    });

    // THE APP'S MARK IS READ AGAIN LATER IN A TRANSACTION'S CALL TOO, where the directory has come to hold a key for
    // an app whose row is queued: before that key is marked. A read that fails THERE is the same case again, AND THE
    // APP'S MARK IS NOT WRITTEN: the record that could not be read may be the person's removal.
    const APP_OTHER = `row:shop ${hexOf(markBytes({ what: "other", at: 1_000_000 }))}`;
    it.each([
        ["this device's key of the kind asked for", KEY_PLAIN, PLAIN, APP_SAME],
        ["this device's key of the other kind", KEY_EXTENDED, PLAIN, APP_SAME],
        ["a key this vault does not make", KEY_PLAIN, hexOf(another(PLAIN)), APP_OTHER],
    ] as [string, PublishKind, string, string][])(
        "THE APP'S MARK, READ AT THE START OF A TRANSACTION AND NOT READ LATER IN THE CALL (the directory has come to hold, for the app, %s): nothing is added and NOTHING IS SAID, the store's words are logged as a mark's, and THE APP'S MARK IS NOT WRITTEN; the next transaction reads it and writes it",
        async (_holds, kind, key, mark) => {
            // (The app's mark: read by the ask, read at the transaction's start, and its THIRD read fails.)
            const h = oneUnread("row:shop", 3);
            const queued = await h.publications.asked("shop", kind);
            h.world.key = key;
            h.written.length = 0;
            const failed = [await h.added("shop"), [...h.waited], [...h.unadded], [...h.written]];
            h.written.length = 0;
            expect([queued, failed, await h.added("shop"), h.waited, h.written]).toEqual([PENDING, [[], [], [unreadLine(ONE_UNREAD)], [ACCOUNT_SAME]], [], [], [ACCOUNT_SAME, mark, ROOTS_SAME]]);
        },
    );

    it("THE ONE TRANSACTION AFTER A CHAIN'S REFUSAL GOES WITHOUT THE ROW ALSO WHERE ITS MARKS CANNOT BE READ: that one is the transaction that follows, and the row is carried again by the one after it", async () => {
        const d = device();
        const store = d.store("alice");
        let unread = false;
        const h = hostOver({ get: (...read) => (unread ? Promise.reject(new Error("the tables of this test could not be read")) : store.get(...read)), apply: (...write) => store.apply(...write) });
        // The app's row is queued and rides, and THE CHAIN REFUSES THAT TRANSACTION.
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        const carried = await h.publications.suffix("shop", 1, true);
        await h.publications.failed(carried, "chain: the transaction was refused");
        // The transaction that follows: no mark can be read, and it is given nothing. THE ONE AFTER: read, and the row rides.
        unread = true;
        const follows = await h.added("shop");
        unread = false;
        expect([queued, carried.actions.map((action) => action.method), follows, await h.added("shop")]).toEqual([PENDING, [PUBLISH_APP_KEY_METHOD], [], [PUBLISH_APP_KEY_METHOD]]);
    });

    it("THE SAME OF THE ACCOUNT'S ROW AND OF THE OLDER ROOTS: the one transaction after a chain's refusal of them goes without them also where its marks cannot be read, and both are carried again by the one after it", async () => {
        const d = device();
        const store = d.store("alice");
        let unread = false;
        const h = hostOver({ get: (...read) => (unread ? Promise.reject(new Error("the tables of this test could not be read")) : store.get(...read)), apply: (...write) => store.apply(...write) });
        // The directory has no row for the account and no pair of older roots: both ride a transaction of the app's
        // page (the app has asked for no row of its own). THE CHAIN REFUSES THAT TRANSACTION.
        h.world.firstContact = "";
        h.world.noRoots = true;
        const BOTH = [SET_ROOTS_METHOD, PUBLISH_ACCOUNT_METHOD];
        const carried = await h.publications.suffix("shop", 1, true);
        await h.publications.failed(carried, "chain: the transaction was refused");
        // The transaction that follows: no mark can be read, and it is given nothing. THE ONE AFTER: read, and both ride.
        unread = true;
        const follows = await h.added("shop");
        unread = false;
        expect([carried.actions.map((action) => action.method), follows, await h.added("shop")]).toEqual([BOTH, [], BOTH]);
    });

    // NO MARK THE HOST WRITES IS WRITTEN OVER THE PERSON'S REMOVAL (publications.ts `write`; gofractally/psibase#3665).
    // The host reads an app's mark, asks the vault and the directory, and then marks what the directory holds. THE
    // DOCK'S DOOR MAY WRITE THE PERSON'S HOLD IN BETWEEN: the mark is then not written, and the call answers as it
    // does where it reads the removal at its start.
    /**
     * `hostOver` a device's store, where THE DOCK'S DOOR WRITES THE HOLD OF shop's KEY INSIDE A CALL OF THE HOST'S,
     * once, after `race.at` is set. "write": as the host hands its next write of shop's mark to the store (after the
     * host's last look at the record, before the store's transaction of that write). "look": at the host's second
     * read of shop's mark from then on (the first is the read at the call's start, the second the look for the
     * write). `record`: shop's record as the door reads it, and the apps the door lists as held.
     */
    const holdLands = () => {
        const d = device();
        const store = d.store("alice");
        const shop = String(markKey("shop"));
        const race: { at?: "look" | "write"; reads: number } = { reads: 0 };
        const lands = async (at: "look" | "write", key: Uint8Array) => {
            if (race.at !== at || String(key) !== shop || (at === "look" && ++race.reads < 2)) return;
            [race.at, race.reads] = [undefined, 0];
            await d.doors.hold("alice", "shop");
        };
        const h = hostOver({
            get: async (...read) => (await lands("look", read[2]), store.get(...read)),
            apply: async (...write) => (await lands("write", write[1][0].key), store.apply(...write)),
        });
        const record = async () => [await d.doors.markFor("alice", "shop"), await d.doors.held("alice")];
        return { d, h, race, record };
    };
    /** What the directory holds for shop when the hold lands, and the kind of key the app asks for. */
    const HOLDINGS: [string, PublishKind, string][] = [
        ["this device's key of the kind asked for", KEY_PLAIN, PLAIN],
        ["this device's key of the other kind", KEY_EXTENDED, PLAIN],
        ["a key this vault does not make", KEY_PLAIN, hexOf(another(PLAIN))],
    ];
    const CALLS = ["an ask", "a transaction"] as const;
    /**
     * THE CALL IN WHICH THE HOLD LANDS (`at`), the directory holding `key` for shop by then. "an ask": the plugin's
     * `app_publish(kind)`, with a wish OF THE OTHER KIND queued before it. "a transaction": one of the app's page,
     * with the wish of `kind` queued before it. Answers how that wish was queued, and what the call answered (the
     * ask's answer; the methods the transaction was given).
     */
    const raced = async (w: ReturnType<typeof holdLands>, by: (typeof CALLS)[number], at: "look" | "write", kind: PublishKind, key: string) => {
        const queued = await w.h.publications.asked("shop", by === "a transaction" ? kind : kind === KEY_PLAIN ? KEY_EXTENDED : KEY_PLAIN);
        w.h.world.key = key;
        w.race.at = at;
        return [queued, by === "an ask" ? await w.h.publications.asked("shop", kind) : await w.h.added("shop")];
    };
    /** What `raced` answers where no mark is written over the removal: the ask is answered `removed`, the transaction is given nothing. */
    const asAtARemoval = (by: (typeof CALLS)[number]) => [PENDING, by === "an ask" ? REMOVED : []];

    it.each([
        ...HOLDINGS.flatMap(([holds, kind, key]) => CALLS.map((by) => [by, "write", holds, kind, key] as const)),
        ...CALLS.map((by) => [by, "look", ...HOLDINGS[0]] as const),
    ])(
        "THE DOOR WRITES THE PERSON'S HOLD INSIDE %s OF THE HOST'S, at the host's %s of the app's mark (the directory holds %s): NO MARK IS WRITTEN OVER IT. The record is still the removal and the call answers as at a removal; a day later a new ask is answered `removed` and nothing rides",
        async (by, at, _holds, kind, key) => {
            const w = holdLands();
            const call = await raced(w, by, at, kind, key);
            const record = await w.record();
            // THE PERSON'S REMOVE APPLIED (the directory has no row for the app), AND MORE THAN A DAY PASSES: a mark
            // written in the removal's place would have lapsed by now, and the app's row would be queued and ride.
            w.h.world.key = undefined;
            w.h.world.now += MARK_FOR_MS + 1;
            const later = [await w.h.publications.asked("shop", kind), await w.h.added("shop"), await w.record()];
            expect([call, record, later]).toEqual([asAtARemoval(by), ["removed", ["shop"]], [REMOVED, [], ["removed", ["shop"]]]]);
        },
    );

    it.each(HOLDINGS.flatMap(([holds, kind, key]) => CALLS.map((by) => [by, holds, kind, key] as const)))(
        "THE WISH AT A HOLD WRITTEN INSIDE %s (the directory held %s) IS WHAT IT IS AT A REMOVAL READ AT THE CALL'S START: the ask drops what was queued before it, and a transaction leaves its queued wish, which rides once the person lets the app publish again",
        async (by, _holds, kind, key) => {
            const w = holdLands();
            const call = await raced(w, by, "write", kind, key);
            // (The person's Remove applied: the directory has no row for the app. Then "Publish again": the hold is lifted.)
            w.h.world.key = undefined;
            await w.d.doors.release("alice", "shop");
            expect([call, await w.h.added("shop")]).toEqual([asAtARemoval(by), by === "an ask" ? [] : [PUBLISH_APP_KEY_METHOD]]);
        },
    );

    it("THE SAME OF THE MARK OF TWO REFUSALS RUNNING (`failed`): the hold written as that mark is handed to the store is not written over; a day later a new ask is answered `removed` and nothing rides", async () => {
        const w = holdLands();
        const refused = "chain: the transaction was refused";
        const queued = await w.h.publications.asked("shop", KEY_PLAIN);
        // The app's row rides and the chain refuses it; the one transaction that follows goes without it; the one
        // after carries it again, and the chain refuses that one too.
        await w.h.publications.failed(await w.h.publications.suffix("shop", 1, true), refused);
        const follows = await w.h.added("shop");
        const again = await w.h.publications.suffix("shop", 1, true);
        w.race.at = "write";
        await w.h.publications.failed(again, refused);
        const record = await w.record();
        w.h.world.now += MARK_FOR_MS + 1;
        const later = [await w.h.publications.asked("shop", KEY_PLAIN), await w.h.added("shop")];
        expect([queued, follows, again.actions.map((action) => action.method), record, later]).toEqual([PENDING, [], [PUBLISH_APP_KEY_METHOD], ["removed", ["shop"]], [REMOVED, []]]);
    });

    it.each([
        ["`same`", markBytes({ what: "same", kind: KEY_EXTENDED, at: 1 })],
        ["`other`", markBytes({ what: "other", at: 1 })],
        ["`failed`", markBytes({ what: "failed", at: 1 })],
    ])("A RECORD THAT IS NO REMOVAL IS WRITTEN OVER AS BEFORE: an older %s that has lapsed is replaced by the `same` of an ask that finds this device's key", async (_older, older) => {
        const store = device().store("alice");
        const h = hostOver(store);
        await store.apply(HOST_OWN_APP, [{ table: MARKS_TABLE, key: markKey("shop"), value: older, check: false, expect: null }]);
        // (More than a day after the older mark was written.)
        h.world.now = MARK_FOR_MS + 2;
        h.world.key = PLAIN;
        const answered = await h.publications.asked("shop", KEY_PLAIN);
        const kept = await store.get(HOST_OWN_APP, MARKS_TABLE, markKey("shop"));
        expect([answered, kept && hexOf(kept)]).toEqual([PUBLISHED, hexOf(markBytes({ what: "same", kind: KEY_PLAIN, at: MARK_FOR_MS + 2 }))]);
    });

    it("A STORE THAT TAKES NO WRITE OF A MARK (it answers each time that the record is another): the write is tried three times, each after a look of its own, and the ask is answered as where a mark is not kept", async () => {
        const store = device().store("alice");
        const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);
        const tried: string[] = [];
        const h = hostOver({
            get: (...read) => (tried.push(`look ${text(read[2])}`), store.get(...read)),
            apply: async (...write) => (tried.push(`write ${text(write[1][0].key)}`), false),
        });
        h.world.key = PLAIN;
        const answered = await h.publications.asked("shop", KEY_PLAIN);
        // (The first look is the ask's read at its start; the second serves the first write.)
        expect([answered, tried.filter((what) => what.endsWith(" row:shop")).map((what) => what.split(" ")[0])]).toEqual([PUBLISHED, ["look", "look", "write", "look", "write", "look", "write"]]);
    });

    it("THE LOOK FOR A WRITE IS A READ OF A MARK LIKE ANY OTHER: where the look at the older roots' mark fails, the transaction is given nothing and nothing is said (the store's words are logged as a mark's); the next one carries what was due", async () => {
        // (The older roots' mark: read at the transaction's start, and its SECOND read, the look for its write, fails.)
        const h = oneUnread("older-roots", 2);
        // (The directory has no row for the account: its row is due. The older roots there are this vault's: they are to be marked.)
        h.world.firstContact = "";
        expect([await h.added("shop"), [...h.waited], [...h.unadded], await h.added("shop")]).toEqual([[], [], [unreadLine(ONE_UNREAD)], [PUBLISH_ACCOUNT_METHOD]]);
    });

    it("A REFUSAL OF THE CHAIN'S IS TAKEN WITHOUT A FAILURE ALSO WHERE THE LOOK FOR ITS MARK FAILS (`failed` does not reject): no mark is written, and the row is carried by the next transaction", async () => {
        const store = device().store("alice");
        let unread = false;
        const h = hostOver({ get: (...read) => (unread ? Promise.reject(new Error("the tables of this test could not be read")) : store.get(...read)), apply: (...write) => store.apply(...write) });
        const refused = "chain: the transaction was refused";
        const queued = await h.publications.asked("shop", KEY_PLAIN);
        // Refused once; the one transaction that follows goes without the row; the one after carries it and is
        // refused too, WHILE NO MARK CAN BE READ.
        await h.publications.failed(await h.publications.suffix("shop", 1, true), refused);
        const follows = await h.added("shop");
        const again = await h.publications.suffix("shop", 1, true);
        unread = true;
        const taken = await ended(h.publications.failed(again, refused));
        unread = false;
        expect([queued, follows, taken, await h.added("shop")]).toEqual([PENDING, [], ["answered", undefined], [PUBLISH_APP_KEY_METHOD]]);
    });

    it("a list is ONE PAGE over the keys of apps' marks: no other row of the table is read for it, and of more marks than a page has, the most a page has and one row more; A NAMED APP'S MARK IS READ BY ITS KEY, one row, past the page as inside it", async () => {
        const d = device();
        // Apps' marks, every second one a removal and the others a key of another passkey; and beside them the
        // table's other rows: the account's own mark, the older roots', two refusals (their keys sort before the
        // apps'), and a row of a kind nothing writes today, whose key sorts after them.
        const other = markBytes({ what: "other", at: 1 });
        const row = (key: Uint8Array, value: Uint8Array) => ({ table: MARKS_TABLE, key, value, check: false, expect: null });
        const kept = (account: string, apps: string[]) =>
            d.store(account).apply(HOST_OWN_APP, [
                ...apps.map((app, i) => row(markKey(app), i % 2 ? removedMark(1) : other)),
                row(markKey(ACCOUNT_MARK), other),
                row(ROOTS_MARK_KEY, other),
                row(rootsFailedKey("app000"), markBytes({ what: "failed", at: 1 })),
                row(accountFailedKey("app000"), markBytes({ what: "failed", at: 1 })),
                row(new TextEncoder().encode("rows of a later kind"), other),
            ]);
        // alice: more apps' marks than a page has. bob: three.
        const apps = Array.from({ length: MAX_PAGE + 7 }, (_, i) => `app${String(i).padStart(3, "0")}`);
        await kept("alice", apps);
        await kept("bob", apps.slice(0, 3));
        const page = apps.slice(0, MAX_PAGE);
        // (`others` reads the account's own mark beside the page: one row more.)
        expect([await read(() => d.doors.held("alice")), await read(() => d.doors.others("alice")), await read(() => d.doors.held("bob")), await read(() => d.doors.others("bob"))]).toEqual([
            [page.filter((_, i) => i % 2), MAX_PAGE + 1],
            [[ACCOUNT_MARK, ...page.filter((_, i) => !(i % 2))], MAX_PAGE + 2],
            [["app001"], 3],
            [[ACCOUNT_MARK, "app000", "app002"], 4],
        ]);
        // AN APP THAT IS NAMED (`markFor`): its mark is read by its own key, ONE ROW, whether the lists reach it or
        // not. alice's marks inside the page and past it, of both kinds; a mark of another kind (the row holds this
        // device's key), which is neither; an app with no mark; the account's own; and bob, who has no such app.
        await d.store("alice").apply(HOST_OWN_APP, [row(markKey("same-app"), markBytes({ what: "same", kind: KEY_PLAIN, at: 1 }))]);
        const named = (account: string, app: string) => read(() => d.doors.markFor(account, app));
        expect([
            [await named("alice", apps[0]), await named("alice", apps[1])],
            [await named("alice", apps[MAX_PAGE + 4]), await named("alice", apps[MAX_PAGE + 5])],
            [await named("alice", "same-app"), await named("alice", "app999"), await named("alice", ACCOUNT_MARK), await named("bob", apps[MAX_PAGE + 4])],
        ]).toEqual([
            [["other", 1], ["removed", 1]],
            [["other", 1], ["removed", 1]],
            [[undefined, 1], [undefined, 0], ["other", 1], [undefined, 0]],
        ]);
    });

    it("ONE BACKEND AN ACCOUNT AND CHAIN, whichever doors ask: the database is opened once for an account, and once more for another", async () => {
        const d = device();
        await d.doors.hold("alice", "shop");
        const calls = [await d.doors.held("alice"), await d.doors.others("alice"), await d.doors.rootsMarked("alice")];
        await d.doors.release("alice", "shop");
        const one = d.opens();
        const others = [await d.again().held("alice"), d.opens()];
        await d.doors.held("bob");
        expect([calls, one, others, d.opens()]).toEqual([[["shop"], [], false], 1, [[], 1], 2]);
    });
});

// THE PUSH OF THE DOOR'S ONE TRANSACTION (a Remove the person pressed), AND WHAT THE NODE'S ANSWER SAYS OF IT
// (packages/system/Transact/PUSH-LEVELS.md): it applied; THE NODE REFUSED it (it did not apply and will not); or THE
// OUTCOME IS NOT KNOWN, which the door throws as a failure of a kind of its own and the dock is told under the code
// `not-known`. (What a press does with each of the three: publish-roots.test.ts.)
describe("the push of a Remove: what the node's answer says of the transaction (`push`)", () => {
    // (The log's fold reads the store of the notes: nothing of it is these cases'.)
    beforeAll(() => setFold(undefined));
    afterEach(() => vi.unstubAllGlobals());
    /** What the node answers a push with: a response, or none (the request fails as a request). */
    type Answer = () => Response | Promise<never>;
    /** ONE PUSH to a node that answers `answer`, and what came of it: "applied", or what the dock is told of the failure (publish-roots.ts `keyRowsFailed`). */
    const pushed = async (answer: Answer) => {
        vi.stubGlobal("fetch", async () => answer());
        const unasked = async (): Promise<AppKeySaid> => ({ ok: false, code: "invalid-input", message: "not asked here" });
        return rootsDoors("c0ffee", async () => "a-token", unasked, unasked)
            .push(Uint8Array.of(1, 2, 3))
            .then(
                () => "applied" as const,
                (e: unknown) => keyRowsFailed(e),
            );
    };
    const json =
        (reply: unknown, status = 200): Answer =>
        () =>
            new Response(JSON.stringify(reply), { status, headers: { "Content-Type": "application/json" } });
    const plain =
        (text: string, status: number): Answer =>
        () =>
            new Response(text, { status, headers: { "Content-Type": "text/plain" } });

    const APPLIED: [string, Answer][] = [
        ["in its block", json({ level: "block", outcome: "ok" })],
        ["in a final block", json({ level: "final", outcome: "ok" })],
    ];
    it.each(APPLIED)("APPLIED (status 200, `ok`, %s): the push does not fail", async (_which, answer) => {
        expect(await pushed(answer)).toBe("applied");
    });

    /**
     * THE NODE'S REFUSAL OBJECT, the whole body of its answer with status 500 (PUSH-LEVELS.md, "The refusal object"):
     * who refused, the statement of what ran, the words. `bytes`: a service's words as hex; for the node its cause's
     * number, four bytes. `trxId`: the empty string where the node knows no transaction.
     */
    const refusal = (cause: "service" | "node", text: string, bytes: string, trxId = "") => ({ cause, error: { trxId, actionIndex: null, service: null, method: null, bytes }, text });
    /** A service's words as the object's `bytes` carries them: the hex of their UTF-8. (`hexOf`, at the head of this file, is of bytes.) */
    const hexOfWords = (words: string) => hexOf(new TextEncoder().encode(words));

    const REFUSED: [string, Answer, string][] = [
        ["status 200: the trial failed, and nothing is queued (`trial_failed`)", json({ level: "speculative", outcome: "trial_failed", error: "the trial failed: no fuel" }), "chain: the trial failed: no fuel"],
        ["status 200: it failed where the node applied it, and is in no block (`failed`)", json({ level: "block", outcome: "failed", error: "the action failed" }), "chain: the action failed"],
        ["status 200: its time passed, and it is in no block (`expired`)", json({ level: "block", outcome: "expired", error: "the transaction expired" }), "chain: the transaction expired"],
        [
            "status 500 and the refusal object, a service its cause and `trxId` the empty string: the push refused in its first look, in the object's `text`",
            json(refusal("service", "transaction has expired", hexOfWords("transaction has expired")), 500),
            "chain: transaction has expired",
        ],
        [
            "status 500 and the refusal object, a service its cause, with the transaction's id: the push service's own refusal",
            json(refusal("service", "proofs and claims must have same size", hexOfWords("proofs and claims must have same size"), "ab".repeat(32)), 500),
            "chain: proofs and claims must have same size",
        ],
        [
            "status 500 and a service's refusal object WITH NO WORDS (`text` the empty string: a service that aborts with none): refused all the same, in the sentence the one place that reads the object has for it",
            json(refusal("service", "", ""), 500),
            "chain: The transaction was refused.",
        ],
    ];
    it.each(REFUSED)("THE NODE REFUSED (%s): a failure like any other, in the node's words", async (_which, answer, told) => {
        expect(await pushed(answer)).toEqual({ code: "unavailable", message: told });
    });

    const NOT_KNOWN: [string, Answer, string][] = [
        ["the request fails as a request: no answer came", () => Promise.reject(new TypeError("the line dropped")), "chain: no answer came from the node: the line dropped"],
        ["a 200 whose body is no JSON", plain("<html>", 200), "chain: the node answered 200"],
        ["a 200 with no body", plain("", 200), "chain: the node answered 200"],
        ["a 2xx that is not 200, with `ok` at a block's level", json({ level: "block", outcome: "ok" }, 202), "chain: the node answered 202"],
        ["a 502 of something on the way", plain("Bad Gateway", 502), "chain: the node answered 502"],
        ["the node's own 503, the block was not kept (`lost`)", json({ outcome: "lost", error: "the block was not kept" }, 503), "chain: the block was not kept"],
        ["the node's own 503, it stopped waiting (`wait_ended`)", json({ outcome: "wait_ended", error: "the node is stopping" }, 503), "chain: the node is stopping"],
        ["status 500 and WORDS, a body that is no JSON: such an answer says nothing of what became of the transaction", plain("transaction has expired", 500), "chain: the node answered 500"],
        ["status 500 and the refusal object, THE NODE its cause (a run stopped at its time limit), in the object's `text`", json(refusal("node", "transaction timed out", "01000000"), 500), "chain: transaction timed out"],
        [
            "status 500 and a service's refusal object whose words say the transaction is in the chain already (a body the node sends with status 200 only)",
            json(refusal("service", "duplicate transaction", hexOfWords("duplicate transaction")), 500),
            "chain: duplicate transaction",
        ],
        ["status 500 and JSON that is not the refusal object (it names no cause), its `error` an object: no words are made of that member", json({ error: { trxId: "" }, text: "transaction has expired" }, 500), "chain: the node answered 500"],
        ["status 500 and a failed trial as its body (a body the node sends with status 200 only): JSON that is not the refusal object", json({ level: "speculative", outcome: "trial_failed", error: "the trial failed: no fuel" }, 500), "chain: the trial failed: no fuel"],
        ["status 400 and words (a refusal by its status alone is not counted)", plain("not a transaction", 400), "chain: the node answered 400"],
        ["`ok` at the level of the trial only", json({ level: "speculative", outcome: "ok" }), "chain: the node answered 200"],
        ["a failed trial whose words say the transaction is in the chain already", json({ level: "speculative", outcome: "trial_failed", error: "the trial failed: duplicate transaction" }), "chain: the trial failed: duplicate transaction"],
        ["an outcome that is none of a reply's", json({ level: "block", outcome: "queued" }), "chain: the node answered 200"],
        ["a reply that says no outcome", json({}), "chain: the node answered 200"],
    ];
    it.each(NOT_KNOWN)("THE OUTCOME IS NOT KNOWN (%s): the door's own kind of failure, which the dock is told under the code `not-known`", async (_which, answer, told) => {
        expect(await pushed(answer)).toEqual({ code: "not-known", message: told });
    });
});
