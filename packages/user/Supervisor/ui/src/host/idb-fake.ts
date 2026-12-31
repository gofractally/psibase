// A FAKE of IndexedDB, for tests only (nothing a page loads imports this): as
// much of it as the host's own stores and removers use.
//
// WHO RUNS ON IT, in their tests: the store of the plugins' tables (tables.ts
// with idb-table-reads.ts, its largest user: binary keys, bounded pages either
// way round, the grouped reads, the step of a version); the log of what this
// browser sent (signed-rows.ts); the lists of outside hosts and of background
// sending (outside-store.ts, background-store.ts); and the removers of all of
// them (storage-keys.ts).
//
// WHAT IT OFFERS. Databases of object stores with out-of-line keys. A key is
// a number, a text, an ArrayBuffer (a view is kept as its own bytes) or a
// list of those, and keys order as IndexedDB orders them: numbers, then
// texts, then binary keys by their unsigned bytes, then lists member by
// member. On a store: `get`; `getKey`, `getAllKeys` and `getAll`, of every
// row or of a range, the last two with a count; `count`; `put`; `delete` of
// one key; `clear`; a cursor with values (`openCursor`) or without
// (`openKeyCursor`) over the keys in order, all of them or those in a range,
// either way round, whose `continue` goes to the next key or on to a named
// one. A range is `fakeKeyRange.bound`, and no more. A transaction, on one
// store or on several, that completes when what was asked of it is done;
// `deleteDatabase`. A database has a VERSION: an open at a higher one than it
// has runs `onupgradeneeded` with the old version and a transaction on every
// store, and succeeds when that transaction is done; an open at a lower one
// fails with a VersionError; an open that names none takes the database as it
// is, and makes one of version 1 with no store where there was none. A
// connection says whether its database has a store of a name
// (`objectStoreNames.contains`, and no more of that list), and `close` is
// counted (`connections`: how many are open). Everything answers a turn
// later, as the real one does, and a value is copied when it is put and when
// it is read. AN OPEN CAN BE HELD UP where a test says so (`holdUp`): an open
// that would raise the version is then told `blocked` and waits until the
// test lets go.
//
// WHAT IT DOES NOT. No `getAllRecords` (the tables' pages run on their cursor
// here), no indexes, no rollback, no keeping of one transaction's writes from
// another's reads, no `versionchange`, and no `blocked` of its own finding (an
// open connection holds nothing up unless a test says so; and opens that
// come while one waits do not queue behind it, as a browser's do). No request
// of it fails but an open at a lower version, and `bound` takes bounds a browser
// refuses; it throws, in words of its own, only where a transaction names a
// store that is not there or that it is not on, or writes while read-only.
// It is not evidence of how a browser's IndexedDB behaves, only a place for
// the code to run (the tables on a browser's own IndexedDB:
// e2e/tables.test.mts).
type Row = { key: unknown; value: unknown };
type Stores = Map<string, Row[]>;
type Database = { version: number; stores: Stores };

const keyCopy = (key: unknown): unknown => {
    if (Array.isArray(key)) return key.map(keyCopy);
    if (ArrayBuffer.isView(key)) return new Uint8Array(key.buffer, key.byteOffset, key.byteLength).slice().buffer;
    return key instanceof ArrayBuffer ? key.slice(0) : key;
};
const rank = (value: unknown) =>
    typeof value === "number" ? 0 : typeof value === "string" ? 1 : value instanceof ArrayBuffer ? 2 : 3;
