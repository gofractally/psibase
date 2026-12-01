// The list of a passkey's accounts (gofractally/psibase#2275, section 4.2).
//
// The keys of an account depend on its name and sequence values, so a
// passkey alone does not say which accounts exist. The list is kept on the
// node as one opaque blob of fixed size, stored at a locator and sealed
// with a key that both come from the passkey's root. Both are the vault's
// (Vault passkey/list.ts): this page asks the vault where the list is, has
// it sealed and opened there, and carries the blob to and from the node.
// Writes are signed by the guest key, in the vault, and sent with the guest
// session's token: the node binds the locator to that passkey identity on
// the first write. Reads need neither.
import type { ListedAccount } from "../../../../Vault/ui/src/passkey/wire";
import { hexToBytes, sha256Hex } from "./key-format";
import { type Unlocked, listLocator, openList, sealList } from "./passkey";

export type { ListedAccount };

export interface AccountList {
    accounts: ListedAccount[];
    /** The version the node holds; 0 when nothing is stored yet. */
    version: number;
}

/** The text the guest key signs for a write. */
export const writeMessage = (locatorHex: string, version: number, blob: Uint8Array) =>
    `psibase account list\n${locatorHex}\n${version}\n${sha256Hex(blob)}`;

export interface ListStore {
    /** Base address of the service that keeps the list. */
    origin: string;
    /** What the passkey unlocked: the vault finds, seals and opens the list with it. */
    unlocked: Unlocked;
    /** The guest session token: the node takes writes from a signed-in passkey only. */
    token: string;
}

export const fetchList = async (store: ListStore): Promise<AccountList> => {
    const res = await fetch(`${store.origin}/list/${await listLocator(store.unlocked)}`);
    if (res.status === 404) return { accounts: [], version: 0 };
    if (!res.ok) throw new Error("Could not read your account list.");
    const reply = (await res.json()) as { blob: string; version: number };
    return {
        accounts: await openList(store.unlocked, reply.blob),
        version: reply.version,
    };
};

/**
 * Applies `change` to the stored list and writes it back. A write that lost
 * a race with another device is read again and retried.
 */
export const updateList = async (
    store: ListStore,
    change: (accounts: ListedAccount[]) => ListedAccount[],
): Promise<ListedAccount[]> => {
    const locatorHex = await listLocator(store.unlocked);
    let lastStatus = 0;
    for (let attempt = 0; attempt < 3; ++attempt) {
        const current = await fetchList(store);
        const accounts = change(current.accounts);
        const blob = await sealList(store.unlocked, accounts);
        const version = current.version + 1;
        const res = await fetch(`${store.origin}/list/${locatorHex}`, {
            method: "PUT",
            headers: {
                "Content-Type": "application/json",
                Authorization: `Bearer ${store.token}`,
            },
            body: JSON.stringify({
                blob,
                key: store.unlocked.guest.publicKey,
                version,
                sig: await store.unlocked.guest.sign(writeMessage(locatorHex, version, hexToBytes(blob))),
            }),
        });
        if (res.ok) return accounts;
        lastStatus = res.status;
        if (res.status !== 409) break;
    }
    throw new Error(`Could not save your account list (${lastStatus}).`);
};

/** `accounts` with `entry` added or replaced. */
export const withAccount = (accounts: ListedAccount[], entry: ListedAccount) => [
    ...accounts.filter((a) => a.name !== entry.name),
    entry,
];
