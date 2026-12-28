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
//
// AND UNDER A SECRET THAT IS GONE ONCE ANYBODY SIGNS OUT (gofractally/psibase#3451). The key above lies beside what
// it seals, in one place's storage: nothing a sign-out did elsewhere reached it, and for its ten minutes the handle
// opened it whatever had happened since. So there are TWO LAYERS:
// - INNER: what is kept, sealed under a key made from THE HOLD'S SECRET, 32 random bytes that live in a cookie of the
//   vault's host and nowhere in this storage (../enter/epoch.ts, where the cookie is written, read and removed). The
//   key is made for this handle alone (HKDF-SHA256, the handle in `info`), used and dropped, and the handle is the
//   seal's additional data too.
// - OUTER: the key that cannot be exported, as before, over the inner text.
// EVERY RAISE OF AN ACCOUNT'S EPOCH REMOVES EVERY HOLD'S SECRET (`raiseEpoch`): the two sign-outs, a vault's holder
// locking it, and an app's keys destroyed or a phrase brought in on the vault's own page. What was held before then
// opens in no place, for nobody, and no number written back brings it back.
//
// ONE WAY IN (`standing`), behind `take` and `carried`: a record that is past its time, or does not open (not under
// this handle; its secret gone from the host's cookies, or another), IS REMOVED where it is met, and nothing is given.
// Nothing sweeps by opening: what nobody asks for goes by its time.
//
// CARRIED TO ANOTHER PLACE, IT STAYS SEALED: what leaves this place is the inner text, and the place that keeps it
// puts its own outer layer over the same text. The copy is of the same hold and ends with it.
import { type HoldSecret, holdSecret, newHoldSecret } from "../enter/epoch";
import { guestSecret, publicKeyHex } from "./account-keys";
import type { PasskeyNotes } from "./labels";
import { dbName } from "../place";
import type { Unlocked } from "./passkey";

const DB = "psibase-passkey";
const STORE = "held";
const KEEP_MS = 10 * 60 * 1000;
const HANDLE = /^[0-9a-f]{48}$/;

export interface Held {
    key: CryptoKey;
    iv: Uint8Array;
    /** The outer layer, over the inner text. */
    data: ArrayBuffer;
    until: number;
    /** Which of the host's hold secrets the inner text is sealed under: its cookie's id (../enter/epoch.ts). Not secret. */
    secret: string;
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
/** What the inner layer is bound to: the handle, under a label of this layer's own. The key's `info` and the seal's additional data. */
const innerBound = (handle: string) => new TextEncoder().encode(`psibase/vault/held-root/inner/v1\n${handle}`);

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

// ------------------------------------------------------------------------------------------------ the two layers

/** The inner layer's key: from the hold's secret, for this handle alone. It cannot be exported, and is dropped by whoever asked for it. */
const innerKey = async (secret: Uint8Array, handle: string): Promise<CryptoKey> =>
    crypto.subtle.deriveKey(
        { name: "HKDF", hash: "SHA-256", salt: new Uint8Array(0), info: innerBound(handle) },
        await crypto.subtle.importKey("raw", secret as BufferSource, "HKDF", false, ["deriveKey"]),
        { name: "AES-GCM", length: 256 },
        false,
        ["encrypt", "decrypt"],
    );

/** THE INNER TEXT: `plain` sealed under the hold's secret for `handle` (12 bytes of iv, then the sealed bytes). */
const sealInner = async (plain: Uint8Array, secret: Uint8Array, handle: string): Promise<Uint8Array> => {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: innerBound(handle) }, await innerKey(secret, handle), plain as BufferSource));
    const inner = new Uint8Array(iv.length + sealed.length);
    inner.set(iv);
    inner.set(sealed, iv.length);
    return inner;
};

/** What the inner text holds, opened with the hold's secret for `handle`; nothing where it is not that secret, that handle or that text. */
const openInner = async (inner: Uint8Array, secret: Uint8Array, handle: string): Promise<Uint8Array | undefined> => {
    try {
        return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: inner.slice(0, 12), additionalData: innerBound(handle) }, await innerKey(secret, handle), inner.slice(12)));
    } catch {
        return undefined;
    }
};

