import { fromHex, toHex } from "../../../../../../external/psio/js/src/hex";
import { boundedBytes, boundedList, boundedUtf8, fixedBytes, optional, record, u64 } from "../../../../../../external/psio/js/src/types";

import { isLocalHandler, isSharedTable, maxInlineValue, maxSharedKey as maxKey, sharedPrefix, sharedValueLimit } from "./device-policy";
import { clientTable, createTableStore, webLocks, type indexedDbBackend, type memoryBackend, type Write } from "./tables";

export type SharedTableOptions = {
    chain: string;
    user: string;
    backend: ReturnType<typeof memoryBackend> | ReturnType<typeof indexedDbBackend>;
    shared: Readonly<Record<string, readonly string[]>>;
    changed?: (app: string, tables: string[], keys: ReadonlyMap<string, string[]>) => void;
    validate?: (app: string, table: string, key: Uint8Array, value: Uint8Array | null) => boolean;
};

export const pageSize = 64;
export const nameType = boundedUtf8(128);
const memoryUsers = new WeakMap<SharedTableOptions["backend"], { chain: string; user: string }>();
const keyType = boundedBytes(maxKey);
const Stamp = record("SharedStamp", { clock: u64, writer: fixedBytes(16) }, { fixed: true });
export const Row = record("SharedRow", { key: keyType, stamp: Stamp, value: optional(boundedBytes(maxInlineValue)) });
export type SharedRow = ReturnType<typeof Row.decode>;
export type Changes = { app: string; table: string; keys: string[] };
const Invalidate = record("SharedInvalidation", { app: nameType, table: nameType, keys: boundedList(keyType, pageSize) });
export const meta = (table: string) => "\0stamp:" + table;
export const dataTable = (app: string, table: string) => {
    if (!clientTable(table).startsWith(sharedPrefix)) return table;
    if (!isSharedTable(app, table)) throw new Error("invalid shared table name");
    // Keep unrelated, unstamped rows under old literal names private even after an app opts in.
    return "\0data:" + table;
};
function hex(bytes: Uint8Array): string {
    if (bytes.length <= maxInlineValue) return toHex(bytes).toUpperCase();
    const chunks = [];
    for (let i = 0; i < bytes.length; i += maxInlineValue)
        chunks.push(toHex(bytes.subarray(i, i + maxInlineValue)).toUpperCase());
    return chunks.join("");
}
const stamp = (value: string) => Stamp.decode(fromHex(value));
const newer = (incoming: SharedRow["stamp"], saved: string | null) => {
    if (!saved) return true;
    const previous = stamp(saved);
    return incoming.clock > previous.clock ||
        (incoming.clock === previous.clock && toHex(incoming.writer) > toHex(previous.writer));
};
const write = (table: string, key: string, value: string | null, expect?: string | null): Write =>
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
                channel.postMessage(Invalidate.encodeChecked({ app, table, keys: keys.slice(i, i + pageSize).map(fromHex) }));
        }
        if (!isLocalHandler(app, table)) send(change, source);
        if (source || fromTab) changed?.(app, [table], new Map([[table, keys]]));
    };
    if (channel) channel.onmessage = ({ data }) => {
        if (!(data instanceof Uint8Array) || data.length > 48 * 1024 || !Invalidate.validate(data).ok) return;
        const { app, table, keys } = Invalidate.decode(data);
        if (isLocalHandler(app, table)) {
            // A device-local install invalidates only the elected tab. No
            // definition, code or request crosses the WebRTC connection.
            if (keys.length === 1 && hex(keys[0]) === "00") notify({ app, table, keys: ["00"] }, undefined, true);
            return;
        }
        if (!shares(app, table) || !keys.length || (validate && !keys.every((key) => validate(app, table, key, null)))) return;
        notify({ app, table, keys: keys.map(hex) }, undefined, true);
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
            return raw.get(app, dataTable(app, table), shares(app, table) ? key.toUpperCase() : key);
        },
        async range(app, table, page) {
            return raw.range(app, dataTable(app, table), shares(app, table) ?
                { ...page, after: page.after?.toUpperCase() ?? null, before: page.before?.toUpperCase() ?? null } : page);
        },
        async apply(app, writes) {
            const handlers = new Set<string>();
            const installed = () => {
                for (const table of handlers) notify({ app, table, keys: ["00"] });
                return true;
            };
            const touched = new Map<string, Set<string>>();
            const rows = writes.map((w) => {
                const table = dataTable(app, w.table);
                if (isLocalHandler(app, w.table) && w.key === "00") handlers.add(w.table);
                if (!shares(app, w.table)) {
                    if (w.table.startsWith(sharedPrefix)) throw new Error("backend does not support shared tables");
                    return w;
                }
                const maxValue = sharedValueLimit(app, w.table);
                if (w.key.length > 2 * maxKey || (w.value?.length ?? 0) > 2 * maxValue ||
                    (w.expect?.length ?? 0) > 2 * maxValue) throw new Error("oversized shared row");
                const key = w.key.toUpperCase();
                check(app, w.table, fromHex(key), w.value === null ? null : fromHex(w.value));
                if (!touched.has(w.table)) touched.set(w.table, new Set());
                touched.get(w.table)!.add(key);
                return { ...w, table, key, value: w.value?.toUpperCase() ?? null, expect: w.expect?.toUpperCase() ?? null };
            });
            if (!touched.size) {
                if (!handlers.size) return raw.apply(app, rows);
                return (await raw.apply(app, rows)) && installed();
            }
            const entries = Array.from(touched, ([table, keys]) => ({ app, table, keys: [...keys] }));
            const stamps = entries.flatMap(({ table, keys }) => keys.map((key) => ({ table: meta(table), key })));
            for (;;) {
                const old = await snapshot(app, stamps);
                const versions = stamps.map(({ table, key }, i) => {
                    const clock = old[i] ? stamp(old[i]).clock + 1n : 1n;
                    return write(table, key, toHex(Stamp.encodeChecked({ clock, writer })), old[i]);
                });
                if (await raw.apply(app, rows.concat(versions))) {
                    installed();
                    entries.forEach((e) => notify(e));
                    return true;
                }
                const after = await snapshot(app, stamps);
                if (after.every((s, i) => s === versions[i].expect)) return false;
            }
        },
    };
    async function* pages(app: string, table: string) {
        if (!("readBatch" in backend)) {
            const data = await backend(app, table).rows();
            data.sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
            for (let i = 0; i < data.length && !closed; i += pageSize)
                yield data.slice(i, i + pageSize).map(([cursor, node]) => ({ cursor, node }));
            return;
        }
        let after: string | null = null;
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
            if (await raw.get(app, marker, "")) continue;
            for await (const edges of pages(app, table)) {
                if (closed) return;
                const stamps = edges.map(({ cursor }) => ({ table: meta(table), key: cursor.toUpperCase() }));
                for (;;) {
                    const old = await snapshot(app, stamps);
                    const changes: Write[] = [];
                    for (const [i, { cursor, node }] of edges.entries()) {
                        if (old[i]) continue;
                        const { key } = stamps[i];
                        try {
                            check(app, table, fromHex(key), fromHex(node));
                        } catch {
                            // Keep malformed legacy records local for repair. Never transmit their keys or values.
                            continue;
                        }
                        changes.push(write(meta(table), key, toHex(Stamp.encodeChecked({ clock: 1n, writer })), null));
                        if (key !== cursor)
                            changes.push(write(table, cursor, null, node), write(table, key, node.toUpperCase(), null));
                    }
                    if (!changes.length || await raw.apply(app, changes)) break;
                    const after = await snapshot(app, stamps);
                    if (after.every((v, i) => v === old[i])) throw new Error("shared table migration conflict");
                }
            }
            await raw.apply(app, [write(marker, "", "01")]);
        }
    };
    async function* inventory(app: string, table: string) {
        for await (const edges of pages(app, meta(table)))
            yield edges.map(({ cursor, node }) => ({ key: fromHex(cursor), stamp: stamp(node), value: null }));
    }
    async function read(app: string, table: string, keys: string[]): Promise<SharedRow[]> {
        const values = await snapshot(app, keys.flatMap((key) => [{ table: meta(table), key }, { table: dataTable(app, table), key }]));
        return keys.map((key, i) => {
            const version = values[i * 2], row = values[i * 2 + 1];
            if (!version) throw new Error("unknown shared row");
            const value = row === null ? null : fromHex(row);
            const bytes = fromHex(key);
            check(app, table, bytes, value);
            return { key: bytes, stamp: stamp(version), value };
        });
    }
    async function accept(app: string, table: string, rows: SharedRow[], offer: boolean, source: object, active: () => boolean) {
        if (!shares(app, table) || !rows.length) throw new Error("unknown shared table");
        const keys = rows.map((r) => hex(r.key));
        if (new Set(keys).size !== keys.length) throw new Error("duplicate shared keys");
        for (const r of rows) {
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
                return [write(dataTable(app, table), keys[i], row.value === null ? null : hex(row.value)),
                    write(meta(table), keys[i], toHex(Stamp.encodeChecked(row.stamp)), old[i])];
            });
            if (await raw.apply(app, writes)) {
                notify({ app, table, keys: indices.map((i) => keys[i]) }, source);
                return [];
            }
        }
    }
    return { tables, names, prepare, inventory, read, accept, close() { closed = true; channel?.close(); } };
}
