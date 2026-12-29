// The tables a client plugin keeps ON THE DEVICE (its `persistent` tables):
// the same calls a plugin makes for a table in its own memory, answered by
// the host. A table is a map from a key's bytes to a row's bytes, in the
// order of the keys' bytes; the host knows nothing of what a row means.
//
// Here keys, rows and cursors travel as lowercase hex, which sorts as the
// bytes do. The rules are rust/psibase_client_plugin/src/{store,page}.rs.
//
// WHERE A TABLE IS KEPT is the host's choice per table:
//   - by default in IndexedDB, per user and app (`indexedDbTables`);
//   - or BOUND to an adapter (`bind`): another store that already holds the
//     records, read and written in place. This is how a client plugin and a
//     legacy plugin share ONE store with no copy and no migration (tokens's
//     standing permissions are host:db records in the supervisor origin's
//     localStorage). An adapter may live in another context than the host
//     (a SharedWorker has no localStorage): the interface is asynchronous
//     so that it can be reached over a port.
//
// A group of writes is applied whole or not at all, to what the store holds
// NOW: `apply` runs under a Web Lock named for the user and app, so that two
// hosts (two tabs under plan B, a tab and a worker) never interleave a
// read-modify-write.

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

/** One table of one app and user: every row, by key. Small by design. */
export interface TableBackend {
    /** All rows, as [key hex, row hex]; any order. */
    rows(): Promise<[string, string][]>;
    get(key: string): Promise<string | null>;
    /** Applied together. `null` removes. */
    put(rows: [string, string | null][]): Promise<void>;
}

/** Where the tables of one user are. */
export interface TableStore {
    get(app: string, table: string, key: string): Promise<string | null>;
    range(app: string, table: string, page: Page): Promise<Connection>;
    apply(app: string, writes: Write[]): Promise<boolean>;
}

const MAX_PAGE = 100;

/** page_of of page.rs, over rows sorted by key. */
export const pageOf = (sorted: [string, string][], page: Page): Connection => {
    const forward = page.last === null || page.last === undefined;
    if (!forward && page.first !== null && page.first !== undefined) throw new Error("a page is `first` or `last`, not both");
    const size = Math.min(MAX_PAGE, (forward ? page.first : page.last) ?? MAX_PAGE);
    const cursor = (c: string | null) => {
        if (!c) return undefined;
        if (c.length % 2 !== 0 || !/^[0-9a-f]*$/.test(c)) throw new Error("not a cursor");
        return c;
    };
    const after = cursor(page.after);
    const before = cursor(page.before);
    const empty: Connection = {
        edges: [],
        pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" },
        block: 0,
    };
    if (after !== undefined && before !== undefined && after >= before) return empty;
    const window = sorted.filter(([k]) => (after === undefined || k > after) && (before === undefined || k < before));
    const more = window.length > size;
    const rows = forward ? window.slice(0, size) : window.slice(Math.max(0, window.length - size));
    const below = after !== undefined && sorted.some(([k]) => k <= after);
    const above = before !== undefined && sorted.some(([k]) => k >= before);
    const edges = rows.map(([k, v]) => ({ node: v, cursor: k }));
    return {
        edges,
        pageInfo: {
            hasNextPage: forward ? more : above,
            hasPreviousPage: forward ? below : more,
            startCursor: edges[0]?.cursor ?? "",
            endCursor: edges[edges.length - 1]?.cursor ?? "",
        },
        block: 0,
    };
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
    backend: (app: string, table: string) => TableBackend,
    lock: Locker = webLocks,
) => {
    const bound = new Map<string, TableBackend>();
    const of = (app: string, table: string) => bound.get(`${app}/${table}`) ?? backend(app, table);
    const store: TableStore & { bind(app: string, table: string, adapter: TableBackend): void } = {
        /** `app`'s `table` is kept by `adapter` from now on. */
        bind: (app, table, adapter) => void bound.set(`${app}/${table}`, adapter),
        get: (app, table, key) => of(app, table).get(key),
        range: async (app, table, page) => {
            const rows = await of(app, table).rows();
            rows.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
            return pageOf(rows, page);
        },
        apply: (app, writes) =>
            lock(`psibase-client-plugin-tables:${user}:${app}`, async () => {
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
    return (app: string, table: string): TableBackend => {
        const name = `${app}/${table}`;
        const rows = () => tables.get(name) ?? tables.set(name, new Map()).get(name)!;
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
};

const ROWS = "rows";

/**
 * Tables in IndexedDB (database `HOST_TABLES_DB` of the supervisor's
 * origin): a row's key is [chain id, user, app, table, key hex]. Rows of one
 * user or one network are never read as another's: both are part of every
 * key. `eraseHostKept()` (storage-keys.ts) removes the database.
 */
export const indexedDbBackend = (chain: string, user: string, idb: IDBFactory = indexedDB) => {
    let opened: Promise<IDBDatabase> | undefined;
    const db = () =>
        (opened ??= new Promise<IDBDatabase>((resolve, reject) => {
            const request = idb.open(HOST_TABLES_DB, 1);
            request.onupgradeneeded = () => request.result.createObjectStore(ROWS);
            request.onsuccess = () => {
                const made = request.result;
                // Somebody is deleting the database (`eraseHostKept`: the
                // person erases what this browser kept) or changing it: this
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
    return (app: string, table: string): TableBackend => ({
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
            const tx = (await db()).transaction(ROWS, "readwrite");
            const store = tx.objectStore(ROWS);
            for (const [k, v] of changes) {
                if (v === null) store.delete([chain, user, app, table, k]);
                else store.put(v, [chain, user, app, table, k]);
            }
            await new Promise<void>((resolve, reject) => {
                tx.oncomplete = () => resolve();
                tx.onerror = tx.onabort = () => reject(tx.error);
            });
        },
    });
};
