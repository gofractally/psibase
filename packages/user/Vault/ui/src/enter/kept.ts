// The grants a frame keeps in ITS storage, which in a browser that keeps a
// framed origin's storage apart is one app's partition (gofractally/
// psibase#2334, sections 1 and 4). Each is encrypted under a key made here
// that the browser will not export. It is still this origin's storage: no
// app's script reads it.
//
// A grant is checked every time it is used and dropped when it no longer
// stands (by age only where it carries the vault secret, below):
// - the account's epoch is not the one it was made at (the account was
//   signed out of this browser everywhere, its vault was locked by its
//   holder, or keys were destroyed; or the epoch's cookie went and the
//   epoch was begun anew, epoch.ts): `usable`;
// - a newer one is placed for the same account: it takes the older one's
//   place (`keepGrant`);
// - the chain names another signing key: a signature is then asked for by
//   another public key, this grant does not answer it, and the visitor is
//   taken through the hop, which replaces it.
//
// THE DOCK'S GRANT CARRIES P (grant.ts, version 2), and is held to more:
// - IT STANDS `PORTABLE_STANDS_S` FROM WHEN IT WAS MADE and is then deleted,
//   whoever looks at it next (`usable`): the visitor is taken through the
//   hop, and the vault's own page places a new one;
// - P IS ANSWERED FROM ONLY WHILE THE CHAIN STILL NAMES THE GRANT'S SIGNING
//   KEY AS THE ACCOUNT'S (`vaultSecretKept`): once the key was replaced on
//   another device ("Sign out other devices") the grant is deleted, and
//   where the chain cannot be asked nothing is answered;
// - every grant that no longer stands is deleted whenever anything is asked
//   of the frame (`dropFallen`), not only when it is itself asked for.
//
// A GRANT STAYS WHEN THE APP IS ENTERED AS ANOTHER ACCOUNT. Several accounts'
// grants are kept side by side, and the one PLACED LAST (`at`) is who the
// app was last entered as. Going back to an account whose grant is here
// fetches nothing: the frame is told who, by a statement that account's own
// key signed, and notes that grant as placed now (`enteredAs`; statement.ts).
import { bytesToHex } from "@noble/hashes/utils";

import { idOfPrivate, signedBy } from "../keystore-codec";
import * as store from "../store";
import { DOCK_APP } from "./dock";
import { type Grant, decodeGrant, encodeGrant } from "./grant";

/** How long a grant that carries the vault secret stands from when it was made: 30 days. */
export const PORTABLE_STANDS_S = 30 * 24 * 60 * 60;

interface KeptGrant {
    /** `grant:<chain hex>:<account>` */
    id: string;
    chain: string;
    account: string;
    app: string;
    epoch: number;
    /** When it was placed here, or last stated to be who the app is entered as (ms): the latest for an app is who the app was last entered as. Absent on older records. */
    at?: number;
    /** Only on a grant that carries the vault secret: when it stops standing (seconds since 1970). */
    until?: number;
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
            ...(grant.portable ? { until: grant.time + PORTABLE_STANDS_S } : {}),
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
    if (now === undefined || kept.epoch !== now) {
        // Not the account's present epoch: the account was signed out
        // everywhere or keys were destroyed since, or the epoch's cookie
        // went and the epoch was begun anew (epoch.ts). AND WHERE THE
        // ACCOUNT'S EPOCH CANNOT BE READ THE GRANT GOES TOO, whatever
        // epoch its record says, and where it says none. This answers
        // as the one question of a kept key does (keystore.ts
        // `keptStands`), and is written out here: that file imports
        // this one.
        await store.deleteRecord(kept.id);
        return undefined;
    }
    if (kept.until !== undefined && Date.now() / 1000 >= kept.until) {
        // It carries the vault secret and its time is up.
        await store.deleteRecord(kept.id);
        return undefined;
    }
    return kept;
};

/**
 * Deletes every grant kept here that no longer stands. EACH IS TRIED WHATEVER BECAME OF THE OTHERS: one that the store
 * fails to delete stays, every other one that no longer stands goes, and this fails with the first failure once all
 * were tried. Where the listing itself fails, none is tried (`all`).
 */
export const dropFallen = async (epochs: Epochs): Promise<void> => {
    const failures: unknown[] = [];
    for (const each of await all()) await usable(each, epochs).catch((e: unknown) => void failures.push(e));
    if (failures.length) throw failures[0];
};

/**
 * The same, asked by a frame of the vault's as it starts under some page (frame.ts, through its worker): so a grant
 * that stopped standing while no frame was there (the account was signed out on the sign-in page, which is another
 * top-level page) is deleted when a page it was kept under is next opened, and not only when something is asked.
 * Where this is the vault's own storage there are no grants and nothing is looked at.
 */
export const dropFallenApart = async (epochs: Epochs): Promise<void> => {
    if (!(await store.seesOwnPage())) await dropFallen(epochs);
};

