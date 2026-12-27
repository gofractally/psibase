// The tables a client plugin keeps ON THE DEVICE (its `persistent` tables):
// the same calls a plugin makes for a table in its own memory, answered by
// the host. A table is a map from a key's bytes to a row's bytes, in the
// order of the keys' bytes; the host knows nothing of what a row means.
//
// Here keys, rows and cursors travel as lowercase hex, which sorts as the
// bytes do. The rules are rust/psibase_client_plugin/src/{store,page}.rs.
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
import { HOST_TABLES_DB } from "./storage-keys";

export type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
export type Write = { table: string; key: string; value: string | null; check: boolean; expect: string | null };
export type Edge = { node: string; cursor: string };
export type Connection = {
    edges: Edge[];
    pageInfo: { hasNextPage: boolean; hasPreviousPage: boolean; startCursor: string; endCursor: string };
    block: number;
};

/** One table of one app and user, ordered by key. */
export interface TableBackend {
    /** Ordered stores can seek directly. Small adapters may supply just rows(). */
    range?(page: Page): Promise<Connection>;
    /** All rows, as [key hex, row hex]; any order. */
    rows(): Promise<[string, string][]>;
    get(key: string): Promise<string | null>;
    /** Applied together. `null` removes. */
    put(rows: [string, string | null][]): Promise<void>;
}

type TableSource = {
    (app: string, table: string): TableBackend;
    /** Check and apply the app's entire batch inside the backing store. */
    applyBatch?(app: string, writes: Write[]): Promise<boolean>;
};

/** Where the tables of one user are. */
export interface TableStore {
    get(app: string, table: string, key: string): Promise<string | null>;
    range(app: string, table: string, page: Page): Promise<Connection>;
    apply(app: string, writes: Write[]): Promise<boolean>;
}

// Reserved host metadata must also be inaccessible from a host with replication disabled.
export const clientTable = (name: string) => {
    if (name.includes("\0")) throw new Error("reserved host table");
    return name;
};

const MAX_PAGE = 100;

const pageBounds = (page: Page) => {
    const forward = page.last === null || page.last === undefined;
    if (!forward && page.first !== null && page.first !== undefined) throw new Error("a page is `first` or `last`, not both");
    const size = Math.min(MAX_PAGE, (forward ? page.first : page.last) ?? MAX_PAGE);
    if (!Number.isInteger(size) || size < 0) throw new Error("invalid page size");
    const cursor = (c: string | null) => {
        if (!c) return undefined;
        if (c.length % 2 !== 0 || !/^[0-9a-f]*$/i.test(c)) throw new Error("not a cursor");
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
        startCursor: edges[0]?.cursor ?? "",
        endCursor: edges[edges.length - 1]?.cursor ?? "",
    },
    block: 0,
});

/** page_of of page.rs, over rows sorted by key. */
export const pageOf = (sorted: [string, string][], page: Page): Connection => {
    const { forward, size, after, before } = pageBounds(page);
    if (after !== undefined && before !== undefined && after >= before) return connection([], false, false);
    const window = sorted.filter(([k]) => (after === undefined || k > after) && (before === undefined || k < before));
    const more = window.length > size;
    const rows = forward ? window.slice(0, size) : window.slice(Math.max(0, window.length - size));
    const below = after !== undefined && sorted.some(([k]) => k <= after);
    const above = before !== undefined && sorted.some(([k]) => k >= before);
    const edges = rows.map(([k, v]) => ({ node: v, cursor: k }));
    return connection(edges, forward ? below : more, forward ? more : above);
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
        get: async (app, table, key) => of(app, scope === "host" ? table : clientTable(table)).get(key),
        range: async (app, table, page) => {
            const source = of(app, scope === "host" ? table : clientTable(table));
            if (source.range) return source.range(page);
            const rows = await source.rows();
            rows.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
            return pageOf(rows, page);
        },
        apply: (app, writes) =>
            lock(`psibase-client-plugin-tables:${user}:${app}`, async () => {
                if (!writes.length) return true;
                if (scope === "client") for (const w of writes) clientTable(w.table);
                const custom = bound.size && writes.find((w) => bound.has(`${app}/${w.table}`));
                if (custom) {
                    if (writes.some((w) => w.table !== custom.table))
                        throw new Error("cannot make a batch atomic across independent table adapters");
                } else if (backend.applyBatch) {
                    return backend.applyBatch(app, writes);
                }
                for (const w of writes)
                    if (w.check && (await of(app, w.table).get(w.key)) !== (w.expect ?? null)) return false;
                const byTable = new Map<string, [string, string | null][]>();
                for (const w of writes) {
                    let rows = byTable.get(w.table);
                    if (!rows) byTable.set(w.table, (rows = []));
                    rows.push([w.key, w.value]);
                }
                for (const [table, rows] of byTable) await of(app, table).put(rows);
                return true;
            }),
    };
    return store;
};

