// What the vault keeps in this browser, on its own origin (gofractally/
// psibase#2334, sections 7 and 8).
//
// Per account and network there are two things:
//
// - the header: one wrapper of V per passkey (V encrypted under that
//   passkey's wrap key). Not secret; useless without the passkey. The wrap
//   key is made from the account's passkey where that passkey is used,
//   which is on this origin too (passkey/).
// - the cache: V itself, encrypted under an AES-GCM key that the browser
//   will not export, so that a page load does not ask for the passkey. It
//   has NO END IN TIME (decided 3 December, gofractally/psibase#2334): the
//   passkey is asked for when the account is first signed in to the vault on
//   a browser, and after that the vault stays usable until the account is
//   signed out here (`signedOut`: the cache goes, and the passkey is what
//   makes V again) or its holder locks the vault (`lock`). What that gives
//   up:
//   someone with the unlocked device can use it at any later time, not only
//   within some hours of the passkey's last use. What hands a secret OUT of
//   the vault (a recovery phrase, the backup file, the signing key, a
//   terminal's sign-in, destroying keys) asks for the passkey anew each
//   time (`markProved` / `takeProved`).
//
// Both are in this origin's IndexedDB. Script on any other origin,
// Supervisor's included, cannot read either.
//
// SINCE 2026-12-10 V COMES FROM THE PASSKEY (README, "V comes from the
// passkey"): a vault made by the passkey has the same V on every device
// that has it, and needs no copy anywhere. NOT BUILT: the wrapper kept with
// the account's passkeys for a SECOND passkey of the account (see
// `nodeCopy`, below), and secrets stored for apps. A vault from before, and
// what cannot be derived (the state), exist in the browser they were made
// in and in the backup files their owner saved.

import { dbName, here } from "./place";

const DB = "psibase-vault";
const STORE = "vaults";

/** The id of the mark the vault's own pages leave (place.ts). */
const OWN_PAGE = "own-page";

export interface Wrapper {
    credentialId: Uint8Array;
    nonce: Uint8Array;
    /** AES-256-GCM(wrap key, V), with the vault's id as additional data. */
    wrapped: Uint8Array;
}

interface Cache {
    key: CryptoKey;
    iv: Uint8Array;
    data: ArrayBuffer;
}

export interface VaultRecord {
    /** `${chainId hex}:${account}` */
    id: string;
    revision: number;
    wrappers: Wrapper[];
    /**
     * What cannot be derived, encrypted under the state key (which comes
     * from V): AES-256-GCM(state key, nonce, JSON), with the vault's id as
     * additional data. Absent while there is nothing to keep.
     */
    state?: { nonce: Uint8Array; data: Uint8Array };
    cache?: Cache;
    /**
     * Until when the account's passkey counts as just used: set when
     * the passkey was used for the vault's own page (passkey/page.ts),
     * and spent by the one action that asked for it.
     */
    proved?: number;
    /**
     * Made when a passkey was made for a NEW account, before the account
     * exists: nothing can have been kept in it yet. If that sign-up is
     * given up and the name is asked for again with a new passkey, this
     * vault is made anew for that passkey. The mark goes the first time the
     * vault is opened for the account once it exists (`confirm`); a vault
     * without the mark is never replaced.
     */
    provisional?: boolean;
    /**
     * V IS P, the vault secret from the passkey (derive.ts): a vault made
     * since 2026-12-10 by the passkey itself. Absent: V was made at random
     * in a browser (before then), or came from a backup file.
     */
    rooted?: boolean;
    /**
     * P, IN A VAULT WHOSE V IS NOT P: AES-256-GCM(K(V, 7), nonce, P), with
     * the vault's id as additional data. Kept the first time the passkey is
     * used here after 2026-12-10 and never replaced (a later passkey of the
     * account has another P; the first one's stands). Absent in such a vault:
     * the passkey has not been used here since, and nothing that comes from
     * P (the settings key) can be made yet.
     */
    portable?: { nonce: Uint8Array; data: Uint8Array };
    /**
     * When the vault was last locked by its holder. What a passkey unlocked
     * BEFORE then does not open it again (enter/page.ts): the lock asks for
     * the passkey anew.
     */
    lockedAt?: number;
    /**
     * WHAT LAST OPENED THIS VAULT WAS NO PASSKEY: the account's secret key was typed in a passkey's place, and the id
     * its wrapper is kept under only stands in for a passkey's (passkey/secret-key.ts). Kept in the clear, as the id
     * is; it opens nothing, and says only which question the vault's pages ask first while the vault is locked: the
     * key, with no passkey named to the device (gofractally/psibase#3314). Absent: a passkey, or a vault from before
     * this was kept, which is asked for a passkey as ever. One writer (`noteOpenedBy`), one reader (`opensByKey`).
     */
    byKey?: true;
}