const order = (a: unknown, b: unknown): number => {
    if (rank(a) !== rank(b)) return rank(a) - rank(b);
    if (a instanceof ArrayBuffer && b instanceof ArrayBuffer) {
        const left = new Uint8Array(a);
        const right = new Uint8Array(b);
        for (let i = 0; i < Math.min(left.length, right.length); i++) {
            if (left[i] !== right[i]) return left[i] - right[i];
        }
        return left.length - right.length;
    }
    if (!Array.isArray(a) || !Array.isArray(b)) return a === b ? 0 : (a as number | string) < (b as number | string) ? -1 : 1;
    for (let i = 0; i < Math.min(a.length, b.length); ++i) {
        const member = order(a[i], b[i]);
        if (member) return member;
    }
    return a.length - b.length;
};
type Range = { lower: unknown; upper: unknown; lowerOpen: boolean; upperOpen: boolean };
/** What stands for `IDBKeyRange` where there is none (`vi.stubGlobal("IDBKeyRange", fakeKeyRange)`): `bound`, and no more. */
export const fakeKeyRange = { bound: (lower: unknown, upper: unknown, lowerOpen = false, upperOpen = false): Range => ({ lower: keyCopy(lower), upper: keyCopy(upper), lowerOpen, upperOpen }) };
const isRange = (query: unknown): query is Range => typeof query === "object" && query !== null && !Array.isArray(query) && "lower" in query && "upper" in query;
const within = (key: unknown, range: Range | undefined) => {
    if (!range) return true;
    const [low, high] = [order(key, range.lower), order(key, range.upper)];
    return (range.lowerOpen ? low > 0 : low >= 0) && (range.upperOpen ? high < 0 : high <= 0);
};

