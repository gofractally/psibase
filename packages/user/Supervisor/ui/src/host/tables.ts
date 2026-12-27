// The tables a client plugin keeps ON THE DEVICE (its `persistent` tables):
// the same calls a plugin makes for a table in its own memory, answered by
// the host. A table is a map from a key's bytes to a row's bytes, in the
// order of the keys' bytes; the host knows nothing of what a row means.
//
// Keys, rows and cursors remain bytes throughout. The rules are
// rust/psibase_client_plugin/src/{store,page}.rs.
//
// WHERE A TABLE IS KEPT is the host's choice per table:
//   - by default in IndexedDB, per user and app (`indexedDbBackend`);
//   - or BOUND to an adapter (`bind`): another store that already holds the
//     records, read and written in place. This is how a client plugin and a
//     legacy plugin share ONE store with no copy and no migration (tokens's
//     standing permissions are host:db records in the supervisor origin's
//     localStorage). An adapter may live in another context than the host
//     (a SharedWorker has no localStorage): the interface is asynchronous
//     so that it can be reached over a port.
//
// A group of writes is applied whole or not at all, to what the store holds
// NOW. IndexedDB serializes checks and changes in one transaction, even if
// another writer does not use the Web Lock. Separate adapters cannot
// participate in that transaction.
//
// ON SAFARI (checked on Safari itself, 26.3.1: gofractally/psibase#2376) both IndexedDB and Web
// Locks at this origin are per TOP-LEVEL origin: an app's tables as kept here
// are seen only under that app's own pages (its plugin loaded under another
// app's page would find them empty), and the lock excludes only hosts under
// the same app's pages. The default store is therefore not yet the one
// store for every app's page that the design asks for.
import { firstKey, rowKey, tableReads, type TableReads } from "./idb-table-reads";
import { HOST_TABLES_DB } from "./storage-keys";

export type Page = { first: number | null; after: Uint8Array | null; last: number | null; before: Uint8Array | null };
export type Write = { table: string; key: Uint8Array; value: Uint8Array | null; check: boolean; expect: Uint8Array | null };
export type Edge = { node: Uint8Array; cursor: Uint8Array };
export type Connection = {
    edges: Edge[];
    pageInfo: { hasNextPage: boolean; hasPreviousPage: boolean; startCursor: Uint8Array; endCursor: Uint8Array };
    block: number;
};

/** One table of one app and user, ordered by key. */
export interface TableBackend {
    /** Ordered stores can seek directly. Small adapters may supply just rows(). */
    range?(page: Page): Promise<Connection>;
    /** All rows, as [key, row]; any order. */
    rows(): Promise<[Uint8Array, Uint8Array][]>;
    get(key: Uint8Array): Promise<Uint8Array | null>;
    /** Applied together. `null` removes. */
    put(rows: [Uint8Array, Uint8Array | null][]): Promise<void>;
}

type TableSource = {
    (app: string, table: string): TableBackend;
    /** The store transfers ownership of its snapshots. Direct callers retain their inputs. */
    applyBatch?(app: string, writes: Write[], owned?: boolean): Promise<boolean>;
};

/** Where the tables of one user are. */
export interface TableStore {
    get(app: string, table: string, key: Uint8Array): Promise<Uint8Array | null>;
    range(app: string, table: string, page: Page): Promise<Connection>;
    apply(app: string, writes: Write[]): Promise<boolean>;
}

// Reserved host metadata must also be inaccessible from a host with replication disabled.
export const clientTable = (name: string) => {
    if (name.includes("\0")) throw new Error("reserved host table");
    return name;
};

export const compareBytes = (a: Uint8Array, b: Uint8Array): number => {
    const length = Math.min(a.length, b.length);
    for (let i = 0; i < length; i++) {
        if (a[i] !== b[i]) return a[i] - b[i];
    }
    return a.length - b.length;
};

export const equalBytes = (a: Uint8Array | null, b: Uint8Array | null): boolean =>
    a === b || (a !== null && b !== null && a.length === b.length && compareBytes(a, b) === 0);

const copy = (a: Uint8Array) => {
    if (!(a instanceof Uint8Array)) throw new Error("expected table bytes");
    return new Uint8Array(a);
};

export const snapshotWrite = ({ table, key, value, check, expect }: Write) => ({
    table,
    key: copy(key),
    value: value === null ? null : copy(value),
    check,
    expect: expect === null ? null : copy(expect),
});

const boundIndex = <V>(rows: [Uint8Array, V][], key: Uint8Array, upper = false) => {
    let lo = 0;
    let hi = rows.length;
    while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        const order = compareBytes(rows[mid][0], key);
        if (order < 0 || (upper && order === 0)) lo = mid + 1;
        else hi = mid;
    }
    return lo;
};

