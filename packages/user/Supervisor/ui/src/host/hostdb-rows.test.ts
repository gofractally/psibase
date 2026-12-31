// The record source (hostdb-rows.ts): today's localStorage source reads as
// the readers always read, and the node's client speaks the routes of the
// team's PR #2134 plus the agreed read route, against the fake node
// (hostdb-fake.ts). Nothing here runs on a page of bytemaster/head.
import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";

import { MOST_ANSWER_BYTES, SUPERVISOR_ORIGIN, fakeHostDb } from "./hostdb-fake";
import { MOST_PLAIN_BYTES, SEAL_BYTES, localRows, nodeRows, toHex } from "./hostdb-rows";

const key = (n: number) => n.toString(16).padStart(64, "0");
const bytes = (length: number, fill = 1) => new Uint8Array(length).fill(fill);
const sha = async (b: Uint8Array<ArrayBuffer>) => toHex(await webcrypto.subtle.digest("SHA-256", b));
/** A browser that the legacy path has started (it holds a device cookie) and the node's client in it. */
const started = async (route: "kv-read" | "plain-get" = "kv-read") => {
    const node = fakeHostDb();
    const browser = node.browser();
    await browser.mint();
    node.seen.length = 0;
    return { node, browser, rows: nodeRows(browser.fetch, node.url, route), device: browser.device()! };
};

describe("today's source: the supervisor origin's localStorage", () => {
    it("reads every item in one synchronous step, before anything is awaited", async () => {
        const order: string[] = [];
        const rows = localRows({ getItem: (name) => (order.push(name), name === "a" ? "AQID" : null) });
        const reading = rows.read(["a", "b"]);
        // Both were read before the caller got anything to await.
        expect(order).toEqual(["a", "b"]);
        expect(await reading).toEqual({ ok: true, device: "local", rows: [{ state: "held", sealed: Uint8Array.from([1, 2, 3]) }, { state: "absent" }] });
    });
    it("an item that is not base64 is held and cannot open: never absent", async () => {
        const read = await localRows({ getItem: () => "not base64!" }).read(["a"]);
        expect(read).toEqual({ ok: true, device: "local", rows: [{ state: "held", sealed: new Uint8Array(0) }] });
    });
    it("says what kind it is: names carry the chain id there", () => {
        expect(localRows({ getItem: () => null }).kind).toBe("local");
    });
});

