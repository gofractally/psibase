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
//   signed out here or its holder locks the vault. What that gives up:
//   someone with the unlocked device can use it at any later time, not only
//   within some hours of the passkey's last use. What hands a secret OUT of
//   the vault (a recovery phrase, the backup file, the signing key, a
//   terminal's sign-in, destroying keys) asks for the passkey anew each
//   time (`remember` with `fresh` / `takeProved`).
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
    /**
     * THE ACCOUNT'S EPOCH THIS OPENING IS HELD TO (enter/epoch.ts; gofractally/psibase#3475): the stamp of the unlock
     * that opened the vault (`Opens.stamp`). A sign-out made where this storage is not reached raises the account's
     * epoch and nothing else, and where no signing key of the account's is kept beside its vault nothing but this
     * stamp says here that it was signed out: every open vault whose stamp no longer stands is locked by the first
     * page of the vault that starts (`lockOpenedBefore`), as a kept key that no longer stands is taken away.
     *
     * IT IS PART OF THE OPENING AND LEAVES WITH IT: a lock takes the whole of this away (`lock`), and what is made of
     * a record to be kept elsewhere (a backup file, `WrapperUnit`) reads nothing of this. Absent: the vault is open
     * since before a stamp was kept. It does not stand, and it is never written again so (`rememberAgain`). The
     * vault's unlock writes no opening where it has no epoch to stamp with (passkey/ops.ts `openVaultWith`).
     */
    epoch?: number;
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
     * exists. A VAULT THAT CARRIES THIS MARK IS NOBODY'S YET: nothing is
     * kept in it (no record is made with the mark and a state, and no
     * state is written into one: `create`, `editContents`), and nothing is
     * read out of it for an app, open or locked (`recallOwn`, `ownState`).
     * If that sign-up is given up and the name is asked for again with a
     * new passkey, this vault is made anew for that passkey. And where a
     * passkey that was found to be the account's, by the key the chain
     * names, opens none of its wrappers, it is started again as that
     * passkey's own vault (session.ts `openWith`). The mark goes
     * (`confirm`) where the sign-up that made the vault learns that its
     * account came to be, where the chain names the key that making kept
     * beside the vault (enter/page.ts), and where a passkey that was found
     * to be the account's, by the key the chain names, opens the vault;
     * until then no opening but one for the new account opens it
     * (session.ts `openWith`). A vault without the mark is never replaced.
     */
    provisional?: boolean;
    /**
     * THE NEW ACCOUNT'S TWO PUBLIC KEYS, each as the chain holds a key (its
     * SubjectPublicKeyInfo bytes), and nothing else. Kept only while the
     * mark above stands: the page that made the vault writes them once
     * (`keepMadeKeys`), a vault made anew has none until its own making
     * writes them (`create`), and they go with the mark (`confirm`). Read
     * by `madeKeys` alone.
     */
    madeKeys?: MadeKeys;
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
     * HOW OFTEN THIS VAULT WAS LOCKED, by whatever locked it: its holder, a sign-out of its account, a page that
     * found the account left. EVERY lock raises it, also the lock of a vault that is locked already (`lock`). Not a
     * time and nothing secret: an unlock reads it where it begins and writes only where it has not moved since
     * (`Begun`: every write an unlock makes to this record), so that an unlock begun before a lock never lands after
     * it (gofractally/psibase#3462). Absent: never locked, 0 (`locksOf`).
     *
     * AND A MAKING THAT STARTS THE VAULT AGAIN RAISES IT, over the one it replaces (`create`): the vault an unlock
     * began on is then gone, which ends that unlock as a lock does.
     */
    locks?: number;
    /**
     * WHAT LAST OPENED THIS VAULT WAS NO PASSKEY: the account's secret key was typed in a passkey's place, and the id
     * its wrapper is kept under only stands in for a passkey's (passkey/secret-key.ts). Kept in the clear, as the id
     * is; it opens nothing, and says only which question the vault's pages ask first while the vault is locked: the
     * key, with no passkey named to the device (gofractally/psibase#3314). Absent: a passkey, or a vault from before
     * this was kept, which is asked for a passkey as ever. One writer (`noteOpenedBy`), one reader (`opensByKey`).
     */
    byKey?: true;
    /**
     * THE CHECK VALUE OF THIS VAULT'S SECRET (gofractally/psibase#3461): AES-256-GCM over nothing under the state key
     * (which comes from V), with the vault's id and the word "check" as additional data: `tag`, 16 bytes, is all such
     * a sealing gives. IT TELLS WHETHER A SECRET HANDED IN FROM OUTSIDE IS THIS VAULT'S V WHILE THE VAULT IS LOCKED
     * (`opensCheck`): the wrappers open only under a passkey's key, and a state is kept only once there is something
     * to keep.
     *
     * WRITTEN BY THE WRITE THAT MAKES THE VAULT (`create`), whose maker has V at hand: a record is never without the
     * check of its own secret, from its first write on. Once, and never replaced. A lock leaves it. IT STAYS IN THIS
     * RECORD: what is made of a record to be kept elsewhere (a backup file, `WrapperUnit`) reads nothing of it.
     * Absent: a record from before the making wrote one, which no opening has given one since (`keepCheck`); no secret
     * can be checked against it. Such a record is never a vault made anew.
     */
    check?: Check;
}
/** A check value (`VaultRecord.check`). */
export interface Check {
    nonce: Uint8Array;
    tag: Uint8Array;
}

