// WHETHER AN APP'S CLIENT PLUGIN SUBSCRIBED THE LAST TIME IT RAN HERE: one
// boolean per network and app, kept by the host so that it knows, before
// the plugin's file has even arrived, whether to open the event socket's
// connection ahead (events.ts `prepare`). An app whose plugin does not
// subscribe gets no connection opened for it; the first visit of an app
// that does pays the round trip once, and no later one.
//
// It is in the supervisor origin's IndexedDB (a database of its own). It
// holds no credential, no user's name and nothing of anybody's data: the
// key is [chain id, app] and the fact is about the app's code.
// `forgetHostSession` (storage-keys.ts) removes it, with the host's other records of its own running.
// (On Safari IndexedDB here is per top-level origin (checked on Safari itself, 26.3.1: gofractally/psibase#2376):
// the fact is then kept per app's pages, which is all it is asked for.)
import { HOST_HABITS_DB, HOST_HABITS_STORE } from "./storage-keys";

export type SubscribedStore = {
    /** Whether `app`'s plugin subscribed last time. False when nothing is known, or the store cannot be read. */
    get(app: string): Promise<boolean>;
    /** Never rejects: what cannot be written is not remembered. */
    set(app: string, subscribed: boolean): Promise<void>;
};

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes. */
export const idbSubscribed = (idb: IDBFactory, chain: string): SubscribedStore => {
    const inStore = <T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>) =>
        new Promise<T>((resolve, reject) => {
            const request = idb.open(HOST_HABITS_DB, 1);
            request.onupgradeneeded = () => request.result.createObjectStore(HOST_HABITS_STORE);
            request.onerror = () => reject(request.error);
            request.onblocked = () => reject(new Error("being removed"));
            request.onsuccess = () => {
                const db = request.result;
                // Somebody is deleting or changing the database: this connection must not hold it up.
                db.onversionchange = () => db.close();
                try {
                    const tx = db.transaction(HOST_HABITS_STORE, mode);
                    const asked = run(tx.objectStore(HOST_HABITS_STORE));
                    tx.oncomplete = () => (db.close(), resolve(asked.result));
                    tx.onerror = tx.onabort = () => (db.close(), reject(tx.error));
                } catch (e) {
                    db.close();
                    reject(e);
                }
            };
        });
    return {
        get: (app) => inStore("readonly", (s) => s.get([chain, app])).then(
            (row) => row === true,
            () => false,
        ),
        set: (app, subscribed) => {
            const done: Promise<unknown> = subscribed
                ? inStore("readwrite", (s) => s.put(true, [chain, app]))
                : inStore("readwrite", (s) => s.delete([chain, app]));
            return done.then(
                () => undefined,
                () => undefined,
            );
        },
    };
};

/** The same in memory: for tests, and for a context with no IndexedDB. */
export const memorySubscribed = (known: string[] = []): SubscribedStore & { all(): string[] } => {
    const apps = new Set(known);
    return {
        get: async (app) => apps.has(app),
        set: async (app, subscribed) => void (subscribed ? apps.add(app) : apps.delete(app)),
        all: () => [...apps].sort(),
    };
};
