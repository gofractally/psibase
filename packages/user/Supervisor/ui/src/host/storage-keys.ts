// Everything the host of client plugins keeps AT REST in this browser, by
// name, and the one function that removes all of it. This file imports
// nothing, so that the sign-in pages can call `forgetHostSession()` from
// "sign out of this browser" and `clearHostState()` from a change of the
// network's chain id, without loading the host. `eraseHostKept()` is the
// host frame's own to call, at the dock's word from "Erase what this
// browser kept" in Home's settings (erase-dock.ts): no sign-in page
// calls it. (Logging ONE app out does not call it: see the
// condition at `clearHostState`.)
//
// WHAT IS KEPT (on the supervisor's origin):
//   - `HOST_TABLES_DB` (IndexedDB): the client plugins' persistent tables.
//     A row's key is [chain id, user, app, table, key]. They hold what a
//     plugin chose to keep on the device (which apps the user let read a
//     profile, tokens the user watches, requests waiting for a decision,
//     and the standing permissions the user gave: those are their plugin's
//     rows and nothing else, the host keeps no record of one).
//     No credential, no token and no key is in them: a plugin is never
//     given one.
//   - `HOST_HABITS_DB` (IndexedDB): for [chain id, app], that the app's
//     client plugin subscribed the last time it ran here (subscribed.ts):
//     the host opens the event socket's connection ahead only then. A
//     fact about an app's code: no credential, no user, no data.
//   - `HOST_OUTSIDE_DB` (IndexedDB): the user's list of outside hosts, by
//     [chain id, user, app, via, host] (outside-store.ts): which app,
//     through which app's plugin, may contact which host outside the
//     network. The user's own setting. No credential.
//   - `HOST_BACKGROUND_DB` (IndexedDB): the user's switch "May send in the
//     background" for each app that asked, by [chain id, user, app]
//     (background-store.ts; ../../../BACKGROUND-SEND.md). The user's own
//     setting, kept and removed with the list of outside hosts. No credential.
//   - `HOST_FLOOR_PREFIX`<chain id>:<user> (localStorage; floor-record.ts):
//     the block of that user's last transaction through the host and the
//     time its receipt passed, `{ floor, at }`: two numbers. A host started
//     within a few seconds of it (the only tab reloaded: the host ended
//     with it) is told that block and reads nothing below it. A block
//     number and a time: NO credential, no token, no key, nothing of a
//     page or of a transaction's content.
//   - `HOST_SIGNED_DB` (IndexedDB; signed-rows.ts): THE LOG OF WHAT THIS
//     BROWSER SENT TO BE PUT IN A BLOCK, by [chain id, account, time, name]:
//     each transaction this origin pushed (its bytes as they were sent to
//     the node, which app's page it was for, what the node answered), and,
//     by [chain id, account, app], which apps the person lets read it.
//     The person's own record. No key and no token: a transaction's bytes
//     and its signatures are what the node was sent in the clear.
//   - `HOST_SIGNED_PENDING_PREFIX`<a random name> (localStorage;
//     signed-log.ts): one such transaction for the moment between its push
//     and its move into that database (a plugin's push is synchronous, and
//     nothing else can be written before it).
//   - Nothing else. No token is kept at rest in any form: the host reads
//     it from the legacy store each time it starts and holds it in memory.
//     `HOST_IDENTITY_KEY` names a localStorage item an earlier form of the
//     host wrote; it is removed here and when the host loads.
// ON SAFARI (checked on Safari itself, 26.3.1: gofractally/psibase#2376) every item above is kept per
// TOP-LEVEL origin: under one app's pages only. Cookies are the only thing
// in that browser that is one for all apps' pages, and the host writes none.
// The host writes no cookie, no sessionStorage and no cache entry. (A table
// BOUND to another store, tables.ts, is that store's and is not touched.)

export const HOST_IDENTITY_KEY = "psibase.client-host.identity.v1";
export const HOST_TABLES_DB = "psibase-client-plugin-tables";
export const HOST_HABITS_DB = "psibase-client-host-habits";
export const HOST_HABITS_STORE = "subscribed";
export const HOST_OUTSIDE_DB = "psibase-client-host-outside";
export const HOST_OUTSIDE_STORE = "allowed";
/** Also the name of the BroadcastChannel a change of it is said on (background-store.ts `watch`). */
export const HOST_BACKGROUND_DB = "psibase-client-host-background";
export const HOST_BACKGROUND_STORE = "apps";
/** The start of the name of each user's floor record: `<this><chain id>:<user>` (floor-record.ts). */
export const HOST_FLOOR_PREFIX = "psibase-client-host-floor:";
/** The log of what this browser sent to be put in a block (signed-rows.ts): the rows, and which apps may read them. Also the name of the BroadcastChannel a writing of a line is said on (signed-rows.ts `watch`). */
export const HOST_SIGNED_DB = "psibase-client-host-signed";
export const HOST_SIGNED_STORE = "sent";
export const HOST_SIGNED_READERS = "readers";
/** The start of the name of a transaction noted before its push and not yet a row: `<this><a random name>` (signed-log.ts). */
export const HOST_SIGNED_PENDING_PREFIX = "psibase-client-host-signed-pending:";