/** The mark of a vault that is opened with its account's secret key: read here and nowhere else. */
export const opensByKey = (record: Pick<VaultRecord, "byKey"> | undefined): boolean => record?.byKey === true;

/**
 * WHETHER A BACKUP FILE CAN BE CHECKED AGAINST THIS VAULT HERE: its record keeps a check value (`VaultRecord.check`).
 * Only then does the vault's page take a file for a vault that is kept (session.ts `restoreVault`), and only then do
 * the vault's pages offer the file for a locked one (opened-with-words.ts). Of no vault: no.
 */
export const hasCheck = (record: Pick<VaultRecord, "check"> | undefined): boolean => Boolean(record?.check);

/** How often a vault was locked (`VaultRecord.locks`); 0 for one that never was, and where there is no vault. */
export const locksOf = (record: Pick<VaultRecord, "locks"> | undefined): number => record?.locks ?? 0;

/** What an unlock that began before a lock ends with: the passkey used again begins a new one. */
export const LOCKED_MEANWHILE = "The vault was locked while it was being opened. Use the passkey again.";
export class LockedMeanwhile extends Error {
    constructor() {
        super(LOCKED_MEANWHILE);
    }
}

/**
 * WHAT AN UNLOCK READS WHERE IT BEGINS, which is where the person is asked for the passkey, and holds its writes to.
 * EVERY WRITE AN UNLOCK MAKES TO THE VAULT'S RECORD is made only where this still stands, inside the transaction that
 * makes it: the write that makes the vault (`create`), the one that gives a passkey a wrapper of its secret
 * (`addWrapper`), the ones that keep what the opening found (`markRooted`, `keepPortable`, `keepCheck`, `confirm`,
 * `noteOpenedBy`) and the one that opens it (`remember`). Where it does not stand, that write is not made
 * (`LockedMeanwhile`), and the unlock gives up.
 */
export interface Begun {
    /** The vault's count of locks as it was then (`locksOf`). */
    locks: number;
    /**
     * TOLD THE VAULT'S COUNT ONCE THIS UNLOCK HAS MADE THE VAULT (session.ts `openWith`, with what `create` answers):
     * a making over a vault that a sign-up left moves the count, and the unlock's own writes after it are held to the
     * count it wrote. So is whatever the one who began the unlock writes to the vault it made once the unlock has
     * ended (passkey/page.ts: the mark that the account came to be, `confirm`).
     */
    made?: (locks: number) => void;
    /**
     * WHERE THE ACCOUNT HAD NO VAULT HERE THEN, and so no count: what else of the account is kept here that a
     * sign-out removes (its kept keys: keystore.ts `keptKeysThen`). The making of the vault reads them again in its
     * own transaction (`create`).
     */
    beside?: Beside;
}
/**
 * WHAT AN UNLOCK THAT OPENS THE VAULT HOLDS ITSELF TO, AND THE STAMP OF ITS OPENING (session.ts `openWith`). AN
 * OPENING IS WRITTEN WITH A STAMP OR NOT AT ALL (`remember`): whoever opens a vault hands one.
 */
export interface Opens extends Begun {
    /**
     * THE ACCOUNT'S EPOCH THE VAULT IS OPENED AT, written with the opening (`Cache.epoch`): made by the one who opens
     * the vault, from the epoch it read where the unlock began (passkey/ops.ts `stampOf`). ASKED FOR ONLY ONCE THE
     * VAULT WAS OPENED OR MADE, right before the opening is written: what opened nothing is asked for no stamp. IT
     * ANSWERS AN EPOCH OR IT FAILS: where there is none to stamp with (the browser kept no cookie) the one who opens
     * the vault refuses here, in words, and no opening is written.
     */
    stamp: () => number;
}
/** Other things kept in this store, by id, and whether they still stand as they were first read: `now` is each of them as it is read again, in the order of `ids`. */
export interface Beside {
    ids: readonly string[];
    stand: (now: readonly unknown[]) => boolean;
}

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

/**
 * THE ONE WAY A VAULT'S RECORD IS WRITTEN (gofractally/psibase#3462): READ AND WRITTEN IN ONE TRANSACTION. Each writer
 * read the record in one transaction and wrote the whole of it back in another, and whatever another tab had written
 * between the two was lost: a lock (the vault was open again), a passkey's wrapper, a sub-seed.
 *
 * `change` is handed the record AS IT IS NOW (none: there is no such vault) and answers the record to keep in its
 * place, or nothing where nothing is to be written. What was written is answered.
 *
 * `change` RUNS INSIDE THE TRANSACTION AND WAITS FOR NOTHING: a transaction ends once its requests are answered and
 * nothing more was asked of it. A writer that needs WebCrypto (a wrapper, a sealing) does that work BEFORE it calls
 * this, and its `change` looks whether the record is still the one the work was done for (the count of locks, the
 * state's nonce). NO WRITER KEEPS A RECORD ACROSS AN `await` TO WRITE IT BACK.
 *
 * `beside`: the ids of other things kept in this store that are read IN THE SAME TRANSACTION and handed to `change`
 * as they are now, in that order (`create`).
 *
 * A `change` that throws writes nothing, and its error is this call's. (It is caught inside the answer it runs in: a
 * browser aborts a transaction whose request's answer lets an error out.)
 */
