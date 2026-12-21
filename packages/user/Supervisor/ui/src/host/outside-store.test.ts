// @vitest-environment node
// THE USER'S LIST OF OUTSIDE HOSTS (outside-store.ts): a line is ALLOWED or REFUSED and never both; a refusal allows
// nothing (the read a request is let through by does not find it); it is one account's, on one network, for one
// app, plugin and host, exactly as an allowance is; and it goes when the line is taken away or the browser's kept
// state is cleared. Each held of both forms of the store: the one in memory, and the one in IndexedDB (on the fake
// of it, idb-fake.ts: a place for the code to run, not evidence of a browser's IndexedDB).
import { afterEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb } from "./idb-fake";
import { type OutsideRequest, outsideIfAllowed } from "./outside";
import { type OutsideStore, REFUSED, idbOutside, memoryOutside } from "./outside-store";
import { HOST_OUTSIDE_DB, HOST_OUTSIDE_STORE, clearHostState } from "./storage-keys";

const CHAIN = "c0ffee";
const H = "provider.example:8443";
const get: OutsideRequest = { host: H, method: "GET", path: "/x", contentType: "", body: new Uint8Array() };
const env = { fetch: (async () => new Response("bytes", { status: 200 })) as typeof fetch, setTimeout: () => 0, clearTimeout: () => undefined };
/** What a plugin's request to `H` comes to, by the check `/outside.html` runs: the answer's status, or the words of the refusal. */
const request = (store: OutsideStore, who: { chain?: string; user?: string; app?: string; via?: string } = {}) =>
    outsideIfAllowed({ chain: CHAIN, user: "alice", app: "chat", via: "chat", ...who }, get, store.has, env).then(
        (answer) => answer.status,
        (e: Error) => e.message,
    );
/** The list as [via, host, "allowed" | "refused"]. */
const lines = async (store: OutsideStore, user = "alice", chain = CHAIN) => (await store.list(chain, user)).map((l) => [l.app, l.via, l.host, l.refused ? "refused" : "allowed"]);

const FORMS: [string, () => OutsideStore][] = [
    ["in memory", () => memoryOutside()],
    ["in IndexedDB", () => idbOutside(fakeIndexedDb().idb)],
];

