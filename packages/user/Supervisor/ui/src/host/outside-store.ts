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
//
// A LINE IS ALLOWED OR REFUSED, and never both. The row above is an
// ALLOWANCE. What the person REFUSED (the dock's "Don't allow") is a row of
// the same store with the same five members and a sixth, the word `refused`:
//   [chain id, user, app, via, host, "refused"]
// The account is in it where it is in an allowance, so one person's refusal
// is nobody else's in this browser, and one app's is no other app's. A
// REFUSAL ALLOWS NOTHING: `has`, which is what a request is let through by
// (host.ts; outside.ts `outsideIfAllowed`, in `/outside.html`), asks for the
// five-member row exactly and so cannot find one. It is kept for the dock,
// which reads it in `list` and does not put its question again for that host
// until the person takes the line back. Writing a line either way takes the
// other away in the same transaction.
//
// It is the USER's setting. No plugin and no page of an app writes it: the
// host has no call that does. It has two writers, both through `list` and
// `set` below: the dock's top page, for the app of its own channel
// (outside-dock.ts, which says what is checked and what is the dock's word),
// and a developer or a test from the `/host.html` frame's own context
// (host-entry.ts, `outsideHosts`).
//
// It is in the supervisor origin's IndexedDB (a database of its own), holds
// no credential, and goes with everything else the host keeps
// (storage-keys.ts `clearHostState`).
//
// ON SAFARI storage of the framed supervisor is per TOP-LEVEL site (see
// storage-keys.ts): a row is read under the page of the app it is for, which is
// where it is used, but a screen on another site does not see it. Not found
// is never allowed: it fails closed.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { hostFault } from "./outside";
import { HOST_OUTSIDE_DB, HOST_OUTSIDE_STORE } from "./storage-keys";

/** One line, as the screen shows it. `at`: when it was written (ms). `refused`: the person said no to it; it allows nothing. */
export type Line = { app: string; via: string; host: string; at: number; refused?: true };
/** The sixth member of a refusal's row. */
export const REFUSED = "refused";

export type OutsideStore = {
    /** Whether the line is there AND ALLOWED. A refused line is no allowance. */
    has(chain: string, user: string, app: string, via: string, host: string): Promise<boolean>;
    /** The user's list on this network, allowed and refused lines alike, by app, then via, then host. */
    list(chain: string, user: string): Promise<Line[]>;
    /**
     * Writes the line as ALLOWED (`allowed`; a refusal of it goes), or takes the line away, allowed or refused. Said
     * again, nothing changes. Rejects for what is not an app or a host.
     */
    set(chain: string, user: string, app: string, via: string, host: string, allowed: boolean): Promise<void>;
    /** Writes the line as REFUSED (an allowance of it goes). Said again, nothing changes. Rejects as `set` does. */
    refuse(chain: string, user: string, app: string, via: string, host: string): Promise<void>;
};

const APP = appNamePattern;
/** Whether `name` can be an app's (an account's) in a row of the list. */
export const isApp = (name: unknown): name is string => typeof name === "string" && APP.test(name);
const check = (app: string, via: string, host: string) => {
    for (const name of [app, via]) if (!isApp(name)) throw new Error(`${String(name)} is not an app`);
    const fault = hostFault(host);
    if (fault) throw new Error(fault);
};
const ordered = (rows: Line[]) =>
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

