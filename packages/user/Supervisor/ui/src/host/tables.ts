// The tables a client plugin has the host keep (its `local` and `shared`
// tables): the same calls a plugin makes for a table in its own memory,
// answered by the host. A table is a map from a key's bytes to a row's
// bytes, in the order of the keys' bytes; the host knows nothing of what a
// row means.
//
// Here keys, rows and cursors travel as hex, which sorts as the bytes do.
// The rules are rust/psibase_client_plugin/src/{store,page}.rs.
//
// TWO BUCKETS. The supervisor is where all state is stored on behalf of the
// plugins, in two buckets: `local` (this device) and `shared` (all devices
// of this user). A plugin says which for each table it keeps (its `table!`
// declaration; there is no default), and EVERY call names the bucket of the
// tables it touches: `get` and `range` one word, `apply` one for every table
// its writes name. The store holds each call to it (`bucketNamed`):
//   - a call that names no bucket is refused, in words that say what to do
//     (`BUILT_BEFORE_BUCKETS`: the plugin was built before the buckets);
//   - A TABLE HAS ONE BUCKET: the store remembers the bucket each table of
//     an app was named with, and refuses a call that names the other. One
//     table is never served from two places. It remembers for as long as
//     the plugin that named them runs in its host: when the host starts
//     another build of an app's plugin in the place of the one that ran,
//     that app's words are forgotten (`forget`) and the new build names its
//     tables anew, as the terminal host does (rust/clpsi `module_changed`).
//     No row is moved or removed by that.
// IN THIS PIECE BOTH BUCKETS ARE THE SAME PLACE: the same database, the
// same object store and the same key for a row whichever word its table
// says, exactly where the rows were before tables said one. Nothing moves,
// nothing is sealed and nothing leaves the device; the word reaches the
// backend (`backend(app, table, bucket)`), which is where a later piece
// takes the shared bucket somewhere else.
//
// A ROW CHANGED UNDER A PLUGIN (`watch`). Where each page has its own host
// (Safari's engine: a frame has no shared worker to turn to), two tabs run
// two instances of one plugin over these same rows. A store that has kept
// a group of writes says so on a BroadcastChannel of this origin whose NAME
// holds the chain, the user and the app (`channelName`), and every other
// store of that chain, user and app hands it to its host, which tells its
// own instance of the plugin (`table_changed`: the plugin reads the rows
// again, by the calls above, and answers its live queries again). The
// message says WHICH TABLE and WHICH KEYS; never a row. What is heard is
// held to that form and dropped otherwise (`heard`): its app must be the
// channel's, the store's own messages are not heard, and a table the
// plugin has not named in this host is not passed on. WHO CAN POST OR HEAR:
// a BroadcastChannel reaches only documents and workers of THIS origin (and
// of this storage partition); a page of another origin cannot open it, and
// what it could embed of this origin runs this origin's code. Whoever could
// post could at most make a plugin read its own rows once more.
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
import { failure } from "./failure";
import { HOST_TABLES_DB } from "./storage-keys";

export type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
export type Write = { table: string; key: string; value: string | null; check: boolean; expect: string | null };
/** One of the host's two buckets: `local` is this device, `shared` is all devices of this user. */
export type Bucket = "local" | "shared";
/** A table and the word of its bucket, as `table_apply` says it of every table its writes name. */
export type TableBucket = { table: string; bucket: string };
/** What a plugin whose table call names no bucket is told (psibase_client_plugin's `store::BUILT_BEFORE_BUCKETS`). */
export const BUILT_BEFORE_BUCKETS = "this plugin was built before tables said local or shared: build it again";
/** The most keys of one table a store lists when it says the table changed: beyond it none, which says "any row". */
export const MAX_CHANGED_KEYS = 256;

/** The host's own refusal of a table call, as a plugin is told it (`host: ...`). */
const refusal = (text: string) => new Error(failure("host", text));

