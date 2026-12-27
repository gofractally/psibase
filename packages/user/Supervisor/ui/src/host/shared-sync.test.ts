import { afterEach, describe, expect, it, vi } from "vitest";

import { toHex } from "../../../../../../external/psio/js/src/hex";
import { bytes, fixedBytes, record, u64 } from "../../../../../../external/psio/js/src/types";
import { maxInlineValue, maxSharedValue, sharedTables, validateSharedRow } from "./device-policy";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { createSharedTables, SharedFrame, type SharedLink, type SharedStatus, type SharedTableOptions } from "./shared-sync";
import { createTableStore, indexedDbBackend, memoryBackend } from "./tables";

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
const write = (key: string, value: string | null, table = "Contact", expect?: string | null) =>
    ({ table, key, value, check: expect !== undefined, expect: expect ?? null });
const get = (d: Device, key: string) => d.tables.get("contacts", "Contact", key);
const save = (d: Device, key: string, value: string | null) =>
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
    it("picks up existing rows without launching the app, then sends only committed changes", async () => {
        const backend = memoryBackend();
        await createTableStore("alice", backend).apply("contacts", [write("AD", "00")]);
        const a = device({ backend });
        const changed = vi.fn();
        const b = device({ changed });
        const connection = link(a, b);
        await connection.synced();
        expect(await get(b, "ad")).toBe("00");
        expect(changed).toHaveBeenCalledWith("contacts", ["Contact"], new Map([["Contact", ["AD"]]]));
        const n = connection.traffic.map((s) => s.length);
        const applied = await a.tables.apply("contacts", [write("AD", "FF"), write("01", "local", "Permission", "wrong")]);
        expect(applied).toBe(false);
        expect(await get(a, "AD")).toBe("00");
        await a.tables.apply("contacts", [write("01", "local", "Permission")]);
        await a.tables.apply("mail", [write("AD", "unshared")]);
        expect(await b.tables.get("contacts", "Permission", "01")).toBeNull();
        expect(await b.tables.get("mail", "Contact", "AD")).toBeNull();
        expect(connection.traffic.map((s) => s.length)).toEqual(n);
        await a.tables.apply("contacts", [write("ad", "01"), write("AD", "02", "Contact", "00"), write("0A", "")]);
        await connection.synced();
        expect(await get(b, "AD")).toBe("02");
        expect(await get(b, "0A")).toBe("");
        expect(changed).toHaveBeenCalledTimes(2);
        expect(connection.traffic.map((s) => s.length)).toEqual(n.map((i) => i + 1));
        await expect(a.tables.get("contacts", "\0stamp:Contact", "AD")).rejects.toThrow();
        await expect(a.tables.apply("contacts", [write("AD", null, "\0stamp:Contact")])).rejects.toThrow();
        const local = createTableStore("alice", backend);
        await expect(local.get("contacts", "\0stamp:Contact", "AD")).rejects.toThrow();
        await expect(local.apply("contacts", [write("AD", "01", "\0stamp:Contact")])).rejects.toThrow();
    });

    it("keeps deletion stamps over restarts, merges independent edits and converges on simultaneous writes", async () => {
        const backend = memoryBackend();
        let a = device({ backend });
        const b = device();
        await save(a, "01", "01");
        const before = link(a, b);
        await before.synced();
        before.close();
        await save(a, "01", null);
        a.close();
        a = device({ backend });
        await save(a, "02", "AA");
        await save(b, "03", "BB");
        await save(a, "04", "11");
        await save(b, "04", "22");
        const after = link(a, b);
        await after.synced();
        for (const d of [a, b]) {
            expect(await get(d, "01")).toBeNull();
            expect(await get(d, "02")).toBe("AA");
            expect(await get(d, "03")).toBe("BB");
            expect(["11", "22"]).toContain(await get(d, "04"));
        }
        expect(await get(a, "04")).toBe(await get(b, "04"));
        await Promise.all([save(a, "04", "33"), save(b, "04", "44")]);
        await after.synced();
        expect(await get(a, "04")).toBe(await get(b, "04"));
        expect(["33", "44"]).toContain(await get(b, "04"));
        await save(b, "01", "DD");
        await after.synced();
        expect(await get(a, "01")).toBe("DD");
    });

    it("pages catch-up, caps each frame and omits unchanged values on reconnect", async () => {
        const a = device(), b = device();
        const rows = Array.from({ length: 137 }, (_, i) => write(i.toString(16).padStart(2, "0"), "F0".repeat(1536)));
        rows.push(write("AA", "11".repeat(40960)));
        await a.tables.apply("contacts", rows);
        const first = link(a, b);
        await first.synced();
        first.close();
        expect(await get(b, "AA")).toBe(rows.at(-1)!.value);
        expect(await get(b, "80")).toBe(rows[128].value);
        expect(first.traffic.flat().every((frame) => frame.length <= 48 * 1024)).toBe(true);
        const second = link(a, b);
        await second.synced();
        expect(second.traffic.flat().reduce((sum, frame) => sum + frame.length, 0)).toBeLessThan(512);
        await expect(save(a, "AA", "F0".repeat(40961))).rejects.toThrow();
        expect(await get(a, "AA")).toBe(rows.at(-1)!.value);
    });

    it.each([{ user: "carol" }, { chain: "other" }])("rejects a link for %o before disclosing inventory", async (options) => {
        const a = device(), b = device(options);
        await save(a, "04", "DD");
        const pair = link(a, b);
        await wait(() => pair.state.includes("error"));
        expect(pair.traffic.every((frames) => frames.length <= 1)).toBe(true);
        expect(await get(b, "04")).toBeNull();
    });

    it("rejects an unapproved table and malformed frames without changing storage", async () => {
        const a = device({ shared: { contacts: ["Permission"] } });
        const b = device();
        await a.tables.apply("contacts", [write("02", "44", "Permission")]);
        const pair = link(a, b);
        await wait(() => pair.state.includes("error"));
        expect(await b.tables.get("contacts", "Permission", "02")).toBeNull();
        for (const bytes of [new Uint8Array([0x42]), new Uint8Array(48 * 1024 + 1)]) {
            const test = link(device(), b);
            await test.synced();
            await expect(test.right.receive(bytes)).rejects.toThrow();
            expect(test.state[1]).toBe("error");
        }
    });

    it("keeps malformed legacy rows for repair without blocking other records", async () => {
        const backend = memoryBackend();
        await createTableStore("alice", backend).apply("contacts", [write("01", "FF"), write("02", "12")]);
        const a = device({ backend, validate: (_, __, ___, value) => value?.[0] !== 255 });
        const b = device();
        const pair = link(a, b);
        await pair.synced();
        expect(await get(a, "01")).toBe("FF");
        expect(await get(b, "01")).toBeNull();
        expect(await get(b, "02")).toBe("12");
        await save(a, "01", "20");
        await pair.synced();
        expect(await get(b, "01")).toBe("20");
    });

    it("validates the entire remote batch before changing any row", async () => {
        const a = device(), b = device({ validate: (_, __, ___, value) => value?.[0] !== 255 });
        const pair = link(a, b);
        await pair.synced();
        await a.tables.apply("contacts", [write("01", "11"), write("02", "FF")]);
        await wait(() => pair.state.includes("error"));
        expect(await get(b, "01")).toBeNull();
        expect(await get(b, "02")).toBeNull();
    });

    it("keeps a memory backend bound to the original identity across reconnects", async () => {
        const backend = memoryBackend();
        const alice = device({ backend });
        await save(alice, "01", "CC");
        alice.close();
        expect(() => device({ backend, user: "carol" })).toThrow();
        expect(() => device({ backend, chain: "another" })).toThrow();
        expect(await get(device({ backend }), "01")).toBe("CC");
    });

    it("forwards only newly accepted stamps and stops after disconnect", async () => {
        const a = device(), b = device(), c = device();
        const left = link(a, b), right = link(b, c);
        await Promise.all([left.synced(), right.synced()]);
        await save(a, "05", "BB");
        await wait(async () => await get(c, "05") === "BB");
        await right.synced();
        right.close();
        const frames = right.traffic.flat().length;
        await save(a, "05", null);
        await left.synced();
        expect(await get(c, "05")).toBe("BB");
        expect(right.traffic.flat()).toHaveLength(frames);
        await link(a, c).synced();
        expect(await get(c, "05")).toBeNull();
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
        await save(worker, "AB", "10");
        await wait(async () => await get(remote, "AB") === "10");
        await save(remote, "AB", "12");
        await wait(() => changed.mock.calls.length === 1);
        expect(await get(worker, "AB")).toBe("12");
        expect(await get(carol, "AB")).toBeNull();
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
        await raw.apply("mail", [write("07", "11", table), write("08", "99", table)]);
        const first = device({ ...policy, backend });
        const box = record("TestLetter", { id: u64, nonce: fixedBytes(12), sealed: bytes });
        const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt"]);
        const nonce = crypto.getRandomValues(new Uint8Array(12));
        const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce }, key,
            new TextEncoder().encode("Synthetic private mail")));
        const value = toHex(box.encodeChecked({ id: 7n, nonce, sealed })).toUpperCase();
        await first.tables.apply("mail", [write("07", value, table), write("07", "local", "Setting")]);
        await first.tables.apply("chat", [write("07", "AA", table)]);
        await first.tables.apply("mail", [write("01", "42", "shared/v1/Read_Marker")]);
        first.close();

        const alice = device({ ...policy, backend });
        const changed = vi.fn();
        const phone = device({ ...policy, changed });
        const carol = device({ ...policy, user: "carol", backend: indexedDbBackend("test", "carol", idb) });
        const pair = link(alice, phone);
        await pair.synced();
        expect(await phone.tables.get("mail", table, "07")).toBe(value);
        expect(await phone.tables.get("mail", table, "08")).toBeNull();
        expect(await phone.tables.get("chat", table, "07")).toBe("AA");
        expect(await phone.tables.get("mail", "shared/v1/Read_Marker", "01")).toBe("42");
        expect(await phone.tables.get("mail", "Setting", "07")).toBeNull();
        expect(await carol.tables.get("mail", table, "07")).toBeNull();
        expect(await raw.get("mail", table, "07")).toBe("11");
        expect(await raw.get("mail", table, "08")).toBe("99");
        expect(changed).toHaveBeenCalledTimes(3);
        expect(changed).toHaveBeenCalledWith("mail", [table], new Map([[table, ["07"]]]));
        expect(changed).toHaveBeenCalledWith("chat", [table], new Map([[table, ["07"]]]));
        const hostile = link(alice, carol);
        await wait(() => hostile.state.includes("error"));
        expect(hostile.traffic.flat().length).toBeLessThanOrEqual(2);
        expect(await carol.tables.get("mail", table, "07")).toBeNull();

        pair.close();
        await alice.tables.apply("mail", [write("07", null, table, value)]);
        alice.close();
        await link(device({ ...policy, backend }), phone).synced();
        expect(await phone.tables.get("mail", table, "07")).toBeNull();
        expect(await phone.tables.get("chat", table, "07")).toBe("AA");
        expect(await raw.get("mail", table, "07")).toBe("11");
    });

    it("accepts a new opted-in table after connection and preserves local-only tables", async () => {
        const a = device(policy), b = device(policy);
        const pair = link(a, b);
        await pair.synced();
        const before = pair.traffic.flat().length;
        await a.tables.apply("mail", [write("00", "AA", "Read"), write("01", "BB", "Grant")]);
        expect(pair.traffic.flat().length).toBe(before);
        await a.tables.apply("mail", [write("00", "01", table), write("00", "02", "shared/v1/Read")]);
        await pair.synced();
        expect(await b.tables.get("mail", table, "00")).toBe("01");
        expect(await b.tables.get("mail", "shared/v1/Read", "00")).toBe("02");
        expect(await b.tables.get("mail", "Read", "00")).toBeNull();
        expect(await b.tables.get("mail", "Grant", "01")).toBeNull();
        expect(await b.tables.get("other", table, "00")).toBeNull();
        const page = await b.tables.range("mail", table, { first: 5, after: null, last: null, before: null });
        expect(page.edges).toEqual([{ cursor: "00", node: "01" }]);
    });

    it("rejects invalid app and table paths, oversized rows, and direct access to backing data", async () => {
        const d = device(policy);
        for (const app of ["", "Mail", "mail+1", "bad/app", "two--parts", "123", "a".repeat(25)]) {
            await expect(d.tables.apply(app, [write("07", "00", table)])).rejects.toThrow();
        }
        for (const suffix of ["", ".", "../Grant", "inner/child", "1name", "With Space", "a".repeat(65), "App\0Grant"]) {
            await expect(d.tables.apply("mail", [write("07", "00", "shared/v1/" + suffix)])).rejects.toThrow();
        }
        await expect(d.tables.get("mail", "\0data:" + table, "07")).rejects.toThrow();
        await expect(d.tables.apply("mail", [write("07", "00".repeat(maxSharedValue + 1), table)])).rejects.toThrow();
        await expect(d.tables.apply("mail", [write("01".repeat(513), "00", table)])).rejects.toThrow();
        expect(await d.tables.get("mail", table, "07")).toBeNull();
    });
});