describe("the read route: GET /kv/read?k=<hex>,<hex>", () => {
    it("is ONE simple request: a GET, with the cookies, no header of its own, never cached", async () => {
        const { node, rows } = await started();
        await rows.read([key(1), key(2)]);
        expect(node.seen).toEqual([
            { method: "GET", path: `/kv/read?k=${key(1)},${key(2)}`, credentialed: true, preflighted: false, status: 200, headers: expect.objectContaining({ "Cache-Control": "no-store" }) },
        ]);
    });
    it("a device the node has never seen: `new`, every row positively absent, and the read does NOT make it known", async () => {
        const { node, rows, device } = await started();
        expect(await rows.read([key(1), key(2)])).toEqual({ ok: true, device: "new", rows: [{ state: "absent" }, { state: "absent" }] });
        expect(node.knows(device)).toBe(false);
        expect(await rows.read([key(1)])).toEqual({ ok: true, device: "new", rows: [{ state: "absent" }] });
    });
    it("a known device: held rows as raw bytes, absent rows absent, in the order asked", async () => {
        const { node, rows, device } = await started();
        node.put(device, key(2), bytes(40, 9));
        expect(await rows.read([key(1), key(2)])).toEqual({ ok: true, device: "known", rows: [{ state: "absent" }, { state: "held", sealed: bytes(40, 9) }] });
    });
    it("no device cookie: 401, no answer, and nothing is minted by the read", async () => {
        const node = fakeHostDb();
        const browser = node.browser();
        const read = await nodeRows(browser.fetch, node.url).read([key(1)]);
        expect(read).toEqual({ ok: false, why: "the node does not know this device", status: 401 });
        expect(browser.jar.size).toBe(0);
    });
    it("any other status, and a request that fails: no answer, each said as it was, never tried again", async () => {
        const { node, rows } = await started();
        for (const status of [400, 403, 404, 409, 500, 503]) {
            node.fail(status);
            expect(await rows.read([key(1)])).toEqual({ ok: false, why: `the node answered ${status}`, status });
        }
        node.fail("network");
        expect(await rows.read([key(1)])).toEqual({ ok: false, why: "the node could not be asked: Failed to fetch" });
        expect(node.seen.length).toBe(7);
    });
    it("rows past the answer's 256 KB are deferred: unanswered, never absent; the first row is always whole", async () => {
        const { node, rows, device } = await started();
        const big = MOST_PLAIN_BYTES + SEAL_BYTES;
        for (const n of [1, 2, 3, 5]) node.put(device, key(n), bytes(big, n));
        const read = await rows.read([key(1), key(2), key(3), key(4), key(5)]);
        expect(3 * big > MOST_ANSWER_BYTES && 2 * big <= MOST_ANSWER_BYTES).toBe(true);
        expect(read.ok && read.rows.map((r) => r.state)).toEqual(["held", "held", "unanswered", "absent", "unanswered"]);
    });
    it("at most 16 rows, distinct, each a name: more is not asked at all", async () => {
        const { node, rows } = await started();
        expect((await rows.read(Array.from({ length: 17 }, (_, i) => key(i)))).ok).toBe(false);
        expect((await rows.read([key(1), key(1)])).ok).toBe(false);
        expect((await rows.read(["zz"])).ok).toBe(false);
        expect(node.seen).toEqual([]);
        expect((await rows.read(Array.from({ length: 16 }, (_, i) => key(i)))).ok).toBe(true);
    });
    it("the fake refuses what the route refuses: 17 keys, a duplicate, another origin, a malformed or doubled device cookie", async () => {
        const { node, browser } = await started();
        const get = (path: string, from = browser) => from.fetch(node.url(path), { method: "GET", credentials: "include", cache: "no-store" }).then((r) => r.status);
        expect(await get(`/kv/read?k=${Array.from({ length: 17 }, (_, i) => key(i)).join(",")}`)).toBe(400);
        expect(await get(`/kv/read?k=${key(1)},${key(1)}`)).toBe(400);
        expect(await get("/kv/read?k=abc")).toBe(400);
        expect(await get("/kv/read")).toBe(400);
        expect(await get(`/kv/read?k=${key(1)}`, node.browser("https://tokens.psibase.test"))).toBe(403);
        browser.jar.set("__Host-HOSTDB-DEVICE", "short");
        expect(await get(`/kv/read?k=${key(1)}`)).toBe(400);
        expect(SUPERVISOR_ORIGIN).toMatch(/^https:\/\/supervisor\./);
    });
    it("an answer of another shape is no answer", async () => {
        const answers: unknown[] = [
            null,
            { rows: [{ key: key(1), value: null }] },
            { device: "old", rows: [{ key: key(1), value: null }] },
            { device: "known", rows: [] },
            { device: "known", rows: [{ key: key(2), value: null }] },
            { device: "known", rows: [{ key: key(1), value: "not base64!" }] },
            { device: "known", rows: [{ key: key(1) }] },
            { device: "known", rows: [{ key: key(1), deferred: false }] },
            { device: "known", rows: [{ key: key(1), deferred: true, value: "AQ==" }] },
        ];
        for (const answer of answers) {
            const rows = nodeRows(async () => ({ status: 200, json: async () => answer, arrayBuffer: async () => new ArrayBuffer(0) }), (p) => p);
            expect((await rows.read([key(1)])).ok, JSON.stringify(answer)).toBe(false);
        }
        const rows = nodeRows(
            async () => ({
                status: 200,
                json: async () => {
                    throw new SyntaxError("not JSON");
                },
                arrayBuffer: async () => new ArrayBuffer(0),
            }),
            (p) => p,
        );
        expect((await rows.read([key(1)])).ok).toBe(false);
    });
});

describe("the plain GET routes of #2134 as they are", () => {
    it("a 404 is UNANSWERED, never absent: it is also what a node that never saw the device answers, and it makes the device known", async () => {
        const { node, rows, device } = await started("plain-get");
        expect(node.knows(device)).toBe(false);
        const read = await rows.read([key(1), key(2)]);
        expect(read.ok && read.device).toBe("unknown");
        expect(read.ok && read.rows.map((r) => r.state)).toEqual(["unanswered", "unanswered"]);
        // The side effect that makes a 404 worthless as evidence:
        expect(node.knows(device)).toBe(true);
        expect(node.seen.map((s) => [s.method, s.preflighted, s.status])).toEqual([
            ["GET", false, 404],
            ["GET", false, 404],
        ]);
    });
    it("a 200 is the row's raw bytes; a 401 or any other status is no answer for the whole read", async () => {
        const { node, rows, device } = await started("plain-get");
        node.put(device, key(1), bytes(33, 4));
        const read = await rows.read([key(1), key(2)]);
        expect(read.ok && read.rows[0]).toEqual({ state: "held", sealed: bytes(33, 4) });
        node.fail(200, 500);
        expect(await rows.read([key(1), key(2)])).toEqual({ ok: false, why: "the node answered 500", status: 500 });
        const fresh = fakeHostDb();
        expect(await nodeRows(fresh.browser().fetch, fresh.url, "plain-get").read([key(1)])).toEqual({ ok: false, why: "the node does not know this device", status: 401 });
    });
});