/**
 * THE APP WAS LOGGED OUT under whose pages this is (the app's own "Log out", done by Supervisor's frame there):
 * every grant kept here for `app` THAT CARRIES THE VAULT SECRET is deleted, whoever's it is. (A grant without it
 * stays, as it did: it signs as the account in that app and nothing more, and going back to the account fetches
 * nothing. statement.ts.) Returns how many went.
 *
 * EACH SUCH GRANT IS TRIED WHATEVER BECAME OF THE OTHERS: one that the store fails to delete stays, the rest go, and
 * this fails with the first failure once all were tried. WHERE THE LISTING ITSELF FAILS, NONE IS TRIED: the grants
 * kept here are all read before one is deleted (`all`), and a store that fails while they are read ends this there.
 */
export const dropSecretGrants = async (app: string): Promise<number> => {
    const failures: unknown[] = [];
    let dropped = 0;
    for (const each of await all()) {
        if (each.app !== app || each.until === undefined) continue;
        await store.deleteRecord(each.id).then(
            () => void ++dropped,
            (e: unknown) => void failures.push(e),
        );
    }
    if (failures.length) throw failures[0];
    return dropped;
};

/** What a grant held is wiped, but for what the caller took out of it first. */
export const wipeGrant = (grant: Grant): void => {
    grant.signingKey.secret.fill(0);
    grant.serviceSecret.fill(0);
    grant.settingsKey.fill(0);
    grant.partitionSecret.fill(0);
    grant.portable?.fill(0);
};

/** Whether the dock's grant is kept here for `account`, stands, and carries no vault secret: nothing is opened to say so. */
export const dockGrantWithoutSecret = async (chain: string, account: string, epochs: Epochs): Promise<boolean> => {
    const kept = await usable(await store.getRecord<KeptGrant>(idOf(chain, account)), epochs);
    return kept !== undefined && kept.app === DOCK_APP && kept.until === undefined;
};

/**
 * P of `account`, from the dock's grant kept here, if that grant still stands AND the chain names its signing key as
 * the account's present one. `chainKey`: the account's present signing key by the name of its public key
 * (keystore-codec.ts), as the chain says it now; it throws where the chain cannot be asked, and then this throws
 * too and nothing is answered. A grant whose key the chain no longer names is deleted. The caller wipes what it gets.
 */
export const vaultSecretKept = async (chain: string, account: string, epochs: Epochs, chainKey: (account: string) => Promise<string | undefined>): Promise<Uint8Array | undefined> => {
    const kept = await usable(await store.getRecord<KeptGrant>(idOf(chain, account)), epochs);
    if (!kept || kept.app !== DOCK_APP || kept.until === undefined) return undefined;
    if ((await chainKey(account)) !== kept.publicId) {
        await store.deleteRecord(kept.id);
        return undefined;
    }
    const grant = await opened(kept);
    const p = grant.portable ? Uint8Array.from(grant.portable) : undefined;
    wipeGrant(grant);
    return grant.app === DOCK_APP && grant.account === account && bytesToHex(grant.chainId) === chain ? p : (p?.fill(0), undefined);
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

/**
 * Drops every grant kept here for `account`, on whatever chain (the host was moved to a new one, and what was kept
 * for the old one is still here). EACH IS TRIED WHATEVER BECAME OF THE OTHERS: one that the store fails to delete
 * stays, the rest go, and this fails with the first failure once all were tried. Where the listing itself fails, none
 * is tried (`all`).
 */
export const dropGrant = async (account: string): Promise<void> => {
    const failures: unknown[] = [];
    for (const each of await all()) if (each.account === account) await store.deleteRecord(each.id).catch((e: unknown) => void failures.push(e));
    if (failures.length) throw failures[0];
};

/**
 * The app whose pages this is under is entered as `account`, on the word of
 * a statement (statement.ts) whose fields the caller has checked: here, that
 * a grant for the account and this app is kept and still stands, and that
 * `signature` is one over `digest` by THAT GRANT'S OWN signing key. If so
 * the grant is noted as the one placed last, and nothing else of it changes.
 * False, and nothing changed, if not.
 */
export const enteredAs = async (chain: string, account: string, app: string, epochs: Epochs, digest: Uint8Array, signature: Uint8Array): Promise<boolean> => {
    const kept = await usable(await store.getRecord<KeptGrant>(idOf(chain, account)), epochs);
    if (!kept || kept.app !== app || kept.account !== account) return false;
    const grant = await opened(kept);
    try {
        if (grant.account !== account || grant.app !== app || bytesToHex(grant.chainId) !== chain) return false;
        if (!signedBy(grant.signingKey, digest, signature)) return false;
    } finally {
        wipeGrant(grant);
    }
    await store.putRecord({ ...kept, at: Date.now() } satisfies KeptGrant);
    return true;
};