/** The mark of a vault that is opened with its account's secret key: read here and nowhere else. */
export const opensByKey = (record: Pick<VaultRecord, "byKey"> | undefined): boolean => record?.byKey === true;

/** What the encrypted state holds. */
export interface Contents {
    /** BIP39 phrases brought in from outside, by `${service}\n${name}`. */
    imported: Record<string, string>;
    /** The 32 bytes each erasable sub-seed depends on (hex), by `${service}\n${name}`. */
    erasable?: Record<string, string>;
}

export const vaultId = (chainIdHex: string, account: string) => `${chainIdHex}:${account}`;

const open = (): Promise<IDBDatabase> =>
    new Promise((resolve, reject) => {
        const req = indexedDB.open(dbName(DB), 1);
        req.onupgradeneeded = () => req.result.createObjectStore(STORE, { keyPath: "id" });
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
    });

let marked: Promise<unknown> | undefined;
/**
 * The vault's own page leaves its mark in the vault's storage: a frame that
 * finds it is looking at that same storage (place.ts). Called by every page
 * of the vault that is opened as a page; a frame never writes it.
 */
export const markOwnPage = (): Promise<unknown> => {
    if (!here().own) return Promise.resolve();
    return (marked ??= run("readwrite", (s) => s.put({ id: OWN_PAGE, at: Date.now() })).catch(() => undefined));
};
/** Whether what is stored here is the vault's own page's storage: for a frame, whether it is shared with it. */
export const seesOwnPage = async (): Promise<boolean> => {
    if (here().own) return true;
    try {
        return (await run<unknown>("readonly", (s) => s.get(OWN_PAGE))) !== undefined;
    } catch {
        return false;
    }
};

