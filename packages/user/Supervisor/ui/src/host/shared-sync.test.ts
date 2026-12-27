import { afterEach, describe, expect, it, vi } from "vitest";

import { bytes as byteString, fixedBytes, record, u64 } from "../../../../../../external/psio/js/src/types";
import { maxInlineValue, maxSharedValue, sharedTables, validateSharedRow } from "./device-policy";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { createSharedStore, meta } from "./shared-store";
import { createSharedTables, SharedFrame, type SharedLink, type SharedStatus, type SharedTableOptions } from "./shared-sync";
import { createTableStore, equalBytes, indexedDbBackend, memoryBackend } from "./tables";

const bytes = (...n: number[]) => new Uint8Array(n);
type Device = ReturnType<typeof createSharedTables>;
const devices: Device[] = [];
function device(options: Partial<SharedTableOptions> = {}) {
    const d = createSharedTables({
        user: "alice", chain: "test", backend: memoryBackend(), shared: { contacts: ["Contact"] }, ...options,
    });
    devices.push(d);
    return d;
}
afterEach(() => {
    for (const d of devices.splice(0)) d.close();
    vi.unstubAllGlobals();
});
const write = (key: Uint8Array, value: Uint8Array | null, table = "Contact", expect?: Uint8Array | null) =>
    ({ table, key, value, check: expect !== undefined, expect: expect ?? null });
const get = (d: Device, key: Uint8Array) => d.tables.get("contacts", "Contact", key);
const save = (d: Device, key: Uint8Array, value: Uint8Array | null) =>
    d.tables.apply("contacts", [write(key, value)]);
const wait = (condition: () => boolean | Promise<boolean>) =>
    vi.waitFor(async () => expect(await condition()).toBe(true), { interval: 5, timeout: 3000 });

function link(a: Device, b: Device) {
    const traffic: Uint8Array[][] = [[], []];
    const state: SharedStatus[] = [];
    let right: SharedLink;
    const left = a.connect((data) => {
        traffic[0].push(data);
        return right.receive(data);
    }, (s) => state[0] = s);
    right = b.connect((data) => {
        traffic[1].push(data);
        return left.receive(data);
    }, (s) => state[1] = s);
    return {
        state, traffic, left, right,
        synced: () => wait(() => state[0] === "synced" && state[1] === "synced"),
        close() { left.close(); right.close(); },
    };
}

