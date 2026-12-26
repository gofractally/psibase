// Real IndexedDB. Run with Node 22.18+ and the Playwright browsers installed:
// PLAYWRIGHT_CORE=/path/containing/node_modules node --test e2e/tables.test.mts
// All routes are intercepted. Each engine gets an empty, disposable origin.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, stripTypeScriptTypes } from "node:module";
import { resolve } from "node:path";
import { test } from "node:test";
import type { Write } from "../src/host/tables";

const load = createRequire(process.env.PLAYWRIGHT_CORE ? resolve(process.env.PLAYWRIGHT_CORE, "package.json") : import.meta.url);
const { webkit, chromium } = load("playwright-core") as typeof import("playwright-core");
const source = (name: string) =>
    stripTypeScriptTypes(readFileSync(new URL("../src/host/" + name + ".ts", import.meta.url), "utf8"));
const files = new Map([["/tables", source("tables")], ["/storage-keys", source("storage-keys")]]);

declare global {
    interface Window {
        tables: typeof import("../src/host/tables");
    }
}

for (const engine of [webkit, chromium]) {
    test(engine.name(), async (t) => {
        const browser = await engine.launch();
        try {
            const page = await browser.newPage();
            await page.route("**/*", (route) => {
                const path = new URL(route.request().url()).pathname;
                if (path === "/") return route.fulfill({ contentType: "text/html", body: '<script type="module">import * as t from "/tables"; window.tables = t;</script>' });
                const body = files.get(path);
                return body ? route.fulfill({ contentType: "text/javascript", body }) : route.abort();
            });
            await page.goto("https://supervisor.test/");

            await t.test("a late abort rolls back both tables", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const connect = () => createTableStore("alice", indexedDbBackend("chain", "alice"));
                    const original = IDBObjectStore.prototype.put;
                    let aborted = false;
                    let rejected = false;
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
                        const row = { key: "01", value: "aa", check: false, expect: null };
                        await connect().apply("mail", [{ ...row, table: "Head" }, { ...row, table: "Outbox" }]);
                    } catch {
                        rejected = true;
                    } finally {
                        IDBObjectStore.prototype.put = original;
                    }
                    const reader = connect();
                    return { aborted, rejected, head: await reader.get("mail", "Head", "01"), outbox: await reader.get("mail", "Outbox", "01") };
                });
                assert.deepEqual(result, { aborted: true, rejected: true, head: null, outbox: null });
            });

            await t.test("a synchronous write failure also rolls back preceding requests", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const store = createTableStore("alice", indexedDbBackend("chain", "alice"));
                    const original = IDBObjectStore.prototype.put;
                    let rejected = false;
                    IDBObjectStore.prototype.put = function (value, key) {
                        if (Array.isArray(key) && key[3] === "Fail") throw new Error("injected");
                        return original.call(this, value, key);
                    };
                    try {
                        const row = { key: "01", value: "bb", check: true, expect: null };
                        await store.apply("sync", [{ ...row, table: "Head" }, { ...row, table: "Fail" }]);
                    } catch (error) {
                        rejected = error instanceof Error && error.message === "injected";
                    } finally {
                        IDBObjectStore.prototype.put = original;
                    }
                    return { rejected, head: await store.get("sync", "Head", "01") };
                });
                assert.deepEqual(result, { rejected: true, head: null });
            });

            await t.test("checks and writes share one transaction and check the original state", async () => {
                const result = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    // Even two connections without a shared Web Lock must serialize conditional writes.
                    const connect = () => createTableStore("alice", indexedDbBackend("chain", "alice"), (_, run) => run());
                    const a = connect(), b = connect();
                    const row = (value: string): Write => ({ table: "T", key: "01", value, check: true, expect: null });
                    const modes: string[] = [];
                    const original = IDBDatabase.prototype.transaction;
                    IDBDatabase.prototype.transaction = function (...args) {
                        const tx = original.apply(this, args);
                        modes.push(tx.mode);
                        return tx;
                    };
                    try {
                        const applied = await a.apply("test", [row("01"), row("02"), { ...row("03"), table: "U" }]);
                        const first = modes.slice();
                        const refused = await b.apply("test", [{ ...row("04"), key: "02" }, row("05")]);
                        const race = await Promise.all([a.apply("race", [row("01")]), b.apply("race", [row("02")])]);
                        return { first, applied, refused, winners: race.filter(Boolean).length,
                            last: await b.get("test", "T", "01"), skipped: await a.get("test", "T", "02") };
                    } finally {
                        IDBDatabase.prototype.transaction = original;
                    }
                });
                assert.deepEqual(result, { first: ["readwrite"], applied: true, refused: false, winners: 1, last: "02", skipped: null });
            });

            await t.test("a 50-row page reads at most 51 values even deep in 50,000 rows", async () => {
                const counts = await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend } = window.tables;
                    const db = indexedDbBackend("chain", "alice");
                    const store = createTableStore("alice", db);
                    const key = (n: number) => n.toString(16).padStart(8, "0");
                    const table = db("mail", "Headers");
                    for (let n = 0; n < 50_000; n += 1000)
                        await table.put(Array.from({ length: 1000 }, (_, i) => [key(n + i), "aa"]));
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
                        for (const fallback of getAllRecords ? [false, true] : [true]) {
                            if (fallback) proto.getAllRecords = undefined;
                            for (const reverse of [false, true]) {
                                keys = values = requests = 0;
                                const page = reverse ? { last: 50, before: key(49050), first: null, after: null }
                                    : { first: 50, after: key(48999), last: null, before: null };
                                const result = await store.range("mail", "Headers", page);
                                if (result.edges.length !== 50 || result.edges.some((edge, i) => edge.cursor !== key(49000 + i)))
                                    throw Error("wrong window");
                                pages.push({ keys, values, requests, fallback });
                            }
                        }
                        return pages;
                    } finally {
                        Object.assign(proto, { getAll, getAllKeys, openCursor, get });
                        if (getAllRecords) proto.getAllRecords = getAllRecords;
                        else delete proto.getAllRecords;
                    }
                });
                for (const { keys, values, requests, fallback } of counts) {
                    assert.ok(keys <= 52 && values === 51, `got ${keys} bulk keys and ${values} values`);
                    if (!fallback) assert.equal(requests, 1, "use one bounded bulk read when the browser supports it");
                }
            });

            await t.test("both directions match pageOf including gaps, bounds and adjacent partitions", async () => {
                await page.evaluate(async () => {
                    const { createTableStore, indexedDbBackend, pageOf } = window.tables;
                    const db = indexedDbBackend("chain", "alice");
                    const store = createTableStore("alice", db);
                    const rows: [string, string][] = ["", "00", "0000", "01", "05", "ff", "ffff"].map((key) => [key, key]);
                    await db("app", "T").put(rows);
                    for (const [chain, user, app, table] of [["other","alice","app","T"], ["chain","bob","app","T"],
                        ["chain","alice","other","T"], ["chain","alice","app","TT"]])
                        await indexedDbBackend(chain, user)(app, table).put([["02", "bb"]]);
                    for (const after of [null, "", "00", "02", "ffff"])
                        for (const before of [null, "00", "01", "04", "ffffff"])
                            for (const size of [0, 2, 101])
                                for (const reverse of [true, false]) {
                                    const req = { after, before, first: reverse ? null : size, last: reverse ? size : null };
                                    const got = await store.range("app", "T", req);
                                    if (JSON.stringify(got) !== JSON.stringify(pageOf(rows, req)))
                                        throw Error("wrong page " + JSON.stringify({ req, got }));
                                }
                });
            });
        } finally {
            await browser.close();
        }
    });
}
