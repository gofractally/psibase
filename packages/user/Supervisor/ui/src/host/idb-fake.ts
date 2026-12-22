// A FAKE of IndexedDB, for tests only (nothing a page loads imports this): as
// much of it as the host's own stores and removers use (background-store.ts,
// outside-store.ts, storage-keys.ts). Databases of object stores with
// out-of-line keys; `get`, `count`, `put`, `delete`, `clear`, a cursor over
// the keys in order, all of them or those in a range (`fakeKeyRange`), either
// way round; a transaction, on one store or on several, that
// completes when what was asked of it is done; `deleteDatabase`. Everything
// answers a turn later, as the real one does, and a value is copied when it
// is put. A database opened at a higher version than it has is upgraded as the
// real one is (`onupgradeneeded`, with its stores there to be removed or
// added to). A key may hold bytes. It has no indexes and no errors of its
// own: it is not evidence of how a browser's IndexedDB behaves, only a place
// for the code to run.
type Row = { key: unknown; value: unknown };
type Stores = Map<string, Map<string, Row>>;

/** A key as one text: bytes by their values, so that two runs of the same bytes are one key. */
const name = (key: unknown) => JSON.stringify(key, (_member, value: unknown) => (value instanceof Uint8Array ? { bytes: Array.from(value) } : value));
/** IndexedDB's order for what these stores use as keys: a number before a string before bytes before an array; bytes byte by byte, an array member by member. */
const rank = (value: unknown) => (typeof value === "number" ? 0 : typeof value === "string" ? 1 : value instanceof Uint8Array ? 2 : 3);
const order = (a: unknown, b: unknown): number => {
    if (rank(a) !== rank(b)) return rank(a) - rank(b);
    if (a instanceof Uint8Array && b instanceof Uint8Array) {
        for (let i = 0; i < Math.min(a.length, b.length); ++i) if (a[i] !== b[i]) return a[i] - b[i];
        return a.length - b.length;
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
export const fakeKeyRange = { bound: (lower: unknown, upper: unknown, lowerOpen = false, upperOpen = false): Range => ({ lower, upper, lowerOpen, upperOpen }) };
const isRange = (query: unknown): query is Range => typeof query === "object" && query !== null && !Array.isArray(query) && "lower" in query && "upper" in query;
const within = (key: unknown, range: Range | undefined) => {
    if (!range) return true;
    const [low, high] = [order(key, range.lower), order(key, range.upper)];
    return (range.lowerOpen ? low > 0 : low >= 0) && (range.upperOpen ? high < 0 : high <= 0);
};

export const fakeIndexedDb = () => {
    const databases = new Map<string, { version: number; stores: Stores }>();
    const later = (run: () => void) => queueMicrotask(run);

    const transaction = (stores: Stores, on: string | string[], mode: string) => {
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
        const cursor = (rows: Map<string, Row>, withValue: boolean, query?: unknown, direction?: string) => {
            const range = isRange(query) ? query : undefined;
            const keys = [...rows.values()]
                .map((row) => row.key)
                .filter((key) => within(key, range))
                .sort(order);
            if (direction === "prev") keys.reverse();
            let next = 0;
            const request: any = { result: undefined, onsuccess: null, onerror: null };
            const step = () => {
                pending++;
                later(() => {
                    while (next < keys.length && !rows.has(name(keys[next]))) next++;
                    if (next >= keys.length) request.result = null;
                    else {
                        const key = keys[next++];
                        request.result = { key, primaryKey: key, ...(withValue ? { value: rows.get(name(key))!.value } : {}), continue: step };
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
            if (!wanted.includes(asked_)) throw new Error(`the transaction is not on ${asked_}`);
            const rows = stores.get(asked_)!;
            return {
                get: (key: unknown) => asked(() => rows.get(name(key))?.value),
                count: (key: unknown) => asked(() => (isRange(key) ? [...rows.values()].filter((row) => within(row.key, key)).length : rows.has(name(key)) ? 1 : 0)),
                put: (value: unknown, key: unknown) => (writes(), asked(() => (rows.set(name(key), { key, value: structuredClone(value) }), key))),
                delete: (key: unknown) => (writes(), asked(() => void rows.delete(name(key)))),
                clear: () => (writes(), asked(() => rows.clear())),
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
            const request: any = { result: undefined, error: null, onupgradeneeded: null, onsuccess: null, onerror: null, onblocked: null };
            later(() => {
                let there = databases.get(database);
                // (As the real one: no version asked for is the one it has, or the first.)
                const asked = version ?? there?.version ?? 1;
                const upgraded = !there || asked > there.version;
                if (!there) databases.set(database, (there = { version: asked, stores: new Map() }));
                there.version = Math.max(there.version, asked);
                const held = there.stores;
                request.result = {
                    onversionchange: null,
                    get objectStoreNames() {
                        return [...held.keys()];
                    },
                    createObjectStore: (store: string) => void held.set(store, new Map()),
                    deleteObjectStore: (store: string) => void held.delete(store),
                    transaction: (on: string | string[], mode = "readonly") => transaction(held, on, mode),
                    close: () => undefined,
                };
                if (upgraded) request.onupgradeneeded?.();
                request.onsuccess?.();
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
            return rows && [...rows.values()].map((row) => row.key).sort(order);
        },
    };
};
