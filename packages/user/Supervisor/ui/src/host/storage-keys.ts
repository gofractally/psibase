// Everything the host of client plugins keeps AT REST in this browser, by
// name, and the two functions that remove it. This file imports
// nothing, so that the sign-in pages can call `forgetHostSession()` from
// "sign out of this browser" and from a change of the network's chain id
// (sign-in/network-record.ts), without loading the host. `eraseHostKept()`
// is the host frame's own to call, at the dock's word from "Erase what this
// browser kept" in Home's settings (erase-dock.ts): no sign-in page
// calls it, and NOTHING BUT THAT WORD OF THE PERSON DOES: not a sign-out,
// and not a network that is another chain now (what is kept is filed by
// chain id and is never read on another chain). (Logging ONE app out
// removes nothing here: see the condition above `forgetHostSession`.)
//
// WHAT IS KEPT (on the supervisor's origin):
//   - `HOST_TABLES_DB` (IndexedDB): the client plugins' persistent tables.
//     A row's key is [chain id, user, app, table, the key's bytes], and a
//     row is its bytes. They hold what a
//     plugin chose to keep on the device (which apps the user let read a
//     profile, tokens the user watches, requests waiting for a decision,
//     and the standing permissions the user gave: those are their plugin's
//     rows and nothing else, the host keeps no record of one).
//     No credential, no token and no key is in them: a plugin is never
//     given one.
//     THE HOST'S OWN MARKS OF PUBLISHED KEYS ARE KEPT THERE TOO, as the rows
//     of table `published` (publications.ts) whose app part is
//     `HOST_OWN_APP` (below): a name no account can have, so no app's
//     table call names them. For an app, that its key was read as
//     published, that another key is there, that an append failed, or that
//     the person removed it. App names and times: no credential, no token,
//     no key.
//     THE DATABASE IS AT VERSION 2 (`HOST_TABLES_VERSION`). Version 1 kept
//     keys and rows as hex text; nothing reads that form any more, and the
//     step to version 2 (`upgradeHostTables`) empties the store. So with
//     that step a device shows its plugins' tables empty once, and forgets
//     its marks of published keys once: a person's removal of an app's key
//     on that device is asked for again by pressing Remove.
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
/** The version every opener of `HOST_TABLES_DB` asks for (tables.ts, and `removeRows` below). */
export const HOST_TABLES_VERSION = 2;
/** The one object store of `HOST_TABLES_DB`. */
export const HOST_TABLES_ROWS = "rows";
/**
 * THE APP PART OF THE KEY OF EVERY ROW THE HOST KEEPS FOR ITSELF in `HOST_TABLES_DB` (its marks of published keys:
 * publications.ts, publish-roots-doors.ts). IT IS NO ACCOUNT'S TEXT: not a name (no name has a parenthesis), not a
 * numbered account (`name+n`) and not the text of a number (`#...`). A plugin's table call is filed under its app's
 * name, and an app's name is an account's (a plugin of another name is never started), so the host's own rows are
 * kept under a name no account can have, and no app's table call names them. Everything that keeps a row of the
 * host's own in the table store reads this constant, and nothing writes its text a second time.
 * (table-wire.test.ts holds it to "no account's text" with the reader of an account's text, not with a pattern.)
 */
export const HOST_OWN_APP = "(host)";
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

const ROWS = HOST_TABLES_ROWS;
/** How long the removal of the database is waited for after its rows are gone. */
const DELETE_WAIT_MS = 2000;

/**
 * WHAT EVERY OPENER OF `HOST_TABLES_DB` RUNS IN ITS `onupgradeneeded`, with the version the database had (`from`;
 * 0: there was none). WHERE THE STORE LACKS it makes it: from nothing, and in a database of an older version that
 * was made with no store (an open by the name alone, of a database that was not there, makes one). From version 1
 * with its store it EMPTIES it, with one request and nothing else: that version's rows are hex text, which nothing
 * reads any more (see WHAT IS KEPT above for what a device loses with them, once). It runs inside the open of a
 * database every plugin's tables need, so it reads nothing and turns nothing.
 */
export const upgradeHostTables = (open: IDBOpenDBRequest, from: number) => {
    if (!open.result.objectStoreNames.contains(ROWS)) open.result.createObjectStore(ROWS);
    else if (from < 2) open.transaction!.objectStore(ROWS).clear();
};

// WHAT EACH REMOVER BELOW ANSWERS: `true`, WHAT IT REMOVES COULD NOT BE EMPTIED (said in the console as well, with
// why); `false`, it is gone. None rejects, and each ends: what throws inside the browser's callback (a database of
// the name and version that cannot give its store) is caught there, so that whoever waits for an erasing is answered.