const run = async <T>(mode: IDBTransactionMode, fn: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> => {
    const db = await open();
    try {
        return await new Promise<T>((resolve, reject) => {
            const tx = db.transaction(STORE, mode);
            const req = fn(tx.objectStore(STORE));
            tx.oncomplete = () => resolve(req.result);
            tx.onerror = () => reject(tx.error);
            tx.onabort = () => reject(tx.error);
        });
    } finally {
        db.close();
    }
};

export const load = (id: string) =>
    run<VaultRecord | undefined>("readonly", (s) => s.get(id));
const save = (record: VaultRecord) => run("readwrite", (s) => s.put(record));

// Other things this origin keeps beside the vaults, each under an id of
// its own kind (the key store's records: keystore.ts).
export const getRecord = <T>(id: string) => run<T | undefined>("readonly", (s) => s.get(id));
export const putRecord = <T extends { id: string }>(record: T) => run("readwrite", (s) => s.put(record));
/** Keeps `record` unless one of its id is there already; says whether it was kept. */
export const addRecord = <T extends { id: string }>(record: T) =>
    run("readwrite", (s) => s.add(record)).then(
        () => true,
        () => false,
    );
export const deleteRecord = (id: string) => run("readwrite", (s) => s.delete(id));
/** The ids of everything kept whose id starts with `prefix`. */
export const idsWith = async (prefix: string) =>
    (await run<IDBValidKey[]>("readonly", (s) => s.getAllKeys())).map(String).filter((id) => id.startsWith(prefix));

const aad = (id: string) => new TextEncoder().encode(`psibase/vault/v1\n${id}`);
const aes = (raw: Uint8Array, usage: KeyUsage[]) =>
    crypto.subtle.importKey("raw", raw as BufferSource, "AES-GCM", false, usage);

/** V under one passkey's wrap key. */
export const wrap = async (id: string, wrapKey: Uint8Array, credentialId: Uint8Array, v: Uint8Array): Promise<Wrapper> => {
    const nonce = crypto.getRandomValues(new Uint8Array(12));
    const wrapped = await crypto.subtle.encrypt(
        { name: "AES-GCM", iv: nonce, additionalData: aad(id) },
        await aes(wrapKey, ["encrypt"]),
        v as BufferSource,
    );
    return { credentialId, nonce, wrapped: new Uint8Array(wrapped) };
};

/** V from a wrapper; fails if the key is not the one it was wrapped under. */
export const unwrap = async (id: string, wrapKey: Uint8Array, wrapper: Wrapper): Promise<Uint8Array> =>
    new Uint8Array(
        await crypto.subtle.decrypt(
            { name: "AES-GCM", iv: wrapper.nonce as BufferSource, additionalData: aad(id) },
            await aes(wrapKey, ["decrypt"]),
            wrapper.wrapped as BufferSource,
        ),
    );

// ------------------------------------------------- one wrapper, as a unit
//
// THE COPY ON THE NODE IS NOT BUILT (gofractally/psibase#2334 section 5,
// #2376). Its proposed shape is one row per WRAPPER, that is per passkey,
// found by that passkey's guest identity and readable with the session that
// passkey makes: a new device goes passkey, root, guest log-in, fetch,
// unwrap. So a wrapper travels with all it needs to stand alone: which
// vault it opens, V wrapped under that passkey's key, the passkey's id, and
// the vault's encrypted state. `wrapperUnit` makes one, `takeWrapperUnit`
// takes one in, and `nodeCopy` is the ONE place the copy will be written
// from: today it stores nothing.

export interface WrapperUnit {
    version: 1;
    /** Hex id of the chain. */
    chain: string;
    account: string;
    /** The vault record's revision when this was made: a later one replaces an earlier. */
    revision: number;
    wrapper: Wrapper;
    /** The vault's state, encrypted under a key that comes from V (so useless without the passkey). */
    state?: { nonce: Uint8Array; data: Uint8Array };
}

/** The wrapper of `credentialId` in the vault `id`, with what it needs to stand alone. */
export const wrapperUnit = async (id: string, credentialId: Uint8Array): Promise<WrapperUnit | undefined> => {
    const record = await load(id);
    const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((v, i) => v === b[i]);
    const wrapper = record?.wrappers.find((w) => same(w.credentialId, credentialId));
    if (!record || !wrapper) return undefined;
    const at = id.indexOf(":");
    return { version: 1, chain: id.slice(0, at), account: id.slice(at + 1), revision: record.revision, wrapper, state: record.state };
};

/**
 * Takes a wrapper in, where this browser has no vault for the account: the
 * vault is then there, locked, and opens with that passkey. A vault that
 * exists is never replaced or added to from outside.
 */
export const takeWrapperUnit = async (unit: WrapperUnit): Promise<boolean> => {
    if (unit?.version !== 1) return false;
    const id = vaultId(unit.chain, unit.account);
    if (await load(id)) return false;
    await save({ id, revision: unit.revision, wrappers: [unit.wrapper], state: unit.state });
    return true;
};

/** Where the node's copy of a wrapper will be written. It stores nothing: the copy is not built. */
export const nodeCopy = async (_unit: WrapperUnit): Promise<void> => undefined;

/** Every wrapper of the vault `id` as it is now, to the node's copy. */
const copied = async (id: string) => {
    const record = await load(id);
    for (const w of record?.wrappers ?? []) {
        const unit = await wrapperUnit(id, w.credentialId);
        if (unit) await nodeCopy(unit).catch(() => undefined);
    }
};

/** A new vault: its first wrapper, and its state if it is being restored. Never over one that exists. */
export const create = async (id: string, wrapper: Wrapper, state?: VaultRecord["state"], provisional = false, rooted = false) => {
    const there = await load(id);
    // Only over one that was made for an account that never came to be.
    if (there && !(there.provisional && provisional)) throw new Error("This account already has a vault in this browser.");
    await save({ id, revision: 1, wrappers: [wrapper], state, ...(provisional ? { provisional } : {}), ...(rooted ? { rooted } : {}) });
    await copied(id);
};

/**
 * One more passkey opens this vault: its wrapper of V is added beside the
 * ones that are there (section 10: both stand until the old one is taken
 * away, which is harmless).
 */
export const addWrapper = async (id: string, wrapper: Wrapper) => {
    const record = await load(id);
    if (!record) throw new Error("No vault to add a passkey to.");
    await save({ ...record, revision: record.revision + 1, wrappers: [...record.wrappers, wrapper] });
    await copied(id);
};

/**
 * Notes what just opened (or made) the vault `id`: the account's secret key, typed (`byKey`), or a passkey. Written
 * here and nowhere else, at every making and every unlock (session.ts `openWith`), so a passkey that opens the vault
 * later takes the mark away, and a vault from before gets its mark the next time its key opens it.
 */
export const noteOpenedBy = async (id: string, byKey: boolean) => {
    const record = await load(id);
    if (!record || opensByKey(record) === byKey) return;
    const { byKey: _was, ...rest } = record;
    await save({ ...rest, ...(byKey ? { byKey: true as const } : {}) });
};

/** This vault's V was found to be P itself (a vault restored from a backup file of a vault made by the same passkey). */
export const markRooted = async (id: string) => {
    const record = await load(id);
    if (!record || record.rooted || record.portable) return;
    await save({ ...record, rooted: true });
};

/** Keeps P beside a V that is not P, under `key` (derive.ts `portableWrapKey` of V). Once: what is kept is never replaced. */
export const keepPortable = async (id: string, key: Uint8Array, p: Uint8Array) => {
    const record = await load(id);
    if (!record || record.rooted || record.portable) return;
    const nonce = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: aad(id) }, await aes(key, ["encrypt"]), p as BufferSource);
    await save({ ...record, portable: { nonce, data: new Uint8Array(data) } });
};

