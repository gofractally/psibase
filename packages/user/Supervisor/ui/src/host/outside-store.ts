// THE USER'S LIST OF OUTSIDE HOSTS (gofractally/psibase#2456): for each
// network and user, which app, through which app's plugin, may contact which
// host outside the network.
//
// A row is [chain id, user, app, via, host]:
//   app   the app whose PAGE the user is on (host.ts `pageThatAsked`);
//   via   the app whose PLUGIN makes the request; the same as `app` when the
//         page's own plugin does ("Bridge may contact H"), another where the
//         page's plugin called it ("Bridge, through Relay, may contact H");
//   host  exactly as written (outside.ts `hostFault`): no wildcard, no
//         parent domain.
// It is the USER's setting. No plugin and no page of an app writes it: the
// host has no call that does. It has two writers, both through `list` and
// `set` below: the dock's top page, for the app of its own channel
// (outside-dock.ts, which says what is checked and what is the dock's word),
// and a developer or a test from the `/host.html` frame's own context
// (host-entry.ts, `outsideHosts`).
//
// It is in the supervisor origin's IndexedDB (a database of its own), holds
// no credential, and goes with everything else the apps saved on the device,
// at the person's own word (storage-keys.ts `eraseHostKept`).
//
// ON SAFARI storage of the framed supervisor is per TOP-LEVEL site (see
// storage-keys.ts): a row is read under the page of the app it is for, which is
// where it is used, but a screen on another site does not see it. Not found
// is never allowed: it fails closed.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { hostFault } from "./outside";
import { HOST_OUTSIDE_DB, HOST_OUTSIDE_STORE } from "./storage-keys";

/** One allowance, as the screen shows it. `at`: when it was given (ms). */
export type Allowed = { app: string; via: string; host: string; at: number };

export type OutsideStore = {
    has(chain: string, user: string, app: string, via: string, host: string): Promise<boolean>;
    /** The user's list on this network, by app, then via, then host. */
    list(chain: string, user: string): Promise<Allowed[]>;
    /** Adds (`allowed`) or removes one; said again, nothing changes. Rejects for what is not an app or a host. */
    set(chain: string, user: string, app: string, via: string, host: string, allowed: boolean): Promise<void>;
};

const APP = appNamePattern;
/** Whether `name` can be an app's (an account's) in a row of the list. */
export const isApp = (name: unknown): name is string => typeof name === "string" && APP.test(name);
const check = (app: string, via: string, host: string) => {
    for (const name of [app, via]) if (!isApp(name)) throw new Error(`${String(name)} is not an app`);
    const fault = hostFault(host);
    if (fault) throw new Error(fault);
};
const ordered = (rows: Allowed[]) =>
    rows.sort((a, b) => (a.app !== b.app ? (a.app < b.app ? -1 : 1) : a.via !== b.via ? (a.via < b.via ? -1 : 1) : a.host < b.host ? -1 : a.host > b.host ? 1 : 0));

const open = (idb: IDBFactory) =>
    new Promise<IDBDatabase>((resolve, reject) => {
        const request = idb.open(HOST_OUTSIDE_DB, 1);
        request.onupgradeneeded = () => request.result.createObjectStore(HOST_OUTSIDE_STORE);
        request.onerror = () => reject(request.error ?? new Error("the list of outside hosts could not be opened"));
        request.onblocked = () => reject(new Error("the list of outside hosts is being removed"));
        request.onsuccess = () => {
            const db = request.result;
            db.onversionchange = () => db.close();
            resolve(db);
        };
    });

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes. */
export const idbOutside = (idb: IDBFactory): OutsideStore => {
    const inStore = async <T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> => {
        const db = await open(idb);
        try {
            return await new Promise<T>((resolve, reject) => {
                const tx = db.transaction(HOST_OUTSIDE_STORE, mode);
                const request = run(tx.objectStore(HOST_OUTSIDE_STORE));
                tx.oncomplete = () => resolve(request.result);
                tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the list of outside hosts could not be used"));
            });
        } finally {
            db.close();
        }
    };
    return {
        has: (chain, user, app, via, host) => inStore("readonly", (s) => s.count([chain, user, app, via, host])).then((n) => n > 0),
        list: async (chain, user) => {
            const db = await open(idb);
            try {
                return await new Promise<Allowed[]>((resolve, reject) => {
                    const rows: Allowed[] = [];
                    const tx = db.transaction(HOST_OUTSIDE_STORE, "readonly");
                    const cursor = tx.objectStore(HOST_OUTSIDE_STORE).openCursor();
                    cursor.onsuccess = () => {
                        const at = cursor.result;
                        if (!at) return;
                        const key = at.key as unknown[];
                        if (Array.isArray(key) && key[0] === chain && key[1] === user)
                            rows.push({ app: String(key[2]), via: String(key[3]), host: String(key[4]), at: Number((at.value as { at?: number })?.at) || 0 });
                        at.continue();
                    };
                    tx.oncomplete = () => resolve(ordered(rows));
                    tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the list of outside hosts could not be read"));
                });
            } finally {
                db.close();
            }
        },
        set: async (chain, user, app, via, host, allowed) => {
            check(app, via, host);
            const key = [chain, user, app, via, host];
            if (!allowed) return inStore("readwrite", (s) => s.delete(key)).then(() => undefined);
            // (An allowance that is there keeps the time it was given.)
            if (await inStore("readonly", (s) => s.count(key))) return;
            await inStore("readwrite", (s) => s.put({ at: Date.now() }, key));
        },
    };
};

/** The same in memory: for tests, and for a context with no IndexedDB (nothing is allowed there). */
export const memoryOutside = (): OutsideStore => {
    const rows = new Map<string, Allowed & { chain: string; user: string }>();
    const key = (...parts: string[]) => JSON.stringify(parts);
    return {
        has: async (...k) => rows.has(key(...k)),
        list: async (chain, user) =>
            ordered([...rows.values()].filter((r) => r.chain === chain && r.user === user).map(({ app, via, host, at }) => ({ app, via, host, at }))),
        set: async (chain, user, app, via, host, allowed) => {
            check(app, via, host);
            const k = key(chain, user, app, via, host);
            if (!allowed) return void rows.delete(k);
            if (!rows.has(k)) rows.set(k, { chain, user, app, via, host, at: Date.now() });
        },
    };
};
