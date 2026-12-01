// What the vault keeps in this browser, on its own origin (gofractally/
// psibase#2334, sections 7 and 8).
//
// Per account and network there are two things:
//
// - the header: one wrapper of V per passkey (V encrypted under that
//   passkey's wrap key). Not secret; useless without the passkey.
// - the cache: V itself, encrypted under an AES-GCM key that the browser
//   will not export, so that a page load does not ask for the passkey. It
//   has an end, and it is gone at lock.
//
// Both are in this origin's IndexedDB. Script on any other origin,
// Supervisor's included, cannot read either.
//
// NOT BUILT YET: the copy kept by the node, erasable sub-seeds and secrets
// stored for apps. Until the first, a vault exists in the browser it was
// made in and in the backup files its owner saved.

const DB = "psibase-vault";
const STORE = "vaults";

/** How long an unlocked vault stays usable without the passkey. */
export const UNLOCKED_MS = 12 * 60 * 60 * 1000;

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
    until: number;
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
        const req = indexedDB.open(DB, 1);
        req.onupgradeneeded = () => req.result.createObjectStore(STORE, { keyPath: "id" });
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
    });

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

/** A new vault: its first wrapper, and its state if it is being restored. Never over one that exists. */
export const create = async (id: string, wrapper: Wrapper, state?: VaultRecord["state"]) => {
    if (await load(id)) throw new Error("This account already has a vault in this browser.");
    await save({ id, revision: 1, wrappers: [wrapper], state });
};

/** One more way to unlock: a wrapper of the same V under another passkey. */
export const addWrapper = async (id: string, wrapper: Wrapper) => {
    const record = await load(id);
    if (!record) throw new Error("No vault to add a passkey to.");
    await save({ ...record, revision: record.revision + 1, wrappers: [...record.wrappers, wrapper] });
};

/** Drops every wrapper but one passkey's. Only once that one is known to work. */
export const keepOnlyWrapper = async (id: string, credentialId: Uint8Array) => {
    const record = await load(id);
    if (!record) return;
    const same = (a: Uint8Array) => a.length === credentialId.length && a.every((v, i) => v === credentialId[i]);
    const kept = record.wrappers.filter((w) => same(w.credentialId));
    if (kept.length !== 1) throw new Error("The passkey to keep is not one of this vault's.");
    await save({ ...record, revision: record.revision + 1, wrappers: kept });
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
};

/** Keeps V usable across page loads, until `UNLOCKED_MS` from now. */
export const remember = async (id: string, v: Uint8Array) => {
    const record = await load(id);
    if (!record) throw new Error("No vault to unlock.");
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, [
        "encrypt",
        "decrypt",
    ]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, v as BufferSource);
    await save({ ...record, cache: { key, iv, data, until: Date.now() + UNLOCKED_MS } });
};

/** V, if the vault is unlocked here; an expired cache is removed. */
export const recall = async (id: string): Promise<Uint8Array | undefined> => {
    const record = await load(id);
    const cache = record?.cache;
    if (!record || !cache) return undefined;
    if (cache.until <= Date.now()) {
        await lock(id);
        return undefined;
    }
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

/** The ticket, once: it is deleted as it is read. */
export const takeTicket = async (ticket: string): Promise<Ticket | undefined> => {
    const id = `ticket:${ticket}`;
    const found = (await run<unknown>("readonly", (s) => s.get(id))) as Ticket | undefined;
    if (!found) return undefined;
    await run("readwrite", (s) => s.delete(id));
    return found.until > Date.now() ? found : undefined;
};

export const lock = async (id: string) => {
    const record = await load(id);
    if (record?.cache) await save({ ...record, cache: undefined });
};