describe.each(FORMS)("the list of outside hosts %s: a line is allowed or refused", (_form, make) => {
    it("a refused line is listed as refused, allows nothing, and a request to it is refused in the words of a host with no line", async () => {
        const store = make();
        const none = await request(store);
        expect(none).toMatch(/^not-allowed: /);
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        expect(await lines(store)).toEqual([["chat", "chat", H, "refused"]]);
        expect(await store.has(CHAIN, "alice", "chat", "chat", H)).toBe(false);
        expect(await request(store)).toBe(none);
    });

    it("an allowed line is listed with no mark of a refusal, and lets the request through", async () => {
        const store = make();
        await store.set(CHAIN, "alice", "chat", "chat", H, true);
        expect(await store.list(CHAIN, "alice")).toEqual([{ app: "chat", via: "chat", host: H, at: expect.any(Number) }]);
        expect(await request(store)).toBe(200);
    });

    it("a refusal takes the allowance away: one line, refused, and the request is refused again", async () => {
        const store = make();
        await store.set(CHAIN, "alice", "chat", "chat", H, true);
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        expect(await lines(store)).toEqual([["chat", "chat", H, "refused"]]);
        expect(await request(store)).toMatch(/^not-allowed: /);
    });

    it("an allowance takes the refusal away: one line, allowed", async () => {
        const store = make();
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        await store.set(CHAIN, "alice", "chat", "chat", H, true);
        expect(await lines(store)).toEqual([["chat", "chat", H, "allowed"]]);
        expect(await request(store)).toBe(200);
    });

    it("taken away, a refused line is gone as an allowed one is, and what is not there is taken away without complaint", async () => {
        const store = make();
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        await store.set(CHAIN, "alice", "chat", "chat", "other.example", true);
        await store.set(CHAIN, "alice", "chat", "chat", H, false);
        expect(await lines(store)).toEqual([["chat", "chat", "other.example", "allowed"]]);
        await store.set(CHAIN, "alice", "chat", "chat", "other.example", false);
        await store.set(CHAIN, "alice", "chat", "chat", "never.example", false);
        expect(await lines(store)).toEqual([]);
    });

    it("a refusal said again keeps the time it was first written, as an allowance does", async () => {
        const store = make();
        const now = vi.spyOn(Date, "now");
        try {
            now.mockReturnValue(1000);
            await store.refuse(CHAIN, "alice", "chat", "chat", H);
            await store.set(CHAIN, "alice", "chat", "chat", "other.example", true);
            now.mockReturnValue(5000);
            await store.refuse(CHAIN, "alice", "chat", "chat", H);
            await store.set(CHAIN, "alice", "chat", "chat", "other.example", true);
            expect((await store.list(CHAIN, "alice")).map((l) => l.at)).toEqual([1000, 1000]);
            // (Written the other way, it is another line: the time is that answer's.)
            await store.set(CHAIN, "alice", "chat", "chat", H, true);
            expect((await store.list(CHAIN, "alice")).find((l) => l.host === H)?.at).toBe(5000);
        } finally {
            now.mockRestore();
        }
    });

    it("ONE PERSON'S REFUSAL IS NOT ANOTHER'S: not another account's in this browser, not on another network", async () => {
        const store = make();
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        expect(await lines(store, "bob")).toEqual([]);
        expect(await lines(store, "alice", "0ther")).toEqual([]);
        // (Bob allows the same host: his line is his, and hers stays refused.)
        await store.set(CHAIN, "bob", "chat", "chat", H, true);
        expect(await lines(store, "bob")).toEqual([["chat", "chat", H, "allowed"]]);
        expect(await lines(store)).toEqual([["chat", "chat", H, "refused"]]);
        expect(await request(store, { user: "bob" })).toBe(200);
        expect(await request(store)).toMatch(/^not-allowed: /);
        // (And his is taken away without hers.)
        await store.set(CHAIN, "bob", "chat", "chat", H, false);
        expect(await lines(store)).toEqual([["chat", "chat", H, "refused"]]);
    });

    it("a refusal is for exactly its app, its plugin and its host with its port: every other line stands as it was", async () => {
        const store = make();
        const others: [string, string, string][] = [["bridge", "chat", H], ["chat", "relay", H], ["chat", "chat", "provider.example"], ["chat", "chat", "provider.example:8444"]]; // prettier-ignore
        for (const [app, via, host] of others) await store.set(CHAIN, "alice", app, via, host, true);
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        expect(await lines(store)).toEqual([
            ["bridge", "chat", H, "allowed"],
            ["chat", "chat", "provider.example", "allowed"],
            ["chat", "chat", H, "refused"],
            ["chat", "chat", "provider.example:8444", "allowed"],
            ["chat", "relay", H, "allowed"],
        ]);
        for (const [app, via, host] of others) expect(await store.has(CHAIN, "alice", app, via, host), `${app} ${via} ${host}`).toBe(true);
        // (And taking the refusal away takes none of them.)
        await store.set(CHAIN, "alice", "chat", "chat", H, false);
        expect((await lines(store)).length).toBe(4);
    });

    it("what is not an app or not a host is refused to be written, as for an allowance", async () => {
        const store = make();
        await expect(store.refuse(CHAIN, "alice", "Not An App", "chat", H)).rejects.toThrow(/not an app/);
        await expect(store.refuse(CHAIN, "alice", "chat", "", H)).rejects.toThrow(/not an app/);
        await expect(store.refuse(CHAIN, "alice", "chat", "chat", "https://provider.example")).rejects.toThrow();
        await expect(store.refuse(CHAIN, "alice", "chat", "chat", "10.0.0.7")).rejects.toThrow();
        expect(await lines(store)).toEqual([]);
    });
});