describe("shared envelopes over multiple frames", () => {
    const table = "shared/v1/Envelope";
    const set = (d: Device, value: string | null, key = "04") =>
        d.tables.apply("chat", [write(key, value, table)]);
    const read = (d: Device, key = "04") => d.tables.get("chat", table, key);
    const sealed = "02".repeat(maxInlineValue) + "35".repeat(maxInlineValue) + "FF";

    it("commits a maximum row once and acknowledges the full write while the other peer sends a row", async () => {
        const changed = vi.fn();
        const a = device(), b = device({ changed });
        const pair = link(a, b);
        await pair.synced();
        const start = pair.traffic.map((frames) => frames.length);
        const key = "A1".repeat(512);
        const large = "FE".repeat(maxSharedValue - 1) + "01";
        await Promise.all([set(a, large, key), set(b, sealed)]);
        await pair.synced();
        expect(await read(b, key)).toBe(large);
        expect(await read(a)).toBe(sealed);
        expect(changed).toHaveBeenCalledOnce();
        expect(changed).toHaveBeenCalledWith("chat", [table], new Map([[table, [key]]]));
        for (const [i, size] of [maxSharedValue, sealed.length / 2].entries()) {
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
            write(i.toString(16).padStart(2, "0"), i === 32 ? sealed : "41", table)));
        const pair = link(a, b);
        await pair.synced();
        expect(await read(b, "20")).toBe(sealed);
        expect(await read(b, "3F")).toBe("41");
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
        expect(changed).toHaveBeenCalledWith("chat", [table], new Map([[table, ["04"]]]));
        expect(await read(owner)).toBe(sealed);
        expect(await read(carol)).toBeNull();
        expect(unrelated).not.toHaveBeenCalled();
    });

    it("keeps the old row on interruption, then requests the complete row on reconnect", async () => {
        const changed = vi.fn();
        const a = device(), b = device({ changed });
        await set(a, "01");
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
        expect(await read(b)).toBe("01");
        expect(changed).not.toHaveBeenCalled();
        await link(a, b).synced();
        expect(await read(b)).toBe(sealed);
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
                await set(b, "33");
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
                else if (field === "key") row.key = Uint8Array.of(1);
                else if (field === "stamp") ++row.stamp.clock;
                else if (field === "size") row.value = Uint8Array.of(1);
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
        expect(validate.mock.calls[0][3]).toHaveLength(sealed.length / 2);
        expect(await read(b)).toBeNull();
    });
});