/** A sorted map that owns its keys and compares them by content. Values, as in Map, are borrowed. */
export class BytesMap<V> {
    readonly #rows: [Uint8Array, V][] = [];

    constructor(entries?: Iterable<readonly [Uint8Array, V]>) {
        if (entries) for (const [key, value] of entries) this.set(key, value);
    }

    get size() { return this.#rows.length; }
    clear() { this.#rows.length = 0; }

    #index(key: Uint8Array) {
        const i = boundIndex(this.#rows, key);
        return i < this.size && equalBytes(this.#rows[i][0], key) ? i : -1;
    }

    get(key: Uint8Array): V | undefined { return this.#rows[this.#index(key)]?.[1]; }
    has(key: Uint8Array) { return this.#index(key) >= 0; }

    set(key: Uint8Array, value: V): this {
        const i = boundIndex(this.#rows, key);
        if (i < this.size && equalBytes(this.#rows[i][0], key)) this.#rows[i][1] = value;
        else this.#rows.splice(i, 0, [copy(key), value]);
        return this;
    }

    delete(key: Uint8Array): boolean {
        const i = this.#index(key);
        if (i < 0) return false;
        this.#rows.splice(i, 1);
        return true;
    }

    *entries(): IterableIterator<[Uint8Array, V]> {
        for (const [key, value] of this.#rows) yield [copy(key), value];
    }
    *keys() { for (const [key] of this.#rows) yield copy(key); }
    *values() { for (const [, value] of this.#rows) yield value; }
    [Symbol.iterator]() { return this.entries(); }

    range(this: BytesMap<Uint8Array>, page: Page) { return pageOf(this.#rows, page); }
}

const MAX_PAGE = 100;

const pageBounds = (page: Page) => {
    const forward = page.last === null || page.last === undefined;
    if (!forward && page.first !== null && page.first !== undefined) throw new Error("a page is `first` or `last`, not both");
    const size = Math.min(MAX_PAGE, (forward ? page.first : page.last) ?? MAX_PAGE);
    if (!Number.isInteger(size) || size < 0) throw new Error("invalid page size");
    const cursor = (c: Uint8Array | null) => {
        if (c == null) return undefined;
        if (!(c instanceof Uint8Array)) throw new Error("not a cursor");
        return c;
    };
    const after = cursor(page.after);
    const before = cursor(page.before);
    return { forward, size, after, before };
};

const connection = (edges: Edge[], hasPreviousPage: boolean, hasNextPage: boolean): Connection => ({
    edges,
    pageInfo: {
        hasNextPage,
        hasPreviousPage,
        startCursor: edges[0]?.cursor ?? new Uint8Array(),
        endCursor: edges[edges.length - 1]?.cursor ?? new Uint8Array(),
    },
    block: 0,
});

/** page_of of page.rs, over rows sorted by key. */
export const pageOf = (sorted: [Uint8Array, Uint8Array][], page: Page): Connection => {
    const { forward, size, after, before } = pageBounds(page);
    if (after && before && compareBytes(after, before) >= 0) return connection([], false, false);
    const lo = after ? boundIndex(sorted, after, true) : 0;
    const hi = before ? boundIndex(sorted, before) : sorted.length;
    const start = forward ? lo : Math.max(lo, hi - size);
    const end = forward ? Math.min(hi, lo + size) : hi;
    const edges: Edge[] = [];
    for (let i = start; i < end; ++i) {
        const [key, value] = sorted[i];
        edges.push({ cursor: copy(key), node: copy(value) });
    }
    return connection(edges, forward ? lo > 0 : start > lo, forward ? end < hi : hi < sorted.length);
};

export type Locker = <T>(name: string, run: () => Promise<T>) => Promise<T>;

/** Web Locks where there are any; otherwise one at a time in this context. */
export const webLocks: Locker = (() => {
    let chain: Promise<unknown> = Promise.resolve();
    return <T>(name: string, run: () => Promise<T>): Promise<T> => {
        const locks = (globalThis as any).navigator?.locks;
        if (locks?.request) return locks.request(name, {}, run);
        const next = chain.then(run, run);
        chain = next.catch(() => undefined);
        return next;
    };
})();

/**
 * The tables of `user`: each table is `backend(app, table)`, unless one was
 * bound for it.
 */
export const createTableStore = (
    user: string,
    backend: TableSource,
    lock: Locker = webLocks,
    scope: "client" | "host" = "client",
) => {
    const bound = new Map<string, TableBackend>();
    const of = (app: string, table: string) => bound.get(`${app}/${table}`) ?? backend(app, table);
    const store: TableStore & { bind(app: string, table: string, adapter: TableBackend): void } = {
        /** `app`'s `table` is kept by `adapter` from now on. */
        bind: (app, table, adapter) => void bound.set(`${app}/${clientTable(table)}`, adapter),
        get: async (app, table, key) => {
            if (scope === "client") clientTable(table);
            const adapter = bound.get(`${app}/${table}`);
            if (!adapter) return backend(app, table).get(key);
            const value = await adapter.get(copy(key));
            return value === null ? null : copy(value);
        },
        range: async (app, table, page) => {
            const source = of(app, scope === "host" ? table : clientTable(table));
            if (source.range) return source.range(page);
            const request = {
                ...page,
                after: page.after == null ? null : copy(page.after),
                before: page.before == null ? null : copy(page.before),
            };
            const rows = await source.rows();
            rows.sort(([a], [b]) => compareBytes(a, b));
            return pageOf(rows, request);
        },
        apply: async (app, changes) => {
            // The caller can reuse its buffer as soon as this call yields, even while the lock is pending.
            const writes = changes.map(snapshotWrite);
            return lock(`psibase-client-plugin-tables:${user}:${app}`, async () => {
                if (!writes.length) return true;
                if (scope === "client") for (const w of writes) clientTable(w.table);
                const custom = bound.size && writes.find((w) => bound.has(`${app}/${w.table}`));
                if (custom) {
                    if (writes.some((w) => w.table !== custom.table))
                        throw new Error("cannot make a batch atomic across independent table adapters");
                } else if (backend.applyBatch) {
                    return backend.applyBatch(app, writes, true);
                }
                for (const w of writes)
                    if (w.check && !equalBytes(await of(app, w.table).get(w.key), w.expect)) return false;
                const byTable = new Map<string, [Uint8Array, Uint8Array | null][]>();
                for (const w of writes) {
                    let rows = byTable.get(w.table);
                    if (!rows) byTable.set(w.table, (rows = []));
                    rows.push([w.key, w.value]);
                }
                for (const [table, rows] of byTable) await of(app, table).put(rows);
                return true;
            });
        },
    };
    return store;
};

/** Tables in memory: for tests, and for a browser that refuses IndexedDB. */
export const memoryBackend = () => {
    const tables = new Map<string, BytesMap<Uint8Array>>();
    const data = (app: string, table: string) => {
        const name = `${app}/${table}`;
        return tables.get(name) ?? tables.set(name, new BytesMap<Uint8Array>()).get(name)!;
    };
    const tableOf = (app: string, table: string): TableBackend => {
        const rows = () => data(app, table);
        return {
            range: async (page) => rows().range(page),
            rows: async () => Array.from(rows(), ([key, value]) => [key, copy(value)]),
            get: async (key) => {
                const value = rows().get(key);
                return value === undefined ? null : copy(value);
            },
            put: async (changes) => {
                for (const [k, v] of changes) {
                    if (v === null) rows().delete(k);
                    else rows().set(k, copy(v));
                }
            },
        };
    };
    const applyBatch = async (app: string, writes: Write[], owned = false) => {
        for (const w of writes)
            if (w.check && !equalBytes(data(app, w.table).get(w.key) ?? null, w.expect)) return false;
        for (const { table, key, value } of writes) {
            if (value === null) data(app, table).delete(key);
            else data(app, table).set(key, owned ? value : copy(value));
        }
        return true;
    };
    const tableNames = async (prefix: string) => {
        const names: { app: string; table: string }[] = [];
        for (const [name, rows] of tables) {
            const slash = name.indexOf("/");
            const table = name.slice(slash + 1);
            if (rows.size && table.startsWith(prefix)) names.push({ app: name.slice(0, slash), table });
        }
        return names;
    };
    return Object.assign(tableOf, { applyBatch, tableNames });
};

const ROWS = "rows";

// Structured cloning a subarray would retain every byte of the backing buffer.
const exact = (value: Uint8Array) =>
    value.buffer instanceof ArrayBuffer && value.byteLength === value.buffer.byteLength ? value : copy(value);


// This project's DOM declarations predate getAllRecords. Older engines use
// an ordinary cursor with the same bounds, direction and look-ahead.
type OrderedStore = IDBObjectStore & {
    getAllRecords?(options: { query: IDBKeyRange; count: number; direction: IDBCursorDirection }):
        IDBRequest<{ key: IDBValidKey; value: Uint8Array }[]>;
};

/**
 * Tables in IndexedDB (database `HOST_TABLES_DB` of the supervisor's
 * origin): a row's key is [chain id, user, app, table, key bytes]. Rows of one
 * user or one network are never read as another's: both are part of every
 * key. `clearHostState()` (storage-keys.ts) removes the database.
 */
export const indexedDbBackend = (chain: string, user: string, idb: IDBFactory = indexedDB) => {
    let opened: Promise<IDBDatabase> | undefined;
    const db = () =>
        (opened ??= new Promise<IDBDatabase>((resolve, reject) => {
            const request = idb.open(HOST_TABLES_DB, 1);
            request.onupgradeneeded = () => request.result.createObjectStore(ROWS);
            request.onsuccess = () => {
                const made = request.result;
                // Somebody is deleting the database (`clearHostState`: the
                // browser is being signed out) or changing it: this
                // connection is closed AT ONCE, so that they are not held
                // up, and the next call opens what is there then. What the
                // tables held is gone; a plugin reads them again when it
                // next asks.
                made.onversionchange = () => {
                    made.close();
                    opened = undefined;
                };
                made.onclose = () => (opened = undefined);
                resolve(made);
            };
            request.onerror = () => {
                opened = undefined;
                reject(request.error);
            };
        }));
    const done = <T>(request: IDBRequest<T>) =>
        new Promise<T>((resolve, reject) => {
            request.onsuccess = () => resolve(request.result);
            request.onerror = () => reject(request.error);
        });
    type Read = {
        issue(store: OrderedStore, plan: TableReads): () => void;
        reject(error: unknown): void;
    };
    type ReadGroup = { app: string; reads: Read[] };
    let pending: ReadGroup | undefined;
    const startReads = (group: ReadGroup) => {
        const fail = (error: unknown) => group.reads.forEach((read) => read.reject(error));
        const clear = () => {
            if (pending === group) pending = undefined;
        };
        queueMicrotask(clear);
        void db().then((database) => {
            const tx = database.transaction(ROWS, "readonly");
            const store = tx.objectStore(ROWS) as OrderedStore;
            tx.onabort = () => fail(tx.error ?? new Error("table read aborted"));
            const plan = tableReads(store, chain, user, group.app, compareBytes);
            const finish = group.reads.map((read) => read.issue(store, plan));
            plan.flush();
            tx.oncomplete = () => finish.forEach((complete) => complete());
        }).catch(fail);
    };
    const read = <T>(app: string, issue: (store: OrderedStore, plan: TableReads) => () => T) =>
        new Promise<T>((resolve, reject) => {
            if (!pending || pending.app !== app || pending.reads.length >= 64) {
                pending = { app, reads: [] };
                startReads(pending);
            }
            pending.reads.push({
                issue(store, plan) {
                    const result = issue(store, plan);
                    return () => {
                        try {
                            resolve(result());
                        } catch (error) {
                            reject(error);
                        }
                    };
                },
                reject,
            });
        });
    const applyBatch = async (app: string, changes: Write[], owned = false): Promise<boolean> => {
        pending = undefined;
        const writes = owned ? changes : changes.map(snapshotWrite);
        const database = await db();
        return new Promise((resolve, reject) => {
            const tx = database.transaction(ROWS, "readwrite");
            const store = tx.objectStore(ROWS);
            const key = (w: Write) => [chain, user, app, w.table, exact(w.key).buffer as ArrayBuffer];
            let matches = true;
            let fault: unknown;
            tx.oncomplete = () => resolve(matches);
            tx.onabort = () => reject(fault ?? tx.error ?? new Error("table write aborted"));

            // Issue every check against the original rows, including repeated keys.
            // Enqueue writes in the last success callback while the transaction is active.
            const write = () => {
                try {
                    for (const w of writes) {
                        if (w.value === null) store.delete(key(w));
                        else store.put(exact(w.value), key(w));
                    }
                } catch (error) {
                    // A synchronous exception does not roll back earlier requests by itself.
                    fault = error;
                    tx.abort();
                }
            };
            let pending = 0;
            for (const w of writes) {
                if (!w.check) continue;
                ++pending;
                const request = store.get(key(w));
                request.onsuccess = () => {
                    if (!equalBytes(request.result ?? null, w.expect)) matches = false;
                    if (--pending === 0 && matches) write();
                };
            }
            if (!pending) write();
        });
    };

    const tableOf = (app: string, table: string): TableBackend => ({
        range: async (page) => {
            const { forward, size, after, before } = pageBounds(page);
            if (after && before && compareBytes(after, before) >= 0) return connection([], false, false);
            const key = (k: ArrayBuffer | []) => [chain, user, app, table, k];
            const low = key(firstKey);
            const high = key([]);
            const lower = after && copy(after);
            const upper = before && copy(before);
            const start = lower ? key(lower.buffer as ArrayBuffer) : low;
            const end = upper ? key(upper.buffer as ArrayBuffer) : high;
            // Nothing precedes the empty key. IndexedDB rejects equal bounds with an open end.
            const bounds = upper?.length === 0 ? undefined : IDBKeyRange.bound(start, end, !!lower, !!upper);
            return read(app, (store, plan) => {
                const cursor = forward ? lower : upper;
                const other = cursor && plan.boundary(table, forward, cursor);
                const edges: Edge[] = [];
                let more = false;
                const accept = (cursor: Uint8Array, node: Uint8Array) => {
                    if (edges.length === size) more = true;
                    else edges.push({ node, cursor });
                };
                const direction = forward ? "next" : "prev";
                const single = () => {
                    if (bounds && store.getAllRecords) {
                        const request = store.getAllRecords({ query: bounds, count: size + 1, direction });
                        request.onsuccess = () => request.result.forEach((r) => accept(rowKey(r.key), r.value));
                    } else if (bounds) {
                        const request = store.openCursor(bounds, direction);
                        request.onsuccess = () => {
                            const row = request.result;
                            if (!row) return;
                            accept(rowKey(row.key), row.value);
                            if (!more) row.continue();
                        };
                    }
                };
                if (forward && lower && upper && bounds) {
                    plan.add(table, { lower, upper, point: false, limit: size + 1, accept, single });
                } else single();
                return () => {
                    const adjacent = other?.() ?? false;
                    if (!forward) edges.reverse();
                    return connection(edges, forward ? adjacent : more, forward ? more : adjacent);
                };
            });
        },
        rows: async () => {
            const store = (await db()).transaction(ROWS, "readonly").objectStore(ROWS);
            const range = IDBKeyRange.bound([chain, user, app, table, firstKey], [chain, user, app, table, []]);
            const [keys, values] = await Promise.all([done(store.getAllKeys(range)), done(store.getAll(range))]);
            return keys.map((k, i) => [rowKey(k), values[i] as Uint8Array]);
        },
        get: async (key) => {
            const k = copy(key);
            return read(app, (store, plan) => {
                let value: Uint8Array | null = null;
                plan.add(table, {
                    lower: k,
                    upper: k,
                    point: true,
                    limit: 1,
                    accept: (_, row) => { value = row; },
                    single() {
                        const request = store.get([chain, user, app, table, k.buffer]);
                        request.onsuccess = () => { value = request.result ?? null; };
                    },
                });
                return () => value;
            });
        },
        put: async (changes) => {
            await applyBatch(app, changes.map(([key, value]) => ({ table, key, value, check: false, expect: null })));
        },
    });
    const readBatch = async (app: string, places: Pick<Write, "table" | "key">[]) => {
        const keys = places.map(({ table, key }) => [chain, user, app, table, copy(key).buffer]);
        const store = (await db()).transaction(ROWS, "readonly").objectStore(ROWS);
        const values = await Promise.all(keys.map((key) => done(store.get(key))));
        return values.map((v: Uint8Array | undefined) => v ?? null);
    };
    const tableNames = async (prefix: string) => {
        const database = await db();
        return new Promise<{ app: string; table: string }[]>((resolve, reject) => {
            const names: { app: string; table: string }[] = [];
            const tx = database.transaction(ROWS, "readonly");
            const bounds = IDBKeyRange.bound([chain, user], [chain, user, []], false, true);
            const request = tx.objectStore(ROWS).openKeyCursor(bounds);
            request.onsuccess = () => {
                const cursor = request.result;
                if (!cursor) return;
                const [, , app, table, key] = cursor.key as IDBValidKey[];
                if (typeof app !== "string" || typeof table !== "string") return cursor.continue();
                if (table < prefix) return cursor.continue([chain, user, app, prefix]);
                if (!table.startsWith(prefix)) return cursor.continue([chain, user, app, []]);
                if (typeof key === "string") return cursor.continue([chain, user, app, table, firstKey]);
                if (!(key instanceof ArrayBuffer)) return cursor.continue();
                const previous = names[names.length - 1];
                if (previous?.app !== app || previous.table !== table) names.push({ app, table });
                cursor.continue([chain, user, app, table, []]);
            };
            tx.onabort = () => reject(tx.error ?? new Error("table discovery aborted"));
            tx.oncomplete = () => resolve(names);
        });
    };
    return Object.assign(tableOf, { applyBatch, readBatch, tableNames, chain, user });
};