describe("shared plugin tables", () => {
    it("borrows rows from one private queued frame and releases only the changed keys", async () => {
        const changed = vi.fn(), observed: Uint8Array[] = [];
        const a = device(), b = device({
            changed,
            validate(_app, _table, key, value) {
                if (value) observed.push(key, value);
                return true;
            },
        });
        let left: SharedLink, synced = false;
        const right = b.connect((frame) => left.receive(frame), (state) => synced = state === "synced");
        left = a.connect((frame) => {
            const pending = right.receive(frame);
            // The transport can reuse its storage as soon as receive returns.
            frame.fill(0);
            return pending;
        });
        try {
            await wait(() => synced);
            await save(a, bytes(8), bytes(10, 20, 30));
            await wait(() => changed.mock.calls.length === 1);
            expect(observed).toHaveLength(2);
            expect(observed[0].buffer).toBe(observed[1].buffer);
            expect(await get(b, bytes(8))).toEqual(bytes(10, 20, 30));
            const [key] = changed.mock.calls[0][2].get("Contact");
            expect(key).toEqual(bytes(8));
            expect(key.buffer.byteLength).toBe(1);
        } finally {
            left.close();
            right.close();
        }
    });

    it("snapshots slices before awaiting stamps and emits one key for equal bytes", async () => {
        const backend = memoryBackend(), changed = vi.fn();
        const a = device({ backend }), b = device({ changed });
        const pair = link(a, b);
        await pair.synced();
        const buffer = bytes(71, 0, 255, 72, 128, 0, 255, 73);
        const key = buffer.subarray(1, 3);
        const apply = a.tables.apply("contacts", [
            write(key.slice(), bytes(1)),
            write(key, buffer.subarray(4, 7)),
        ]);
        buffer.fill(0);
        expect(await apply).toBe(true);
        await pair.synced();
        expect(await get(b, bytes(0, 255))).toEqual(bytes(128, 0, 255));
        expect(await get(a, bytes(0, 0))).toBeNull();
        expect(changed).toHaveBeenCalledOnce();
        expect(changed).toHaveBeenCalledWith("contacts", ["Contact"], new Map([["Contact", [bytes(0, 255)]]]));
        const stamp = await backend("contacts", meta("Contact")).get(bytes(0, 255));
        expect(stamp).toBeInstanceOf(Uint8Array);
        expect(stamp).toHaveLength(24);
        expect(u64.decode(stamp!.subarray(0, 8))).toBe(1n);
    });

    it("rejects duplicate keys by content and breaks ties by unsigned writer bytes", async () => {
        const backend = memoryBackend(), changed = vi.fn();
        const store = createSharedStore({ backend, user: "alice", chain: "test", shared: {}, changed }, () => {});
        const table = "shared/v1/Example";
        const row = (id: number) => ({
            key: bytes(128, 0), value: bytes(id), stamp: { clock: 7n, writer: new Uint8Array(16).fill(id) },
        });
        const deliver = (...ids: number[]) => store.accept("mail", table, ids.map(row), false, {}, () => true);
        try {
            await expect(deliver(2, 10)).rejects.toThrow(/duplicate shared keys/);
            expect(await store.tables.get("mail", table, bytes(128, 0))).toBeNull();
            await deliver(2);
            await deliver(10);
            await deliver(9);
            expect(await store.tables.get("mail", table, bytes(128, 0))).toEqual(bytes(10));
            expect(changed).toHaveBeenCalledTimes(2);
        } finally {
            store.close();
        }
    });

    it("rejects truncated or padded stamps even when reading only the counter", async () => {
        const backend = memoryBackend(), d = device({ backend });
        const key = bytes(19), stamps = backend("contacts", meta("Contact"));
        for (const length of [8, 23, 25]) {
            await stamps.put([[key, new Uint8Array(length)]]);
            await expect(save(d, key, bytes(2))).rejects.toThrow();
            expect(await get(d, key)).toBeNull();
        }
    });

    it("picks up existing rows without launching the app, then sends only committed changes", async () => {
        const backend = memoryBackend();
        await createTableStore("alice", backend).apply("contacts", [write(bytes(173), bytes(0))]);
        const a = device({ backend });
        const changed = vi.fn();
        const b = device({ changed });
        const connection = link(a, b);
        await connection.synced();
        expect(await get(b, bytes(173))).toEqual(bytes(0));
        expect(changed).toHaveBeenCalledWith("contacts", ["Contact"], new Map([["Contact", [bytes(173)]]]));
        const n = connection.traffic.map((s) => s.length);
        const applied = await a.tables.apply("contacts", [write(bytes(173), bytes(255)), write(bytes(1), bytes(7), "Permission", bytes(8))]);
        expect(applied).toBe(false);
        expect(await get(a, bytes(173))).toEqual(bytes(0));
        await a.tables.apply("contacts", [write(bytes(1), bytes(7), "Permission")]);
        await a.tables.apply("mail", [write(bytes(173), bytes(9))]);
        expect(await b.tables.get("contacts", "Permission", bytes(1))).toBeNull();
        expect(await b.tables.get("mail", "Contact", bytes(173))).toBeNull();
        expect(connection.traffic.map((s) => s.length)).toEqual(n);
        await a.tables.apply("contacts", [
            write(bytes(173), bytes(1)),
            write(bytes(173), bytes(2), "Contact", bytes(0)),
            write(bytes(10), bytes()),
        ]);
        await connection.synced();
        expect(await get(b, bytes(173))).toEqual(bytes(2));
        expect(await get(b, bytes(10))).toEqual(bytes());
        expect(changed).toHaveBeenCalledTimes(2);
        expect(connection.traffic.map((s) => s.length)).toEqual(n.map((i) => i + 1));
        await expect(a.tables.get("contacts", "\0stamp:Contact", bytes(173))).rejects.toThrow();
        await expect(a.tables.apply("contacts", [write(bytes(173), null, "\0stamp:Contact")])).rejects.toThrow();
        const local = createTableStore("alice", backend);
        await expect(local.get("contacts", "\0stamp:Contact", bytes(173))).rejects.toThrow();
        await expect(local.apply("contacts", [write(bytes(173), bytes(1), "\0stamp:Contact")])).rejects.toThrow();
    });

    it("keeps deletion stamps over restarts, merges independent edits and converges on simultaneous writes", async () => {
        const backend = memoryBackend();
        let a = device({ backend });
        const b = device();
        await save(a, bytes(1), bytes(1));
        const before = link(a, b);
        await before.synced();
        before.close();
        await save(a, bytes(1), null);
        a.close();
        a = device({ backend });
        await save(a, bytes(2), bytes(170));
        await save(b, bytes(3), bytes(187));
        await save(a, bytes(4), bytes(17));
        await save(b, bytes(4), bytes(34));
        const after = link(a, b);
        await after.synced();
        for (const d of [a, b]) {
            expect(await get(d, bytes(1))).toBeNull();
            expect(await get(d, bytes(2))).toEqual(bytes(170));
            expect(await get(d, bytes(3))).toEqual(bytes(187));
            expect([bytes(17), bytes(34)]).toContainEqual(await get(d, bytes(4)));
        }
        expect(await get(a, bytes(4))).toEqual(await get(b, bytes(4)));
        await Promise.all([save(a, bytes(4), bytes(51)), save(b, bytes(4), bytes(68))]);
        await after.synced();
        expect(await get(a, bytes(4))).toEqual(await get(b, bytes(4)));
        expect([bytes(51), bytes(68)]).toContainEqual(await get(b, bytes(4)));
        await save(b, bytes(1), bytes(221));
        await after.synced();
        expect(await get(a, bytes(1))).toEqual(bytes(221));
    });

    it("pages catch-up, caps each frame and omits unchanged values on reconnect", async () => {
        const memory = memoryBackend();
        const fullScan = vi.fn(async () => { throw new Error("unbounded table read"); });
        const backend = Object.assign((app: string, name: string) => ({ ...memory(app, name), rows: fullScan }), memory);
        const a = device({ backend }), b = device();
        const rows = Array.from({ length: 137 }, (_, i) => write(bytes(i), new Uint8Array(1536).fill(240)));
        rows.push(write(bytes(170), new Uint8Array(40960).fill(17)));
        await a.tables.apply("contacts", rows);
        const first = link(a, b);
        await first.synced();
        first.close();
        expect(await get(b, bytes(170))).toEqual(rows.at(-1)!.value);
        expect(await get(b, bytes(128))).toEqual(rows[128].value);
        expect(first.traffic.flat().every((frame) => frame.length <= 48 * 1024)).toBe(true);
        const second = link(a, b);
        await second.synced();
        expect(fullScan).not.toHaveBeenCalled();
        expect(second.traffic.flat().reduce((sum, frame) => sum + frame.length, 0)).toBeLessThan(512);
        await expect(save(a, bytes(170), new Uint8Array(40961).fill(240))).rejects.toThrow();
        expect(await get(a, bytes(170))).toEqual(rows.at(-1)!.value);
    });

    it.each([{ user: "carol" }, { chain: "other" }])("rejects a link for %o before disclosing inventory", async (options) => {
        const a = device(), b = device(options);
        await save(a, bytes(4), bytes(221));
        const pair = link(a, b);
        await wait(() => pair.state.includes("error"));
        expect(pair.traffic.every((frames) => frames.length <= 1)).toBe(true);
        expect(await get(b, bytes(4))).toBeNull();
    });

    it("rejects an unapproved table and malformed frames without changing storage", async () => {
        const a = device({ shared: { contacts: ["Permission"] } });
        const b = device();
        await a.tables.apply("contacts", [write(bytes(2), bytes(68), "Permission")]);
        const pair = link(a, b);
        await wait(() => pair.state.includes("error"));
        expect(await b.tables.get("contacts", "Permission", bytes(2))).toBeNull();
        for (const bytes of [new Uint8Array([0x42]), new Uint8Array(48 * 1024 + 1)]) {
            const test = link(device(), b);
            await test.synced();
            await expect(test.right.receive(bytes)).rejects.toThrow();
            expect(test.state[1]).toBe("error");
        }
    });

    it("rejects a frame with a trailing absent optional that a field view alone would accept", async () => {
        const b = device(), pair = link(device(), b);
        await pair.synced();
        const key = bytes(13);
        const frame = SharedFrame.encodeChecked({
            kind: 2, id: 1, app: "contacts", table: "Contact", want: [],
            rows: [{ key, stamp: { clock: 1n, writer: new Uint8Array(16) }, value: bytes(14) }],
            part: { total: 8, offset: 0 },
        });
        // Leave the part slot in place but remove the fixed-size fragment it named.
        const malformed = frame.subarray(0, frame.length - 8);
        expect(SharedFrame.view(malformed).get("part")).toBeNull();
        expect(SharedFrame.validate(malformed).ok).toBe(false);
        await expect(pair.right.receive(malformed)).rejects.toThrow("invalid sync frame");
        expect(await get(b, key)).toBeNull();
    });

    it("keeps malformed legacy rows for repair without blocking other records", async () => {
        const backend = memoryBackend();
        await createTableStore("alice", backend).apply("contacts", [write(bytes(1), bytes(255)), write(bytes(2), bytes(18))]);
        const a = device({ backend, validate: (_, __, ___, value) => value?.[0] !== 255 });
        const b = device();
        const pair = link(a, b);
        await pair.synced();
        expect(await get(a, bytes(1))).toEqual(bytes(255));
        expect(await get(b, bytes(1))).toBeNull();
        expect(await get(b, bytes(2))).toEqual(bytes(18));
        await save(a, bytes(1), bytes(32));
        await pair.synced();
        expect(await get(b, bytes(1))).toEqual(bytes(32));
    });

    it("validates the entire remote batch before changing any row", async () => {
        const a = device(), b = device({ validate: (_, __, ___, value) => value?.[0] !== 255 });
        const pair = link(a, b);
        await pair.synced();
        await a.tables.apply("contacts", [write(bytes(1), bytes(17)), write(bytes(2), bytes(255))]);
        await wait(() => pair.state.includes("error"));
        expect(await get(b, bytes(1))).toBeNull();
        expect(await get(b, bytes(2))).toBeNull();
    });

    it("keeps a memory backend bound to the original identity across reconnects", async () => {
        const backend = memoryBackend();
        const alice = device({ backend });
        await save(alice, bytes(1), bytes(204));
        alice.close();
        expect(() => device({ backend, user: "carol" })).toThrow();
        expect(() => device({ backend, chain: "another" })).toThrow();
        expect(await get(device({ backend }), bytes(1))).toEqual(bytes(204));
    });

    it("forwards only newly accepted stamps and stops after disconnect", async () => {
        const a = device(), b = device(), c = device();
        const left = link(a, b), right = link(b, c);
        await Promise.all([left.synced(), right.synced()]);
        await save(a, bytes(5), bytes(187));
        await wait(async () => equalBytes(await get(c, bytes(5)), bytes(187)));
        await right.synced();
        right.close();
        const frames = right.traffic.flat().length;
        await save(a, bytes(5), null);
        await left.synced();
        expect(await get(c, bytes(5))).toEqual(bytes(187));
        expect(right.traffic.flat()).toHaveLength(frames);
        await link(a, c).synced();
        expect(await get(c, bytes(5))).toBeNull();
    });

    it("relays committed changes between a worker and another supervisor on the same IndexedDB", async () => {
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const { idb } = fakeIndexedDb();
        const changed = vi.fn();
        const worker = device({ backend: indexedDbBackend("test", "alice", idb), changed });
        const window = device({ backend: indexedDbBackend("test", "alice", idb) });
        const carol = device({ user: "carol", backend: indexedDbBackend("test", "carol", idb) });
        const remote = device();
        const pair = link(window, remote);
        await pair.synced();
        await save(worker, bytes(171), bytes(16));
        await wait(async () => equalBytes(await get(remote, bytes(171)), bytes(16)));
        await save(remote, bytes(171), bytes(18));
        await wait(() => changed.mock.calls.length === 1);
        expect(await get(worker, bytes(171))).toEqual(bytes(18));
        expect(await get(carol, bytes(171))).toBeNull();
        expect(() => device({ user: "carol", backend: indexedDbBackend("test", "alice", idb) })).toThrow();
    });
});