const update = async (
    id: string,
    change: (record: VaultRecord | undefined, beside: readonly unknown[]) => VaultRecord | undefined,
    beside: readonly string[] = [],
): Promise<VaultRecord | undefined> => {
    const db = await open();
    try {
        return await new Promise<VaultRecord | undefined>((resolve, reject) => {
            const tx = db.transaction(STORE, "readwrite");
            const s = tx.objectStore(STORE);
            // (Answered in the order they are asked: the others are there when the record's own read answers.)
            const others = beside.map((other) => s.get(other) as IDBRequest<unknown>);
            const read = s.get(id) as IDBRequest<VaultRecord | undefined>;
            let ended: { written: VaultRecord | undefined } | { failed: unknown } | undefined;
            read.onsuccess = () => {
                try {
                    const written = change(
                        read.result,
                        others.map((other) => other.result),
                    );
                    if (written) s.put(written);
                    ended = { written };
                } catch (failed) {
                    ended = { failed };
                }
            };
            tx.oncomplete = () => (ended && "failed" in ended ? reject(ended.failed) : resolve(ended?.written));
            tx.onerror = () => reject(tx.error);
            tx.onabort = () => reject(tx.error);
        });
    } finally {
        db.close();
    }
};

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
/**
 * ONE OF THOSE RECORDS, READ AND WRITTEN IN ONE TRANSACTION, as `update` does it for a vault's: for a writer whose
 * write depends on what is under the id. `change` is handed the record AS IT IS NOW (none: nothing is kept under the
 * id) and answers what becomes of it: `put`, the record to keep in its place; `remove`; or nothing, and nothing is
 * written. Answers whether it wrote or removed. THE RECORD IS REMOVED ONLY WHERE THE ANSWER SAYS `remove: true`:
 * whatever else is answered with no `put` (a `remove` that is not true, an empty answer, a promise) writes nothing
 * and removes nothing, as where nothing is answered.
 *
 * `change` RUNS INSIDE THE TRANSACTION AND WAITS FOR NOTHING, as `update`'s does: a writer that needs WebCrypto (a
 * sealing) does that work BEFORE it calls this, for the record it read then, and its `change` looks whether the
 * record now under the id is still that one. A `change` that throws writes nothing, and its error is this call's.
 */
export const changeRecord = async <T extends { id: string }>(id: string, change: (now: T | undefined) => { put: T } | { remove: true } | undefined): Promise<boolean> => {
    const db = await open();
    try {
        return await new Promise<boolean>((resolve, reject) => {
            const tx = db.transaction(STORE, "readwrite");
            const s = tx.objectStore(STORE);
            const read = s.get(id) as IDBRequest<T | undefined>;
            let ended: { changed: boolean } | { failed: unknown } | undefined;
            read.onsuccess = () => {
                try {
                    const to: { put?: T; remove?: unknown } | undefined = change(read.result);
                    const removes = to !== undefined && !("put" in to) && to.remove === true;
                    if (to !== undefined && "put" in to) s.put(to.put);
                    else if (removes) s.delete(id);
                    ended = { changed: to !== undefined && ("put" in to || removes) };
                } catch (failed) {
                    ended = { failed };
                }
            };
            tx.oncomplete = () => (ended && "failed" in ended ? reject(ended.failed) : resolve(ended?.changed ?? false));
            tx.onerror = () => reject(tx.error);
            tx.onabort = () => reject(tx.error);
        });
    } finally {
        db.close();
    }
};
/** The ids of everything kept whose id starts with `prefix`. */
export const idsWith = async (prefix: string) =>
    (await run<IDBValidKey[]>("readonly", (s) => s.getAllKeys())).map(String).filter((id) => id.startsWith(prefix));
/**
 * The account a vault's id names, found by the id's own form (`vaultId`: a chain's id in hex, then the name); nothing
 * for the id of anything else kept here: the id of every other kind of record begins with its kind's own word.
 */
const accountOfVault = (id: string): string | undefined => (/^(?:[0-9a-f]{2})+:/.test(id) ? id.slice(id.indexOf(":") + 1) : undefined);
/**
 * The ids of every vault kept here under `account`'s name, WHATEVER CHAIN EACH WAS MADE FOR (`accountOfVault`). The
 * network is not asked which chain this is.
 */
export const vaultIdsOf = async (account: string) => (await idsWith("")).filter((id) => accountOfVault(id) === account);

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
    return (await update(id, (there) => (there ? undefined : { id, revision: unit.revision, wrappers: [unit.wrapper], state: unit.state }))) !== undefined;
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

