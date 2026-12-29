import { utf8ToBytes } from "@noble/hashes/utils";

import { K, type Scope, accountNumber } from "../derive";

export const SEALED_RUN_KIND = 15;
export const RECORD_VERSION = 1;
const NONCE = 12;
const TAG = 16;
export const RECORD_OVERHEAD = 1 + NONCE + TAG;
const DOMAIN = utf8ToBytes("psibase/vault/sealed-run/v1");

/**
 * Safety: the key is made from the vault secret, the network, the account, the app and the SHA-256 of the module's
 * bytes, so what one app's module sealed opens for no other app, module, account or network.
 */
export const sealedRunKey = (p: Uint8Array, scope: Scope, app: string, moduleHash: Uint8Array): Uint8Array => {
    if (!(moduleHash instanceof Uint8Array) || moduleHash.length !== 32) throw new Error("a module's hash must be 32 bytes");
    const number = accountNumber(app);
    if (number === 0n) throw new Error("the app is not an account's name");
    const of = new Uint8Array(8);
    new DataView(of.buffer).setBigUint64(0, number, true);
    return K(p, "vault secret", scope, SEALED_RUN_KIND, of, moduleHash);
};

export const recordKey = (key: Uint8Array): Promise<CryptoKey> => crypto.subtle.importKey("raw", key as BufferSource, "AES-GCM", false, ["encrypt", "decrypt"]);

export const sealRecord = async (key: CryptoKey, plain: Uint8Array): Promise<Uint8Array> => {
    const nonce = crypto.getRandomValues(new Uint8Array(NONCE));
    const data = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: DOMAIN as BufferSource }, key, plain as BufferSource));
    const out = new Uint8Array(1 + NONCE + data.length);
    out[0] = RECORD_VERSION;
    out.set(nonce, 1);
    out.set(data, 1 + NONCE);
    return out;
};

export const openRecord = async (key: CryptoKey, sealed: Uint8Array): Promise<Uint8Array | undefined> => {
    if (sealed.length < RECORD_OVERHEAD || sealed[0] !== RECORD_VERSION) return undefined;
    try {
        return new Uint8Array(
            await crypto.subtle.decrypt({ name: "AES-GCM", iv: sealed.subarray(1, 1 + NONCE) as BufferSource, additionalData: DOMAIN as BufferSource }, key, sealed.subarray(1 + NONCE) as BufferSource),
        );
    } catch {
        return undefined;
    }
};