describe("the versioned shared namespace", () => {
    const table = "shared/v1/FetchedLetter";
    const policy = { shared: sharedTables, validate: validateSharedRow };
    it.each(["memory", "indexeddb"])("discovers only stamped rows with no plugin open on %s", async (storage) => {
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const { idb } = fakeIndexedDb();
        const backend = storage === "memory" ? memoryBackend() : indexedDbBackend("test", "alice", idb);
        const raw = createTableStore("alice", backend);
        await raw.apply("mail", [write(bytes(7), bytes(17), table), write(bytes(8), bytes(153), table)]);
        const first = device({ ...policy, backend });
        const box = record("TestLetter", { id: u64, nonce: fixedBytes(12), sealed: byteString });
        const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt"]);
        const nonce = crypto.getRandomValues(new Uint8Array(12));
        const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce }, key,
            new TextEncoder().encode("Synthetic private mail")));
        const value = box.encodeChecked({ id: 7n, nonce, sealed });
        await first.tables.apply("mail", [write(bytes(7), value, table), write(bytes(7), bytes(7), "Setting")]);
        await first.tables.apply("chat", [write(bytes(7), bytes(170), table)]);
        await first.tables.apply("mail", [write(bytes(1), bytes(66), "shared/v1/Read_Marker")]);
        first.close();

        const alice = device({ ...policy, backend });
        const changed = vi.fn();
        const phone = device({ ...policy, changed });
        const carol = device({ ...policy, user: "carol", backend: indexedDbBackend("test", "carol", idb) });
        const pair = link(alice, phone);
        await pair.synced();
        expect(await phone.tables.get("mail", table, bytes(7))).toEqual(value);
        expect(await phone.tables.get("mail", table, bytes(8))).toBeNull();
        expect(await phone.tables.get("chat", table, bytes(7))).toEqual(bytes(170));
        expect(await phone.tables.get("mail", "shared/v1/Read_Marker", bytes(1))).toEqual(bytes(66));
        expect(await phone.tables.get("mail", "Setting", bytes(7))).toBeNull();
        expect(await carol.tables.get("mail", table, bytes(7))).toBeNull();
        expect(await raw.get("mail", table, bytes(7))).toEqual(bytes(17));
        expect(await raw.get("mail", table, bytes(8))).toEqual(bytes(153));
        expect(changed).toHaveBeenCalledTimes(3);
        expect(changed).toHaveBeenCalledWith("mail", [table], new Map([[table, [bytes(7)]]]));
        expect(changed).toHaveBeenCalledWith("chat", [table], new Map([[table, [bytes(7)]]]));
        const hostile = link(alice, carol);
        await wait(() => hostile.state.includes("error"));
        expect(hostile.traffic.flat().length).toBeLessThanOrEqual(2);
        expect(await carol.tables.get("mail", table, bytes(7))).toBeNull();

        pair.close();
        await alice.tables.apply("mail", [write(bytes(7), null, table, value)]);
        alice.close();
        await link(device({ ...policy, backend }), phone).synced();
        expect(await phone.tables.get("mail", table, bytes(7))).toBeNull();
        expect(await phone.tables.get("chat", table, bytes(7))).toEqual(bytes(170));
        expect(await raw.get("mail", table, bytes(7))).toEqual(bytes(17));
    });

    it("accepts a new opted-in table after connection and preserves local-only tables", async () => {
        const a = device(policy), b = device(policy);
        const pair = link(a, b);
        await pair.synced();
        const before = pair.traffic.flat().length;
        await a.tables.apply("mail", [write(bytes(0), bytes(170), "Read"), write(bytes(1), bytes(187), "Grant")]);
        expect(pair.traffic.flat().length).toBe(before);
        await a.tables.apply("mail", [write(bytes(0), bytes(1), table), write(bytes(0), bytes(2), "shared/v1/Read")]);
        await pair.synced();
        expect(await b.tables.get("mail", table, bytes(0))).toEqual(bytes(1));
        expect(await b.tables.get("mail", "shared/v1/Read", bytes(0))).toEqual(bytes(2));
        expect(await b.tables.get("mail", "Read", bytes(0))).toBeNull();
        expect(await b.tables.get("mail", "Grant", bytes(1))).toBeNull();
        expect(await b.tables.get("other", table, bytes(0))).toBeNull();
        const page = await b.tables.range("mail", table, { first: 5, after: null, last: null, before: null });
        expect(page.edges).toEqual([{ cursor: bytes(0), node: bytes(1) }]);
    });

    it("rejects invalid app and table paths, oversized rows, and direct access to backing data", async () => {
        const d = device(policy);
        for (const app of ["", "Mail", "mail+1", "bad/app", "two--parts", "123", "a".repeat(25)]) {
            await expect(d.tables.apply(app, [write(bytes(7), bytes(0), table)])).rejects.toThrow();
        }
        for (const suffix of ["", ".", "../Grant", "inner/child", "1name", "With Space", "a".repeat(65), "App\0Grant"]) {
            await expect(d.tables.apply("mail", [write(bytes(7), bytes(0), "shared/v1/" + suffix)])).rejects.toThrow();
        }
        await expect(d.tables.get("mail", "\0data:" + table, bytes(7))).rejects.toThrow();
        await expect(d.tables.apply("mail", [write(bytes(7), new Uint8Array(maxSharedValue + 1), table)])).rejects.toThrow();
        await expect(d.tables.apply("mail", [write(new Uint8Array(513).fill(1), bytes(0), table)])).rejects.toThrow();
        expect(await d.tables.get("mail", table, bytes(7))).toBeNull();
    });
});