/** THE OUTER LAYER over an inner text, with a key of this place's own that cannot be exported: the record as it is put away. */
const sealOuter = async (inner: Uint8Array, handle: string, until: number, secret: string): Promise<Held> => {
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: bound(handle) }, key, inner as BufferSource);
    return { key, iv, data, until, secret };
};

/** The inner text of `held`, where it was put away under `handle`; nothing if it is not that. */
const openOuter = async (held: Held, handle: string): Promise<Uint8Array | undefined> => {
    try {
        return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: new Uint8Array(held.iv), additionalData: bound(handle) }, held.key, held.data));
    } catch {
        return undefined;
    }
};

/** Whether `read` is what `hold` keeps of a passkey's use. */
const isPayload = (read: Partial<Payload>): read is Payload =>
    typeof read.root === "string" && /^[0-9a-f]{128}$/.test(read.root) && typeof read.chainId === "string" && typeof read.credentialId === "string";

/** What was kept, from its opened bytes. */
const keptOf = (plain: Uint8Array, until: number): Kept => {
    const { root: rootHex, chainId: chainHex, byKey, ...facts } = JSON.parse(new TextDecoder().decode(plain)) as Payload;
    const root = unhex(rootHex);
    const chainId = unhex(chainHex);
    const secret = guestSecret(chainId, root);
    return {
        chainId,
        root,
        guest: { publicKey: publicKeyHex(secret), secret },
        credentialId: facts.credentialId,
        // (Said only where the sealed payload says it: read in one place, ops.ts `openedByKey`.)
        ...(byKey === true ? { byKey: true as const } : {}),
        userId: facts.userId,
        notes: facts.notes,
        notesWritten: facts.notesWritten,
        facts,
        heldSince: until - KEEP_MS,
        wipe: () => {
            root.fill(0);
            secret.fill(0);
        },
    };
};

/** Both layers of `held` opened, under `handle` and with the hold's `secret`: its inner text, and what that holds. Nothing if either does not open. */
const openLayers = async (held: Held, handle: string, secret: Uint8Array): Promise<{ inner: Uint8Array; kept: Kept } | undefined> => {
    const inner = await openOuter(held, handle);
    const plain = inner && (await openInner(inner, secret, handle));
    if (!inner || !plain) return undefined;
    try {
        return { inner, kept: keptOf(plain, held.until) };
    } catch {
        return undefined;
    } finally {
        plain.fill(0);
    }
};

/**
 * What is kept of `unlocked` under `handle`, sealed under the hold's `secret` and put in a record that names it (no
 * storage is touched: `hold` puts it away). The root and the chain's id go in whole: whatever is worked out later from
 * what is kept is what the passkey itself gives.
 */
export const sealHeld = async (unlocked: Unlocked, facts: Omit<Facts, "credentialId" | "userId" | "notes" | "notesWritten">, handle: string, until: number, secret: HoldSecret): Promise<Held> => {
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
    const plain = new TextEncoder().encode(JSON.stringify(payload));
    try {
        return await sealOuter(await sealInner(plain, secret.value, handle), handle, until, secret.id);
    } finally {
        plain.fill(0);
    }
};

/** What `held` keeps, opened under the handle it was sealed for and with its hold's secret; nothing if it is not both. */
export const openHeld = async (held: Held, handle: string, secret: Uint8Array): Promise<Kept | undefined> => (await openLayers(held, handle, secret))?.kept;

/** Keeps what `unlocked` holds; the handle is what it is asked for by. Fails, with nothing kept, where the browser did not keep the hold's secret. */
export const hold = async (unlocked: Unlocked, facts: Omit<Facts, "credentialId" | "userId" | "notes" | "notesWritten"> = {}): Promise<string> => {
    await sweep().catch(() => undefined);
    const handle = hex(crypto.getRandomValues(new Uint8Array(24)));
    // (A secret of this hold's own, written to the host's cookies now and never again: ../enter/epoch.ts.)
    const secret = newHoldSecret();
    try {
        const held = await sealHeld(unlocked, facts, handle, Date.now() + KEEP_MS, secret);
        await run("readwrite", (s) => s.put(held, handle));
    } finally {
        secret.value.fill(0);
    }
    return handle;
};

/** What is held under `handle` in this place is given up. THE HOLD'S SECRET STAYS: a copy of the same hold in another place lives on it. */
export const release = async (handle: string): Promise<void> => {
    try {
        await run("readwrite", (s) => s.delete(handle));
    } catch {
        // Nothing was kept, or this browser has no such storage.
    }
};