/**
 * A new vault: its first wrapper, the check value of its secret, and its state if it is being restored. Never over one
 * that exists: of two makings in the same moment one makes it and the other is told there is one.
 *
 * `check`: the check value of the new vault's V, made by the maker before this (`sealCheck`). IT IS WRITTEN HERE, IN
 * THE WRITE THAT MAKES THE RECORD, and by no later one: whoever reads a record this made can tell from its first write
 * on whether a secret in hand is this vault's (`opensCheck`). A change to the state that was sealed under another
 * vault's secret finds that out (`editContents`).
 *
 * `begun`: what the unlock that makes it read where it began. THE MAKING HOLDS ITSELF TO IT, in its own transaction:
 * the count of what it replaces (a vault that carries the mark and is started again: `again`) is the one read then,
 * and what else of the account was kept here then (`Begun.beside`: its kept keys, which a sign-out removes) is read
 * again and still stands. Where not, nothing is made (`LockedMeanwhile`).
 *
 * A VAULT THAT IS REPLACED IS GONE, AND THE COUNT MOVES AS BY A LOCK OF IT: the new vault has the old one's count and
 * one more. An unlock that began on the old vault holds every write it makes to the count it read then (`Begun`), so
 * none of them lands on the new one: not its opening, and not what it would keep beside (the mark that the account
 * came to be, the check value of a secret that is not this vault's). THE COUNT THE NEW VAULT HAS IS ANSWERED: its
 * maker's own writes after this are held to it. (A vault made where there was none has the count of no vault, 0.)
 *
 * NO RECORD IS MADE THAT CARRIES THE MARK WITH A STATE (`provisional` and `state` both): a vault for a new account is
 * made with nothing in it, as nothing is written into it while the mark stands (`editContents`). Handed both, nothing
 * is made. That is its caller's fault and no race (asked again it is refused again), so it fails in words of its own
 * and not as an unlock that a lock overtook.
 *
 * `again`: THIS MAKING STARTS AGAIN A VAULT THAT CARRIES THE MARK, which holds nothing. ASKED FOR BY ITS CALLER, and
 * taken only over a record that carries the mark: a sign-up's making asks (as it always did: none said, it is as
 * `provisional`), and so does the opening of a passkey that was found to be the account's and opens none of that
 * vault's wrappers (session.ts `openWith`). A making that did not ask is told there is a vault, whatever the record
 * carries: one that read no record where it began never replaces a vault a sign-up made in the same moment. A VAULT
 * WITHOUT THE MARK IS NEVER REPLACED, whoever asks.
 */
export const create = async (id: string, wrapper: Wrapper, check: Check, state?: VaultRecord["state"], provisional = false, rooted = false, begun?: Begun, again = provisional): Promise<number> => {
    const made = await update(
        id,
        (there, beside) => {
            if (provisional && state) throw new Error("A vault for a new account is made with nothing in it.");
            // Only over one that carries the mark, and only by a making that asked to start it again.
            if (there && !(there.provisional && again)) throw new Error("This account already has a vault in this browser.");
            if (begun && (locksOf(there) !== begun.locks || begun.beside?.stand(beside) === false)) throw new LockedMeanwhile();
            return { id, revision: 1, wrappers: [wrapper], check, state, ...(provisional ? { provisional } : {}), ...(rooted ? { rooted } : {}), ...(there ? { locks: locksOf(there) + 1 } : {}) };
        },
        begun?.beside?.ids,
    );
    await copied(id);
    return locksOf(made);
};

/**
 * One more passkey opens this vault: its wrapper of V is added beside the
 * ones that are there (section 10: both stand until the old one is taken
 * away, which is harmless).
 *
 * `since`: the vault's count of locks where the unlock that adds it began. Where the vault was locked since, or made
 * anew by a sign-up (`create`), the wrapper is not added (`LockedMeanwhile`).
 *
 * `checked`: handed where the wrapper holds a V that did NOT come from the open vault but from the vault's backup file
 * (session.ts `openWith`; gofractally/psibase#3461): the check value that V was found to open (`opensCheck`). THE
 * WRAPPER IS ADDED ONLY WHERE THE RECORD HAS THAT VERY CHECK INSIDE THE WRITE: a record whose check is another by
 * then, or that has none, is left as it is, and the answer is false. True: added.
 */
export const addWrapper = async (id: string, wrapper: Wrapper, since: number, checked?: VaultRecord["check"]): Promise<boolean> => {
    const added = await update(id, (record) => {
        if (!record) throw new Error("No vault to add a passkey to.");
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        if (checked && !sameCheck(record.check, checked)) return undefined;
        return { ...record, revision: record.revision + 1, wrappers: [...record.wrappers, wrapper] };
    });
    if (added) await copied(id);
    return added !== undefined;
};

/**
 * Notes what just opened (or made) the vault `id`: the account's secret key, typed (`byKey`), or a passkey. Written
 * here and nowhere else, at every making and every unlock (session.ts `openWith`), so a passkey that opens the vault
 * later takes the mark away, and a vault from before gets its mark the next time its key opens it.
 *
 * `since`: the vault's count as the unlock that notes it holds it (`Begun`). Where it moved, nothing is noted
 * (`LockedMeanwhile`): the record may be another vault's by now.
 */
export const noteOpenedBy = async (id: string, byKey: boolean, since: number) => {
    await update(id, (record) => {
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        if (!record || opensByKey(record) === byKey) return undefined;
        const { byKey: _was, ...rest } = record;
        return { ...rest, ...(byKey ? { byKey: true as const } : {}) };
    });
};

/** Whether something is still to be said of P in this record: there is a vault, its V is not known to be P, and no P is kept beside it. */
const lacksPortable = (record: VaultRecord | undefined): record is VaultRecord => !!record && !record.rooted && !record.portable;