/**
 * P of the vault `id`, given its V and the key P is kept under: V itself
 * where the vault is rooted; what is kept beside it otherwise; undefined
 * where nothing is (the passkey has not been used here since 2026-12-10).
 */
export const portableOf = async (id: string, v: Uint8Array, key: Uint8Array): Promise<Uint8Array | undefined> => {
    const record = await load(id);
    if (!record) return undefined;
    if (record.rooted) return Uint8Array.from(v);
    if (!record.portable) return undefined;
    return new Uint8Array(
        await crypto.subtle.decrypt({ name: "AES-GCM", iv: record.portable.nonce as BufferSource, additionalData: aad(id) }, await aes(key, ["decrypt"]), record.portable.data as BufferSource),
    );
};

/** The account exists and its passkey opened this vault: it is the account's from now on. */
export const confirm = async (id: string) => {
    const record = await load(id);
    if (record?.provisional) {
        delete record.provisional;
        await save(record);
    }
};

export const readContents = async (id: string, stateKey: Uint8Array): Promise<Contents> => {
    const record = await load(id);
    if (!record?.state) return { imported: {} };
    const plain = await crypto.subtle.decrypt(
        { name: "AES-GCM", iv: record.state.nonce as BufferSource, additionalData: aad(id) },
        await aes(stateKey, ["decrypt"]),
        record.state.data as BufferSource,
    );
    return JSON.parse(new TextDecoder().decode(plain)) as Contents;
};