describe("the list of outside hosts in IndexedDB: the rows", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("an allowance is the five-member row and a refusal the same five with a sixth; neither is left beside the other", async () => {
        const fake = fakeIndexedDb();
        const store = idbOutside(fake.idb);
        await store.set(CHAIN, "alice", "chat", "chat", H, true);
        expect(fake.keys(HOST_OUTSIDE_DB, HOST_OUTSIDE_STORE)).toEqual([[CHAIN, "alice", "chat", "chat", H]]);
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        expect(fake.keys(HOST_OUTSIDE_DB, HOST_OUTSIDE_STORE)).toEqual([[CHAIN, "alice", "chat", "chat", H, REFUSED]]);
        await store.set(CHAIN, "alice", "chat", "chat", H, true);
        expect(fake.keys(HOST_OUTSIDE_DB, HOST_OUTSIDE_STORE)).toEqual([[CHAIN, "alice", "chat", "chat", H]]);
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        await store.set(CHAIN, "alice", "chat", "chat", H, false);
        expect(fake.keys(HOST_OUTSIDE_DB, HOST_OUTSIDE_STORE)).toEqual([]);
    });

    it("a row that is neither form is no line: not listed, and nothing is allowed by it", async () => {
        const fake = fakeIndexedDb();
        const store = idbOutside(fake.idb);
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        // (Rows written under the store: a sixth member that is not the word, a seventh, and one short.)
        const db = await new Promise<IDBDatabase>((resolve) => {
            const open = fake.idb.open(HOST_OUTSIDE_DB, 1);
            open.onsuccess = () => resolve(open.result);
        });
        await new Promise<void>((resolve) => {
            const tx = db.transaction(HOST_OUTSIDE_STORE, "readwrite");
            const rows = tx.objectStore(HOST_OUTSIDE_STORE);
            rows.put({ at: 1 }, [CHAIN, "alice", "chat", "chat", "a.example", "allowed"]);
            rows.put({ at: 1 }, [CHAIN, "alice", "chat", "chat", "b.example", REFUSED, "more"]);
            rows.put({ at: 1 }, [CHAIN, "alice", "chat", "chat"]);
            tx.oncomplete = () => resolve();
        });
        db.close();
        expect(await lines(store)).toEqual([["chat", "chat", H, "refused"]]);
        for (const host of ["a.example", "b.example"]) expect(await store.has(CHAIN, "alice", "chat", "chat", host)).toBe(false);
    });

    it("where a row of each kind is found for one line, the list says what a request goes by: allowed, once", async () => {
        const fake = fakeIndexedDb();
        const store = idbOutside(fake.idb);
        await store.set(CHAIN, "alice", "chat", "chat", H, true);
        const db = await new Promise<IDBDatabase>((resolve) => {
            const open = fake.idb.open(HOST_OUTSIDE_DB, 1);
            open.onsuccess = () => resolve(open.result);
        });
        await new Promise<void>((resolve) => {
            const tx = db.transaction(HOST_OUTSIDE_STORE, "readwrite");
            tx.objectStore(HOST_OUTSIDE_STORE).put({ at: 1 }, [CHAIN, "alice", "chat", "chat", H, REFUSED]);
            tx.oncomplete = () => resolve();
        });
        db.close();
        expect(await lines(store)).toEqual([["chat", "chat", H, "allowed"]]);
        expect(await store.has(CHAIN, "alice", "chat", "chat", H)).toBe(true);
    });

    it("clearing what the browser kept for ONE app takes that app's refusals with its allowances, and no other app's", async () => {
        const fake = fakeIndexedDb();
        vi.stubGlobal("indexedDB", fake.idb);
        const store = idbOutside(fake.idb);
        await store.refuse(CHAIN, "alice", "chat", "chat", H);
        await store.set(CHAIN, "alice", "chat", "chat", "kept.example", true);
        await store.refuse(CHAIN, "alice", "bridge", "chat", H);
        await store.refuse(CHAIN, "alice", "mail", "mail", H);
        await clearHostState("chat");
        expect(await lines(store)).toEqual([["mail", "mail", H, "refused"]]);
    });
});
