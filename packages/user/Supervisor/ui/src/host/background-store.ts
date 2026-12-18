// THE PERSON'S SWITCH "MAY SEND IN THE BACKGROUND", for each app that asked
// (../../../BACKGROUND-SEND.md): for each network and user, whether an app
// may have its OWN transactions sent with no press at that moment.
//
// A row is [chain id, user, app] -> { on, reason, at }:
//   no row   the app never asked: the first `background_ask` is put to the
//            person (host.ts);
//   on false the person was asked and said "Not now", or switched it off:
//            nothing is sent in the background, and the app's asking again
//            is answered no without a question;
//   on true  the person allowed it, in the question or by the switch.
//   reason   the app's own words when it asked (plain text, background.ts);
//   at       when the switch was last written (ms).
// OFF IS THE DEFAULT: only a row that says `on: true` allows anything.
//
// It is the PERSON's setting, kept beside their list of outside hosts
// (outside-store.ts) and in the same manner. No plugin and no page of an app
// writes it: the host has no call that sets it. Its writers: the host, with
// the person's answer to the question the dock drew (host.ts
// `backgroundAnswered`); the dock's top page, by the switch in its settings
// (background-dock.ts); a developer or a test from the `/host.html` frame's
// own context (host-entry.ts, `backgroundSends`).
//
// It is in the supervisor origin's IndexedDB (a database of its own), holds
// no credential, STAYS when the person signs out, and goes with "Erase what
// this browser kept" and with everything else the host keeps
// (storage-keys.ts). Another account on the same device has rows of its own.
//
// A CHANGE IS SAID, NOT POLLED FOR: every `set` tells who watches (`watch`),
// in this context and, by a BroadcastChannel named as the database, in every
// other context of this origin (a host in a worker writes; the dock's frame
// watches). Nobody decides by what was said: each use reads the row.
//
// ON SAFARI storage of the framed supervisor is per TOP-LEVEL site (see
// storage-keys.ts), and so is the channel: under the dock every app's page
// and the dock's settings see one set of rows; a page at its own address has
// its own. Not found is never on: it fails closed.
import { REASON_MAX, wordsFault } from "./background";
import { isApp } from "./outside-store";
import { HOST_BACKGROUND_DB, HOST_BACKGROUND_STORE } from "./storage-keys";

/** One app that asked, as the settings screen shows it. */
export type Background = { app: string; on: boolean; reason: string; at: number };

export type BackgroundStore = {
    /** The app's row; undefined: it never asked. */
    get(chain: string, user: string, app: string): Promise<Background | undefined>;
    /** The apps that asked, of this user on this network, by name. */
    list(chain: string, user: string): Promise<Background[]>;
    /**
     * Writes the switch. `reason`: the app's words when it asked; without one the row keeps the reason it has.
     * Rejects for what is not an app, and for a reason that is not plain words.
     */
    set(chain: string, user: string, app: string, on: boolean, reason?: string): Promise<void>;
    /** `changed` is called after every write, here or in another context of this origin. Returns how to stop. */
    watch(changed: () => void): () => void;
};

/** How a write is said to the other contexts of this origin, and heard from them. */
export type Told = { post(): void; listen(heard: () => void): void };

const check = (app: string, reason: string | undefined) => {
    if (!isApp(app)) throw new Error(`${String(app)} is not an app`);
    const fault = reason === undefined ? undefined : wordsFault(reason, REASON_MAX);
    if (fault) throw new Error(`the reason: ${fault}`);
};
const ordered = (rows: Background[]) => rows.sort((a, b) => (a.app < b.app ? -1 : a.app > b.app ? 1 : 0));
/** A row as it is read: only `on: true` is on. */
const rowOf = (app: string, value: unknown): Background => {
    const kept = (value ?? {}) as { on?: unknown; reason?: unknown; at?: unknown };
    return { app, on: kept.on === true, reason: typeof kept.reason === "string" ? kept.reason : "", at: Number(kept.at) || 0 };
};

