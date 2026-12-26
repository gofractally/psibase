// Credential ciphertext lives only on the Vault origin. Web Locks serializes
// read -> open -> budget charge -> reseal across the worker in every tab and
// the confirmation sheet. It spans crypto operations outside an IDB turn.
import { dbName } from "../place";
import type { RecordRow } from "./access";

export interface Shelf {
    byName(id: string): Promise<RecordRow | undefined>;
    byTicket(ticket: string): Promise<RecordRow | undefined>;
    put(row: RecordRow): Promise<void>;
    remove(id: string): Promise<void>;
}

const database = "psibase-vault-http-v1";
const records = "credentials";

function open(name: string): Promise<IDBDatabase> {
    return new Promise((resolve, reject) => {
        const req = indexedDB.open(name, 1);
        req.onupgradeneeded = () => {
            req.result.createObjectStore(records, { keyPath: "id" }).createIndex("ticket", "ticket", { unique: true });
        };
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(new Error("Vault storage could not open."));
    });
}

export const stored = async <T>(f: (shelf: Shelf) => Promise<T>): Promise<T> => {
    const name = dbName(database);
    return await navigator.locks.request(name, async () => {
        const db = await open(name);
        function tx<T>(mode: IDBTransactionMode, op: (store: IDBObjectStore) => IDBRequest<T>) {
            return new Promise<T>((resolve, reject) => {
                const current = db.transaction(records, mode);
                const req = op(current.objectStore(records));
                current.oncomplete = () => resolve(req.result);
                current.onabort = () => reject(new Error("Vault could not access the credential."));
            });
        }
        try {
            return await f({
                byName: (id) => tx("readonly", (s) => s.get(id)),
                byTicket: (ticket) => tx("readonly", (s) => s.index("ticket").get(ticket)),
                put: async (row) => {
                    await tx("readwrite", (s) => s.put(row));
                },
                remove: async (id) => {
                    await tx("readwrite", (s) => s.delete(id));
                },
            });
        } finally {
            db.close();
        }
    });
};