/** The store's rows, of every app, user and network, removed in one transaction. Never rejects. */
const removeRows = (idb: IDBFactory) =>
    new Promise<boolean>((resolve) => {
        const failed = (e: unknown) => {
            console.error("client host: the plugins' tables could not be emptied:", e);
            resolve(true);
        };
        try {
            const open = idb.open(HOST_TABLES_DB, HOST_TABLES_VERSION);
            // Never made: there is nothing to remove, and it is made as the host makes it. At an older version:
            // it is brought to this one as the host brings it.
            open.onupgradeneeded = (event) => upgradeHostTables(open, event.oldVersion);
            open.onerror = () => failed(open.error);
            open.onblocked = () => failed("blocked");
            open.onsuccess = () => {
                const db = open.result;
                // This connection must not hold up the deletion that follows.
                db.onversionchange = () => db.close();
                try {
                    const tx = db.transaction(ROWS, "readwrite");
                    // (Every key: [chain id, user, app, table, the key's bytes].)
                    tx.objectStore(ROWS).clear();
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

/** Forgets which apps' plugins subscribed (subscribed.ts), on every network. Never rejects. */
const removeHabits = (idb: IDBFactory) =>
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
                    // (Every key: [chain id, app].)
                    tx.objectStore(HOST_HABITS_STORE).clear();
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

/** The user's list of outside hosts (outside-store.ts), of every app, user and network. Never rejects. */
const removeOutside = (idb: IDBFactory) =>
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
                    // (Every key: [chain id, user, app, via, host].)
                    tx.objectStore(HOST_OUTSIDE_STORE).clear();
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
 * The log of what this browser sent (signed-rows.ts): every row, every reader and every note not yet a row, of
 * every chain (a note of another chain than the one at this address now waits here for nothing else: signed-rows.ts
 * `foldNoted`). Whoever watches the lines is told (the channel of the database's name), as for the switches below.
 * Never rejects.
 */
const removeSigned = (idb: IDBFactory | undefined) =>
    new Promise<boolean>((resolve) => {
        const failed = (e: unknown) => {
            console.error("client host: the log of what this browser sent could not be emptied:", e);
            resolve(true);
        };
        /** A note that could not be removed: the log is not empty, whatever becomes of its rows. */
        let noteLeft = false;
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
                    tx.objectStore(HOST_SIGNED_STORE).clear();
                    // (Every key: [chain id, account, app].)
                    tx.objectStore(HOST_SIGNED_READERS).clear();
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
 * The user's switches "Background transactions" (background-store.ts), of every app, user and network. Whoever
 * watches the switches is told (the channel of the database's name). Never rejects.
 */
const removeBackground = (idb: IDBFactory) =>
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
                    // (Every key: [chain id, user, app].)
                    tx.objectStore(HOST_BACKGROUND_STORE).clear();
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
 *   WHAT GOES WHEN THE PERSON SIGNS OUT OF THE BROWSER, and where the network at this address is another chain
 *     now (`forgetHostSession`): `identity`, `floors`, `habits`: records of the host's own running and of who was
 *     here.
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

// LOGGING ONE APP OUT REMOVES NOTHING HERE. It does not clear what the app's plugin keeps on this device (the
// user's kept choices survive signing back in). Some of what is kept are GRANTS another app relies on (tokens's
// standing permissions and its read grant, profiles' Permission table). A grant is a row of the plugin that keeps
// it, filed under the chain's id and the account's name, and a host opens the rows of the ONE account its plugins
// are told (deps.ts `makeDeps`; which host a page is on follows who its own app is entered as, frame.ts `enter`):
// IT IS NEVER ANOTHER ACCOUNT'S ROWS. FOR A TRANSACTION a grant is honoured only while the user is signed in to the
// app that keeps it: the check where it is signed (consent.ts, STANDING and JOINED) requires the key store to have
// the granting app entered as the same user, and that is tested (the grant itself is the plugin's row and the
// plugin's decision). FOR A READ IT IS NOT SO. The host starts the plugin of an app that another plugin addresses
// (host.ts `load_plugin`) and reads no session for it, and the broker routes the call inside itself. So a read
// under a kept grant is answered while the ASKING app's page is entered as the account, whether or not the
// granting app still is, from what the granting app's plugin keeps on this device and from the node, which the
// host asks with ONE token for every app (deps.ts `authorized`): the token a frame of the account stated, which is
// the account's from the key store while that frame's page's app is entered as it (frame.ts `tokenOf`; a token the
// node no longer takes is asked of the frames again, remote.ts `serveHost`). An app's own "Log out" therefore
// stops what is SIGNED under its grants and not what is READ under them; the person's sign-out at the dock ends
// the account's session at every app (sign-out.ts) and so ends both, and so does taking the grant back in the
// granting app. NOT BUILT (gofractally/psibase#3707 lists the ways): a check of the granting app's session before
// such a read; a one-app logout that removes that app's rows.

/**
 * THE HOST'S SESSION PART: its records of its own running and of who was here go. Called from "SIGN OUT OF THIS
 * BROWSER", and where the network at this address is another chain now (sign-in/network-record.ts). WHAT THE APPS
 * SAVED ON THE DEVICE STAYS (the plugins' tables, the standing permissions among them): it is filed under the
 * chain's id and the account's name, is there when the account logs in again, and is read on no other chain.
 * Never rejects.
 */
export const forgetHostSession = async (kept: HostKept = browserKept()): Promise<void> => {
    kept.identity();
    kept.floors();
    await kept.habits();
};

/**
 * "ERASE WHAT THIS BROWSER KEPT": what the apps saved on this device, of every account AND OF EVERY CHAIN (so that
 * what was kept under a chain that is no longer at this address can be removed too). First the rows, in one
 * transaction, so that nothing readable remains whatever else happens (the standing permissions are among those
 * rows); then the database itself: every host closes its connection when it is told of the deletion (tables.ts),
 * so the deletion completes at once; it is waited for, for at most two seconds (a connection that does not close,
 * in a tab of an older version, cannot keep the erasing waiting: its rows are already gone). Never rejects.
 * IT ANSWERS WHAT IT COULD NOT EMPTY, by part (`ERASED_PARTS`), in the order they are erased; none: all of it is
 * gone. A part that was left does not stop the ones after it.
 */
export const eraseHostKept = async (kept: HostKept = browserKept()): Promise<ErasedPart[]> => {
    const left: ErasedPart[] = [];
    for (const part of ERASED_PARTS) if ((await kept[part]()) === true) left.push(part);
    await kept.tables();
    return left;
};