const open = (idb: IDBFactory) =>
    new Promise<IDBDatabase>((resolve, reject) => {
        const request = idb.open(HOST_BACKGROUND_DB, 1);
        request.onupgradeneeded = () => request.result.createObjectStore(HOST_BACKGROUND_STORE);
        request.onerror = () => reject(request.error ?? new Error("the background switches could not be opened"));
        request.onblocked = () => reject(new Error("the background switches are being removed"));
        request.onsuccess = () => {
            const db = request.result;
            db.onversionchange = () => db.close();
            resolve(db);
        };
    });

/** This origin's BroadcastChannel of the database's name; none where the context has no such thing. */
const broadcast = (): Told | undefined => {
    if (typeof BroadcastChannel === "undefined") return undefined;
    const channel = new BroadcastChannel(HOST_BACKGROUND_DB);
    return { post: () => channel.postMessage(0), listen: (heard) => channel.addEventListener("message", () => heard()) };
};

/** Who watches in this context, and the other contexts (made when first written or watched). */
const watchers = (make: () => Told | undefined) => {
    const mine = new Set<() => void>();
    let others: Told | undefined;
    let made = false;
    const tell = () => mine.forEach((changed) => changed());
    const reach = () => {
        if (made) return others;
        made = true;
        others = make();
        others?.listen(tell);
        return others;
    };
    return {
        wrote: () => {
            reach()?.post();
            tell();
        },
        watch: (changed: () => void) => {
            reach();
            mine.add(changed);
            return () => void mine.delete(changed);
        },
    };
};

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes. */
export const idbBackground = (idb: IDBFactory, told: () => Told | undefined = broadcast): BackgroundStore => {
    const inStore = async <T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> => {
        const db = await open(idb);
        try {
            return await new Promise<T>((resolve, reject) => {
                const tx = db.transaction(HOST_BACKGROUND_STORE, mode);
                const request = run(tx.objectStore(HOST_BACKGROUND_STORE));
                tx.oncomplete = () => resolve(request.result);
                tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the background switches could not be used"));
            });
        } finally {
            db.close();
        }
    };
    const { wrote, watch } = watchers(told);
    const get = async (chain: string, user: string, app: string) => {
        const value = await inStore<unknown>("readonly", (s) => s.get([chain, user, app]));
        return value === undefined ? undefined : rowOf(app, value);
    };
    return {
        get,
        list: async (chain, user) => {
            const db = await open(idb);
            try {
                return await new Promise<Background[]>((resolve, reject) => {
                    const rows: Background[] = [];
                    const tx = db.transaction(HOST_BACKGROUND_STORE, "readonly");
                    const cursor = tx.objectStore(HOST_BACKGROUND_STORE).openCursor();
                    cursor.onsuccess = () => {
                        const at = cursor.result;
                        if (!at) return;
                        const key = at.key as unknown[];
                        if (Array.isArray(key) && key[0] === chain && key[1] === user) rows.push(rowOf(String(key[2]), at.value));
                        at.continue();
                    };
                    tx.oncomplete = () => resolve(ordered(rows));
                    tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the background switches could not be read"));
                });
            } finally {
                db.close();
            }
        },
        set: async (chain, user, app, on, reason) => {
            check(app, reason);
            const kept = reason ?? (await get(chain, user, app))?.reason ?? "";
            await inStore("readwrite", (s) => s.put({ on: on === true, reason: kept, at: Date.now() }, [chain, user, app]));
            wrote();
        },
        watch,
    };
};

/** The same in memory: for tests, and for a context with no IndexedDB (nothing is on there). */
export const memoryBackground = (): BackgroundStore => {
    const rows = new Map<string, Background & { chain: string; user: string }>();
    const key = (...parts: string[]) => JSON.stringify(parts);
    const { wrote, watch } = watchers(() => undefined);
    return {
        get: async (chain, user, app) => {
            const row = rows.get(key(chain, user, app));
            return row && { app: row.app, on: row.on, reason: row.reason, at: row.at };
        },
        list: async (chain, user) => ordered([...rows.values()].filter((r) => r.chain === chain && r.user === user).map(({ app, on, reason, at }) => ({ app, on, reason, at }))),
        set: async (chain, user, app, on, reason) => {
            check(app, reason);
            const k = key(chain, user, app);
            rows.set(k, { chain, user, app, on: on === true, reason: reason ?? rows.get(k)?.reason ?? "", at: Date.now() });
            wrote();
        },
        watch,
    };
};
