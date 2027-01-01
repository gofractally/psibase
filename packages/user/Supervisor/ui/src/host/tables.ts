// The tables a client plugin keeps ON THE DEVICE (its `persistent` tables):
// the same calls a plugin makes for a table in its own memory, answered by
// the host. A table is a map from a key's bytes to a row's bytes, in the
// order of the keys' bytes; the host knows nothing of what a row means.
//
// Keys, rows and cursors remain bytes throughout: nothing here is hex text
// and nothing is JSON. (A plugin's call arrives as one packed record with
// bytes in it, and is answered one: table-wire.ts reads and writes them.)
// The rules are rust/psibase_client_plugin/src/{store,page}.rs.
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
import { HOST_TABLES_DB, HOST_TABLES_ROWS, HOST_TABLES_VERSION, upgradeHostTables } from "./storage-keys";

/**
 * A SCAN'S PAGE (page.rs `ScanPage`): `first` rows after the key `after`, or `last` rows before the key `before`; both
 * bounds are exclusive. A bound that is null is NO BOUND; ONE OF NO BYTES IS THE EMPTY KEY, a key like any other.
 */
export type Page = { first: number | null; after: Uint8Array | null; last: number | null; before: Uint8Array | null };
export type Write = { table: string; key: Uint8Array; value: Uint8Array | null; check: boolean; expect: Uint8Array | null };
export type Edge = { node: Uint8Array; cursor: Uint8Array };
/**
 * A PAGE'S ANSWER (page.rs `ScanConnection`). Its two ends are the keys of its first and last row, and NULL WHERE THE
 * PAGE HAS NO ROWS: an end of no bytes is the empty key's row, so whoever pages on from an end stops on null.
 */
export type Connection = {
    edges: Edge[];
    pageInfo: { hasNextPage: boolean; hasPreviousPage: boolean; startCursor: Uint8Array | null; endCursor: Uint8Array | null };
    block: number;
};