/**
 * This vault's V was found to be P itself (a vault restored from a backup file of a vault made by the same passkey).
 * `since`: the vault's count as the unlock that found it holds it (`Begun`). Where it moved, nothing is marked
 * (`LockedMeanwhile`): what was found was found of the vault that was there then.
 */
export const markRooted = async (id: string, since: number) => {
    await update(id, (record) => {
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        return lacksPortable(record) ? { ...record, rooted: true } : undefined;
    });
};

/**
 * Keeps P beside a V that is not P, under `key` (derive.ts `portableWrapKey` of V). Once: what is kept is never
 * replaced. SEALED BEFORE THE WRITE (`update` waits for nothing), and written only where none is kept by then.
 *
 * `since`: the vault's count as the unlock that keeps it holds it (`Begun`). Where it moved, nothing is kept
 * (`LockedMeanwhile`): P is sealed under a key that comes from the V this unlock read, and the record may be another
 * vault's by now.
 */
export const keepPortable = async (id: string, key: Uint8Array, p: Uint8Array, since: number) => {
    // (Looked at first only to spare the sealing where there is nothing to keep: the write looks again.)
    if (!lacksPortable(await load(id))) return;
    const nonce = crypto.getRandomValues(new Uint8Array(12));
    const data = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: aad(id) }, await aes(key, ["encrypt"]), p as BufferSource));
    await update(id, (record) => {
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        return lacksPortable(record) ? { ...record, portable: { nonce, data } } : undefined;
    });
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

const checkAad = (id: string) => new TextEncoder().encode(`psibase/vault/v1\n${id}\ncheck`);
/** Whether two check values are one and the same, byte for byte. Never where either is none. */
const sameCheck = (a: VaultRecord["check"], b: VaultRecord["check"]): boolean => {
    const same = (x: Uint8Array, y: Uint8Array) => x.length === y.length && x.every((byte, i) => byte === y[i]);
    return !!a && !!b && same(a.nonce, b.nonce) && same(a.tag, b.tag);
};

/**
 * THE CHECK VALUE OF A SECRET FOR THE VAULT `id`, MADE (`VaultRecord.check`): sealed under `key`, the state key of that
 * V (derive.ts `stateKey`). Made by whoever has V at hand, BEFORE the write that keeps it (`update` waits for nothing):
 * the making of a vault (`create`), and the opening of a record that has none (`keepCheck`).
 */
export const sealCheck = async (id: string, key: Uint8Array): Promise<Check> => {
    const nonce = crypto.getRandomValues(new Uint8Array(12));
    const tag = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: checkAad(id) }, await aes(key, ["encrypt"]), new Uint8Array(0)));
    return { nonce, tag };
};

/**
 * Gives the record of the vault `id` its check value where it has none: a record from before the making wrote one
 * (`create`). Under `key`, the state key of its V (derive.ts `stateKey`). ONCE: what is kept is never replaced. SEALED
 * BEFORE THE WRITE (`sealCheck`), and written only where the record has none by then.
 *
 * `since`: the vault's count as the unlock that keeps it holds it (`Begun`). Where it moved, nothing is kept
 * (`LockedMeanwhile`): on a record that is another vault's by now, this would be the check value of a secret that is
 * not that vault's.
 */
export const keepCheck = async (id: string, key: Uint8Array, since: number) => {
    const check = await sealCheck(id, key);
    await update(id, (record) => {
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        return record && !record.check ? { ...record, check } : undefined;
    });
};

/**
 * WHETHER `key` IS THE STATE KEY OF THE V THAT `check` WAS KEPT FOR IN THE VAULT `id`: the secret it was made from is
 * then that vault's own. No check tells nothing: false, whatever the key.
 */
export const opensCheck = async (id: string, key: Uint8Array, check: VaultRecord["check"]): Promise<boolean> => {
    if (!check) return false;
    try {
        await crypto.subtle.decrypt({ name: "AES-GCM", iv: check.nonce as BufferSource, additionalData: checkAad(id) }, await aes(key, ["decrypt"]), check.tag as BufferSource);
        return true;
    } catch {
        return false;
    }
};

/**
 * The account exists and this vault's passkey is the account's: the vault is the account's from now on. Said by an
 * opening whose caller found the passkey to be the account's by the key the chain names (session.ts `openWith`), by
 * the sign-up that made the vault once its account came to be (passkey/page.ts), and by the page on the way into an
 * app where the chain names the key kept beside the vault (enter/page.ts).
 *
 * `since`: the vault's count as the one who says so holds it: an unlock (`Begun`), or the page that made the vault or
 * read its record. Where it moved, nothing is marked (`LockedMeanwhile`): the record may be a vault that a later
 * sign-up of the name made anew, which is not the account's.
 */
export const confirm = async (id: string, since: number) => {
    await update(id, (record) => {
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        if (!record?.provisional) return undefined;
        // (The new account's two public keys are kept for as long as the mark: they go with it.)
        const { provisional: _was, madeKeys: _keys, ...own } = record;
        return own;
    });
};

/** A new account's two public keys, each as the chain holds a key: its SubjectPublicKeyInfo bytes. */
export type MadeKeys = { owner: Uint8Array; active: Uint8Array };

