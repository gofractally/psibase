// Everything the host of client plugins keeps AT REST in this browser, by
// name, and the one function that removes all of it. This file imports
// nothing, so that the sign-in pages can call `clearHostState()` from
// "sign out of this browser", from a change of the network's chain id and
// from logging one app out, without loading the host.
//
// WHAT IS KEPT (on the supervisor's origin):
//   - `HOST_TABLES_DB` (IndexedDB): the client plugins' persistent tables.
//     A row's key is [chain id, user, app, table, key]. They hold what a
//     plugin chose to keep on the device (which apps the user let read a
//     profile, tokens the user watches, requests waiting for a decision).
//     No credential, no token and no key is in them: a plugin is never
//     given one.
//   - Nothing else. No token is kept at rest in any form: the host reads
//     it from the legacy store each time it starts and holds it in memory.
//     `HOST_IDENTITY_KEY` names a localStorage item an earlier form of the
//     host wrote; it is removed here and when the host loads.
// The host writes no cookie, no sessionStorage and no cache entry. (A table
// BOUND to another store, tables.ts, is that store's and is not touched.)

export const HOST_IDENTITY_KEY = "psibase.client-host.identity.v1";
export const HOST_TABLES_DB = "psibase-client-plugin-tables";

const ROWS = "rows";

/**
 * With no argument: removes everything the host keeps for this browser
 * (sign-out of the browser; a change of the network's chain id).
 * With an app: removes only what is kept for that app, its tables' rows of
 * every user and network (sign-out of one account in one app).
 * Resolves when it is gone; never rejects (what cannot be removed is
 * reported to the console).
 */
export const clearHostState = async (app?: string): Promise<void> => {
    try {
        globalThis.localStorage?.removeItem(HOST_IDENTITY_KEY);
    } catch (e) {
        console.error("client host: an old record could not be removed:", e);
    }
    const idb = globalThis.indexedDB;
    if (!idb) return;
    if (app === undefined)
        return new Promise<void>((resolve) => {
            try {
                const request = idb.deleteDatabase(HOST_TABLES_DB);
                request.onsuccess = request.onerror = request.onblocked = () => resolve();
            } catch (e) {
                console.error("client host: the plugins' tables could not be removed:", e);
                resolve();
            }
        });
    return new Promise<void>((resolve) => {
        const failed = (e: unknown) => {
            console.error(`client host: ${app}'s tables could not be removed:`, e);
            resolve();
        };
        try {
            const open = idb.open(HOST_TABLES_DB, 1);
            // Never made: there is nothing to remove, and it is made as the host makes it.
            open.onupgradeneeded = () => open.result.createObjectStore(ROWS);
            open.onerror = () => failed(open.error);
            open.onsuccess = () => {
                const db = open.result;
                const tx = db.transaction(ROWS, "readwrite");
                const cursor = tx.objectStore(ROWS).openKeyCursor();
                cursor.onsuccess = () => {
                    const at = cursor.result;
                    if (!at) return;
                    // [chain id, user, app, table, key]
                    if (Array.isArray(at.key) && at.key[2] === app) tx.objectStore(ROWS).delete(at.key);
                    at.continue();
                };
                tx.oncomplete = () => {
                    db.close();
                    resolve();
                };
                tx.onerror = tx.onabort = () => {
                    db.close();
                    failed(tx.error);
                };
            };
        } catch (e) {
            failed(e);
        }
    });
};