const ROWS = "rows";
/** How long the removal of the database is waited for after its rows are gone. */
const DELETE_WAIT_MS = 2000;

// WHAT EACH REMOVER BELOW ANSWERS: `true`, WHAT IT REMOVES COULD NOT BE EMPTIED (said in the console as well, with
// why); `false`, it is gone. None rejects, and each ends: what throws inside the browser's callback (a database of
// the name and version that cannot give its store) is caught there, so that whoever waits for an erasing is answered.

/** The store's rows, all or one app's, removed in one transaction. Never rejects. */
const removeRows = (idb: IDBFactory, app?: string) =>
    new Promise<boolean>((resolve) => {
        const failed = (e: unknown) => {
            console.error("client host: the plugins' tables could not be emptied:", e);
            resolve(true);
        };
        try {
            const open = idb.open(HOST_TABLES_DB, 1);
            // Never made: there is nothing to remove, and it is made as the host makes it.
            open.onupgradeneeded = () => open.result.createObjectStore(ROWS);
            open.onerror = () => failed(open.error);
            open.onblocked = () => failed("blocked");
            open.onsuccess = () => {
                const db = open.result;
                // This connection must not hold up the deletion that follows.
                db.onversionchange = () => db.close();
                try {
                    const tx = db.transaction(ROWS, "readwrite");
                    const store = tx.objectStore(ROWS);
                    if (app === undefined) store.clear();
                    else {
                        const cursor = store.openKeyCursor();
                        cursor.onsuccess = () => {
                            const at = cursor.result;
                            if (!at) return;
                            // [chain id, user, app, table, key]
                            if (Array.isArray(at.key) && at.key[2] === app) store.delete(at.key);
                            at.continue();
                        };
                    }
                    tx.oncomplete = () => {
                        db.close();
                        resolve(false);
                    };
                    tx.onerror = tx.onabort = () => {
                        db.close();
                        failed(tx.error);
                    };
                } catch (e) {
                    db.close();
                    failed(e);
                }
            };
        } catch (e) {
            failed(e);
        }
    });

/**
 * With no argument: removes everything the host keeps for this browser
 * (a change of the network's chain id; signing out of the browser does NOT:
 * `forgetHostSession`). First the
 * rows, in one transaction, so that nothing readable remains whatever else
 * happens; then the database itself. Every host closes its connection when
 * it is told of the deletion (tables.ts), so the deletion completes at
 * once; it is waited for, for at most two seconds (a connection that does
 * not close, in a tab of an older version, cannot keep the sign-out
 * waiting: its rows are already gone).
 * With an app: removes only that app's rows, of every user and network.
 *
 * LOGGING ONE APP OUT DOES NOT CALL THIS. Logging one app out does not clear
 * what its plugin keeps on this device (the user's kept choices survive
 * signing back in). Some of what is kept are GRANTS another app relies on
 * (tokens's standing permissions, profiles' Permission table). That is safe
 * only because a grant is honoured only while the user is signed in to the
 * app that keeps it. FOR A TRANSACTION that is enforced where it is signed:
 * the check (consent.ts, STANDING and JOINED) requires the key store to
 * have the granting app entered as the same user, and that is tested (the
 * grant itself is the plugin's row and the plugin's decision). For a READ under a kept
 * grant (profiles' Permission) it is NOT yet enforced by the host: a
 * plugin no page opened is not loaded in the browser host, so nothing can
 * exercise one today; it MUST be enforced (a check of the granting app's
 * session before any cross-app delivery, with a test) in the same change
 * that builds loading such a plugin. If that check is ever not possible,
 * the one-app logout must call `clearHostState(app)` instead.
 *
 * Resolves when that is done; never rejects (what cannot be removed is
 * reported to the console).
 */