/** Tables in memory: for tests, and for a browser that refuses IndexedDB. */
export const memoryBackend = () => {
    const tables = new Map<string, Map<string, string>>();
    const data = (app: string, table: string) => {
        const name = `${app}/${table}`;
        return tables.get(name) ?? tables.set(name, new Map<string, string>()).get(name)!;
    };
    const tableOf = (app: string, table: string): TableBackend => {
        const rows = () => data(app, table);
        return {
            rows: async () => [...rows()],
            get: async (key) => rows().get(key) ?? null,
            put: async (changes) => {
                for (const [k, v] of changes) {
                    if (v === null) rows().delete(k);
                    else rows().set(k, v);
                }
            },
        };
    };
    const applyBatch = async (app: string, writes: Write[]) => {
        for (const w of writes)
            if (w.check && (data(app, w.table).get(w.key) ?? null) !== (w.expect ?? null)) return false;
        for (const { table, key, value } of writes) {
            if (value === null) data(app, table).delete(key);
            else data(app, table).set(key, value);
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

// This project's DOM declarations predate getAllRecords. Older engines use
// an ordinary cursor with the same bounds, direction and look-ahead.
type OrderedStore = IDBObjectStore & {
    getAllRecords?(options: { query: IDBKeyRange; count: number; direction: IDBCursorDirection }):
        IDBRequest<{ key: IDBValidKey; value: string }[]>;
};

/**
 * Tables in IndexedDB (database `HOST_TABLES_DB` of the supervisor's
 * origin): a row's key is [chain id, user, app, table, key hex]. Rows of one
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
    const applyBatch = async (app: string, writes: Write[]): Promise<boolean> => {
        const database = await db();
        return new Promise((resolve, reject) => {
            const tx = database.transaction(ROWS, "readwrite");
            const store = tx.objectStore(ROWS);
            const key = (w: Write) => [chain, user, app, w.table, w.key];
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
                        else store.put(w.value, key(w));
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
                    if ((request.result ?? null) !== (w.expect ?? null)) matches = false;
                    if (--pending === 0 && matches) write();
                };
            }
            if (!pending) write();
        });
    };

    const tableOf = (app: string, table: string): TableBackend => ({
        range: async (page) => {
            const { forward, size, after, before } = pageBounds(page);
            if (after !== undefined && before !== undefined && after >= before) return connection([], false, false);
            const key = (k: string) => [chain, user, app, table, k];
            const low = key("");
            const high = key("\uffff");
            const bounds = IDBKeyRange.bound(after ? key(after) : low, before ? key(before) : high, !!after, !!before);
            const database = await db();
            return new Promise<Connection>((resolve, reject) => {
                const tx = database.transaction(ROWS, "readonly");
                const store = tx.objectStore(ROWS) as OrderedStore;
                // Probe one key on the other side of the window in the same snapshot.
                const other = forward
                    ? after && store.getKey(IDBKeyRange.bound(low, key(after)))
                    : before && store.getKey(IDBKeyRange.bound(key(before), high));
                const edges: Edge[] = [];
                let more = false;
                const append = (item: { key: IDBValidKey; value: string }) => {
                    if (edges.length === size) more = true;
                    else edges.push({ node: item.value, cursor: (item.key as string[])[4] });
                };
                const direction = forward ? "next" : "prev";
                if (store.getAllRecords) {
                    // A single request avoids one browser round trip per row.
                    const request = store.getAllRecords({ query: bounds, count: size + 1, direction });
                    request.onsuccess = () => request.result.forEach(append);
                } else {
                    const request = store.openCursor(bounds, direction);
                    request.onsuccess = () => {
                        const cursor = request.result;
                        if (!cursor) return;
                        append(cursor);
                        if (!more) cursor.continue();
                    };
                }
                tx.onabort = () => reject(tx.error ?? new Error("table read aborted"));
                tx.oncomplete = () => {
                    const adjacent = !!other && other.result !== undefined;
                    if (!forward) edges.reverse();
                    resolve(connection(edges, forward ? adjacent : more, forward ? more : adjacent));
                };
            });
        },
        rows: async () => {
            const store = (await db()).transaction(ROWS, "readonly").objectStore(ROWS);
            const range = IDBKeyRange.bound([chain, user, app, table, ""], [chain, user, app, table, "￿"]);
            const [keys, values] = await Promise.all([done(store.getAllKeys(range)), done(store.getAll(range))]);
            return keys.map((k, i) => [(k as string[])[4], values[i] as string]);
        },
        get: async (key) => {
            const store = (await db()).transaction(ROWS, "readonly").objectStore(ROWS);
            return ((await done(store.get([chain, user, app, table, key]))) as string | undefined) ?? null;
        },
        put: async (changes) => {
            await applyBatch(app, changes.map(([key, value]) => ({ table, key, value, check: false, expect: null })));
        },
    });
    const readBatch = async (app: string, places: Pick<Write, "table" | "key">[]) => {
        const store = (await db()).transaction(ROWS, "readonly").objectStore(ROWS);
        const values = await Promise.all(places.map(({ table, key }) => done(store.get([chain, user, app, table, key]))));
        return values.map((v: string | undefined) => v ?? null);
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
                const [, , app, table] = cursor.key as string[];
                if (typeof app !== "string" || typeof table !== "string") return cursor.continue();
                if (table < prefix) return cursor.continue([chain, user, app, prefix]);
                if (!table.startsWith(prefix)) return cursor.continue([chain, user, app, []]);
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