/** The bucket a call names for `table` (anything: it is a plugin's word), or the refusal. */
export const bucketNamed = (table: string, word: unknown): Bucket => {
    if (word === null || word === undefined) throw refusal(`the table ${table} was named with no bucket: ${BUILT_BEFORE_BUCKETS}`);
    if (word !== "local" && word !== "shared") throw refusal(`the table ${table} was named with the bucket ${JSON.stringify(word)}: a bucket is local or shared`);
    return word;
};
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

/**
 * Where the tables of one user are. `bucket` and `buckets` are what the call names (`bucketNamed`; a plugin's word,
 * so anything): the bucket of the table, and of every table the writes name.
 */
export interface TableStore {
    get(app: string, table: string, key: string, bucket: unknown): Promise<string | null>;
    range(app: string, table: string, page: Page, bucket: unknown): Promise<Connection>;
    /** Applied whole or not at all, as ONE write, whichever buckets the tables are in. */
    apply(app: string, writes: Write[], buckets: unknown): Promise<boolean>;
    /**
     * `changed` is called when ANOTHER store of the same chain, user and app kept writes to a table of `app` that
     * was named in this one: the table, and the keys written or removed (none: any row may have). Never for this
     * store's own writes. Returns what stops it. (A store that has no way to hear of another has no `watch`.)
     */
    watch?(app: string, changed: (table: string, keys: string[]) => void): () => void;
    /**
     * THE BUCKETS `app`'S TABLES WERE NAMED WITH ARE FORGOTTEN: another build of its plugin runs in the place of the
     * one that named them, and names them anew (a new build may say another word for a table). Only what is
     * remembered of THAT app: no other app's tables are touched, and no row is moved or removed.
     */
    forget?(app: string): void;
}

/** A channel between the stores of one storage partition, by name: what a `BroadcastChannel` is. */
export type TableChannel = { post(message: unknown): void; listen(heard: (message: unknown) => void): void };
/** This origin's BroadcastChannel of that name; none where the context has no such thing. */
export const broadcastChannel = (name: string): TableChannel | undefined => {
    if (typeof BroadcastChannel === "undefined") return undefined;
    const channel = new BroadcastChannel(name);
    return { post: (message) => channel.postMessage(message), listen: (heard) => channel.addEventListener("message", (event) => heard((event as MessageEvent).data)) };
};
/** The name of the channel of one chain, user and app: all three are part of what is matched, each quoted. */
export const channelName = (chain: string, user: string, app: string) => `${HOST_TABLES_DB}:${JSON.stringify([chain, user, app])}`;

/** What one store says to the others when it kept writes: who says it, for which app, and for each table the keys (hex). */
type Told = { from: string; app: string; changed: [string, string[]][] };
const isKey = (key: unknown): key is string => typeof key === "string" && key.length % 2 === 0 && /^[0-9A-Fa-f]*$/.test(key);
/** What was heard on a channel, if it is a store's word in full; anything else is nothing. */
const heard = (message: unknown): Told | undefined => {
    if (typeof message !== "object" || message === null || Array.isArray(message)) return undefined;
    const { from, app, changed } = message as Record<string, unknown>;
    if (typeof from !== "string" || typeof app !== "string" || !Array.isArray(changed)) return undefined;
    for (const entry of changed) {
        if (!Array.isArray(entry) || entry.length !== 2 || typeof entry[0] !== "string" || !Array.isArray(entry[1])) return undefined;
        if (entry[1].length > MAX_CHANGED_KEYS || !entry[1].every(isKey)) return undefined;
    }
    return { from, app, changed: changed as [string, string[]][] };
};

const MAX_PAGE = 100;

/** A key's hex in one case: hex of one case sorts as the bytes do, whichever case the key was written in. */
const bytesOf = (hex: string) => hex.toLowerCase();

/**
 * page_of of page.rs, over rows sorted by key.
 *
 * A CURSOR IS A KEY'S HEX IN EITHER CASE, as page.rs `key_of` takes it (gofractally/psibase#3279): the cursor handed
 * out is the key AS KEPT, and the broker writes a key's bytes in upper case. A cursor is held against the keys BY
 * THEIR BYTES, not by the case of the text.
 */