/**
 * The page that made a new account's vault keeps the account's two public keys with it, for as long as the vault
 * carries the mark of that making: what is asked about the new account later is answered from here, when what the
 * passkey unlocked is no longer held.
 *
 * `since`: the vault's count as its making answered it. Where it moved the record is another making's, and nothing
 * is written (`LockedMeanwhile`). A record without the mark is written nothing.
 */
export const keepMadeKeys = async (id: string, since: number, keys: MadeKeys) => {
    await update(id, (record) => {
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        if (!record?.provisional) return undefined;
        return { ...record, madeKeys: { owner: keys.owner, active: keys.active } };
    });
};

/** The two public keys kept with a vault that carries the mark of a new account's making; nothing for any other vault, and where there is none. */
export const madeKeys = async (id: string): Promise<MadeKeys | undefined> => {
    const record = await load(id);
    return record?.provisional ? record.madeKeys : undefined;
};

/** What a sealed state holds, opened with the state key; nothing yet where there is no state. */
const openState = async (id: string, stateKey: Uint8Array, state: VaultRecord["state"]): Promise<Contents> => {
    if (!state) return { imported: {} };
    const plain = await crypto.subtle.decrypt({ name: "AES-GCM", iv: state.nonce as BufferSource, additionalData: aad(id) }, await aes(stateKey, ["decrypt"]), state.data as BufferSource);
    return JSON.parse(new TextDecoder().decode(plain)) as Contents;
};

export const readContents = async (id: string, stateKey: Uint8Array): Promise<Contents> => openState(id, stateKey, (await load(id))?.state);

/** Whether two sealed states are one and the same sealing: each sealing has a nonce of its own. */
const sameState = (a: VaultRecord["state"], b: VaultRecord["state"]): boolean =>
    a === undefined || b === undefined ? a === b : a.nonce.length === b.nonce.length && a.nonce.every((byte, i) => byte === b.nonce[i]);

/** How often a change to the state is made again on a state that another writer replaced meanwhile, before it fails in words. */
const EDIT_TRIES = 4;

/**
 * CHANGES WHAT THE STATE HOLDS, as the next revision. `edit` is handed what the state holds NOW and changes it in
 * place; where it throws, nothing is written and its error is this call's.
 *
 * THE CHANGE IS MADE ON THE STATE THAT IS REALLY THERE. A state is opened and sealed with WebCrypto, which a write's
 * transaction cannot wait for (`update`): so the state is read, opened, changed and sealed first, and written ONLY
 * WHERE THE RECORD STILL HOLDS THE STATE THAT WAS READ. Where another writer replaced it meanwhile, the whole is done
 * again on what is there now (`edit` is called again, and may refuse now what it did before: a sub-seed that the
 * other writer made). A few times; then it fails in words, with nothing written.
 *
 * A RECORD THAT CARRIES THE MARK OF A NEW ACCOUNT'S MAKING IS WRITTEN NO STATE (`VaultRecord.provisional`): a vault
 * holds nothing before it is the account's own. THE MARK IS LOOKED AT INSIDE THE WRITE: a change that read the record
 * with the mark and writes once the mark is gone (`confirm`) is made, and one whose write finds the mark writes
 * nothing and ends as an unlock does that a lock overtook (`LockedMeanwhile`).
 *
 * A STATE SEALED UNDER A SECRET IS WRITTEN ONLY INTO THE RECORD OF THE VAULT THAT SECRET OPENS. `stateKey` comes from a
 * V its caller read a moment before, and the record may be another vault's by the time it is read or written here: the
 * browser erased this site's storage and a sign-in made the account's vault again, with a secret of its own, which
 * would then not open its own state. The check value says which vault a secret is of (`VaultRecord.check`): the record
 * read here has one that `stateKey` opens (`opensCheck`), and inside the write the record still has that very one
 * (`sameCheck`). Where not, nothing is written, and the change ends in the same way (`LockedMeanwhile`). The vault's
 * count is not asked: a lock leaves the vault the same vault, and a change that read its secret before the lock is
 * written to it.
 *
 * A RECORD THAT HAS NO CHECK is one from before the making wrote one, and so is not a vault made again since, which
 * has its check from its first write: the change is taken. Unless the record has one by the time of the write (another
 * tab's opening gave it: `keepCheck`): whether `stateKey` opens that one takes WebCrypto, which the write cannot wait
 * for, so the change ends in the same way, and made again it is taken.
 */
export const editContents = async (id: string, stateKey: Uint8Array, edit: (contents: Contents) => void): Promise<void> => {
    for (let tries = 0; tries < EDIT_TRIES; ++tries) {
        const read = await load(id);
        if (!read) throw new Error("No vault to write to.");
        if (read.check && !(await opensCheck(id, stateKey, read.check))) throw new LockedMeanwhile();
        const contents = await openState(id, stateKey, read.state);
        edit(contents);
        const nonce = crypto.getRandomValues(new Uint8Array(12));
        const data = new Uint8Array(
            await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: aad(id) }, await aes(stateKey, ["encrypt"]), new TextEncoder().encode(JSON.stringify(contents))),
        );
        const written = await update(id, (record) => {
            if (!record) throw new Error("No vault to write to.");
            if (record.provisional) throw new LockedMeanwhile();
            if (read.check ? !sameCheck(record.check, read.check) : record.check !== undefined) throw new LockedMeanwhile();
            return sameState(record.state, read.state) ? { ...record, revision: record.revision + 1, state: { nonce, data } } : undefined;
        });
        if (written) {
            await copied(id);
            return;
        }
    }
    throw new Error("The vault's contents kept changing while they were being written. Try again.");
};

