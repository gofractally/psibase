// Unlocking, making and locking a vault: the steps shared by the vault's
// own page and its frame.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import { Keys } from "./core";
import { rootFrom, wrapKey } from "./derive";
import { createPasskey, readSecret } from "./passkey";
import * as store from "./store";

/** The host of the network: this page's host without its first label. */
export const rootHost = () => location.host.slice(location.host.indexOf(".") + 1);
export const supervisorOrigin = () => `${location.protocol}//supervisor.${rootHost()}`;

let chain: Promise<Uint8Array> | undefined;
/** The network's id, asked of this host once. */
export const chainId = () =>
    (chain ??= fetch("/common/chainid")
        .then((r) => {
            if (!r.ok) throw new Error("The network could not be asked which it is.");
            return r.json();
        })
        .then((hex: string) => hexToBytes(hex.toLowerCase())));

export const idOf = async (account: string) => store.vaultId(bytesToHex(await chainId()), account);

export type State = "none" | "locked" | "unlocked";

export const stateOf = async (account: string): Promise<State> => {
    const id = await idOf(account);
    const record = await store.load(id);
    if (!record) return "none";
    return (await store.recall(id)) ? "unlocked" : "locked";
};

/** The account's keys, if its vault is unlocked in this browser. */
export const keysOf = async (account: string): Promise<Keys | undefined> => {
    const v = await store.recall(await idOf(account));
    return v ? new Keys(v, { chainId: await chainId(), account }) : undefined;
};

/** Makes the account's vault: a new secret, wrapped under a new passkey. */
export const createVault = async (account: string, onSecondTouch: () => void) => {
    const id = await idOf(account);
    if (await store.load(id)) throw new Error("This account already has a vault in this browser.");
    const { credentialId, secret } = await createPasskey(rootHost().replace(/:\d+$/, ""), account, onSecondTouch);
    const chainBytes = await chainId();
    const root = rootFrom(chainBytes, secret);
    secret.fill(0);
    const v = crypto.getRandomValues(new Uint8Array(32));
    await store.create(id, await store.wrap(id, wrapKey(chainBytes, root, account), credentialId, v));
    root.fill(0);
    await store.remember(id, v);
    v.fill(0);
};

/** Unlocks the account's vault with one of its passkeys. */
export const unlockVault = async (account: string) => {
    const id = await idOf(account);
    const record = await store.load(id);
    if (!record) throw new Error("This account has no vault in this browser.");
    const { credentialId, secret } = await readSecret(record.wrappers.map((w) => w.credentialId));
    const chainBytes = await chainId();
    const root = rootFrom(chainBytes, secret);
    secret.fill(0);
    const wrapper = record.wrappers.find((w) => bytesToHex(w.credentialId) === bytesToHex(credentialId));
    if (!wrapper) throw new Error("That passkey is not one of this vault's.");
    let v: Uint8Array;
    try {
        v = await store.unwrap(id, wrapKey(chainBytes, root, account), wrapper);
    } catch {
        // The vault is never replaced because it would not open.
        throw new Error("That passkey did not open this vault.");
    } finally {
        root.fill(0);
    }
    await store.remember(id, v);
    v.fill(0);
};

export const lockVault = async (account: string) => store.lock(await idOf(account));
