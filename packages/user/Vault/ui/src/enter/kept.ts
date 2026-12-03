// The grants a frame keeps in ITS storage, which in a browser that keeps a
// framed origin's storage apart is one app's partition (gofractally/
// psibase#2334, sections 1 and 4). Each is encrypted under a key made here
// that the browser will not export. It is still this origin's storage: no
// app's script reads it.
//
// A grant is checked every time it is used and dropped when it no longer
// stands (never by age):
// - the account's epoch moved past it (the account was signed out of this
//   browser everywhere, or keys were destroyed): `usable`;
// - the app is no longer entered as the account: Supervisor says so
//   (`dropAllBut`);
// - the chain names another signing key: a signature is then asked for by
//   another public key, this grant does not answer it, and the visitor is
//   taken through the hop, which replaces it.
import { bytesToHex } from "@noble/hashes/utils";

import { idOfPrivate } from "../keystore-codec";
import * as store from "../store";
import { type Grant, decodeGrant, encodeGrant } from "./grant";

interface KeptGrant {
    /** `grant:<chain hex>:<account>` */
    id: string;
    chain: string;
    account: string;
    app: string;
    epoch: number;
    /** When it was kept here (ms): the latest one kept for an app is who the app was last entered as. Absent on older records. */
    at?: number;
    /** The signing key by the name of its public key (keystore-codec.ts). Not secret. */
    publicId: string;
    key: CryptoKey;
    iv: Uint8Array;
    data: Uint8Array;
}

const PREFIX = "grant:";
const idOf = (chain: string, account: string) => `${PREFIX}${chain}:${account}`;
const bound = (id: string) => new TextEncoder().encode(`psibase/vault/grant-kept/v1\n${id}`);

/** The present epoch of each account, as the frame's page read it (epoch.ts): a missing one counts as moved on. */
export type Epochs = Record<string, number>;

export const keepGrant = async (grant: Grant): Promise<void> => {
    const chain = bytesToHex(grant.chainId);
    const id = idOf(chain, grant.account);
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plain = encodeGrant(grant);
    try {
        const data = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: bound(id) }, key, plain as BufferSource));
        await store.putRecord({
            id,
            chain,
            account: grant.account,
            app: grant.app,
            epoch: grant.epoch,
            at: Date.now(),
            publicId: idOfPrivate(grant.signingKey),
            key,
            iv,
            data,
        } satisfies KeptGrant);
    } finally {
        plain.fill(0);
    }
};

const usable = async (kept: KeptGrant | undefined, epochs: Epochs): Promise<KeptGrant | undefined> => {
    if (!kept) return undefined;
    const now = epochs[kept.account];
    if (now === undefined || kept.epoch < now) {
        // Behind: the account was signed out everywhere or keys were
        // destroyed since. (An epoch that cannot be read counts as that.)
        await store.deleteRecord(kept.id);
        return undefined;
    }
    return kept;
};

const opened = async (kept: KeptGrant): Promise<Grant> =>
    decodeGrant(
        new Uint8Array(
            await crypto.subtle.decrypt({ name: "AES-GCM", iv: kept.iv as BufferSource, additionalData: bound(kept.id) }, kept.key, kept.data as BufferSource),
        ),
    );

const all = async (): Promise<KeptGrant[]> => {
    const found: KeptGrant[] = [];
    for (const id of await store.idsWith(PREFIX)) {
        const kept = await store.getRecord<KeptGrant>(id);
        if (kept) found.push(kept);
    }
    return found;
};

/** The grant kept here for `account` on `chain` (hex), if it still stands. */
export const grantOf = async (chain: string, account: string, epochs: Epochs): Promise<Grant | undefined> => {
    const kept = await usable(await store.getRecord<KeptGrant>(idOf(chain, account)), epochs);
    return kept ? opened(kept) : undefined;
};

/** The grant kept here whose signing key has this public key's name, if it still stands. */
export const grantSigning = async (publicId: string, epochs: Epochs): Promise<Grant | undefined> => {
    for (const each of await all()) {
        if (each.publicId !== publicId) continue;
        const kept = await usable(each, epochs);
        if (kept) return opened(kept);
    }
    return undefined;
};

/** The accounts whose grants for `app` are kept here and still stand: nothing is opened to say so. */
export const heldFor = async (app: string, epochs: Epochs): Promise<{ account: string; at: number }[]> => {
    const held: { account: string; at: number }[] = [];
    for (const each of await all()) {
        if (each.app !== app) continue;
        if (await usable(each, epochs)) held.push({ account: each.account, at: each.at ?? 0 });
    }
    // The one kept last first: it is who the app was last entered as.
    return held.sort((a, b) => b.at - a.at);
};

/** Whether any grant is kept here for `account` (on any chain): nothing is opened to say so. */
export const hasGrant = async (account: string): Promise<boolean> => (await all()).some((g) => g.account === account);

/** Drops the grant kept here for `account`. */
export const dropGrant = async (account: string): Promise<void> => {
    for (const each of await all()) if (each.account === account) await store.deleteRecord(each.id);
};

/**
 * The app whose pages this is under is entered as `account`, or as nobody:
 * every grant here for another account is dropped (it was signed out of
 * this app).
 */
export const dropAllBut = async (account: string | null): Promise<void> => {
    for (const each of await all()) if (each.account !== account) await store.deleteRecord(each.id);
};