/** Forgets which apps' plugins subscribed (subscribed.ts): one app's on every network, or all. Never rejects. */
const removeHabits = (idb: IDBFactory, app?: string) =>
    new Promise<boolean>((resolve) => {
        const failed = (e: unknown) => {
            console.error("client host: the record of which plugins subscribe could not be emptied:", e);
            resolve(true);
        };
        try {
            const open = idb.open(HOST_HABITS_DB, 1);
            open.onupgradeneeded = () => open.result.createObjectStore(HOST_HABITS_STORE);
            open.onerror = () => failed(open.error);
            open.onblocked = () => failed("blocked");
            open.onsuccess = () => {
                const db = open.result;
                db.onversionchange = () => db.close();
                try {
                    const tx = db.transaction(HOST_HABITS_STORE, "readwrite");
                    const store = tx.objectStore(HOST_HABITS_STORE);
                    if (app === undefined) store.clear();
                    else {
                        const cursor = store.openKeyCursor();
                        cursor.onsuccess = () => {
                            const at = cursor.result;
                            if (!at) return;
                            // [chain id, app]
                            if (Array.isArray(at.key) && at.key[1] === app) store.delete(at.key);
                            at.continue();
                        };
                    }
                    tx.oncomplete = () => (db.close(), resolve(false));
                    tx.onerror = tx.onabort = () => (db.close(), failed(tx.error));
                } catch (e) {
                    db.close();
                    failed(e);
                }
            };
        } catch (e) {
            failed(e);
        }
    });

/** The user's list of outside hosts (outside-store.ts): what involves one app (as the page's or as the plugin's), or all. Never rejects. */
const removeOutside = (idb: IDBFactory, app?: string) =>
    new Promise<boolean>((resolve) => {
        const failed = (e: unknown) => {
            console.error("client host: the list of outside hosts could not be emptied:", e);
            resolve(true);
        };
        try {
            const open = idb.open(HOST_OUTSIDE_DB, 1);
            open.onupgradeneeded = () => open.result.createObjectStore(HOST_OUTSIDE_STORE);
            open.onerror = () => failed(open.error);
            open.onblocked = () => failed("blocked");
            open.onsuccess = () => {
                const db = open.result;
                db.onversionchange = () => db.close();
                try {
                    const tx = db.transaction(HOST_OUTSIDE_STORE, "readwrite");
                    const store = tx.objectStore(HOST_OUTSIDE_STORE);
                    if (app === undefined) store.clear();
                    else {
                        const cursor = store.openKeyCursor();
                        cursor.onsuccess = () => {
                            const at = cursor.result;
                            if (!at) return;
                            // [chain id, user, app, via, host]
                            if (Array.isArray(at.key) && (at.key[2] === app || at.key[3] === app)) store.delete(at.key);
                            at.continue();
                        };
                    }
                    tx.oncomplete = () => (db.close(), resolve(false));
                    tx.onerror = tx.onabort = () => (db.close(), failed(tx.error));
                } catch (e) {
                    db.close();
                    failed(e);
                }
            };
        } catch (e) {
            failed(e);
        }
    });

/**
 * The log of what this browser sent (signed-rows.ts). With no app: every row, every reader and every note not yet a
 * row. With an app: only that app's leave to read (a row is the person's record, not the app's: it stays). Whoever
 * watches the lines is told (the channel of the database's name), as for the switches below. Never rejects.
 */
const removeSigned = (idb: IDBFactory | undefined, app?: string) =>
    new Promise<boolean>((resolve) => {
        const failed = (e: unknown) => {
            console.error("client host: the log of what this browser sent could not be emptied:", e);
            resolve(true);
        };
        /** A note that could not be removed: the log is not empty, whatever becomes of its rows. */
        let noteLeft = false;
        if (app === undefined) {
            try {
                const storage = globalThis.localStorage;
                const names: string[] = [];
                for (let i = 0; storage && i < storage.length; ++i) {
                    const name = storage.key(i);
                    if (name?.startsWith(HOST_SIGNED_PENDING_PREFIX)) names.push(name);
                }
                for (const name of names) storage.removeItem(name);
            } catch (e) {
                console.error("client host: a transaction noted before its push could not be removed:", e);
                noteLeft = true;
            }
        }
        if (!idb) return resolve(noteLeft);
        try {
            const open = idb.open(HOST_SIGNED_DB, 1);
            open.onupgradeneeded = () => {
                open.result.createObjectStore(HOST_SIGNED_STORE);
                open.result.createObjectStore(HOST_SIGNED_READERS);
            };
            open.onerror = () => failed(open.error);
            open.onblocked = () => failed("blocked");
            open.onsuccess = () => {
                const db = open.result;
                db.onversionchange = () => db.close();
                // (What throws here, in the browser's callback, is caught here: nothing below reaches it, and an
                // erasing that never ends would hold up everything that waits for it.)
                try {
                    const tx = db.transaction([HOST_SIGNED_STORE, HOST_SIGNED_READERS], "readwrite");
                    const readers = tx.objectStore(HOST_SIGNED_READERS);
                    if (app === undefined) {
                        tx.objectStore(HOST_SIGNED_STORE).clear();
                        readers.clear();
                    } else {
                        const cursor = readers.openKeyCursor();
                        cursor.onsuccess = () => {
                            const at = cursor.result;
                            if (!at) return;
                            // [chain id, account, app]
                            if (Array.isArray(at.key) && at.key[2] === app) readers.delete(at.key);
                            at.continue();
                        };
                    }
                    tx.oncomplete = () => {
                        db.close();
                        // (Whoever watches the lines is told, as of a writing of one: the store's own channel, signed-rows.ts `watch`.)
                        try {
                            const told = new BroadcastChannel(HOST_SIGNED_DB);
                            told.postMessage(0);
                            told.close();
                        } catch {
                            /* nobody can be told here: each reading reads the lines itself */
                        }
                        resolve(noteLeft);
                    };
                    tx.onerror = tx.onabort = () => (db.close(), failed(tx.error));
                } catch (e) {
                    db.close();
                    failed(e);
                }
            };
        } catch (e) {
            failed(e);
        }
    });