export const pageOf = (sorted: [string, string][], page: Page): Connection => {
    const forward = page.last === null || page.last === undefined;
    if (!forward && page.first !== null && page.first !== undefined) throw new Error("a page is `first` or `last`, not both");
    const size = Math.min(MAX_PAGE, (forward ? page.first : page.last) ?? MAX_PAGE);
    const cursor = (c: string | null) => {
        if (!c) return undefined;
        if (c.length % 2 !== 0 || !/^[0-9A-Fa-f]*$/.test(c)) throw new Error("not a cursor");
        return bytesOf(c);
    };
    const after = cursor(page.after);
    const before = cursor(page.before);
    const empty: Connection = {
        edges: [],
        pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" },
        block: 0,
    };
    if (after !== undefined && before !== undefined && after >= before) return empty;
    const window = sorted.filter(([k]) => (after === undefined || bytesOf(k) > after) && (before === undefined || bytesOf(k) < before));
    const more = window.length > size;
    const rows = forward ? window.slice(0, size) : window.slice(Math.max(0, window.length - size));
    const below = after !== undefined && sorted.some(([k]) => bytesOf(k) <= after);
    const above = before !== undefined && sorted.some(([k]) => bytesOf(k) >= before);
    // (The cursor of a row is its key as kept.)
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
 * The tables of `user`: each table is `backend(app, table, bucket)`, unless one was bound for it.
 *
 * `told`: the stores of one chain, user and app tell each other of the writes they kept (`watch`), on
 * `told.channel(name)` (this origin's BroadcastChannel unless another is given). Without it the store says
 * nothing and hears nothing.
 */
export const createTableStore = (
    user: string,
    backend: (app: string, table: string, bucket: Bucket) => TableBackend,
    lock: Locker = webLocks,
    told?: { chain: string; channel?: (name: string) => TableChannel | undefined },
) => {
    const bound = new Map<string, TableBackend>();
    const of = (app: string, table: string, bucket: Bucket) => bound.get(`${app}/${table}`) ?? backend(app, table, bucket);

    // THE BUCKET EACH TABLE WAS NAMED WITH, by app and table, until the app's are forgotten (`forget`).
    const named = new Map<string, Bucket>();
    /** The bucket the call names for `app`'s `table`, held to the one it was named with before; not remembered here. */
    const held = (app: string, table: string, word: unknown): Bucket => {
        const bucket = bucketNamed(table, word);
        const known = named.get(`${app}/${table}`);
        if (known !== undefined && known !== bucket) throw refusal(`the table ${table} is kept in the ${known} bucket and was named as ${bucket}: a table has one bucket`);
        return bucket;
    };
    const read = (app: string, table: string, word: unknown): Bucket => {
        const bucket = held(app, table, word);
        named.set(`${app}/${table}`, bucket);
        return bucket;
    };
    /** The bucket of every table the writes name: all remembered, or (a refusal) none. */
    const written = (app: string, writes: Write[], buckets: unknown): Map<string, Bucket> => {
        const said = new Map<string, Bucket>();
        if (buckets !== null && buckets !== undefined) {
            if (!Array.isArray(buckets)) throw refusal("the buckets of a group of writes are a list of tables and their buckets");
            for (const entry of buckets as Partial<TableBucket>[]) {
                if (typeof entry?.table !== "string") throw refusal("the buckets of a group of writes are a list of tables and their buckets");
                const bucket = held(app, entry.table, entry.bucket);
                if ((said.get(entry.table) ?? bucket) !== bucket) throw refusal(`the table ${entry.table} was named in two buckets: a table has one bucket`);
                said.set(entry.table, bucket);
            }
        }
        // (A write whose table has no bucket among them: "no bucket", in the words that say what to do.)
        for (const w of writes) if (!said.has(w.table)) bucketNamed(w.table, undefined);
        for (const [table, bucket] of said) named.set(`${app}/${table}`, bucket);
        return said;
    };

    // WHAT THE OTHER STORES ARE TOLD, AND WHAT IS HEARD OF THEM: one channel an app, opened when first needed.
    const instance = Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, "0")).join("");
    const channels = new Map<string, TableChannel | undefined>();
    const watchers = new Map<string, Set<(table: string, keys: string[]) => void>>();
    const channelOf = (app: string): TableChannel | undefined => {
        if (!told) return undefined;
        if (!channels.has(app)) {
            const channel = (told.channel ?? broadcastChannel)(channelName(told.chain, user, app));
            channels.set(app, channel);
            channel?.listen((message) => {
                const said = heard(message);
                // (Not a store's word; this store's own; or another app's name on this app's channel: nothing.)
                if (!said || said.from === instance || said.app !== app) return;
                for (const [table, keys] of said.changed) {
                    // (A table the plugin has not named here: it holds nothing of it.)
                    if (!named.has(`${app}/${table}`)) continue;
                    for (const changed of watchers.get(app) ?? []) changed(table, keys);
                }
            });
        }
        return channels.get(app);
    };
    /** The other stores are told which rows of which tables of `app` this one wrote. */
    const tell = (app: string, writes: Write[]) => {
        const changed = new Map<string, Set<string>>();
        for (const w of writes) (changed.get(w.table) ?? changed.set(w.table, new Set()).get(w.table)!).add(w.key);
        if (changed.size === 0) return;
        const message: Told = { from: instance, app, changed: [...changed].map(([table, keys]) => [table, keys.size > MAX_CHANGED_KEYS ? [] : [...keys]]) };
        try {
            channelOf(app)?.post(message);
        } catch {
            // (The rows are kept whether or not anybody could be told.)
        }
    };

    const store: TableStore & { watch: NonNullable<TableStore["watch"]>; forget: NonNullable<TableStore["forget"]>; bind(app: string, table: string, adapter: TableBackend): void } = {
        /** `app`'s `table` is kept by `adapter` from now on. */
        bind: (app, table, adapter) => void bound.set(`${app}/${table}`, adapter),
        get: async (app, table, key, bucket) => of(app, table, read(app, table, bucket)).get(key),
        range: async (app, table, page, bucket) => {
            const rows = await of(app, table, read(app, table, bucket)).rows();
            rows.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
            return pageOf(rows, page);
        },
        apply: async (app, writes, buckets) => {
            const where = written(app, writes, buckets);
            const at = (table: string) => of(app, table, where.get(table)!);
            // ONE LOCK AND ONE GROUP whichever buckets the tables are in: a group is applied whole or not at all.
            const applied = await lock(`psibase-client-plugin-tables:${user}:${app}`, async () => {
                for (const w of writes) if (w.check && (await at(w.table).get(w.key)) !== (w.expect ?? null)) return false;
                const byTable = new Map<string, [string, string | null][]>();
                for (const w of writes) {
                    let rows = byTable.get(w.table);
                    if (!rows) byTable.set(w.table, (rows = []));
                    rows.push([w.key, w.value]);
                }
                for (const [table, rows] of byTable) await at(table).put(rows);
                return true;
            });
            if (applied) tell(app, writes);
            return applied;
        },
        watch: (app, changed) => {
            const set = watchers.get(app) ?? watchers.set(app, new Set()).get(app)!;
            set.add(changed);
            channelOf(app);
            return () => void set.delete(changed);
        },
        // (An account's name has no "/": the tables of `app` are the names that begin with it and one.)
        forget: (app) => {
            for (const name of [...named.keys()]) if (name.startsWith(`${app}/`)) named.delete(name);
        },
    };
    return store;
};

/** Tables in memory: for tests, and for a browser that refuses IndexedDB. (One place for both buckets, as IndexedDB is.) */
export const memoryBackend = () => {
    const tables = new Map<string, Map<string, string>>();
    return (app: string, table: string, _bucket?: Bucket): TableBackend => {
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
 * key. `clearHostState()` (storage-keys.ts) removes the database.
 *
 * BOTH BUCKETS ARE HERE, under the same key: the bucket a table says is not
 * part of where its rows are (`_bucket` is given and not used), so the rows
 * kept before tables said a bucket are the rows read now, for either word.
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
    return (app: string, table: string, _bucket?: Bucket): TableBackend => ({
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