/** A row's key as a line of `chain` and `user`: its three names, and whether it is a refusal; undefined for any other row. */
const lineOfKey = (key: unknown, chain: string, user: string): { app: string; via: string; host: string; refused: boolean } | undefined => {
    if (!Array.isArray(key) || key[0] !== chain || key[1] !== user) return undefined;
    if (key.length !== 5 && !(key.length === 6 && key[5] === REFUSED)) return undefined;
    return { app: String(key[2]), via: String(key[3]), host: String(key[4]), refused: key.length === 6 };
};
/** One line for each (app, via, host): where a row of each kind is found, the ALLOWANCE stands, as `has` goes by it. */
const oneEach = (rows: Line[]): Line[] => {
    const allowed = new Set(rows.filter((r) => !r.refused).map((r) => JSON.stringify([r.app, r.via, r.host])));
    return ordered(rows.filter((r) => !r.refused || !allowed.has(JSON.stringify([r.app, r.via, r.host]))));
};

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes. */
export const idbOutside = (idb: IDBFactory): OutsideStore => {
    const inStore = async <T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T> | undefined): Promise<T | undefined> => {
        const db = await open(idb);
        try {
            return await new Promise<T | undefined>((resolve, reject) => {
                const tx = db.transaction(HOST_OUTSIDE_STORE, mode);
                const request = run(tx.objectStore(HOST_OUTSIDE_STORE));
                tx.oncomplete = () => resolve(request?.result);
                tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the list of outside hosts could not be used"));
            });
        } finally {
            db.close();
        }
    };
    /** ONE TRANSACTION: the row of the other kind goes, and this one is written unless it is there (it keeps the time it was first written). */
    const write = (key: unknown[], other: unknown[]) =>
        inStore<undefined>("readwrite", (s) => {
            s.delete(other as IDBValidKey);
            const there = s.count(key as IDBValidKey);
            there.onsuccess = () => {
                if (!there.result) s.put({ at: Date.now() }, key as IDBValidKey);
            };
            return undefined;
        }).then(() => undefined);
    return {
        // (THE FIVE-MEMBER ROW, EXACTLY: a refusal's row has six and is not found here.)
        has: (chain, user, app, via, host) => inStore("readonly", (s) => s.count([chain, user, app, via, host])).then((n) => (n ?? 0) > 0),
        list: async (chain, user) => {
            const db = await open(idb);
            try {
                return await new Promise<Line[]>((resolve, reject) => {
                    const rows: Line[] = [];
                    const tx = db.transaction(HOST_OUTSIDE_STORE, "readonly");
                    const cursor = tx.objectStore(HOST_OUTSIDE_STORE).openCursor();
                    cursor.onsuccess = () => {
                        const at = cursor.result;
                        if (!at) return;
                        const line = lineOfKey(at.key, chain, user);
                        if (line) rows.push({ app: line.app, via: line.via, host: line.host, at: Number((at.value as { at?: number })?.at) || 0, ...(line.refused ? { refused: true as const } : {}) });
                        at.continue();
                    };
                    tx.oncomplete = () => resolve(oneEach(rows));
                    tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the list of outside hosts could not be read"));
                });
            } finally {
                db.close();
            }
        },
        set: async (chain, user, app, via, host, allowed) => {
            check(app, via, host);
            const key = [chain, user, app, via, host];
            if (allowed) return write(key, [...key, REFUSED]);
            // (Taken away, allowed or refused: both rows, in one transaction.)
            await inStore<undefined>("readwrite", (s) => {
                s.delete(key);
                s.delete([...key, REFUSED]);
                return undefined;
            });
        },
        refuse: async (chain, user, app, via, host) => {
            check(app, via, host);
            const key = [chain, user, app, via, host];
            return write([...key, REFUSED], key);
        },
    };
};

/** The same in memory: for tests, and for a context with no IndexedDB (nothing is allowed there). */
export const memoryOutside = (): OutsideStore => {
    const rows = new Map<string, Line & { chain: string; user: string }>();
    const key = (...parts: string[]) => JSON.stringify(parts);
    return {
        has: async (...k) => rows.has(key(...k)),
        list: async (chain, user) =>
            oneEach([...rows.values()].filter((r) => r.chain === chain && r.user === user).map(({ app, via, host, at, refused }) => ({ app, via, host, at, ...(refused ? { refused } : {}) }))),
        set: async (chain, user, app, via, host, allowed) => {
            check(app, via, host);
            const k = key(chain, user, app, via, host);
            rows.delete(key(chain, user, app, via, host, REFUSED));
            if (!allowed) return void rows.delete(k);
            if (!rows.has(k)) rows.set(k, { chain, user, app, via, host, at: Date.now() });
        },
        refuse: async (chain, user, app, via, host) => {
            check(app, via, host);
            const k = key(chain, user, app, via, host, REFUSED);
            rows.delete(key(chain, user, app, via, host));
            if (!rows.has(k)) rows.set(k, { chain, user, app, via, host, at: Date.now(), refused: true });
        },
    };
};
