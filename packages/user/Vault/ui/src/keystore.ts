// The key store of the network's plugins, kept by the vault (gofractally/
// psibase#2334, sections 3 and 8).
//
// `host:crypto` signs for an account by naming its public key. The private
// keys it signs with are here, on the vault's origin, and are used here:
// what goes back is a signature. A key never leaves once it is in.
//
// Two kinds of key are kept, each under its public key:
//
// - AN ACCOUNT'S ACTIVE KEY, of an account that has a passkey. The vault
//   derives it from the passkey and puts it here itself; it was never
//   anywhere else. It is encrypted under a key OF ITS OWN that the browser
//   will not export (made for this one record, kept with it), not under one
//   made from the vault secret: it stays usable until the account is signed
//   out of this browser or its vault is locked by its holder, with no end in
//   time (decided 3 December). A vault that was locked refuses to sign as
//   the account until its passkey unlocks it.
// - A KEY A CALLER HANDED IN (`import-key`): an account's key from a key
//   file, a key a plugin made for an account it is creating. The caller had
//   the key and gave it to the vault to keep; from then on it is here and
//   signs here. It is encrypted under a key of this origin that the
//   browser will not export.
//
// Both sit in this origin's IndexedDB. Only requests the Supervisor's own
// `host` service forwards reach them (answer.ts); an app's requests for
// its own keys have no operation that names one of these.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import { VaultError } from "./core";
import { type PrivateKey, idOfPrivate, idOfPublic, parsePkcs8, pemBody, signDigest } from "./keystore-codec";
import { chainId } from "./session";
import * as store from "./store";

interface Kept {
    id: string;
    /** Set for an account's active key: whose vault it is kept under. */
    account?: string;
    /** And on which chain (hex id): the vault is that account's on that chain. */
    chain?: string;
    /** An account's active key: the key it is encrypted under, this record's own, not exportable. */
    key?: CryptoKey;
    iv: Uint8Array;
    data: Uint8Array;
}

const recordId = (publicId: string) => `key:${publicId}`;
const bound = (id: string) => new TextEncoder().encode(`psibase/vault/keystore/v1\n${id}`);

const seal = async (key: CryptoKey, id: string, secret: PrivateKey): Promise<Pick<Kept, "iv" | "data">> => {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plain = new TextEncoder().encode(JSON.stringify({ curve: secret.curve, secret: bytesToHex(secret.secret) }));
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: bound(id) }, key, plain);
    plain.fill(0);
    return { iv, data: new Uint8Array(data) };
};

const unseal = async (key: CryptoKey, kept: Kept): Promise<PrivateKey> => {
    const plain = new Uint8Array(
        await crypto.subtle.decrypt(
            { name: "AES-GCM", iv: kept.iv as BufferSource, additionalData: bound(kept.id) },
            key,
            kept.data as BufferSource,
        ),
    );
    const { curve, secret } = JSON.parse(new TextDecoder().decode(plain)) as { curve: PrivateKey["curve"]; secret: string };
    plain.fill(0);
    return { curve, secret: hexToBytes(secret) };
};

/** This origin's own key for what callers hand in: made once, never exportable. */
const originKey = async (): Promise<CryptoKey> => {
    const kept = await store.getRecord<{ id: string; key: CryptoKey }>("keystore-key");
    if (kept) return kept.key;
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    // Another page of this origin may have made one in the same moment:
    // whichever was kept first is the one.
    await store.addRecord({ id: "keystore-key", key });
    return (await store.getRecord<{ id: string; key: CryptoKey }>("keystore-key"))!.key;
};

/** Whether `account`'s vault here was locked by its holder: there is one, and it is not unlocked. */
const lockedByHolder = async (account: string, chain: string): Promise<boolean> => {
    const id = store.vaultId(chain, account);
    if (!(await store.load(id))) return false;
    const v = await store.recall(id);
    v?.fill(0);
    return !v;
};

/**
 * Keeps an account's active key, which the vault has just derived from the
 * account's passkey, under a key of its own that cannot be exported.
 */