/**
 * The user's switches "Background transactions" (background-store.ts): one app's, of every user and network, or
 * all. Whoever watches the switches is told (the channel of the database's name). Never rejects.
 */
const removeBackground = (idb: IDBFactory, app?: string) =>
    new Promise<boolean>((resolve) => {
        const failed = (e: unknown) => {
            console.error("client host: the background switches could not be emptied:", e);
            resolve(true);
        };
        try {
            const open = idb.open(HOST_BACKGROUND_DB, 1);
            open.onupgradeneeded = () => open.result.createObjectStore(HOST_BACKGROUND_STORE);
            open.onerror = () => failed(open.error);
            open.onblocked = () => failed("blocked");
            open.onsuccess = () => {
                const db = open.result;
                db.onversionchange = () => db.close();
                try {
                    const tx = db.transaction(HOST_BACKGROUND_STORE, "readwrite");
                    const store = tx.objectStore(HOST_BACKGROUND_STORE);
                    if (app === undefined) store.clear();
                    else {
                        const cursor = store.openKeyCursor();
                        cursor.onsuccess = () => {
                            const at = cursor.result;
                            if (!at) return;
                            // [chain id, user, app]
                            if (Array.isArray(at.key) && at.key[2] === app) store.delete(at.key);
                            at.continue();
                        };
                    }
                    tx.oncomplete = () => {
                        db.close();
                        try {
                            const told = new BroadcastChannel(HOST_BACKGROUND_DB);
                            told.postMessage(0);
                            told.close();
                        } catch {
                            /* nobody can be told here: each use reads the switch itself */
                        }
                        resolve(false);
                    };
                    tx.onerror = tx.onabort = () => (db.close(), failed(tx.error));
                } catch (e) {
                    db.close();
                    failed(e);
                }
            };
        } catch (e) {
            failed(e);
        }
    });

/** The localStorage item an earlier form of the host wrote. */
const removeIdentity = () => {
    try {
        globalThis.localStorage?.removeItem(HOST_IDENTITY_KEY);
    } catch (e) {
        console.error("client host: an old record could not be removed:", e);
    }
};

/** The floor records (floor-record.ts), of every user and network: they are no app's. (One left behind is ignored ten seconds after it was written.) */
const removeFloors = () => {
    try {
        const storage = globalThis.localStorage;
        const names: string[] = [];
        for (let i = 0; storage && i < storage.length; ++i) {
            const name = storage.key(i);
            if (name?.startsWith(HOST_FLOOR_PREFIX)) names.push(name);
        }
        for (const name of names) storage.removeItem(name);
    } catch (e) {
        console.error("client host: the record of the last transaction's block could not be removed:", e);
    }
};

/** The tables' database itself, after its rows are gone: waited for, for at most two seconds. Never rejects. */
const dropTables = (idb: IDBFactory) =>
    new Promise<void>((resolve) => {
        const timer = setTimeout(() => {
            console.warn("client host: the plugins' tables were emptied; the database itself is still held open elsewhere");
            resolve();
        }, DELETE_WAIT_MS);
        const done = () => {
            clearTimeout(timer);
            resolve();
        };
        try {
            const request = idb.deleteDatabase(HOST_TABLES_DB);
            request.onsuccess = done;
            request.onerror = () => {
                console.error("client host: the plugins' tables could not be removed:", request.error);
                done();
            };
            // `onblocked` is not the end: the deletion goes on when the
            // other connections close, which they do at once.
        } catch (e) {
            console.error("client host: the plugins' tables could not be removed:", e);
            done();
        }
    });

