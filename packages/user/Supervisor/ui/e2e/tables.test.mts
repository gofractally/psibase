// THE STORE OF THE PLUGINS' TABLES (src/host/tables.ts) ON A BROWSER'S OWN IndexedDB, in Chromium and in WebKit.
//
//   PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> node --test e2e/tables.test.mts
//
// Node 22.18 or later (it takes the types off this file and off the sources it serves), and the two browser builds
// that library asks for. Headless. NOTHING IS ASKED OF ANY NETWORK: every request of a page is answered here, by the
// library, from the tree's own sources (`files` below); what is not in that map is aborted, and noted. No server, no
// chain, no build. Every browser context is an empty origin of its own, gone when the run ends.
//
//   WALK_BROWSER=chromium | webkit   one engine only (both without it)
//   CHROME=<path>                    the Chromium to run (without it: the library's own build in the user's cache)
//   TABLES_FAULT=<JSON>              ONE fault planted in the text that is SERVED, never in the tree's files:
//                                    { file, from, to } (the words `from`, which the source must hold exactly once,
//                                    are served as `to`), or { file, omit: true } (that source is not served).
//                                    e2e/tables-faults.mjs has the faults, and judges a run with one planted.
//
// Each sub-test ends in ONE assertion, on what the page answered as plain lists of numbers.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, stripTypeScriptTypes } from "node:module";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

const load = createRequire(process.env.PLAYWRIGHT_CORE ? resolve(process.env.PLAYWRIGHT_CORE, "package.json") : import.meta.url);
const { webkit, chromium } = load("playwright-core") as typeof import("playwright-core");

type Fault = { file: string; from?: string; to?: string; omit?: boolean };
const planted = process.env.TABLES_FAULT ? (JSON.parse(process.env.TABLES_FAULT) as Fault) : undefined;
const source = (name: string) => {
    let text = readFileSync(new URL("../src/host/" + name + ".ts", import.meta.url), "utf8");
    if (planted?.file === name && planted.from !== undefined) {
        const [from, to] = [planted.from, planted.to ?? ""];
        if (text.split(from).length !== 2) throw new Error(`TABLES_FAULT: ${name}.ts does not hold exactly one ${JSON.stringify(from)}: nothing was served`);
        text = text.replace(from, () => to);
    }
    return stripTypeScriptTypes(text);
};
/** What the store is made of: tables.ts and the two sources it imports. */
const SOURCES = ["tables", "storage-keys", "idb-table-reads"];
if (planted && !SOURCES.includes(planted.file)) throw new Error(`TABLES_FAULT: ${JSON.stringify(planted.file)} is none of ${SOURCES.join(", ")}`);
const files = new Map(SOURCES.filter((name) => !(planted?.omit && planted.file === name)).map((name) => ["/" + name, source(name)]));