export const keepAccountKey = async (account: string, secret: PrivateKey): Promise<void> => {
    const id = recordId(idOfPrivate(secret));
    // An account has one active key: one that was kept for it before (its
    // key was replaced since) signs nothing any more, and goes.
    for (const other of await store.idsWith("key:")) {
        if (other !== id && (await store.getRecord<Kept>(other))?.account === account) await store.deleteRecord(other);
    }
    const chain = bytesToHex(await chainId());
    const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    await store.putRecord({ id, account, chain, key, ...(await seal(key, id, secret)) } satisfies Kept);
};

/**
 * Forgets the active key kept for `account` on this chain, whichever key it
 * is: when the account is signed out of this browser. (By account, not by
 * public key: the key kept here may be one from before the account's
 * signing key was replaced, which nobody else can name.)
 */
export const forgetAccountKey = async (account: string): Promise<void> => {
    const chain = bytesToHex(await chainId());
    for (const id of await store.idsWith("key:")) {
        const kept = await store.getRecord<Kept>(id);
        if (kept?.account === account && kept.chain === chain) await store.deleteRecord(id);
    }
};

/**
 * Whether a signing key is kept here for `account` on this chain. Nothing is
 * opened to say so, and which key it is is not said.
 */
export const keepsAccountKey = async (account: string): Promise<boolean> => {
    const chain = bytesToHex(await chainId());
    for (const id of await store.idsWith("key:")) {
        const kept = await store.getRecord<Kept>(id);
        if (kept?.account === account && kept.chain === chain) return true;
    }
    return false;
};

/** Keeps a key a caller handed in. Returns the name it is kept under. */
export const keepGivenKey = async (pem: string): Promise<string> => {
    const secret = parsePkcs8(pemBody(pem));
    try {
        const publicId = idOfPrivate(secret);
        const id = recordId(publicId);
        // An account's own key that is already here under its vault stays as it is.
        const there = await store.getRecord<Kept>(id);
        if (!there?.account) await store.putRecord({ id, ...(await seal(await originKey(), id, secret)) } satisfies Kept);
        return publicId;
    } finally {
        secret.secret.fill(0);
    }
};

export const forgetKey = async (publicKeyDer: Uint8Array): Promise<void> => {
    await store.deleteRecord(recordId(idOfPublic(publicKeyDer)));
};

/**
 * Signs a digest with the key kept for a public key. `transient`: a key the
 * caller handed in for the transaction it is making now (`import-key-
 * transient`); it comes with the request, signs, and is kept nowhere.
 */
export const signWithKept = async (publicKeyDer: Uint8Array, digest: Uint8Array, transient?: string): Promise<Uint8Array> => {
    const publicId = idOfPublic(publicKeyDer);
    let secret: PrivateKey | undefined;
    try {
        if (transient !== undefined) {
            secret = parsePkcs8(pemBody(transient));
            if (idOfPrivate(secret) !== publicId) throw new VaultError("invalid-input", "that is not the key that was handed in");
        } else {
            const kept = await store.getRecord<Kept>(recordId(publicId));
            if (!kept) throw new VaultError("no-key", `no key is kept for the public key ${publicId}`, { publicKey: publicId });
            // (The record says which vault: nothing is asked of the network to sign.)
            if (kept.account && kept.chain && (await lockedByHolder(kept.account, kept.chain)))
                throw new VaultError("locked", `${kept.account}'s vault is locked. Its passkey unlocks it.`, { account: kept.account });
            secret = await unseal(kept.key ?? (await originKey()), kept);
        }
        return signDigest(secret, digest);
    } finally {
        secret?.secret.fill(0);
    }
};

/** What the Supervisor's `host` service asks of the key store. */
export type KeyStoreOp =
    | { op: "ks/sign"; digest: string; publicKey: string; transient?: string }
    /** A key the caller holds, to be kept from now on. */
    | { op: "ks/import"; privateKey: string }
    | { op: "ks/delete"; publicKey: string };

export const keyStoreOp = async (request: KeyStoreOp): Promise<unknown> => {
    switch (request.op) {
        case "ks/sign":
            return {
                signature: bytesToHex(
                    await signWithKept(hexToBytes(request.publicKey), hexToBytes(request.digest), request.transient),
                ),
            };
        case "ks/import":
            return { publicKey: await keepGivenKey(request.privateKey) };
        case "ks/delete":
            await forgetKey(hexToBytes(request.publicKey));
            return {};
        default:
            throw new VaultError("invalid-input", "unknown operation");
    }
};