/**
 * EACH THING THE HOST KEEPS, and how all of it is removed (for every app, user and network). Two groups:
 *   WHAT GOES WHEN THE PERSON SIGNS OUT OF THE BROWSER (`forgetHostSession`): `identity`, `floors`, `habits`:
 *     records of the host's own running and of who was here.
 *   WHAT THE PERSON AND THEIR APPS SAVED ON THE DEVICE (`eraseHostKept`): `rows` (the plugins' tables, the
 *     standing permissions among them), `outside` (the person's own settings the host keeps, neither a key: their
 *     list of outside hosts, and their switches "Background transactions"), `signed` (the log of what this browser
 *     sent to be put in a block, and which apps may read it: the person's own record), `tables` (the tables' database itself). SIGNING OUT
 *     LEAVES THESE: signing out removes keys, and erasing what is kept on the device is the person's own, explicit
 *     act ("Erase what this browser kept" in Home's settings: the host frame does it, erase-dock.ts).
 */
export type HostKept = {
    identity(): void;
    floors(): void;
    habits(): Promise<Left>;
    outside(): Promise<Left>;
    rows(): Promise<Left>;
    signed(): Promise<Left>;
    /** (The database after its rows are gone: one that is still held open elsewhere holds nothing readable, and is no part left.) */
    tables(): Promise<void>;
};
/** What a part answers of its removal: `true`, IT COULD NOT BE EMPTIED; anything else, it is gone. */
export type Left = boolean | void;
/** The parts of what the person and their apps saved that an erasing can leave behind, in the order they are erased. */
export const ERASED_PARTS = ["rows", "outside", "signed"] as const;
export type ErasedPart = (typeof ERASED_PARTS)[number];

/** This browser's. Where there is no IndexedDB, those parts are nothing. */
const browserKept = (): HostKept => {
    const idb = globalThis.indexedDB;
    const each =
        <T>(remove: (idb: IDBFactory) => Promise<T>) =>
        (): Promise<T | void> =>
            idb ? remove(idb) : Promise.resolve();
    // (`outside`: the person's two settings, one after the other; left where either was.)
    const settings = async (idb: IDBFactory) => {
        const hosts = await removeOutside(idb);
        const switches = await removeBackground(idb);
        return hosts || switches;
    };
    return { identity: removeIdentity, floors: removeFloors, habits: each(removeHabits), outside: each(settings), rows: each(removeRows), signed: () => removeSigned(idb), tables: each(dropTables) };
};

/**
 * "SIGN OUT OF THIS BROWSER", the host's part: its records of its own running and of who was here go. WHAT THE APPS
 * SAVED ON THE DEVICE STAYS (the plugins' tables, the standing permissions among them): it is filed under
 * the account's name and is there when the account logs in again. Never rejects.
 */
export const forgetHostSession = async (kept: HostKept = browserKept()): Promise<void> => {
    kept.identity();
    kept.floors();
    await kept.habits();
};

/**
 * "ERASE WHAT THIS BROWSER KEPT": what the apps saved on this device, of every account. First the rows, in one
 * transaction, so that nothing readable remains whatever else happens (the standing permissions are among those
 * rows); then the database itself. Never rejects.
 * IT ANSWERS WHAT IT COULD NOT EMPTY, by part (`ERASED_PARTS`), in the order they are erased; none: all of it is
 * gone. A part that was left does not stop the ones after it.
 */
export const eraseHostKept = async (kept: HostKept = browserKept()): Promise<ErasedPart[]> => {
    const left: ErasedPart[] = [];
    for (const part of ERASED_PARTS) if ((await kept[part]()) === true) left.push(part);
    await kept.tables();
    return left;
};

export const clearHostState = async (app?: string, kept: HostKept = browserKept()): Promise<void> => {
    if (app === undefined) {
        // EVERYTHING (the network at this address is another chain now): both groups.
        await forgetHostSession(kept);
        await eraseHostKept(kept);
        return;
    }
    removeIdentity();
    const idb = globalThis.indexedDB;
    if (!idb) return;
    await removeRows(idb, app);
    await removeHabits(idb, app);
    await removeOutside(idb, app);
    await removeBackground(idb, app);
    await removeSigned(idb, app);
};
