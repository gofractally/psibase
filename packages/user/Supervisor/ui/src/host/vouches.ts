// THE HOST'S RECORD OF STANDING PERMISSIONS IT SAW THE USER GIVE: for each
// network and user, which service's plugin vouched for which app.
//
// A record vouch[chain][user][service][app] is written by the HOST
// (host.ts, the host call `vouch`) when `service`'s client plugin says, on a
// call whose root is a call from a PAGE OF `service`, that the user gave
// `app` a standing permission; it is removed when that plugin says none
// remains (`unvouch`). A transaction under a standing permission is signed
// only while the record exists (consent.ts, STANDING): a plugin's word
// alone ("submit_under") is not enough, the host must have seen the grant
// pass, from the granting app's own page.
//
// It is in the supervisor origin's IndexedDB (a database of its own), so
// that the frame of the page that asked reads it where the key is reached.
// It holds no credential and nothing of the permission's terms (the plugin
// keeps those, in its own table): only that one was given. `clearHostState`
// (storage-keys.ts) removes it with everything else the host keeps; the
// plugin's own rows go at the same time, so a cleared browser and a new
// device start with neither, and the user gives the permission again.
//
// ON SAFARI (checked on Safari itself, 26.3.1: gofractally/psibase#2376) IndexedDB at this origin is
// per TOP-LEVEL origin: the record written under the granting app's page is
// NOT there under the asking app's page, so `has` answers false and the
// transaction is not standing. That is the fail-closed outcome and it must
// stay so: a record that is not found is never a permission, and no other
// top-level page's copy is to be trusted. The record needs a home that is
// one for every app's page (cookies are all that is, in that browser).
// Behind `VouchStore` so that it can move with the check.
import { HOST_VOUCHES_DB, HOST_VOUCHES_STORE } from "./storage-keys";

export type VouchStore = {
    /** Records it; said again, nothing changes. */
    put(chain: string, user: string, service: string, app: string): Promise<void>;
    /** Removes it; not there, nothing changes. */
    remove(chain: string, user: string, service: string, app: string): Promise<void>;
    has(chain: string, user: string, service: string, app: string): Promise<boolean>;
};

const open = (idb: IDBFactory) =>
    new Promise<IDBDatabase>((resolve, reject) => {
        const request = idb.open(HOST_VOUCHES_DB, 1);
        request.onupgradeneeded = () => request.result.createObjectStore(HOST_VOUCHES_STORE);
        request.onerror = () => reject(request.error ?? new Error("the host's record of permissions could not be opened"));
        request.onblocked = () => reject(new Error("the host's record of permissions is being removed"));
        request.onsuccess = () => {
            const db = request.result;
            // Somebody is deleting the database (`clearHostState`): this connection must not hold it up.
            db.onversionchange = () => db.close();
            resolve(db);
        };
    });

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes: nothing is remembered. */
export const idbVouches = (idb: IDBFactory): VouchStore => {
    const inStore = async <T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> => {
        const db = await open(idb);
        try {
            return await new Promise<T>((resolve, reject) => {
                const tx = db.transaction(HOST_VOUCHES_STORE, mode);
                const request = run(tx.objectStore(HOST_VOUCHES_STORE));
                tx.oncomplete = () => resolve(request.result);
                tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the host's record of permissions could not be used"));
            });
        } finally {
            db.close();
        }
    };
    return {
        put: (chain, user, service, app) => inStore("readwrite", (s) => s.put({ at: Date.now() }, [chain, user, service, app])).then(() => undefined),
        remove: (chain, user, service, app) => inStore("readwrite", (s) => s.delete([chain, user, service, app])).then(() => undefined),
        has: (chain, user, service, app) => inStore("readonly", (s) => s.count([chain, user, service, app])).then((n) => n > 0),
    };
};

/** The same in memory: for tests, and for a context with no IndexedDB (nothing is vouched there). */
export const memoryVouches = (): VouchStore & { all(): string[] } => {
    const rows = new Set<string>();
    const key = (...parts: string[]) => JSON.stringify(parts);
    return {
        put: async (...k) => void rows.add(key(...k)),
        remove: async (...k) => void rows.delete(key(...k)),
        has: async (...k) => rows.has(key(...k)),
        all: () => [...rows],
    };
};