export const fakeIndexedDb = () => {
    const databases = new Map<string, Database>();
    const later = (run: () => void) => queueMicrotask(run);
    /** The databases whose version cannot be raised just now (`holdUp`), each with the opens that wait for that. */
    const heldUp = new Map<string, (() => void)[]>();
    /** How many connections to each database are open: made by an open, and not closed since. */
    const connected = new Map<string, number>();

    /** `upgraded`: this is an open's own transaction: every store is in its reach (one made during it too), and `upgraded` runs when it is done. */
    const transaction = (stores: Stores, on: string | string[], mode: string, upgraded?: () => void) => {
        const wanted = typeof on === "string" ? [on] : on;
        for (const store of wanted) if (!stores.has(store)) throw new Error(`no object store ${store}`);
        const tx: any = { error: null, oncomplete: null, onerror: null, onabort: null };
        let pending = 0;
        let done = false;
        const settle = () =>
            later(() => {
                if (done || pending > 0) return;
                done = true;
                tx.oncomplete?.();
                upgraded?.();
            });
        const asked = <T>(work: () => T) => {
            const request: any = { result: undefined, onsuccess: null, onerror: null };
            pending++;
            later(() => {
                request.result = work();
                request.onsuccess?.();
                pending--;
                settle();
            });
            return request;
        };
        const writes = () => {
            if (mode !== "readwrite") throw new Error("the transaction is read-only");
        };
        const matching = (rows: Row[], query?: unknown) => {
            const range = isRange(query) ? query : undefined;
            return rows.filter(({ key }) => within(key, range)).sort((a, b) => order(a.key, b.key));
        };
        const cursor = (rows: Row[], withValue: boolean, query?: unknown, direction?: string) => {
            const keys = matching(rows, query).map((row) => row.key);
            if (direction === "prev") keys.reverse();
            let next = 0;
            const request: any = { result: undefined, onsuccess: null, onerror: null };
            const step = (target?: unknown) => {
                pending++;
                later(() => {
                    request.result = null;
                    while (next < keys.length) {
                        const key = keys[next++];
                        if (target !== undefined && (direction === "prev" ? order(key, target) > 0 : order(key, target) < 0)) continue;
                        const row = rows.find((r) => order(r.key, key) === 0);
                        if (!row) continue;
                        request.result = {
                            key: keyCopy(key), primaryKey: keyCopy(key), continue: step,
                            ...(withValue ? { value: structuredClone(row.value) } : {}),
                        };
                        break;
                    }
                    request.onsuccess?.();
                    pending--;
                    settle();
                });
            };
            step();
            return request;
        };
        tx.objectStore = (asked_: string) => {
            if (upgraded ? !stores.has(asked_) : !wanted.includes(asked_)) throw new Error(`the transaction is not on ${asked_}`);
            const rows = stores.get(asked_)!;
            const locate = (key: unknown) => rows.findIndex((r) => order(r.key, key) === 0);
            return {
                get: (key: unknown) => {
                    const saved = keyCopy(key);
                    return asked(() => structuredClone(rows[locate(saved)]?.value));
                },
                getKey: (query: unknown) => asked(() => keyCopy(matching(rows, query)[0]?.key)),
                getAllKeys: (query?: unknown, count?: number) => asked(() => matching(rows, query).slice(0, count).map(({ key }) => keyCopy(key))),
                getAll: (query?: unknown, count?: number) => asked(() => matching(rows, query).slice(0, count).map(({ value }) => structuredClone(value))),
                count: (key: unknown) => asked(() => isRange(key) ? matching(rows, key).length : locate(keyCopy(key)) >= 0 ? 1 : 0),
                put: (value: unknown, key: unknown) => {
                    writes();
                    const saved = { key: keyCopy(key), value: structuredClone(value) };
                    return asked(() => {
                        const i = locate(saved.key);
                        rows[i < 0 ? rows.length : i] = saved;
                        return keyCopy(saved.key);
                    });
                },
                delete: (key: unknown) => {
                    writes();
                    const saved = keyCopy(key);
                    return asked(() => {
                        const i = locate(saved);
                        if (i >= 0) rows.splice(i, 1);
                    });
                },
                clear: () => (writes(), asked(() => void (rows.length = 0))),
                openCursor: (query?: unknown, direction?: string) => cursor(rows, true, query, direction),
                openKeyCursor: (query?: unknown, direction?: string) => cursor(rows, false, query, direction),
            };
        };
        // (A transaction nothing was asked of completes too.)
        settle();
        return tx;
    };

    const idb = {
        open: (database: string, version?: number) => {
            const request: any = { result: undefined, error: null, transaction: null, onupgradeneeded: null, onsuccess: null, onerror: null, onblocked: null };
            const go = () => {
                const had = databases.get(database);
                const from = had?.version ?? 0;
                const to = version ?? (from || 1);
                if (to < from) {
                    request.error = new DOMException(`The requested version (${to}) is less than the existing version (${from}).`, "VersionError");
                    request.onerror?.();
                    return;
                }
                const held = had?.stores ?? new Map<string, Row[]>();
                databases.set(database, { version: to, stores: held });
                let open = true;
                connected.set(database, (connected.get(database) ?? 0) + 1);
                request.result = {
                    version: to,
                    onversionchange: null,
                    objectStoreNames: { contains: (store: string) => held.has(store) },
                    createObjectStore: (store: string) => void held.set(store, []),
                    transaction: (on: string | string[], mode = "readonly") => transaction(held, on, mode),
                    close: () => {
                        if (open) connected.set(database, connected.get(database)! - 1);
                        open = false;
                    },
                };
                if (to === from) return request.onsuccess?.();
                request.transaction = transaction(held, [], "readwrite", () => {
                    request.transaction = null;
                    request.onsuccess?.();
                });
                request.onupgradeneeded?.({ oldVersion: from, newVersion: to });
            };
            later(() => {
                // HELD UP (`holdUp`): an open that would raise the database's version is told `blocked`, and waits.
                const waiting = heldUp.get(database);
                const from = databases.get(database)?.version ?? 0;
                if (!waiting || (version ?? (from || 1)) <= from) return go();
                waiting.push(go);
                request.onblocked?.({ oldVersion: from, newVersion: version });
            });
            return request;
        },
        deleteDatabase: (database: string) => {
            const request: any = { onsuccess: null, onerror: null };
            later(() => {
                databases.delete(database);
                request.onsuccess?.();
            });
            return request;
        },
    };
    return {
        idb: idb as unknown as IDBFactory,
        /** The keys of a store as they are now, in order; none: there is no such database or store. */
        keys: (database: string, store: string): unknown[] | undefined => {
            const rows = databases.get(database)?.stores.get(store);
            return rows && rows.map((row) => keyCopy(row.key)).sort(order);
        },
        /** The version a database is at now; none: there is no such database. */
        version: (database: string): number | undefined => databases.get(database)?.version,
        /** How many connections to a database are open now: made by an open (its step's too), and not closed since. */
        connections: (database: string): number => connected.get(database) ?? 0,
        /**
         * FROM NOW ON THE VERSION OF A DATABASE CANNOT BE RAISED, as where another connection to it does not close:
         * an open that would raise it has its `onblocked` called, once, and waits. THE FUNCTION THIS RETURNS LETS GO
         * (that connection closed): the opens that waited go on, in the order they came, each as an open does.
         * The fake does not find out by itself that a connection is open: a test says so, here.
         */
        holdUp: (database: string) => {
            heldUp.set(database, []);
            return () => {
                const waiting = heldUp.get(database) ?? [];
                heldUp.delete(database);
                for (const go of waiting) go();
            };
        },
    };
};