const ORIGIN = "https://supervisor.test/";
const CHROME =
    process.env.CHROME ??
    join(homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const engines = {
    // (No name resolves anywhere: a request the library did not answer could reach nothing.)
    chromium: () => chromium.launch({ executablePath: CHROME, headless: true, args: ["--host-resolver-rules=MAP * ~NOTFOUND"] }),
    webkit: () => webkit.launch({ headless: true }),
};
const chosen = process.env.WALK_BROWSER ? [process.env.WALK_BROWSER] : ["chromium", "webkit"];
for (const name of chosen) if (!(name in engines)) throw new Error(`WALK_BROWSER is ${JSON.stringify(name)}: it is chromium or webkit`);
/** How many reads tab A may make to keep its transaction open while it waits for tab B's word (the two tabs' race). */
const SPINS = 200_000;

declare global {
    interface Window {
        tables: typeof import("../src/host/tables");
        raced: Promise<{ before: number[] | null; won: boolean }>;
    }
}

for (const name of chosen) {
    test(name, { timeout: 600_000 }, async (t) => {
        const browser = await engines[name as keyof typeof engines]();
        try {
            const aborted: string[] = [];
            /** A context of its own (an empty origin), every request of it answered here, and a page at the origin. */
            const open = async () => {
                const context = await browser.newContext();
                await context.route("**/*", (route) => {
                    const path = new URL(route.request().url()).pathname;
                    if (path === "/") return route.fulfill({ contentType: "text/html", body: '<script type="module">import * as t from "/tables"; window.tables = t;</script>' });
                    // (What a browser asks for by itself, of any page: there is none.)
                    if (path === "/favicon.ico") return route.fulfill({ status: 204 });
                    const body = files.get(path);
                    if (body === undefined) aborted.push(path);
                    return body === undefined ? route.abort() : route.fulfill({ contentType: "text/javascript", body });
                });
                const page = await context.newPage();
                await page.goto(ORIGIN);
                return { context, page };
            };
            const { context, page } = await open();

            let loaded = false;
            await t.test("the page loaded what the store is made of", async () => {
                const made = await page.evaluate(() => typeof window.tables?.createTableStore);
                loaded = made === "function";
                assert.deepEqual({ made, aborted }, { made: "function", aborted: [] });
            });
            // (Without the store nothing below says anything.)
            if (!loaded) return;

            await t.test("a batch whose check fails writes nothing", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const store = createTableStore("alice", indexedDbBackend("chain", "alice"));
                    const b = (...n: number[]) => new Uint8Array(n);
                    const plain = (v: Uint8Array | null) => v && Array.from(v);
                    // The second write expects a row where there is none.
                    const applied = await store.apply("refuse", [
                        { table: "T", key: b(1), value: b(0xaa), check: false, expect: null },
                        { table: "U", key: b(2), value: b(0xbb), check: true, expect: b(9) },
                    ]);
                    return { applied, first: plain(await store.get("refuse", "T", b(1))), second: plain(await store.get("refuse", "U", b(2))) };
                });
                assert.deepEqual(result, { applied: false, first: null, second: null });
            });

            await t.test("a batch aborted late writes nothing in either table", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const connect = () => createTableStore("alice", indexedDbBackend("chain", "alice"));
                    const b = (...n: number[]) => new Uint8Array(n);
                    const plain = (v: Uint8Array | null) => v && Array.from(v);
                    const original = IDBObjectStore.prototype.put;
                    let aborted = false;
                    let rejected = false;
                    // The transaction of the second table's write is aborted when that write has succeeded.
                    IDBObjectStore.prototype.put = function (value, key) {
                        const req = original.call(this, value, key);
                        if (Array.isArray(key) && key[3] === "Outbox") {
                            req.addEventListener("success", () => {
                                aborted = true;
                                this.transaction.abort();
                            });
                        }
                        return req;
                    };
                    try {
                        const row = { key: b(1), value: b(0xaa), check: false, expect: null };
                        await connect().apply("mail", [{ ...row, table: "Head" }, { ...row, table: "Outbox" }]);
                    } catch {
                        rejected = true;
                    } finally {
                        IDBObjectStore.prototype.put = original;
                    }
                    const reader = connect();
                    return { aborted, rejected, head: plain(await reader.get("mail", "Head", b(1))), outbox: plain(await reader.get("mail", "Outbox", b(1))) };
                });
                assert.deepEqual(result, { aborted: true, rejected: true, head: null, outbox: null });
            });

            await t.test("a write that throws takes the earlier writes of its batch with it", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const store = createTableStore("alice", indexedDbBackend("chain", "alice"));
                    const b = (...n: number[]) => new Uint8Array(n);
                    const plain = (v: Uint8Array | null) => v && Array.from(v);
                    const original = IDBObjectStore.prototype.put;
                    let rejected = false;
                    IDBObjectStore.prototype.put = function (value, key) {
                        if (Array.isArray(key) && key[3] === "Fail") throw new Error("injected");
                        return original.call(this, value, key);
                    };
                    try {
                        const row = { key: b(1), value: b(0xbb), check: true, expect: null };
                        await store.apply("sync", [{ ...row, table: "Head" }, { ...row, table: "Fail" }]);
                    } catch (error) {
                        rejected = error instanceof Error && error.message === "injected";
                    } finally {
                        IDBObjectStore.prototype.put = original;
                    }
                    return { rejected, head: plain(await store.get("sync", "Head", b(1))) };
                });
                assert.deepEqual(result, { rejected: true, head: null });
            });

            await t.test("checks see the rows as they were before the batch, also for a key named twice", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const store = createTableStore("alice", indexedDbBackend("chain", "alice"));
                    const b = (...n: number[]) => new Uint8Array(n);
                    const plain = (v: Uint8Array | null) => v && Array.from(v);
                    const w = (table: string, key: Uint8Array, value: Uint8Array | null, expect?: Uint8Array | null) => ({ table, key, value, check: expect !== undefined, expect: expect ?? null });
                    const rows = async () => [plain(await store.get("before", "U", b(1))), plain(await store.get("before", "T", b()))];
                    await store.apply("before", [w("T", b(), b()), w("U", b(1), b(9))]);
                    // The last check names the key of the write before it, and fails: nothing of the batch is written.
                    const refused = await store.apply("before", [w("U", b(1), null, b(9)), w("T", b(), b(2), b()), w("T", b(), null, null)]);
                    const kept = await rows();
                    // The same with a last check that holds of the row as it was BEFORE the batch.
                    const applied = await store.apply("before", [w("U", b(1), null, b(9)), w("T", b(), b(2), b()), w("T", b(), null, b())]);
                    return { refused, kept, applied, after: await rows() };
                });
                assert.deepEqual(result, { refused: false, kept: [[9], []], applied: true, after: [null, null] });
            });

            await t.test("two connections of one page, no lock between them: a check and its write are one transaction", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const connect = () => createTableStore("alice", indexedDbBackend("chain", "alice"), (_, run) => run());
                    const a = connect(), b = connect();
                    const plain = (v: Uint8Array | null) => v && Array.from(v);
                    const row = (value: number, key = 1) => ({ table: "T", key: new Uint8Array([key]), value: new Uint8Array([value]), check: true, expect: null });
                    const modes: string[] = [];
                    const original = IDBDatabase.prototype.transaction;
                    IDBDatabase.prototype.transaction = function (...args) {
                        const tx = original.apply(this, args);
                        modes.push(tx.mode);
                        return tx;
                    };
                    try {
                        const applied = await a.apply("test", [row(1), row(2), { ...row(3), table: "U" }]);
                        const first = modes.slice();
                        const refused = await b.apply("test", [row(4, 2), row(5)]);
                        const race = await Promise.all([a.apply("race", [row(1)]), b.apply("race", [row(2)])]);
                        return { first, applied, refused, winners: race.filter(Boolean).length,
                            last: plain(await b.get("test", "T", new Uint8Array([1]))), skipped: plain(await a.get("test", "T", new Uint8Array([2]))) };
                    } finally {
                        IDBDatabase.prototype.transaction = original;
                    }
                });
                assert.deepEqual(result, { first: ["readwrite"], applied: true, refused: false, winners: 1, last: [2], skipped: null });
            });

            // TWO PAGES OF ONE BROWSER, each with a store of its own and no lock between them, write the same key on
            // the condition that there is no row. THE RACE IS FORCED, not hoped for: tab A's transaction is kept open,
            // by reads issued from its own answers, until tab B says on a BroadcastChannel that its transaction
            // exists (`told`; A gives up after SPINS reads, and the test fails by `told`). Only then does A's end.
            await t.test("two tabs racing a check-then-write: exactly one wins", async () => {
                const other = await context.newPage();
                try {
                    await other.goto(ORIGIN);
                    // Tab B: its database is open and it listens, before tab A starts.
                    await other.evaluate(async () => {
                        const { createTableStore, indexedDbBackend } = window.tables;
                        const store = createTableStore("alice", indexedDbBackend("chain", "alice"), (_, run) => run());
                        const key = new Uint8Array([1]);
                        const before = await store.get("tabs", "T", key);
                        const channel = new BroadcastChannel("tabs");
                        window.raced = new Promise((resolve, reject) => {
                            channel.onmessage = (event) => {
                                if (event.data !== "a holds") return;
                                const original = IDBDatabase.prototype.transaction;
                                IDBDatabase.prototype.transaction = function (...args) {
                                    const tx = original.apply(this, args);
                                    if (args[1] === "readwrite") channel.postMessage("b exists");
                                    return tx;
                                };
                                store
                                    .apply("tabs", [{ table: "T", key, value: new Uint8Array([0x0b]), check: true, expect: null }])
                                    .then((won) => resolve({ before: before && Array.from(before), won }), reject)
                                    .finally(() => (IDBDatabase.prototype.transaction = original));
                            };
                        });
                    });
                    const [a, b] = await Promise.all([
                        page.evaluate(async (spins) => {
                            const { createTableStore, indexedDbBackend } = window.tables;
                            const store = createTableStore("alice", indexedDbBackend("chain", "alice"), (_, run) => run());
                            const key = new Uint8Array([1]);
                            await store.get("tabs", "T", key);
                            const channel = new BroadcastChannel("tabs");
                            let told = false;
                            channel.onmessage = (event) => {
                                if (event.data === "b exists") told = true;
                            };
                            const original = IDBDatabase.prototype.transaction;
                            let holding = false;
                            let spun = 0;
                            IDBDatabase.prototype.transaction = function (...args) {
                                const tx = original.apply(this, args);
                                if (!holding && args[1] === "readwrite") {
                                    holding = true;
                                    const rows = tx.objectStore("rows");
                                    const spin = () => {
                                        if (!told && ++spun <= spins) rows.get(0).onsuccess = spin;
                                    };
                                    spin();
                                    channel.postMessage("a holds");
                                }
                                return tx;
                            };
                            try {
                                return { won: await store.apply("tabs", [{ table: "T", key, value: new Uint8Array([0x0a]), check: true, expect: null }]), told };
                            } finally {
                                IDBDatabase.prototype.transaction = original;
                                channel.close();
                            }
                        }, SPINS),
                        other.evaluate(() => window.raced),
                    ]);
                    const row = await page.evaluate(async () => {
                        const { createTableStore, indexedDbBackend } = window.tables;
                        const kept = await createTableStore("alice", indexedDbBackend("chain", "alice")).get("tabs", "T", new Uint8Array([1]));
                        return kept && Array.from(kept);
                    });
                    assert.deepEqual({ a, b, row }, { a: { won: true, told: true }, b: { before: null, won: false }, row: [0x0a] });
                } finally {
                    await other.close();
                }
            });

            await t.test("a 50-row page reads at most 51 values even deep in 50,000 rows", async () => {
                const { bulk, pages } = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const db = indexedDbBackend("chain", "alice");
                    const store = createTableStore("alice", db);
                    const key = (n: number) => new Uint8Array([n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255]);
                    const number = (k: Uint8Array) => ((k[0] << 24) | (k[1] << 16) | (k[2] << 8) | k[3]) >>> 0;
                    // The first and the last row by the store, so that its database is there and is its own; the 49,998
                    // between them by this test, in the store's form of a key and of a row, in one transaction.
                    await db("mail", "Headers").put([[key(0), new Uint8Array([0xaa])], [key(49_999), new Uint8Array([0xaa])]]);
                    await new Promise<void>((resolve, reject) => {
                        const open = indexedDB.open("psibase-client-plugin-tables");
                        open.onerror = () => reject(open.error);
                        open.onsuccess = () => {
                            const tx = open.result.transaction("rows", "readwrite");
                            const rows = tx.objectStore("rows");
                            for (let n = 1; n < 49_999; ++n) rows.put(new Uint8Array([0xaa]), ["chain", "alice", "mail", "Headers", key(n).buffer]);
                            tx.oncomplete = () => (open.result.close(), resolve());
                            tx.onabort = () => (open.result.close(), reject(tx.error));
                        };
                    });
                    const proto = IDBObjectStore.prototype as IDBObjectStore & {
                        getAllRecords?(options: unknown): IDBRequest<unknown[]>;
                    };
                    const { getAll, getAllKeys, openCursor, get, getAllRecords } = proto;
                    let values = 0, keys = 0, requests = 0;
                    if (getAllRecords) proto.getAllRecords = function (options) {
                        ++requests;
                        const req = getAllRecords.call(this, options);
                        req.addEventListener("success", () => (values += req.result.length));
                        return req;
                    };
                    proto.getAll = function (...args) {
                        const req = getAll.apply(this, args);
                        req.addEventListener("success", () => (values += req.result.length));
                        return req;
                    };
                    proto.getAllKeys = function (...args) {
                        const req = getAllKeys.apply(this, args);
                        req.addEventListener("success", () => (keys += req.result.length));
                        return req;
                    };
                    proto.openCursor = function (...args) {
                        const req = openCursor.apply(this, args);
                        req.addEventListener("success", () => { if (req.result) ++values; });
                        return req;
                    };
                    proto.get = function (...args) {
                        ++values;
                        return get.apply(this, args);
                    };
                    try {
                        const pages = [];
                        // By the engine's one-request window where it has one, and by a cursor (where it has none, only so).
                        for (const fallback of getAllRecords ? [false, true] : [true]) {
                            if (fallback) proto.getAllRecords = undefined;
                            for (const reverse of [false, true]) {
                                keys = values = requests = 0;
                                const asked = reverse ? { last: 50, before: key(49050), first: null, after: null }
                                    : { first: 50, after: key(48999), last: null, before: null };
                                const result = await store.scan("mail", "Headers", asked);
                                // (The window: rows 49000 to 49049, in the keys' order, either way.)
                                const window = result.edges.every((edge, i) => number(edge.cursor) === 49000 + i) ? result.edges.length : -1;
                                pages.push({ fallback, reverse, window, keys, values, requests });
                            }
                        }
                        return { bulk: !!getAllRecords, pages };
                    } finally {
                        Object.assign(proto, { getAll, getAllKeys, openCursor, get });
                        if (getAllRecords) proto.getAllRecords = getAllRecords;
                        else delete proto.getAllRecords;
                    }
                });
                assert.deepEqual(
                    pages,
                    (bulk ? [false, true] : [true]).flatMap((fallback) =>
                        [false, true].map((reverse) => ({ fallback, reverse, window: 50, keys: 0, values: 51, requests: fallback ? 0 : 1 })),
                    ),
                );
            });

            await t.test("both directions match pageOf, with gaps, bounds, the empty key and the neighbouring tables", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend, pageOf } = window.tables;
                    type Connection = ReturnType<typeof pageOf>;
                    const db = indexedDbBackend("chain", "alice");
                    const store = createTableStore("alice", db);
                    const b = (...n: number[]) => new Uint8Array(n);
                    // (A page's end is null where the page has no rows, and the key of no bytes is an end: `[]`.)
                    const end = (key: Uint8Array | null) => key && Array.from(key);
                    const said = (c: Connection) =>
                        JSON.stringify([c.edges.map((e) => [Array.from(e.cursor), Array.from(e.node)]), c.pageInfo.hasPreviousPage, c.pageInfo.hasNextPage, end(c.pageInfo.startCursor), end(c.pageInfo.endCursor)]);
                    const rows = [b(), b(0), b(0, 0), b(1), b(5), b(255), b(255, 255)].map((key): [Uint8Array, Uint8Array] => [key, key]);
                    await db("app", "T").put(rows);
                    // A row beside it in every part of the key: another chain, user, app, and a table whose name begins with this one's.
                    for (const [chain, user, app, table] of [["other", "alice", "app", "T"], ["chain", "bob", "app", "T"], ["chain", "alice", "other", "T"], ["chain", "alice", "app", "TT"]])
                        await indexedDbBackend(chain, user)(app, table).put([[b(2), b(0xbb)]]);
                    const wrong: string[] = [];
                    // (`before` the key of no bytes: nothing is before it, and a browser REFUSES a range of equal bounds
                    // with an open end, so the store asks for none. A page that is refused is said here as one that is wrong.)
                    for (const after of [null, b(), b(0), b(2), b(255, 255)])
                        for (const before of [null, b(), b(0), b(1), b(4), b(255, 255, 255)])
                            for (const size of [0, 2, 101])
                                for (const reverse of [true, false]) {
                                    const asked = { after, before, first: reverse ? null : size, last: reverse ? size : null };
                                    const got = await store.scan("app", "T", asked).then(said, (e: Error) => "was refused: " + e.name);
                                    if (got !== said(pageOf(rows, asked))) wrong.push(JSON.stringify([after && Array.from(after), before && Array.from(before), size, reverse]) + " gave " + got);
                                }
                    // And four pages as they are, by the store alone: a bound of no bytes is the key of no bytes (the
                    // page after it begins at the next row, and nothing is before it), a bound that is not there is
                    // none, and a page of no rows has no ends.
                    // (A page that is refused is said as that, as above.)
                    const keys = (asked: { first: number | null; after: Uint8Array | null; last: number | null; before: Uint8Array | null }) =>
                        store.scan("app", "T", asked).then(
                            (c) => ({ rows: c.edges.map((e) => Array.from(e.cursor)), ends: [end(c.pageInfo.startCursor), end(c.pageInfo.endCursor)] }),
                            (e: Error) => "was refused: " + e.name,
                        );
                    const pages = [
                        await keys({ first: 2, after: null, last: null, before: null }),
                        await keys({ first: 2, after: b(), last: null, before: null }),
                        await keys({ first: 2, after: b(255, 255), last: null, before: null }),
                        await keys({ first: null, after: null, last: 2, before: b() }),
                    ];
                    return { wrong, pages };
                });
                assert.deepEqual(result, {
                    wrong: [],
                    pages: [
                        { rows: [[], [0]], ends: [[], [0]] },
                        { rows: [[0], [0, 0]], ends: [[0], [0, 0]] },
                        { rows: [], ends: [null, null] },
                        { rows: [], ends: [null, null] },
                    ],
                });
            });

            await t.test("a page ends before the row that would pass 32 MiB of values and says that rows lie beyond it, by either way of reading; rows of exactly 32 MiB together are one page", async () => {
                const { bulk, ways } = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const db = indexedDbBackend("chain", "alice");
                    const store = createTableStore("alice", db);
                    const b = (...n: number[]) => new Uint8Array(n);
                    // Five rows of 8 MiB each, at the keys 1 to 5: four of them are 32 MiB together.
                    const ROW = 8 * 1024 * 1024;
                    for (const n of [1, 2, 3, 4, 5]) await db("big", "T").put([[b(n), new Uint8Array(ROW)]]);
                    const proto = IDBObjectStore.prototype as IDBObjectStore & { getAllRecords?: unknown };
                    const { getAllRecords } = proto;
                    const said = async (asked: { first: number | null; after: Uint8Array | null; last: number | null; before: Uint8Array | null }) => {
                        const c = await store.scan("big", "T", asked);
                        return { rows: c.edges.map((e) => e.cursor[0]), whole: c.edges.every((e) => e.node.length === ROW), before: c.pageInfo.hasPreviousPage, after: c.pageInfo.hasNextPage };
                    };
                    try {
                        const ways = [];
                        // By the engine's one-request window where it has one, and by a cursor (where it has none, only so).
                        for (const fallback of getAllRecords ? [false, true] : [true]) {
                            if (fallback) proto.getAllRecords = undefined;
                            ways.push({
                                fallback,
                                pages: [
                                    await said({ first: 5, after: null, last: null, before: null }),
                                    await said({ first: 5, after: b(4), last: null, before: null }),
                                    await said({ first: null, after: null, last: 5, before: null }),
                                    // (Between two keys, which is read as a group of reads is.)
                                    await said({ first: 5, after: b(0), last: null, before: b(6) }),
                                ],
                            });
                        }
                        return { bulk: !!getAllRecords, ways };
                    } finally {
                        if (getAllRecords) proto.getAllRecords = getAllRecords;
                        else delete proto.getAllRecords;
                    }
                });
                const pages = [
                    { rows: [1, 2, 3, 4], whole: true, before: false, after: true },
                    { rows: [5], whole: true, before: true, after: false },
                    { rows: [2, 3, 4, 5], whole: true, before: true, after: false },
                    { rows: [1, 2, 3, 4], whole: true, before: false, after: true },
                ];
                assert.deepEqual(ways, (bulk ? [false, true] : [true]).map((fallback) => ({ fallback, pages })));
            });

            await t.test("a stored row holds its own bytes only, key and value", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const store = createTableStore("alice", indexedDbBackend("chain", "alice"));
                    // One byte of a megabyte for the key, and the next for the row.
                    const big = new Uint8Array(1 << 20);
                    [big[5], big[6]] = [7, 8];
                    await store.apply("own", [{ table: "T", key: big.subarray(5, 6), value: big.subarray(6, 7), check: false, expect: null }]);
                    // What IndexedDB itself holds, read without the store.
                    return new Promise((resolve, reject) => {
                        const open = indexedDB.open("psibase-client-plugin-tables");
                        open.onerror = () => reject(open.error);
                        open.onsuccess = () => {
                            const db = open.result;
                            const rows = db.transaction("rows").objectStore("rows");
                            const range = IDBKeyRange.bound(["chain", "alice", "own", "T", new ArrayBuffer(0)], ["chain", "alice", "own", "T", []]);
                            const keys = rows.getAllKeys(range);
                            const values = rows.getAll(range);
                            values.onerror = () => reject(values.error);
                            values.onsuccess = () => {
                                db.close();
                                resolve({
                                    keys: keys.result.map((k) => Array.from(new Uint8Array((k as IDBValidKey[])[4] as ArrayBuffer).subarray(0, 8))),
                                    values: (values.result as Uint8Array[]).map((v) => ({ held: v.buffer.byteLength, row: Array.from(v.subarray(0, 8)) })),
                                });
                            };
                        };
                    });
                });
                assert.deepEqual(result, { keys: [[7]], values: [{ held: 1, row: [8] }] });
            });

            await t.test("a read, a write and a read issued in one turn: the second read sees the write", async () => {
                const result = await page.evaluate(async () => {
                    const t = window.tables.indexedDbBackend("chain", "alice")("turn", "T");
                    const b = (...n: number[]) => new Uint8Array(n);
                    await t.put([[b(0), b(100)]]);
                    const [first, , second] = await Promise.all([t.get(b(0)), t.put([[b(0), b(9)]]), t.get(b(0))]);
                    return { first: first && Array.from(first), second: second && Array.from(second) };
                });
                assert.deepEqual(result, { first: [100], second: [9] });
            });

            // WHAT THE STORE'S LOCK IS FOR, through the store as the host calls it: its `apply` hands the write to the
            // lock of the user and app, so two of them do not cross. Shown on A TABLE THAT IS BOUND TO AN ADAPTER, where
            // the lock alone does it: there a batch's check and its write are two calls of the adapter (here each a
            // transaction of its own in IndexedDB), and nothing else makes them one. Both writes are asked in one turn
            // and both expect the row as it is. WHICH OF THE TWO WINS IS NOT HELD, and no order of a read and a write
            // asked in one turn is: only that the other one sees the winner's result and is refused by its check, that
            // the winner's write is not lost, and that a read asked once both were answered sees it.
            await t.test("two checked writes of one app asked of the store in one turn, on a table an adapter keeps, do not cross: one is applied, the other sees its result and is refused by its check, and no write is lost", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const db = indexedDbBackend("chain", "alice");
                    const store = createTableStore("alice", db);
                    const kept = db("locked", "T");
                    store.bind("locked", "T", { rows: () => kept.rows(), get: (key) => kept.get(key), put: (rows) => kept.put(rows) });
                    const b = (...n: number[]) => new Uint8Array(n);
                    const write = (to: number) => [{ table: "T", key: b(0), value: b(to), check: true, expect: b(100) }];
                    await kept.put([[b(0), b(100)]]);
                    const applied = await Promise.all([store.apply("locked", write(1)), store.apply("locked", write(2))]);
                    const then = await store.get("locked", "T", b(0));
                    return { applied, then: then && Array.from(then) };
                });
                // (Exactly one was applied, and the row is that one's.)
                const won = result.applied.indexOf(true);
                assert.deepEqual(result, { applied: [won === 0, won === 1], then: [won + 1] });
            });

            await t.test("point reads issued in one turn are combined and give each its own row", async () => {
                const result = await page.evaluate(async () => {
                    const t = window.tables.indexedDbBackend("chain", "alice")("many", "T");
                    const b = (...n: number[]) => new Uint8Array(n);
                    await t.put(Array.from({ length: 10 }, (_, i): [Uint8Array, Uint8Array] => [b(i), b(100 + i)]));
                    const proto = IDBObjectStore.prototype;
                    const { getAllKeys } = proto;
                    let scans = 0;
                    proto.getAllKeys = function (...args) {
                        ++scans;
                        return getAllKeys.apply(this, args);
                    };
                    try {
                        // Row 3 is there and is not asked for; row 12 is asked for and is not there.
                        const got = await Promise.all([6, 0, 4, 2, 1, 5, 12].map((i) => t.get(b(i))));
                        return { scans, got: got.map((v) => v && Array.from(v)) };
                    } finally {
                        proto.getAllKeys = getAllKeys;
                    }
                });
                assert.deepEqual(result, { scans: 1, got: [[106], [100], [104], [102], [101], [105], null] });
            });

            // THE STEP TO VERSION 2 (src/host/storage-keys.ts `upgradeHostTables`), in a context of its own: a database
            // as version 1 wrote it (hex text for a key and for a row; a plugin's row and one of the host's own marks)
            // is opened by the store.
            await t.test("a database of version 1 is emptied by the step to version 2, and what is written after is kept", async () => {
                const fresh = await open();
                try {
                    const result = await fresh.page.evaluate(async () => {
                        const NAME = "psibase-client-plugin-tables";
                        const opened = (version?: number) =>
                            new Promise<IDBDatabase>((resolve, reject) => {
                                const open = version === undefined ? indexedDB.open(NAME) : indexedDB.open(NAME, version);
                                open.onupgradeneeded = () => open.result.createObjectStore("rows");
                                open.onsuccess = () => resolve(open.result);
                                open.onerror = () => reject(open.error);
                            });
                        const done = (tx: IDBTransaction) =>
                            new Promise<void>((resolve, reject) => {
                                tx.oncomplete = () => resolve();
                                tx.onabort = () => reject(tx.error);
                            });
                        /** The database as IndexedDB itself says it, read without the store: its version and how many rows it holds. */
                        const seen = async () => {
                            const db = await opened();
                            const tx = db.transaction("rows");
                            const keys = tx.objectStore("rows").getAllKeys();
                            await done(tx);
                            db.close();
                            return { version: db.version, rows: keys.result.length };
                        };
                        const old = await opened(1);
                        const tx = old.transaction("rows", "readwrite");
                        tx.objectStore("rows").put("aa", ["chain", "alice", "app", "T", "01"]);
                        tx.objectStore("rows").put("72656d6f7665643a31", ["chain", "alice", "key-roots", "published", "726f773a617070"]);
                        await done(tx);
                        // AN OLDER HOST'S CONNECTION, left open as that host leaves it (src/host/tables.ts before the
                        // step asked for version 1, and closed its connection when the version was to change).
                        let closed = false;
                        old.onversionchange = () => {
                            old.close();
                            closed = true;
                        };
                        const before = await seen();
                        const { createTableStore, indexedDbBackend } = window.tables;
                        const store = createTableStore("alice", indexedDbBackend("chain", "alice"));
                        const key = new Uint8Array([1]);
                        const got = await store.get("app", "T", key);
                        const first = { got: got && Array.from(got), ...(await seen()) };
                        await store.apply("app", [{ table: "T", key, value: new Uint8Array([2]), check: false, expect: null }]);
                        const kept = await store.get("app", "T", key);
                        const after = { got: kept && Array.from(kept), ...(await seen()) };
                        // THE OLDER HOST'S NEXT TABLE CALL opens again, at version 1: what the browser answers it.
                        const again = await opened(1).then(
                            (db) => (db.close(), "opened"),
                            (e: DOMException) => e.name,
                        );
                        return { before, opened: first, after, older: { closed, again } };
                    });
                    assert.deepEqual(result, {
                        before: { version: 1, rows: 2 },
                        opened: { got: null, version: 2, rows: 0 },
                        after: { got: [2], version: 2, rows: 1 },
                        older: { closed: true, again: "VersionError" },
                    });
                } finally {
                    await fresh.context.close();
                }
            });
        } finally {
            await browser.close();
        }
    });
}
