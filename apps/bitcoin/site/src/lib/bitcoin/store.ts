// Where BDK's record of a wallet is kept between visits, so that opening
// the wallet again starts from what was already found instead of asking for
// everything anew. It holds public data only: the public descriptors, the
// wallet's transactions, and the blocks they are in.

export interface WalletStore {
    get(key: string): Promise<string | undefined>;
    set(key: string, value: string): Promise<void>;
}

export const memoryStore = (): WalletStore => {
    const kept = new Map<string, string>();
    return {
        get: async (key) => kept.get(key),
        set: async (key, value) => void kept.set(key, value),
    };
};

const DB = "btcwallet-bdk";
const TABLE = "wallets";

const open = (): Promise<IDBDatabase> =>
    new Promise((resolve, reject) => {
        const request = indexedDB.open(DB, 1);
        request.onupgradeneeded = () => request.result.createObjectStore(TABLE);
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
        request.onblocked = () => reject(new Error("The wallet's storage is busy."));
    });

/**
 * The browser's IndexedDB (a record can be far larger than localStorage
 * allows). Where there is none, or it refuses, nothing is kept and the
 * wallet is found again on every visit.
 */
export const browserStore = (): WalletStore => {
    let db: Promise<IDBDatabase> | undefined;
    const run = async <T>(
        mode: IDBTransactionMode,
        op: (table: IDBObjectStore) => IDBRequest<T>,
    ): Promise<T> => {
        const tx = (await (db ??= open())).transaction(TABLE, mode);
        return new Promise<T>((resolve, reject) => {
            const request = op(tx.objectStore(TABLE));
            tx.oncomplete = () => resolve(request.result);
            tx.onerror = () => reject(tx.error);
            tx.onabort = () => reject(tx.error);
        });
    };
    return {
        async get(key) {
            try {
                const value = await run("readonly", (t) => t.get(key));
                return typeof value === "string" ? value : undefined;
            } catch {
                db = undefined;
                return undefined;
            }
        },
        async set(key, value) {
            try {
                await run("readwrite", (t) => t.put(value, key));
            } catch {
                // Not kept; the next visit asks the servers again.
                db = undefined;
            }
        },
    };
};
