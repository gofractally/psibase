import { boundedBytes, boundedList, boundedUtf8, fixedBytes, optional, record, u64, type Infer, type InferView } from "../../../../../../external/psio/js/src/types";

import { isLocalHandler, isSharedTable, maxInlineValue, maxSharedKey as maxKey, sharedPrefix, sharedValueLimit } from "./device-policy";
import {
    BytesMap, clientTable, compareBytes, createTableStore, equalBytes, snapshotWrite, webLocks,
    type indexedDbBackend, type memoryBackend, type Write,
} from "./tables";

export type SharedTableOptions = {
    chain: string;
    user: string;
    backend: ReturnType<typeof memoryBackend> | ReturnType<typeof indexedDbBackend>;
    shared: Readonly<Record<string, readonly string[]>>;
    changed?: (app: string, tables: string[], keys: ReadonlyMap<string, Uint8Array[]>) => void;
    validate?: (app: string, table: string, key: Uint8Array, value: Uint8Array | null) => boolean;
};

export const pageSize = 64;
export const nameType = boundedUtf8(128);
const memoryUsers = new WeakMap<SharedTableOptions["backend"], { chain: string; user: string }>();
const keyType = boundedBytes(maxKey);
const Stamp = record("SharedStamp", { clock: u64, writer: fixedBytes(16) }, { fixed: true });
export const Row = record("SharedRow", { key: keyType, stamp: Stamp, value: optional(boundedBytes(maxInlineValue)) });
export type SharedRow = Infer<typeof Row>;
const stampOf = (stamp: InferView<typeof Stamp>) => ({ clock: stamp.get("clock"), writer: stamp.get("writer") });
export const sharedRow = (row: InferView<typeof Row>): SharedRow => ({
    key: row.get("key"), stamp: stampOf(row.get("stamp")), value: row.get("value"),
});
export type Changes = { app: string; table: string; keys: Uint8Array[] };
const Invalidate = record("SharedInvalidation", { app: nameType, table: nameType, keys: boundedList(keyType, pageSize) });
export const meta = (table: string) => "\0stamp:" + table;
export const dataTable = (app: string, table: string) => {
    if (!clientTable(table).startsWith(sharedPrefix)) return table;
    if (!isSharedTable(app, table)) throw new Error("invalid shared table name");
    // Keep unrelated, unstamped rows under old literal names private even after an app opts in.
    return "\0data:" + table;
};
const newer = (incoming: SharedRow["stamp"], saved: Uint8Array | null) => {
    if (!saved) return true;
    const previous = Stamp.view(saved);
    const clock = previous.get("clock");
    return incoming.clock > clock ||
        (incoming.clock === clock && compareBytes(incoming.writer, previous.get("writer")) > 0);
};
const write = (table: string, key: Uint8Array, value: Uint8Array | null, expect?: Uint8Array | null): Write =>
    ({ table, key, value, check: expect !== undefined, expect: expect ?? null });