/** How long a passkey prompt made for the vault's page stays good for its action. */
const PROVED_MS = 5 * 60 * 1000;

/**
 * Keeps V usable across page loads, until the vault is locked (`lock`) or the account signed out.
 *
 * `since`: the vault's count of locks where this unlock began (`Begun`). V IS KEPT ONLY WHERE THE VAULT WAS NOT LOCKED
 * SINCE: an unlock that was begun before a lock does not land after it (`LockedMeanwhile`), and the vault stays
 * locked. `fresh`: the passkey was used just now for the vault's own page, which may then do the one thing it asked
 * for (`takeProved`); said in the same write, so that it is never said of a vault this unlock did not open. `stamp`:
 * the account's epoch this opening is held to (`Opens.stamp`), written with it. AN OPENING IS WRITTEN WITH A STAMP OR
 * NOT AT ALL: handed none, this writes nothing.
 *
 * (The key V is kept under is made and V sealed BEFORE the write: `update` waits for nothing.)
 */
export const remember = (id: string, v: Uint8Array, since: number, fresh: boolean, stamp: number) => keep(id, v, since, fresh, () => stamp);

/**
 * THE SAME OPENING, KEPT AGAIN: V was read from the open vault and is sealed anew (session.ts `importPhrase`). Held to
 * the count as `remember` is, and STAMPED AS THE OPENING IS, read inside the write: nothing of an opening is carried
 * across the sealing to be written back.
 *
 * AN OPENING THAT HAS NO STAMP IS NOT WRITTEN AGAIN: nothing is written, and the opening that is there stays as it is
 * until a page's start locks it (`lockOpenedBefore`). Nor where there is no opening.
 */
export const rememberAgain = (id: string, v: Uint8Array, since: number) =>
    keep(id, v, since, false, (record) => {
        const { cache } = record;
        return cache?.epoch;
    });

/**
 * What `remember` and `rememberAgain` do. `stampOf`: the stamp the opening is written with, asked of the record as it
 * is inside the write. NO STAMP, NO OPENING: where it answers no number nothing is written, and the record stays as it
 * is.
 */
const keep = async (id: string, v: Uint8Array, since: number, fresh: boolean, stampOf: (record: VaultRecord) => number | undefined) => {
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, [
        "encrypt",
        "decrypt",
    ]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, v as BufferSource);
    await update(id, (record) => {
        if (!record) throw new Error("No vault to unlock.");
        if (locksOf(record) !== since) throw new LockedMeanwhile();
        const stamp = stampOf(record);
        if (typeof stamp !== "number") return undefined;
        return { ...record, cache: { key, iv, data, epoch: stamp }, ...(fresh ? { proved: Date.now() + PROVED_MS } : {}) };
    });
};