/**
 * THE ONE WAY TO WHAT IS KEPT UNDER `handle`: the record, its inner text still sealed, and what it opens to. Nothing
 * where no record is there. NOTHING, AND THE RECORD REMOVED, where it is past its time, was not put away under this
 * handle, or does not open with the secret its record names as this document reads it now (gone, or another).
 */
const standing = async (handle: unknown): Promise<{ held: Held; inner: Uint8Array; kept: Kept } | undefined> => {
    if (typeof handle !== "string" || !HANDLE.test(handle)) return undefined;
    let held: Held | undefined;
    try {
        held = await run<Held | undefined>("readonly", (s) => s.get(handle));
    } catch {
        return undefined;
    }
    if (!held) return undefined;
    const secret = Date.now() < held.until ? holdSecret(held.secret) : undefined;
    const opened = secret && (await openLayers(held, handle, secret));
    secret?.fill(0);
    if (!opened) {
        await release(handle);
        return undefined;
    }
    return { held, ...opened };
};

/** What is kept under `handle`: use it and wipe it. Nothing if it is gone, past its time, or from before anybody signed out. */
export const take = async (handle: string): Promise<Kept | undefined> => (await standing(handle))?.kept;

// ------------------------------------------------ carried to another place
//
// In a browser that keeps this origin's storage apart under each site, what
// the vault's passkey page holds is not what the frame under Supervisor's
// sign-in page finds. It is carried there sealed to that frame's own
// one-time key (enter/transport.ts), under the same handle and with the
// same end.
//
// WHAT IS CARRIED IS THE INNER TEXT, STILL SEALED under the hold's secret, with its time and the id of that secret
// in front of it. It is never outside that seal between `hold` and a take: a sign-out that lands while it is on its
// way ends it as it ends the record it was read from.

/** What is kept under `handle`, as bytes for the vault's own frame elsewhere: its time, its secret's id, and its inner text unopened. The caller seals them to that frame. */
export const carried = async (handle: string): Promise<Uint8Array | undefined> => {
    const found = await standing(handle);
    if (!found) return undefined;
    // (It was opened to know that it stands. What it opened to is not what is handed on.)
    found.kept.wipe();
    const head = new TextEncoder().encode(`${found.held.until}\n${found.held.secret}\n`);
    const out = new Uint8Array(head.length + found.inner.length);
    out.set(head);
    out.set(found.inner, head.length);
    return out;
};

/**
 * Keeps here, under `handle`, what `carried` gave elsewhere: until the same time, and no longer than this place's own
 * limit. THE SAME INNER TEXT under an outer layer of this place: no secret is made for the copy, and it ends with the
 * hold it is of. KEPT ONLY WHERE IT OPENS HERE, NOW, with the secret it names, to what a passkey unlocked: a place
 * that cannot read that secret, or reads it after it is gone, keeps nothing and says so.
 */
export const keepCarried = async (handle: string, bytes: Uint8Array): Promise<void> => {
    if (!HANDLE.test(handle)) throw new Error("not a handle");
    const first = bytes.indexOf(10);
    const until = Math.min(Number(new TextDecoder().decode(bytes.slice(0, first))), Date.now() + KEEP_MS);
    if (first < 1 || !Number.isFinite(until) || !(Date.now() < until)) throw new Error("what the passkey unlocked is past its time");
    const second = bytes.indexOf(10, first + 1);
    const id = second < 0 ? undefined : new TextDecoder().decode(bytes.slice(first + 1, second));
    const inner = bytes.slice(second + 1);
    const secret = holdSecret(id);
    const plain = secret && (await openInner(inner, secret, handle));
    secret?.fill(0);
    if (!plain) throw new Error("what the passkey unlocked is not held any more");
    // (It is what `hold` keeps: checked to be that before it is kept.)
    try {
        if (!isPayload(JSON.parse(new TextDecoder().decode(plain)) as Partial<Payload>)) throw new Error("not what a passkey unlocked");
    } finally {
        plain.fill(0);
    }
    await sweep().catch(() => undefined);
    const held = await sealOuter(inner, handle, until, id!);
    await run("readwrite", (s) => s.put(held, handle));
};