/** Replaces the state, as the next revision. */
export const writeContents = async (id: string, stateKey: Uint8Array, contents: Contents) => {
    const record = await load(id);
    if (!record) throw new Error("No vault to write to.");
    const nonce = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt(
        { name: "AES-GCM", iv: nonce, additionalData: aad(id) },
        await aes(stateKey, ["encrypt"]),
        new TextEncoder().encode(JSON.stringify(contents)),
    );
    await save({ ...record, revision: record.revision + 1, state: { nonce, data: new Uint8Array(data) } });
    await copied(id);
};

/** Keeps V usable across page loads, until the vault is locked (`lock`) or the account signed out (`signedOut`). */
export const remember = async (id: string, v: Uint8Array) => {
    const record = await load(id);
    if (!record) throw new Error("No vault to unlock.");
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, [
        "encrypt",
        "decrypt",
    ]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, v as BufferSource);
    await save({ ...record, cache: { key, iv, data } });
};

/** V, if the vault is unlocked here. */
export const recall = async (id: string): Promise<Uint8Array | undefined> => {
    const record = await load(id);
    const cache = record?.cache;
    if (!record || !cache) return undefined;
    try {
        return new Uint8Array(
            await crypto.subtle.decrypt({ name: "AES-GCM", iv: cache.iv as BufferSource }, cache.key, cache.data),
        );
    } catch {
        return undefined;
    }
};

// A request to show private material, made by an app through Supervisor
// and carried to the vault's page by its id. The page shows what the
// ticket names and nothing else, so a link cannot ask for another app's
// seed: only the frame, which answers Supervisor alone, writes tickets.

const TICKET_MS = 5 * 60 * 1000;

export interface Ticket {
    id: string;
    /** Show a phrase, take one in, or destroy an erasable sub-seed. */
    kind: "export" | "import" | "destroy";
    vault: string;
    account: string;
    service: string;
    seed: string;
    until: number;
}

export const putTicket = async (ticket: Omit<Ticket, "id" | "until">): Promise<string> => {
    const id = `ticket:${crypto.randomUUID()}`;
    await run("readwrite", (s) => s.put({ ...ticket, id, until: Date.now() + TICKET_MS }));
    return id.slice("ticket:".length);
};

/** The ticket, while it lasts. It is dropped when what it asked for is done. */
export const readTicket = async (ticket: string): Promise<Ticket | undefined> => {
    const found = (await run<unknown>("readonly", (s) => s.get(`ticket:${ticket}`))) as Ticket | undefined;
    return found && found.until > Date.now() ? found : undefined;
};
export const dropTicket = (ticket: string) => run("readwrite", (s) => s.delete(`ticket:${ticket}`));

// ------------------------------------------- a key handed to a terminal
//
// The vault's page that signs a terminal in (cli-login/page.ts) notes that
// an account's signing key was sealed for a terminal, when, and which key
// it was by its public key. Whether it arrived is not known here. The
// account's settings say so where the key is replaced.

export interface TerminalRecord {
    id: string;
    /** Seconds since 1970. */
    at: number;
    /** Hex DER SubjectPublicKeyInfo of the key that was sealed. */
    publicKey: string;
}

export const terminalNoteId = (chainIdHex: string, account: string) => `terminal:${chainIdHex}:${account}`;

/**
 * Locks the vault: its holder pressed the lock, and what a passkey unlocked
 * before now does not open it again.
 */
export const lock = async (id: string) => {
    const record = await load(id);
    if (record?.cache) await save({ ...record, cache: undefined, proved: undefined, lockedAt: Date.now() });
};

/**
 * THE ACCOUNT WAS SIGNED OUT OF THIS BROWSER (keystore.ts `signOutAccount`;
 * the vault's own page, for an account that was signed out where its
 * storage could not be reached: enter/page.ts). THE VAULT'S KEPT SECRET
 * GOES, and with it the mark that the passkey was just used. WHAT ONLY THE
 * PASSKEY OPENS STAYS: the wrappers, the state, P's wrapping beside a V
 * that is not P. So nothing that was sealed is lost, and the same passkey
 * brings the same vault back at the next sign-in. It is not the holder's
 * lock (`lock`): the passkey used to sign in again is what opens it, also
 * one used before this ran.
 */
