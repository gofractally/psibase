// What a passkey unlocked, kept on the vault's origin between pages
// (gofractally/psibase#2334, section 8).
//
// THIS IS THE STATED EXCEPTION to the rule that the root exists only for
// the moment after a passkey prompt (gofractally/psibase#2275, section 4;
// the project owner's decision of 2026-11-27). Signing in takes several
// pages (the passkey is used on this origin, the account is chosen or made
// on Supervisor's, a provider is visited in between), and each would
// otherwise ask for the passkey again.
//
// What is kept, where and for how long:
// - the root and the facts about the passkey that came with it;
// - encrypted with an AES-GCM key made here that cannot be exported
//   (`extractable: false`), so script on this origin can use it and never
//   read it; the key and the ciphertext sit in this origin's IndexedDB;
// - under a random handle, which is all that Supervisor's page is given;
// - until it is released (the action it was for is finished, the visitor
//   signs out), and in any case no longer than ten minutes: what is past
//   its time is removed whenever anything here is used.
import { guestSecret, publicKeyHex } from "./account-keys";
import type { PasskeyNotes } from "./labels";
import type { Unlocked } from "./passkey";

const DB = "psibase-passkey";
const STORE = "held";
const KEEP_MS = 10 * 60 * 1000;

interface Held {
    key: CryptoKey;
    iv: Uint8Array;
    data: ArrayBuffer;
    until: number;
}

/** What comes with the root; none of it secret. */
export interface Facts {
    credentialId: string;
    userId?: string;
    notes?: PasskeyNotes;
    notesWritten?: boolean;
    passwordUsed?: boolean;
    /** The account the passkey was just made for. */
    made?: string;
}

interface Payload extends Facts {
    root: string;
    chainId: string;
}

const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const unhex = (s: string) => Uint8Array.from(s.match(/../g) ?? [], (x) => parseInt(x, 16));

const open = (): Promise<IDBDatabase> =>
    new Promise((resolve, reject) => {
        const req = indexedDB.open(DB, 1);
        req.onupgradeneeded = () => req.result.createObjectStore(STORE);
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
    });

const run = async <T>(mode: IDBTransactionMode, op: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> => {
    const db = await open();
    try {
        return await new Promise<T>((resolve, reject) => {
            const tx = db.transaction(STORE, mode);
            const req = op(tx.objectStore(STORE));
            tx.oncomplete = () => resolve(req.result);
            tx.onerror = () => reject(tx.error);
            tx.onabort = () => reject(tx.error);
        });
    } finally {
        db.close();
    }
};

const bound = (handle: string) => new TextEncoder().encode(`psibase/vault/held-root/v1\n${handle}`);

/** Removes what is past its time. */
const sweep = async () => {
    const db = await open();
    try {
        await new Promise<void>((resolve, reject) => {
            const tx = db.transaction(STORE, "readwrite");
            const cursor = tx.objectStore(STORE).openCursor();
            cursor.onsuccess = () => {
                const at = cursor.result;
                if (!at) return;
                if (!(Date.now() < (at.value as Held).until)) at.delete();
                at.continue();
            };
            tx.oncomplete = () => resolve();
            tx.onerror = () => reject(tx.error);
        });
    } finally {
        db.close();
    }
};

/** Keeps what `unlocked` holds; the handle is what it is asked for by. */
export const hold = async (unlocked: Unlocked, facts: Omit<Facts, "credentialId" | "userId" | "notes" | "notesWritten"> = {}): Promise<string> => {
    await sweep().catch(() => undefined);
    const handle = hex(crypto.getRandomValues(new Uint8Array(24)));
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const payload: Payload = {
        root: hex(unlocked.root),
        chainId: hex(unlocked.chainId),
        credentialId: unlocked.credentialId,
        userId: unlocked.userId,
        notes: unlocked.notes,
        notesWritten: unlocked.notesWritten,
        ...facts,
    };
    const data = await crypto.subtle.encrypt(
        { name: "AES-GCM", iv, additionalData: bound(handle) },
        key,
        new TextEncoder().encode(JSON.stringify(payload)),
    );
    const held: Held = { key, iv, data, until: Date.now() + KEEP_MS };
    await run("readwrite", (s) => s.put(held, handle));
    return handle;
};

export const release = async (handle: string): Promise<void> => {
    try {
        await run("readwrite", (s) => s.delete(handle));
    } catch {
        // Nothing was kept, or this browser has no such storage.
    }
};

/** What is kept under `handle`: use it and wipe it. Nothing if it is gone or past its time. */
export const take = async (handle: string): Promise<(Unlocked & { facts: Facts }) | undefined> => {
    if (typeof handle !== "string" || !/^[0-9a-f]{48}$/.test(handle)) return undefined;
    let held: Held | undefined;
    try {
        held = await run<Held | undefined>("readonly", (s) => s.get(handle));
    } catch {
        return undefined;
    }
    if (!held) return undefined;
    if (!(Date.now() < held.until)) {
        await release(handle);
        return undefined;
    }
    try {
        const plain = await crypto.subtle.decrypt(
            { name: "AES-GCM", iv: new Uint8Array(held.iv), additionalData: bound(handle) },
            held.key,
            held.data,
        );
        const { root: rootHex, chainId: chainHex, ...facts } = JSON.parse(new TextDecoder().decode(plain)) as Payload;
        const root = unhex(rootHex);
        const chainId = unhex(chainHex);
        const secret = guestSecret(chainId, root);
        return {
            chainId,
            root,
            guest: { publicKey: publicKeyHex(secret), secret },
            credentialId: facts.credentialId,
            userId: facts.userId,
            notes: facts.notes,
            notesWritten: facts.notesWritten,
            facts,
            wipe: () => {
                root.fill(0);
                secret.fill(0);
            },
        };
    } catch {
        return undefined;
    }
};