export function createSharedStore(options: SharedTableOptions, send: (change: Changes, source?: object) => void) {
    const { chain, user, backend, shared, changed, validate } = options;
    const identity = "chain" in backend ? backend : memoryUsers.get(backend);
    if (!user || !chain || (identity && (chain !== identity.chain || user !== identity.user)))
        throw new Error("shared table identity mismatch");
    if (!identity) memoryUsers.set(backend, { chain, user });
    const registered = Object.entries(shared).flatMap(([app, tables]) =>
        tables.filter((table) => !table.startsWith(sharedPrefix)).map((table) => ({ app, table: clientTable(table) })));
    const discovers = typeof backend.tableNames === "function";
    const shares = (app: string, table: string) => (discovers && isSharedTable(app, table)) ||
        registered.some((t) => t.app === app && t.table === table);
    const names = async () => {
        const tables = registered.slice();
        if (discovers) {
            for (const { app, table: stampName } of await backend.tableNames(meta(sharedPrefix))) {
                const table = stampName.slice(meta("").length);
                if (isSharedTable(app, table)) tables.push({ app, table });
            }
        }
        return tables.sort((a, b) => a.app < b.app ? -1 : a.app > b.app ? 1 : a.table < b.table ? -1 : a.table > b.table ? 1 : 0);
    };
    const writer = crypto.getRandomValues(new Uint8Array(16));
    const raw = createTableStore(user, backend, webLocks, "host");
    const snapshot = (app: string, places: Pick<Write, "table" | "key">[]) =>
        "readBatch" in backend ? backend.readBatch(app, places) :
            Promise.all(places.map(({ table, key }) => raw.get(app, table, key)));
    const channel = "chain" in backend && typeof BroadcastChannel !== "undefined"
        ? new BroadcastChannel(`psibase:tables:v1:${encodeURIComponent(chain)}:${encodeURIComponent(user)}`) : undefined;
    let closed = false;
    const notify = (change: Changes, source?: object, fromTab = false) => {
        if (closed) return;
        const { app, table, keys } = change;
        if (channel && !fromTab) {
            for (let i = 0; i < keys.length; i += pageSize)
                channel.postMessage(Invalidate.encodeChecked({ app, table, keys: keys.slice(i, i + pageSize) }));
        }
        if (!isLocalHandler(app, table)) send(change, source);
        // A callback can keep a key or inspect its entire buffer. Give it only the key.
        if (source || fromTab) changed?.(app, [table], new Map([[table, keys.map((key) => key.slice())]]));
    };
    if (channel) channel.onmessage = ({ data }) => {
        if (!(data instanceof Uint8Array) || data.length > 48 * 1024 || !(data.buffer instanceof ArrayBuffer)) return;
        let app: string, table: string, keys: Uint8Array[];
        try {
            const frame = Invalidate.view(data);
            app = frame.get("app");
            table = frame.get("table");
            keys = Array.from(frame.get("keys"));
        } catch {
            return;
        }
        if (isLocalHandler(app, table)) {
            // A device-local install invalidates only the elected tab. No
            // definition, code or request crosses the WebRTC connection.
            if (keys.length === 1 && keys[0].length === 1 && keys[0][0] === 0) notify({ app, table, keys }, undefined, true);
            return;
        }
        if (!shares(app, table) || !keys.length || (validate && !keys.every((key) => validate(app, table, key, null)))) return;
        notify({ app, table, keys }, undefined, true);
    };

    const check = (app: string, table: string, key: Uint8Array, value: Uint8Array | null) => {
        if (!shares(app, table) || key.length > maxKey || (value && value.length > sharedValueLimit(app, table)) ||
            (validate && !validate(app, table, key, value))) throw new Error("invalid shared row");
    };
    const tables: typeof raw = {
        bind(app, table, adapter) {
            if (table.startsWith(sharedPrefix) || shares(app, table)) throw new Error("a shared table requires an atomic backend");
            raw.bind(app, clientTable(table), adapter);
        },
        async get(app, table, key) {
            return raw.get(app, dataTable(app, table), key);
        },
        async range(app, table, page) {
            return raw.range(app, dataTable(app, table), page);
        },
        async apply(app, writes) {
            const handlers = new Set<string>();
            const installed = () => {
                for (const table of handlers) notify({ app, table, keys: [Uint8Array.of(0)] });
                return true;
            };
            const touched = new Map<string, BytesMap<true>>();
            const rows = writes.map((w) => {
                const table = dataTable(app, w.table);
                if (isLocalHandler(app, w.table) && w.key.length === 1 && w.key[0] === 0) handlers.add(w.table);
                if (!shares(app, w.table)) {
                    if (w.table.startsWith(sharedPrefix)) throw new Error("backend does not support shared tables");
                    return w;
                }
                if ((w.expect?.length ?? 0) > sharedValueLimit(app, w.table)) throw new Error("oversized shared row");
                check(app, w.table, w.key, w.value);
                if (!touched.has(w.table)) touched.set(w.table, new BytesMap());
                touched.get(w.table)!.set(w.key, true);
                return { ...w, table };
            });
            if (!touched.size) {
                if (!handlers.size) return raw.apply(app, rows);
                return (await raw.apply(app, rows)) && installed();
            }
            // Preserve the exact validated bytes while reading stamps and retrying concurrent edits.
            const changes: Write[] = rows.map(snapshotWrite);
            const entries = Array.from(touched, ([table, keys]) => ({ app, table, keys: [...keys.keys()] }));
            const stamps = entries.flatMap(({ table, keys }) => keys.map((key) => ({ table: meta(table), key })));
            for (;;) {
                const old = await snapshot(app, stamps);
                const versions = stamps.map(({ table, key }, i) => {
                    const clock = old[i] ? Stamp.view(old[i]).get("clock") + 1n : 1n;
                    return write(table, key, Stamp.encodeChecked({ clock, writer }), old[i]);
                });
                if (await raw.apply(app, changes.concat(versions))) {
                    installed();
                    entries.forEach((e) => notify(e));
                    return true;
                }
                const after = await snapshot(app, stamps);
                if (after.every((s, i) => equalBytes(s, versions[i].expect))) return false;
            }
        },
    };
    async function* pages(app: string, table: string) {
        let after: Uint8Array | null = null;
        for (;;) {
            const { edges, pageInfo } = await raw.range(app, table, { first: pageSize, after, last: null, before: null });
            if (edges.length) yield edges;
            if (!pageInfo.hasNextPage || closed) return;
            after = pageInfo.endCursor;
        }
    }
    const prepare = async () => {
        for (const { app, table } of registered) {
            const marker = "\0seed:" + table;
            if (await raw.get(app, marker, new Uint8Array())) continue;
            for await (const edges of pages(app, table)) {
                if (closed) return;
                const stamps = edges.map(({ cursor }) => ({ table: meta(table), key: cursor }));
                for (;;) {
                    const old = await snapshot(app, stamps);
                    const changes: Write[] = [];
                    for (const [i, { node }] of edges.entries()) {
                        if (old[i]) continue;
                        const { key } = stamps[i];
                        try {
                            check(app, table, key, node);
                        } catch {
                            // Keep malformed legacy records local for repair. Never transmit their keys or values.
                            continue;
                        }
                        changes.push(write(meta(table), key, Stamp.encodeChecked({ clock: 1n, writer }), null));
                    }
                    if (!changes.length || await raw.apply(app, changes)) break;
                    const after = await snapshot(app, stamps);
                    if (after.every((v, i) => equalBytes(v, old[i]))) throw new Error("shared table migration conflict");
                }
            }
            await raw.apply(app, [write(marker, new Uint8Array(), Uint8Array.of(1))]);
        }
    };
    async function* inventory(app: string, table: string) {
        for await (const edges of pages(app, meta(table)))
            yield edges.map(({ cursor, node }) => ({ key: cursor, stamp: stampOf(Stamp.view(node)), value: null }));
    }
    async function read(app: string, table: string, keys: Uint8Array[]): Promise<SharedRow[]> {
        const values = await snapshot(app, keys.flatMap((key) => [{ table: meta(table), key }, { table: dataTable(app, table), key }]));
        return keys.map((key, i) => {
            const version = values[i * 2], row = values[i * 2 + 1];
            if (!version) throw new Error("unknown shared row");
            check(app, table, key, row);
            return { key, stamp: stampOf(Stamp.view(version)), value: row };
        });
    }
    async function accept(app: string, table: string, rows: SharedRow[], offer: boolean, source: object, active: () => boolean) {
        if (!shares(app, table) || !rows.length) throw new Error("unknown shared table");
        const keys = rows.map((r) => r.key);
        const seen = new BytesMap<true>();
        for (const r of rows) {
            if (seen.has(r.key)) throw new Error("duplicate shared keys");
            seen.set(r.key, true);
            if (r.stamp.clock < 1n || r.stamp.clock >= 1n << 63n || (offer && r.value !== null))
                throw new Error("invalid shared stamp");
            check(app, table, r.key, r.value);
        }
        for (;;) {
            const old = await snapshot(app, keys.map((key) => ({ table: meta(table), key })));
            const indices = rows.map((_, i) => i).filter((i) => newer(rows[i].stamp, old[i]));
            if (offer || !indices.length || closed || !active()) return offer ? indices : [];
            const writes = indices.flatMap((i) => {
                const row = rows[i];
                return [write(dataTable(app, table), keys[i], row.value),
                    write(meta(table), keys[i], Stamp.encodeChecked(row.stamp), old[i])];
            });
            if (await raw.apply(app, writes)) {
                notify({ app, table, keys: indices.map((i) => keys[i]) }, source);
                return [];
            }
        }
    }
    return { tables, names, prepare, inventory, read, accept, close() { closed = true; channel?.close(); } };
}