describe("the batch: POST /kv/batch", () => {
    it("writes, removes and checks; values are sealed bytes as base64 in the body and raw at rest", async () => {
        const { node, rows, device } = await started();
        expect(await rows.batch([{ key: key(1), value: bytes(30, 5), expected: null }])).toEqual({ ok: true });
        expect(node.rowsOf(device).get(key(1))).toEqual(bytes(30, 5));
        expect(node.seen[0]).toMatchObject({ method: "POST", path: "/kv/batch", credentialed: true, preflighted: true, status: 204 });
        expect(await rows.batch([{ key: key(1), value: null, expected: await sha(bytes(30, 5)) }])).toEqual({ ok: true });
        expect(node.rowsOf(device).size).toBe(0);
    });
    it("a mismatch of ANY expected is a conflict and NOTHING of the batch is written", async () => {
        const { node, rows, device } = await started();
        node.put(device, key(2), bytes(30, 1));
        const result = await rows.batch([
            { key: key(1), value: bytes(30, 5) },
            { key: key(2), value: bytes(30, 6), expected: await sha(bytes(30, 9)) },
        ]);
        expect(result).toEqual({ ok: false, conflict: true, why: "another host wrote first", status: 409 });
        expect([...node.rowsOf(device)]).toEqual([[key(2), bytes(30, 1)]]);
        // Absent expected, and it is there; there expected, and it is absent; a check alone.
        expect((await rows.batch([{ key: key(2), value: bytes(30, 6), expected: null }])).ok).toBe(false);
        expect((await rows.batch([{ key: key(3), value: bytes(30, 6), expected: await sha(bytes(30, 1)) }])).ok).toBe(false);
        expect(await rows.batch([{ key: key(2), expected: await sha(bytes(30, 1)) }])).toEqual({ ok: true });
        expect(await rows.batch([{ key: key(2), expected: null }])).toMatchObject({ conflict: true });
    });
    it("a row over the node's bound is not sent; the node refuses one too", async () => {
        const { node, rows, browser } = await started();
        const over = bytes(MOST_PLAIN_BYTES + SEAL_BYTES + 1);
        expect(await rows.batch([{ key: key(1), value: over }])).toEqual({ ok: false, conflict: false, why: "a row over the node's bound" });
        expect(node.seen).toEqual([]);
        expect((await rows.batch([{ key: key(1), value: bytes(MOST_PLAIN_BYTES + SEAL_BYTES) }])).ok).toBe(true);
        const sent = await browser.fetch(node.url("/kv/batch"), {
            method: "POST",
            credentials: "include",
            cache: "no-store",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ ops: [{ duration: "persistent", key: key(1), value: Buffer.from(over).toString("base64") }] }),
        });
        expect(sent.status).toBe(400);
    });
    it("401, another status and a failed request are failures that are NOT conflicts, and are not tried again", async () => {
        const fresh = fakeHostDb();
        expect(await nodeRows(fresh.browser().fetch, fresh.url).batch([{ key: key(1), value: bytes(30) }])).toEqual({
            ok: false,
            conflict: false,
            why: "the node does not know this device",
            status: 401,
        });
        const { node, rows, device } = await started();
        node.fail(500, "network");
        expect(await rows.batch([{ key: key(1), value: bytes(30) }])).toEqual({ ok: false, conflict: false, why: "the node answered 500", status: 500 });
        expect(await rows.batch([{ key: key(1), value: bytes(30) }])).toEqual({ ok: false, conflict: false, why: "the node could not be asked: Failed to fetch" });
        expect(node.seen.length).toBe(2);
        expect(node.rowsOf(device).size).toBe(0);
    });
    it("only POST /kv/device mints a device, and it keeps one it is shown", async () => {
        const node = fakeHostDb();
        const browser = node.browser();
        const rows = nodeRows(browser.fetch, node.url);
        await rows.read([key(1)]);
        await rows.batch([{ key: key(1), value: bytes(30) }]);
        expect(browser.device()).toBeUndefined();
        await browser.mint();
        const device = browser.device();
        expect(device).toMatch(/^[0-9a-f]{64}$/);
        await browser.mint();
        expect(browser.device()).toBe(device);
    });
});