describe("shared envelopes over multiple frames", () => {
    const table = "shared/v1/Envelope";
    const set = (d: Device, value: Uint8Array | null, key = bytes(4)) =>
        d.tables.apply("chat", [write(key, value, table)]);
    const read = (d: Device, key = bytes(4)) => d.tables.get("chat", table, key);
    const sealed = new Uint8Array(2 * maxInlineValue + 1).fill(2, 0, maxInlineValue).fill(53, maxInlineValue);
    sealed[2 * maxInlineValue] = 255;

    it("commits a maximum row once and acknowledges the full write while the other peer sends a row", async () => {
        const changed = vi.fn();
        const a = device(), b = device({ changed });
        const pair = link(a, b);
        await pair.synced();
        const start = pair.traffic.map((frames) => frames.length);
        const key = new Uint8Array(512).fill(161);
        const large = new Uint8Array(maxSharedValue).fill(254);
        large[maxSharedValue - 1] = 1;
        await Promise.all([set(a, large, key), set(b, sealed)]);
        await pair.synced();
        expect(equalBytes(await read(b, key), large)).toBe(true);
        expect(equalBytes(await read(a), sealed)).toBe(true);
        expect(changed).toHaveBeenCalledOnce();
        expect(changed).toHaveBeenCalledWith("chat", [table], new Map([[table, [key]]]));
        for (const [i, size] of [maxSharedValue, sealed.length].entries()) {
            const frames = pair.traffic[i].slice(start[i]);
            expect(frames.every((data) => data.length <= 48 * 1024)).toBe(true);
            expect(frames.length).toBe(Math.ceil(size / maxInlineValue) + 1);
        }
        pair.close();
        const again = link(a, b);
        await again.synced();
        expect(again.traffic.flat().reduce((bytes, frame) => bytes + frame.length, 0)).toBeLessThan(512);
    });

    it("batches inline rows on either side of a fragmented row", async () => {
        const a = device(), b = device();
        await a.tables.apply("chat", Array.from({ length: 64 }, (_, i) =>
            write(bytes(i), i === 32 ? sealed : bytes(65), table)));
        const pair = link(a, b);
        await pair.synced();
        expect(equalBytes(await read(b, bytes(32)), sealed)).toBe(true);
        expect(await read(b, bytes(63))).toEqual(bytes(65));
        const payloads = pair.traffic[0].slice(2).map((frame) => SharedFrame.decode(frame))
            .filter((frame) => frame.rows.some((row) => row.value));
        expect(payloads.map((frame) => frame.rows.length)).toEqual([32, 1, 1, 1, 31]);
    });

    it("invalidates only the owner’s worker after the IndexedDB commit", async () => {
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const { idb } = fakeIndexedDb();
        const changed = vi.fn(), unrelated = vi.fn();
        const owner = device({ backend: indexedDbBackend("test", "alice", idb), changed });
        const carol = device({ user: "carol", backend: indexedDbBackend("test", "carol", idb), changed: unrelated });
        const home = device({ backend: indexedDbBackend("test", "alice", idb) });
        const remote = device();
        const pair = link(home, remote);
        await pair.synced();
        await set(remote, sealed);
        await pair.synced();
        await wait(() => changed.mock.calls.length === 1);
        expect(changed).toHaveBeenCalledWith("chat", [table], new Map([[table, [bytes(4)]]]));
        expect(equalBytes(await read(owner), sealed)).toBe(true);
        expect(await read(carol)).toBeNull();
        expect(unrelated).not.toHaveBeenCalled();
    });

    it("keeps the old row on interruption, then requests the complete row on reconnect", async () => {
        const changed = vi.fn();
        const a = device(), b = device({ changed });
        await set(a, bytes(1));
        const pair = link(a, b);
        await pair.synced();
        changed.mockClear();
        const sent = pair.traffic[1].length;
        const receive = pair.right.receive;
        let stopped = false;
        pair.right.receive = async (data) => {
            await receive(data);
            pair.close();
            stopped = true;
        };
        await set(a, sealed);
        await wait(() => stopped);
        expect(pair.state).toEqual(["syncing", "syncing"]);
        expect(pair.traffic[1]).toHaveLength(sent);
        expect(await read(b)).toEqual(bytes(1));
        expect(changed).not.toHaveBeenCalled();
        await link(a, b).synced();
        expect(equalBytes(await read(b), sealed)).toBe(true);
        expect(changed).toHaveBeenCalledOnce();
    });

    it("rechecks the stamp after assembly so newer local tombstones win", async () => {
        const a = device(), b = device();
        const pair = link(a, b);
        await pair.synced();
        const receive = pair.right.receive;
        let replaced = false;
        pair.right.receive = async (data) => {
            await receive(data);
            if (!replaced) {
                replaced = true;
                await set(b, bytes(51));
                await set(b, null);
            }
        };
        await set(a, sealed);
        await pair.synced();
        expect(replaced).toBe(true);
        expect(await read(a)).toBeNull();
        expect(await read(b)).toBeNull();
    });

    it.each(["offset", "total", "limit", "app", "table", "key", "stamp", "size", "inline", "id"])(
        "rejects a mismatched %s before any write or notification", async (field) => {
            const changed = vi.fn();
            const a = device(), b = device({ changed });
            const pair = link(a, b);
            await pair.synced();
            const receive = pair.right.receive;
            pair.right.receive = async (data) => {
                const packet = SharedFrame.decode(data);
                const part = packet.part!;
                const row = packet.rows[0];
                if (field === "limit") part.total = maxSharedValue + 1;
                else if (part.offset === 0) return receive(data);
                else if (field === "offset") part.offset = 0;
                else if (field === "total") ++part.total;
                else if (field === "app") packet.app = "mail";
                else if (field === "table") packet.table += "s";
                else if (field === "key") row.key = bytes(1);
                else if (field === "stamp") ++row.stamp.clock;
                else if (field === "size") row.value = bytes(1);
                else if (field === "inline") packet.part = null;
                else if (field === "id") ++packet.id;
                return receive(SharedFrame.encodeChecked(packet));
            };
            await set(a, sealed);
            await wait(() => pair.state[1] === "error");
            expect(await read(b)).toBeNull();
            expect(changed).not.toHaveBeenCalled();
        },
    );

    it("validates the complete payload once before accepting an assembled row", async () => {
        const validate = vi.fn<NonNullable<SharedTableOptions["validate"]>>(() => false);
        const a = device(), b = device({ validate });
        const pair = link(a, b);
        await pair.synced();
        await set(a, sealed);
        await wait(() => pair.state[1] === "error");
        expect(validate).toHaveBeenCalledOnce();
        expect(validate.mock.calls[0][3]).toHaveLength(sealed.length);
        expect(await read(b)).toBeNull();
    });
});