/** V as an opening keeps it in `record` (`Cache`), opened. None where the record keeps no opening. */
const openingOf = async (record: VaultRecord | undefined): Promise<Uint8Array | undefined> => {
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

/**
 * V, if the vault is unlocked here, WHETHER OR NOT THE VAULT IS THE ACCOUNT'S OWN YET: also of a record that carries
 * the mark of a new account's making (`VaultRecord.provisional`).
 *
 * FOR THE VAULT'S OWN PAGES AND THE OPENING ITSELF (session.ts `openWith`, `secretByPasskey`; passkey/; enter/page.ts),
 * and for the question whether a vault's holder locked it (keystore.ts `lockedByHolder`, which uses no key). WHAT
 * ANSWERS AN APP, OR MAKES A KEY FOR ONE, READS `recallOwn`.
 */
export const recall = async (id: string): Promise<Uint8Array | undefined> => openingOf(await load(id));

/** Whether `record` is THE VAULT OF ITS ACCOUNT: there is one, and it carries no mark of a new account's making (`VaultRecord.provisional`). */
const isOwn = (record: VaultRecord | undefined): record is VaultRecord => !!record && !record.provisional;

/**
 * V OF A VAULT THAT IS THE ACCOUNT'S OWN, if it is unlocked here. A VAULT THAT CARRIES THE MARK IS NOBODY'S YET:
 * nothing is read out of it for an app, open or locked, and this answers none, as where the name has no vault.
 * ONE READ OF THE RECORD: the mark and the opening are of the same record.
 *
 * What an app is answered from and what its keys are made from: session.ts `keysOf` and `createErasable`, keystore.ts
 * `appKey` and `vaultForRoots`.
 */
export const recallOwn = async (id: string): Promise<Uint8Array | undefined> => {
    const record = await load(id);
    return isOwn(record) ? openingOf(record) : undefined;
};

/**
 * THE STATE OF THE ACCOUNT'S OWN VAULT, AS AN APP IS TOLD IT: "none" where the record carries the mark, open or
 * locked, as where there is no record. One read of the record, as `recallOwn`.
 */
export const ownState = async (id: string): Promise<"none" | "locked" | "unlocked"> => {
    const record = await load(id);
    if (!isOwn(record)) return "none";
    const v = await openingOf(record);
    v?.fill(0);
    return v ? "unlocked" : "locked";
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

/** `record` as a lock leaves it (`lock`): what kept it open is gone, the stamp of its opening with it, and its count is one more. */
const locked = (record: VaultRecord, byHolder: boolean): VaultRecord => {
    const { cache, proved: _proved, ...rest } = record;
    return { ...rest, locks: locksOf(record) + 1, ...(cache && byHolder ? { lockedAt: Date.now() } : {}) };
};

/**
 * Locks the vault. `byHolder`: its holder pressed the lock, and what a
 * passkey unlocked before now does not open it again. Not so where a vault
 * is closed because its account was signed out of the browser: by the
 * sign-out itself (keystore.ts `signedOutHere`), or by a page of the
 * vault's that finds the account left (`forgetStaleKeys`; enter/page.ts).
 * The passkey used to sign in again is what opens it, and where a page
 * closes the vault that passkey was used before the page ran.
 *
 * EVERY LOCK RAISES THE VAULT'S COUNT (`VaultRecord.locks`), ALSO THE LOCK OF A VAULT THAT IS LOCKED ALREADY: an
 * unlock that is under way in another tab reads the count where it began and keeps V only where it has not moved
 * (`remember`). A sign-out's lock of a locked vault wrote nothing, and an unlock begun before it landed after it.
 * (`lockedAt` is said as before: only where the vault was open and its holder locked it.)
 */
export const lock = async (id: string, byHolder = true) => {
    await update(id, (record) => record && locked(record, byHolder));
};

/**
 * LOCKS EVERY VAULT KEPT HERE THAT IS OPEN AND WHOSE OPENING NO LONGER STANDS (gofractally/psibase#3475), whatever
 * chain each was made for, and answers their accounts' names (one for each vault that was locked). `stands`: whether
 * an opening stamped with `openedAt` (`Cache.epoch`; none where it has no stamp) still stands for `account`: the
 * caller's one rule for everything kept at an epoch (keystore.ts `keptStands`). Not its holder's lock: the passkey
 * that signs the account in again is what opens it.
 *
 * EACH VAULT IS LOOKED AT WITH NO WRITE FIRST, AND AGAIN INSIDE THE WRITE THAT LOCKS IT: one that an unlock in another
 * tab opened anew between the two is judged by that opening, and not locked for the one read before it.
 *
 * WHAT IT READS: the ids of everything kept in this storage, and the record of each vault among them, which are a
 * person's own accounts in this browser. Nothing that grows with the chain's users, and nothing of the network.
 */
export const lockOpenedBefore = async (stands: (account: string, openedAt: number | undefined) => boolean): Promise<string[]> => {
    const accounts: string[] = [];
    for (const id of await idsWith("")) {
        const account = accountOfVault(id);
        if (account === undefined) continue;
        const fell = (record: VaultRecord | undefined): record is VaultRecord => {
            const { cache } = record ?? {};
            return !!cache && !stands(account, cache.epoch);
        };
        if (fell(await load(id)) && (await update(id, (record) => (fell(record) ? locked(record, false) : undefined)))) accounts.push(account);
    }
    return accounts;
};

export const isProved = async (id: string) => ((await load(id))?.proved ?? 0) > Date.now();
/** True once, if the passkey was just used for the vault's page. */
export const takeProved = async (id: string) =>
    (await update(id, (record) => {
        if (!record || (record.proved ?? 0) <= Date.now()) return undefined;
        const { proved: _spent, ...rest } = record;
        return rest;
    })) !== undefined;

// A vault read from a backup file, waiting for the account's passkey to be
// used so that it can be wrapped under it. Kept as the unlocked cache is:
// under a key the browser will not export, for a few minutes.
//
// WHAT ENDS IT BEFORE ITS TIME: its taking, by the unlock that wraps it (`takeRestore`); an unlock of the vault that
// had no need of it (`dropRestore`); and a sign-out of the account (`dropRestoresOf`).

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

/** Whether a vault is held from a backup file for the vault `id` and has not run out: asked without taking it. */
export const holdsRestore = async (id: string): Promise<boolean> => {
    const found = (await run<unknown>("readonly", (s) => s.get(`restore:${id}`))) as Restoring | undefined;
    return !!found && found.until > Date.now();
};

/** What is held from a backup file for the vault `id` is held no longer. (Nothing is done where nothing is held.) */
export const dropRestore = (id: string) => run("readwrite", (s) => s.delete(`restore:${id}`));

/**
 * What is held from a backup file for ANY VAULT UNDER `account`'S NAME is held no longer, whatever chain it names, and
 * also where the account has no vault here yet (a restore that waits for the passkey). Another account's stays.
 */
export const dropRestoresOf = async (account: string) => {
    const HELD = "restore:";
    for (const id of await idsWith(HELD)) if (accountOfVault(id.slice(HELD.length)) === account) await deleteRecord(id);
};

export const takeRestore = async (id: string): Promise<{ v: Uint8Array; state?: VaultRecord["state"] } | undefined> => {
    const found = (await run<unknown>("readonly", (s) => s.get(`restore:${id}`))) as Restoring | undefined;
    if (!found) return undefined;
    await run("readwrite", (s) => s.delete(`restore:${id}`));
    if (found.until <= Date.now()) return undefined;
    const v = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: found.iv as BufferSource }, found.key, found.data));
    return { v, state: found.state };
};
