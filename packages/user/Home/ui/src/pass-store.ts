// Device-local, per-network, single signed-in owner. No cache API, web session,
// service-worker query, account key or export of a private CryptoKey is involved.
// A random slot in localStorage is an emergency stop across tabs (removed
// synchronously at sign-out). Account and ticket numbers are never stored there.
import { type Box, derive, makeKey, nonce, open, present, saltOf, seal, tagOf } from "./pass-crypto";

export const PASS_SLOT = "home.offline-passes.v1";
export type Details = { nftId: number; publicKey: string; title: string; venue: string; when: string; context: string; block?: number; revision?: string };
export type Ticket = Details & { synced: number };
type Entry = { privateKey: CryptoKey; publicKey: string; sealed?: Box; digest?: string; block?: number };
type Store = {
    id: string;
    owner: string;
    salt: Uint8Array<ArrayBuffer>;
    guard: Box;
    attempts: number;
    after: number;
    generation: number;
    tickets: Record<string, Entry>;
};

const db = async () => new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open(PASS_SLOT, 1);
    request.onupgradeneeded = () => request.result.createObjectStore("passes");
    request.onerror = () => reject(request.error);
    request.onsuccess = () => resolve(request.result);
});

// Each mutation compares and writes in one IDB transaction. Slow operations
// such as key creation never keep a transaction open across an await.
const exchange = async (write?: { expected?: Store; value?: Store }) => {
    const connection = await db();
    try {
        return await new Promise<Store | undefined>((resolve, reject) => {
            const tx = connection.transaction("passes", write ? "readwrite" : "readonly");
            const rows = tx.objectStore("passes");
            const lookup = rows.get("active");
            tx.oncomplete = () => resolve(lookup.result);
            tx.onabort = () => reject(tx.error ?? new Error("Tickets changed on this device. Try again."));
            lookup.onsuccess = () => {
                if (!write) return;
                const old: Store | undefined = lookup.result;
                const { expected, value } = write;
                if (old?.id !== expected?.id || old?.generation !== expected?.generation) return tx.abort();
                if (value) rows.put(value, "active");
                else rows.delete("active");
            };
        });
    } finally {
        connection.close();
    }
};

export const currentSlot = () => {
    try {
        return localStorage.getItem(PASS_SLOT);
    } catch {
        return null;
    }
};

const ownerOf = (account: string) => tagOf(JSON.stringify([location.origin, "tickets", account]));
const scope = (store: Pick<Store, "id" | "owner">) => JSON.stringify([location.origin, "tickets/admit/v1", store.owner, store.id]);
const keyId = (store: Store, nftId: number) => tagOf(scope(store) + "/" + nftId);
const ticketScope = (store: Store, id: string, publicKey: string) => scope(store) + "/" + id + "/" + publicKey;
const assertCurrent = (store: Store) => {
    if (currentSlot() !== store.id) throw new Error("Unlock My Tickets again.");
};

export const savedFor = async (account?: string) => {
    const id = currentSlot();
    if (!id) return;
    const store = await exchange();
    if (store?.id !== id || (account !== undefined && store.owner !== await ownerOf(account))) return;
    assertCurrent(store);
    return store;
};

export const forgetPasses = async () => {
    const id = currentSlot();
    if (!id) return;
    localStorage.removeItem(PASS_SLOT);
    const previous = await exchange();
    if (previous?.id === id) await exchange({ expected: previous });
};

const save = async (store: Store, changes: Partial<Store>) => {
    assertCurrent(store);
    const next = { ...store, ...changes, generation: store.generation + 1 };
    await exchange({ expected: store, value: next });
    assertCurrent(next);
};

export const createStore = async (account: string, pin: string, current: () => boolean) => {
    const expected = await exchange();
    const id = nonce();
    const owner = await ownerOf(account);
    const salt = saltOf();
    const key = await derive(pin, salt);
    const guard = await seal(key, scope({ owner, id }), id);
    const value: Store = { owner, id, salt, guard, attempts: 0, after: 0, generation: 0, tickets: {} };
    if (currentSlot() || !current()) throw new Error("Please reopen Tickets.");
    await exchange({ expected, value });
    if (!current()) {
        await exchange({ expected: value });
        throw new Error("Please reopen Tickets.");
    }
    localStorage.setItem(PASS_SLOT, id);
    return { id, key };
};