/** One table of one app and user, ordered by key. */
export interface TableBackend {
    /** Ordered stores can seek directly. Small adapters may supply just rows(). */
    scan?(page: Page): Promise<Connection>;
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
    scan(app: string, table: string, page: Page): Promise<Connection>;
    apply(app: string, writes: Write[]): Promise<boolean>;
}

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

    scan(this: BytesMap<Uint8Array>, page: Page) { return pageOf(this.#rows, page); }
}

/** The most rows one page has, whatever size is asked (page.rs `MAX_PAGE`). */
export const MAX_PAGE = 100;

/**
 * THE MOST BYTES THE ROWS OF ONE PAGE HAVE TOGETHER: their VALUES' bytes, the keys not counted. A page ends before
 * the row that would pass it, AND ALWAYS HOLDS AT LEAST ONE ROW where a row is there to give (one row may be larger
 * than this by itself). What a page left out for it is said as rows beyond the page: a next page of a page asked
 * with `first`, a previous one of a page asked with `last`. So a page of fewer rows than were asked for is not the
 * end of a table: the two flags say that.
 */
export const MAX_PAGE_BYTES = 32 * 1024 * 1024;

/** Whether a page that holds `rows` rows of `bytes` bytes together ends before a row of `next` bytes, by `most`. */
const endsBefore = (rows: number, bytes: number, next: number, most: number) => rows > 0 && bytes + next > most;

const pageBounds = (page: Page) => {
    const first = page.first ?? null;
    const last = page.last ?? null;
    if (first === null && last === null) throw new Error("a page needs a size: `first` or `last`");
    if (first !== null && last !== null) throw new Error("a page is `first` (+ `after`) or `last` (+ `before`), not both");
    const forward = last === null;
    const size = Math.min(MAX_PAGE, (forward ? first : last)!);
    if (!Number.isInteger(size) || size < 0) throw new Error("invalid page size");
    // (Null is no bound. A `Uint8Array` of no bytes is the empty key.)
    const bound = (c: Uint8Array | null) => {
        if (c == null) return undefined;
        if (!(c instanceof Uint8Array)) throw new Error("not a cursor");
        return c;
    };
    const after = bound(page.after);
    const before = bound(page.before);
    return { forward, size, after, before };
};

const connection = (edges: Edge[], hasPreviousPage: boolean, hasNextPage: boolean): Connection => ({
    edges,
    pageInfo: {
        hasNextPage,
        hasPreviousPage,
        startCursor: edges[0]?.cursor ?? null,
        endCursor: edges[edges.length - 1]?.cursor ?? null,
    },
    block: 0,
});

/**
 * `window` of page.rs, over rows sorted by key: the rows a scan selects, and whether rows lie beyond them. `most`:
 * the most bytes the page's values have together (`MAX_PAGE_BYTES`; a test gives a smaller one).
 */
export const pageOf = (sorted: [Uint8Array, Uint8Array][], page: Page, most = MAX_PAGE_BYTES): Connection => {
    const { forward, size, after, before } = pageBounds(page);
    if (after && before && compareBytes(after, before) >= 0) return connection([], false, false);
    const lo = after ? boundIndex(sorted, after, true) : 0;
    const hi = before ? boundIndex(sorted, before) : sorted.length;
    // The rows are taken from the bound the page is asked from: upward from `lo`, or downward from `hi`.
    const edges: Edge[] = [];
    let bytes = 0;
    for (let n = 0; n < size && n < hi - lo; ++n) {
        const [key, value] = sorted[forward ? lo + n : hi - 1 - n];
        if (endsBefore(edges.length, bytes, value.length, most)) break;
        bytes += value.length;
        edges.push({ cursor: copy(key), node: copy(value) });
    }
    // (Rows between the two bounds that the page does not hold: by its size, or by its bytes.)
    const more = edges.length < hi - lo;
    if (!forward) edges.reverse();
    return connection(edges, forward ? lo > 0 : more, forward ? more : hi < sorted.length);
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
) => {
    const bound = new Map<string, TableBackend>();
    const of = (app: string, table: string) => bound.get(`${app}/${table}`) ?? backend(app, table);
    const store: TableStore & { bind(app: string, table: string, adapter: TableBackend): void } = {
        /** `app`'s `table` is kept by `adapter` from now on. */
        bind: (app, table, adapter) => void bound.set(`${app}/${table}`, adapter),
        get: async (app, table, key) => {
            const adapter = bound.get(`${app}/${table}`);
            if (!adapter) return backend(app, table).get(key);
            const value = await adapter.get(copy(key));
            return value === null ? null : copy(value);
        },
        scan: async (app, table, page) => {
            const source = of(app, table);
            if (source.scan) return source.scan(page);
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

/**
 * Tables in memory: for tests, and for a context that has no `indexedDB` at all. ./deps.ts falls back to this only
 * where making `indexedDbBackend` throws, which is where that name is not defined. A browser that has the name and
 * refuses the open is NOT served from memory: the open is lazy (`db` below, at the first call), so there every table
 * call is rejected with the open's error, and the next call tries the open again.
 */
export const memoryBackend = () => {
    const tables = new Map<string, BytesMap<Uint8Array>>();
    return (app: string, table: string): TableBackend => {
        const name = `${app}/${table}`;
        const rows = () => tables.get(name) ?? tables.set(name, new BytesMap<Uint8Array>()).get(name)!;
        return {
            scan: async (page) => rows().scan(page),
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
};

const ROWS = HOST_TABLES_ROWS;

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
 * THE OPEN OF THE TABLES' DATABASE IS HELD UP (`indexedDbBackend` below, at `blocked`): what a table call fails
 * with while it is. A KIND OF ITS OWN, so that a caller of the host's tells this failure by what it is and never
 * by its words. To whoever does not ask it is an Error like any other, with the same words and the same name.
 */
export class OpenHeldUp extends Error {}

/**
 * Tables in IndexedDB (database `HOST_TABLES_DB` of the supervisor's
 * origin): a row's key is [chain id, user, app, table, key bytes]. Rows of one
 * user or one network are never read as another's: both are part of every
 * key. `eraseHostKept()` (storage-keys.ts) removes the database.
 */
export const indexedDbBackend = (chain: string, user: string, idb: IDBFactory = indexedDB) => {
    let opened: Promise<IDBDatabase> | undefined;
    const db = () =>
        (opened ??= new Promise<IDBDatabase>((resolve, reject) => {
            const request = idb.open(HOST_TABLES_DB, HOST_TABLES_VERSION);
            // Made, or brought to this version, as every opener does it (storage-keys.ts).
            request.onupgradeneeded = (event) => upgradeHostTables(request, event.oldVersion);
            // HELD UP: the database is at an older version, and another
            // connection to it HAS NOT CLOSED YET. That is all `blocked`
            // says. Whether it will close is not known here: one that was
            // told of the step and closes is closed only when its own
            // transactions have ended, and one that does not listen stays.
            // The browser does not end such an open: it says `blocked` once
            // and goes on waiting, for as long as that connection lives.
            // THE OPEN FAILS IN WORDS, AT ONCE, for the call that made it
            // and for every table call that comes while it is held up (they
            // are answered by this same refusal: an open of their own would
            // only wait behind this one, without a word). SO A CALL IS
            // REFUSED THAT A MOMENT'S WAIT WOULD HAVE ANSWERED, where the
            // other connection is on its way to closing. THE WORDS MAY BE
            // READ BY A PERSON (a table call's failure is handed on in its
            // words), so they name what the tables are to a person, and
            // say what is known and no more: still open ELSEWHERE IN THIS
            // BROWSER. Another tab holds such a connection, and so does a
            // frame or a worker of this same tab that still runs the older
            // host: `blocked` does not say which, and the words do not
            // guess. And what a person can do, THE STEPS IN THEIR ORDER:
            // close the other tabs (for a connection of theirs), load this
            // page again (for one of this tab's own), and then make the
            // call again. Neither step answers a call, and nothing tells
            // the page that the open went through.
            // THE CONNECTION THAT ARRIVES when the other one closes IS
            // CLOSED AT ONCE (below): nobody waits for it any more. The
            // step has run by then, and THE NEXT TABLE CALL OPENS THE
            // DATABASE ANEW.
            let refused = false;
            request.onblocked = () => {
                refused = true;
                reject(new OpenHeldUp("what the apps saved on this device could not be opened: it is still open elsewhere in this browser (close the other tabs of this network and load this page again, then try again)"));
            };
            request.onsuccess = () => {
                const made = request.result;
                if (refused) {
                    made.close();
                    opened = undefined;
                    return;
                }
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
            // (The checks of this batch that are not read yet. Not the read group `pending` above.)
            let unchecked = 0;
            for (const w of writes) {
                if (!w.check) continue;
                ++unchecked;
                const request = store.get(key(w));
                request.onsuccess = () => {
                    if (!equalBytes(request.result ?? null, w.expect)) matches = false;
                    if (--unchecked === 0 && matches) write();
                };
            }
            if (!unchecked) write();
        });
    };

    const tableOf = (app: string, table: string): TableBackend => ({
        scan: async (page) => {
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
                let bytes = 0;
                // (Rows come in the order the page takes them. Once one is left out, by the page's size or by its
                // bytes, the page has ended: what comes after it is left out too.)
                const accept = (cursor: Uint8Array, node: Uint8Array) => {
                    if (more) return;
                    if (edges.length === size || endsBefore(edges.length, bytes, node.length, MAX_PAGE_BYTES)) {
                        more = true;
                        return;
                    }
                    bytes += node.length;
                    edges.push({ node, cursor });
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
    return Object.assign(tableOf, { applyBatch });
};
