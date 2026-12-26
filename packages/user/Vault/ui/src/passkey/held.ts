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
// - until it is released (the action it was for is finished), until an
//   account is signed out of this browser (`releaseAll`: every hold kept
//   here ends then), and in any case no longer than ten minutes: what is
//   past its time is removed whenever anything here is used.
import { guestSecret, publicKeyHex } from "./account-keys";
import type { PasskeyNotes } from "./labels";
import { dbName } from "../place";
import type { Unlocked } from "./passkey";

const DB = "psibase-passkey";
const STORE = "held";
const KEEP_MS = 10 * 60 * 1000;

export interface Held {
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
    /**
     * What was given was the account's secret key, typed, and no passkey (passkey.ts `Unlocked.byKey`): kept with the
     * root, which cannot say it. Not a fact a caller gives (`Facts`): it is what `unlockWith` said.
     */
    byKey?: true;
}

const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const unhex = (s: string) => Uint8Array.from(s.match(/../g) ?? [], (x) => parseInt(x, 16));

const open = (): Promise<IDBDatabase> =>
    new Promise((resolve, reject) => {
        const req = indexedDB.open(dbName(DB), 1);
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

type Kept = Unlocked & { facts: Facts; /** When the passkey was used, at the latest. */ heldSince: number };

/**
 * What is kept of `unlocked` under `handle`, sealed (no storage is touched: `hold` puts it away). The root and the
 * chain's id go in whole: whatever is worked out later from what is kept is what the passkey itself gives.
 */
export const sealHeld = async (unlocked: Unlocked, facts: Omit<Facts, "credentialId" | "userId" | "notes" | "notesWritten">, handle: string, until: number): Promise<Held> => {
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
        ...(unlocked.byKey === true ? { byKey: true as const } : {}),
    };
    const data = await crypto.subtle.encrypt(
        { name: "AES-GCM", iv, additionalData: bound(handle) },
        key,
        new TextEncoder().encode(JSON.stringify(payload)),
    );
    return { key, iv, data, until };
};

/** What `held` keeps, opened under the handle it was sealed for; nothing if it is not that. */
export const openHeld = async (held: Held, handle: string): Promise<Kept | undefined> => {
    try {
        const plain = await crypto.subtle.decrypt(
            { name: "AES-GCM", iv: new Uint8Array(held.iv), additionalData: bound(handle) },
            held.key,
            held.data,
        );
        const { root: rootHex, chainId: chainHex, byKey, ...facts } = JSON.parse(new TextDecoder().decode(plain)) as Payload;
        const root = unhex(rootHex);
        const chainId = unhex(chainHex);
        const secret = guestSecret(chainId, root);
        return {
            chainId,
            root,
            guest: { publicKey: publicKeyHex(secret), secret },
            credentialId: facts.credentialId,
            ...(byKey === true ? { byKey: true as const } : {}),
            userId: facts.userId,
            notes: facts.notes,
            notesWritten: facts.notesWritten,
            facts,
            heldSince: held.until - KEEP_MS,
            wipe: () => {
                root.fill(0);
                secret.fill(0);
            },
        };
    } catch {
        return undefined;
    }
};

/** Keeps what `unlocked` holds; the handle is what it is asked for by. */
export const hold = async (unlocked: Unlocked, facts: Omit<Facts, "credentialId" | "userId" | "notes" | "notesWritten"> = {}): Promise<string> => {
    await sweep().catch(() => undefined);
    const handle = hex(crypto.getRandomValues(new Uint8Array(24)));
    const held = await sealHeld(unlocked, facts, handle, Date.now() + KEEP_MS);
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

/**
 * Ends every hold kept here, whoever's: an account was signed out of this browser (keystore.ts `signOutAccount`).
 * A root is a passkey's and not one account's (the same root makes the keys of every account of that passkey), so no
 * hold can be told to be only another account's: all go, and the passkey, used again, is what brings a root back.
 * Rejects where they could not be removed.
 */
export const releaseAll = async (): Promise<void> => {
    await run("readwrite", (s) => s.clear());
};

/** What is kept under `handle`: use it and wipe it. Nothing if it is gone or past its time. */
export const take = async (handle: string): Promise<Kept | undefined> => {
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
    return openHeld(held, handle);
};

// ------------------------------------------------ carried to another place
//
// In a browser that keeps this origin's storage apart under each site, what
// the vault's passkey page holds is not what the frame under Supervisor's
// sign-in page finds. It is carried there sealed to that frame's own
// one-time key (enter/transport.ts), under the same handle and with the
// same end.

/** What is kept under `handle`, as bytes for the vault's own frame elsewhere. The caller seals them and wipes them. */
export const carried = async (handle: string): Promise<Uint8Array | undefined> => {
    let held: Held | undefined;
    try {
        held = await run<Held | undefined>("readonly", (s) => s.get(handle));
    } catch {
        return undefined;
    }
    if (!held || !(Date.now() < held.until)) return undefined;
    const plain = new Uint8Array(
        await crypto.subtle.decrypt({ name: "AES-GCM", iv: new Uint8Array(held.iv), additionalData: bound(handle) }, held.key, held.data),
    );
    const until = new TextEncoder().encode(`${held.until}\n`);
    const out = new Uint8Array(until.length + plain.length);
    out.set(until);
    out.set(plain, until.length);
    plain.fill(0);
    return out;
};

/** Keeps here, under `handle`, what `carried` gave elsewhere: until the same time, and no longer than this place's own limit. */
export const keepCarried = async (handle: string, bytes: Uint8Array): Promise<void> => {
    if (!/^[0-9a-f]{48}$/.test(handle)) throw new Error("not a handle");
    const split = bytes.indexOf(10);
    const until = Math.min(Number(new TextDecoder().decode(bytes.slice(0, split))), Date.now() + KEEP_MS);
    if (split < 1 || !Number.isFinite(until) || !(Date.now() < until)) throw new Error("what the passkey unlocked is past its time");
    const payload = bytes.slice(split + 1);
    // (It is what `hold` keeps: checked to be that before it is kept.)
    const read = JSON.parse(new TextDecoder().decode(payload)) as Partial<Payload>;
    if (typeof read.root !== "string" || !/^[0-9a-f]{128}$/.test(read.root) || typeof read.chainId !== "string" || typeof read.credentialId !== "string")
        throw new Error("not what a passkey unlocked");
    await sweep().catch(() => undefined);
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: bound(handle) }, key, payload as BufferSource);
    payload.fill(0);
    await run("readwrite", (s) => s.put({ key, iv, data, until } satisfies Held, handle));
};