export const unlock = async (store: Store, pin: string) => {
    assertCurrent(store);
    if (store.after > Date.now()) throw new Error(`Try again in ${Math.ceil((store.after - Date.now()) / 1000)} seconds.`);
    const key = await derive(pin, store.salt);
    if ((await open(key, scope(store), store.guard).catch(() => "")) !== store.id) {
        const attempts = store.attempts + 1;
        await save(store, { attempts, after: Date.now() + (attempts < 3 ? 0 : 1000 * 2 ** Math.min(9, attempts - 3)) });
        throw new Error("Incorrect passcode. Try again.");
    }
    if (store.attempts) await save(store, { attempts: 0, after: 0 });
    assertCurrent(store);
    return { id: store.id, key };
};

export type Access = Awaited<ReturnType<typeof unlock>>;
const check = (store: Store, access: Access) => {
    assertCurrent(store);
    if (store.id !== access.id) throw new Error("Unlock My Tickets again.");
};

export const status = async (store: Store, nftId: number) => {
    const id = await keyId(store, nftId);
    const row = store.tickets[id];
    return { publicKey: row?.publicKey, ready: !!row?.sealed };
};

export const keyFor = async (store: Store, access: Access, nftId: number) => {
    check(store, access);
    const id = await keyId(store, nftId);
    if (store.tickets[id]) return store.tickets[id].publicKey;
    const entry = await makeKey();
    await save(store, { tickets: { ...store.tickets, [id]: entry } });
    return entry.publicKey;
};

export const remove = async (store: Store, nftId: number, suspend: boolean, block?: number) => {
    const id = await keyId(store, nftId);
    const tickets = { ...store.tickets };
    const row = tickets[id];
    if (!row || (block && row.block && block < row.block)) return;
    if (suspend) {
        if (!row.sealed) return;
        tickets[id] = { publicKey: row.publicKey, privateKey: row.privateKey, block: block ?? row.block };
    } else delete tickets[id];
    await save(store, { tickets });
};

// The Tickets plugin may supply a COMPLETE confirmed ownership snapshot.
// Match against obscured indices even when locked. Preserve fresh keys made
// ahead of the purchase or acceptance transaction that will bind them.
export const reconcile = async (store: Store, ids: number[], block: number) => {
    const kept = new Set(await Promise.all(ids.map((id) => keyId(store, id))));
    const tickets = { ...store.tickets };
    let removed = 0;
    for (const [id, row] of Object.entries(tickets)) {
        if (kept.has(id) || !row.block || row.block > block) continue;
        delete tickets[id];
        removed++;
    }
    if (removed) await save(store, { tickets });
    return removed;
};

// A sync after a cold start can confirm a saved pass without unlocking it.
// A changed admission is unavailable offline until its new context is sealed.
export const sync = async (store: Store, access: Access | undefined, details: Details) => {
    const id = await keyId(store, details.nftId);
    const row = store.tickets[id];
    if (!row || (details.block && row.block && details.block < row.block)) return false;
    if (row.publicKey !== details.publicKey) {
        await remove(store, details.nftId, true, details.block);
        return false;
    }
    const aad = ticketScope(store, id, details.publicKey);
    const digest = await tagOf(JSON.stringify([aad, details.context, details.title, details.venue, details.when]));
    if (row.sealed && row.digest === digest) return true;
    if (!access) {
        await remove(store, details.nftId, true, details.block);
        return false;
    }
    check(store, access);
    const sealed = await seal(access.key, aad, JSON.stringify({ ...details, synced: Date.now() }));
    await save(store, { tickets: { ...store.tickets, [id]: { ...row, block: details.block, digest, sealed } } });
    return true;
};

const read = async (store: Store, access: Access, id: string): Promise<Ticket> => {
    check(store, access);
    const row = store.tickets[id];
    if (!row?.sealed) throw new Error("Open Tickets online to prepare this pass.");
    const data = await open(access.key, ticketScope(store, id, row.publicKey), row.sealed);
    return JSON.parse(data);
};

export const list = async (store: Store, access: Access) =>
    Promise.all(Object.keys(store.tickets).filter((id) => store.tickets[id].sealed).map((id) => read(store, access, id)));

export const display = async (store: Store, access: Access, nftId: number) => {
    const id = await keyId(store, nftId);
    const ticket = await read(store, access, id);
    if (ticket.nftId !== nftId) throw new Error("Open Tickets online to prepare this pass.");
    const proof = await present(store.tickets[id].privateKey, ticket.nftId, ticket.context);
    check(store, access);
    return { ticket, ...proof };
};