export const signedOut = async (id: string) => {
    const record = await load(id);
    if (record && (record.cache !== undefined || record.proved !== undefined)) await save({ ...record, cache: undefined, proved: undefined });
};

/** How long a passkey prompt made for the vault's page stays good for its action. */
const PROVED_MS = 5 * 60 * 1000;

export const markProved = async (id: string) => {
    const record = await load(id);
    if (record) await save({ ...record, proved: Date.now() + PROVED_MS });
};
export const isProved = async (id: string) => ((await load(id))?.proved ?? 0) > Date.now();
/** True once, if the passkey was just used for the vault's page. */
export const takeProved = async (id: string) => {
    const record = await load(id);
    if (!record || (record.proved ?? 0) <= Date.now()) return false;
    await save({ ...record, proved: undefined });
    return true;
};

// A vault read from a backup file, waiting for the account's passkey to be
// used so that it can be wrapped under it. Kept as the unlocked cache is:
// under a key the browser will not export, for a few minutes.

interface Restoring {
    id: string;
    key: CryptoKey;
    iv: Uint8Array;
    data: ArrayBuffer;
    state?: VaultRecord["state"];
    /**
     * The file said the vault it was saved from was last opened with the account's secret key (session.ts
     * `BackupFile.byKey`). A HINT and nothing else: it decides only which of the two the unlock that follows asks for
     * first (`heldRestore`). The record that unlock makes is marked from what was used there (`noteOpenedBy`).
     */
    byKey?: true;
    until: number;
}

export const holdRestore = async (id: string, v: Uint8Array, state?: VaultRecord["state"], byKey = false) => {
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, v as BufferSource);
    const held: Restoring = { id: `restore:${id}`, key, iv, data, state, ...(byKey ? { byKey: true as const } : {}), until: Date.now() + PROVED_MS };
    await run("readwrite", (s) => s.put(held));
};

/**
 * WHAT A VAULT HELD FROM ITS BACKUP FILE SAYS OPENED THE VAULT IT WAS SAVED FROM, read without taking it: it stands
 * in a record's place for the one reader (`opensByKey`) where the account has no vault here yet. None where nothing
 * is held, where what is held has run out, and where the file said nothing.
 */
export const heldRestore = async (id: string): Promise<Pick<VaultRecord, "byKey"> | undefined> => {
    const found = (await run<unknown>("readonly", (s) => s.get(`restore:${id}`))) as Restoring | undefined;
    return found && found.until > Date.now() && found.byKey === true ? { byKey: true } : undefined;
};

/**
 * WHAT SAYS WHICH OF THE TWO OPENS THE VAULT `id`, for the question its pages ask first: its record; and where the
 * account has no vault here yet, a vault held from its backup file, in the record's place.
 */
export const markOf = async (id: string): Promise<Pick<VaultRecord, "byKey"> | undefined> => (await load(id)) ?? (await heldRestore(id));

/**
 * A vault that waits to be restored is not kept any more: its account was
 * signed out of this browser (keystore.ts `signOutAccount`), and it is V
 * as much as the cache is. (Not where the vault's own page finds that an
 * account was signed out elsewhere, enter/page.ts: one that waits there may
 * have been read since, for the passkey that page is about to ask for.)
 */
export const dropRestore = (id: string) => run("readwrite", (s) => s.delete(`restore:${id}`));

export const takeRestore = async (id: string): Promise<{ v: Uint8Array; state?: VaultRecord["state"] } | undefined> => {
    const found = (await run<unknown>("readonly", (s) => s.get(`restore:${id}`))) as Restoring | undefined;
    if (!found) return undefined;
    await run("readwrite", (s) => s.delete(`restore:${id}`));
    if (found.until <= Date.now()) return undefined;
    const v = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: found.iv as BufferSource }, found.key, found.data));
    return { v, state: found.state };
};
