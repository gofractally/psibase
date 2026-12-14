// EACH APP'S KEYS, FROM ITS OWN PRIVATE EXTENSION OF THE MASTER (the owner, 2026-12-13;
// packages/user/KeyRoots/APP-KEYS-DESIGN.md, sections 1 to 3).
//
// THE SAME FUNCTIONS, BYTE FOR BYTE, ARE `rust/psibase_app_keys` (`Master`, `Extension`). Both are held to one file
// of vectors (`rust/psibase_app_keys/vectors/app-keys.json`); a change here is a change there.
//
//   K(key, kind, fields…) = HMAC-SHA-256( key, u32le(1) || u8(kind) || chainId[32] || account u64le || fields… )
//                           (derive.ts's K: the suite, the network and the ACCOUNT are in every step. Kinds 1 to 7 are
//                           derive.ts's; 8 and 9 are the two key roots'.)
//
//   M        = K(P, 10, u32le(generation))                    THE APP-KEYS MASTER: one step from P, the vault secret
//                                                             from the passkey, of a kind of its own. Nothing leads
//                                                             from M to P, to the passkey's secret or to the account's
//                                                             owner and active keys.
//   E_app    = K(M, 11, app u64le)                            THE APP'S PRIVATE EXTENSION. Nothing published says
//                                                             anything about it.
//   plain    : d = K(E_app, 12, app u64le, u8(len) || label, u8(counter)) as a big-endian number, the counter from 0
//              until 1 <= d < n.   P = d*G, 33 bytes.         A KEY NOBODY CAN COMPUTE FROM ANYTHING PUBLISHED.
//   extended : seed = K(E_app, 13, app u64le, u8(len) || label, u8(counter))
//              I = HMAC-SHA-512( key = "psibase/app-xkey/v1", seed );  d = I[0..32] (the counter until it is a key),
//              c = I[32..64].   XPUB = serP(d*G) || c, 65 bytes: anybody derives its CHILDREN's public keys (BIP32
//              CKDpub, key-roots.ts; a child is a 64-bit selector that is not 0, as a path of three steps).
//   first contact : seed = K(M, 14, u8(counter));  I = HMAC-SHA-512( key = "psibase/first-contact/v1", seed )
//              THE ONE EXTENDED KEY AN ACCOUNT HAS FOR APPS IT NEVER OPENED: the child for an app is the app's
//              account number.
//   secret   = HKDF-SHA-256( salt = chainId, ikm = E_app,
//                info = "psibase/vault/app-secret/v1" || account u64le || app u64le || u16le(len) || context )
//
// `label`: 1 to 32 bytes of [a-z0-9][a-z0-9._-]*, the app's own choice, meaningful only under ITS extension. Each
// label is a step of its own: one label's key says nothing of another's.
//
// WHAT A LEAK COSTS. A plain key: that key. A child's private key together with its published extended key: that
// ONE extended key (`rootFromChild` in key-roots.ts is the subtraction) and so its other children; never the
// extension, another label, or M. So a child's private key never leaves the vault; and neither does anything else
// here that is private: what the vault answers is a public key, a KDF's output, or a signature.
//
// Nothing in this module stores anything or talks to anyone.
import { secp256k1 } from "@noble/curves/secp256k1";
import { hkdf } from "@noble/hashes/hkdf";
import { hmac } from "@noble/hashes/hmac";
import { sha256 } from "@noble/hashes/sha256";
import { sha512 } from "@noble/hashes/sha512";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import { VAULT_SUITE } from "./derive";
import { type AppScope, KeyRootError, MAX_CONTEXT, type Xprv, type Xpub, appPath, appPrivate, appPublic } from "./key-roots";

/** derive.ts's `K` kinds taken here. */
export const KIND = { master: 10, extension: 11, plain: 12, extended: 13, firstContact: 14 } as const;
export const XKEY_DOMAIN = "psibase/app-xkey/v1";
export const FIRST_CONTACT_DOMAIN = "psibase/first-contact/v1";
export const SECRET_DOMAIN = "psibase/vault/app-secret/v1";
/** The suite a row of the chain names for these keys. */
export const SUITE = 2;
/** The most bytes of a label. */
export const MAX_LABEL = 32;
const LABEL = /^[a-z0-9][a-z0-9._-]{0,31}$/;

const N = secp256k1.CURVE.n;

/** Whose keys: an account on a network. */
export interface Whose {
    chainId: Uint8Array;
    /** The account's number. */
    account: bigint;
}

const u32le = (v: number) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, v, true);
    return b;
};
const u64le = (v: bigint) => {
    const b = new Uint8Array(8);
    new DataView(b.buffer).setBigUint64(0, v, true);
    return b;
};
const big = (bytes: Uint8Array) => BigInt("0x" + Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(""));
const need = (bytes: Uint8Array, n: number, what: string) => {
    if (!(bytes instanceof Uint8Array) || bytes.length !== n) throw new KeyRootError("invalid-input", `${what} must be ${n} bytes`);
    return bytes;
};
const numbered = (n: bigint, what: string) => {
    if (typeof n !== "bigint" || n <= 0n || n >= 1n << 64n) throw new KeyRootError("invalid-input", `${what} is an account's number`);
    return n;
};
const isKey = (bytes: Uint8Array) => {
    const d = big(bytes);
    return d >= 1n && d < N;
};

const K = (key: Uint8Array, what: string, whose: Whose, kind: number, ...fields: Uint8Array[]) =>
    hmac(sha256, need(key, 32, what), concatBytes(u32le(VAULT_SUITE), Uint8Array.of(kind), need(whose.chainId, 32, "chain id"), u64le(numbered(whose.account, "the account")), ...fields));

/** Whether `label` is one: 1 to 32 bytes of `[a-z0-9][a-z0-9._-]*`. */
export const isLabel = (label: unknown): label is string => typeof label === "string" && LABEL.test(label);

const labelled = (label: string) => {
    if (!isLabel(label)) throw new KeyRootError("invalid-input", `a label is 1 to ${MAX_LABEL} of a-z, 0-9, '.', '_' and '-', and starts with a letter or a digit`);
    const bytes = utf8ToBytes(label);
    return concatBytes(Uint8Array.of(bytes.length), bytes);
};

/** An extended private key from `K(key, kind, fields…, counter)` under `domain`: the counter rises until it is a key. */
const extendedFrom = (key: Uint8Array, what: string, whose: Whose, kind: number, domain: string, ...fields: Uint8Array[]): Xprv => {
    for (let counter = 0; counter < 256; ++counter) {
        const seed = K(key, what, whose, kind, ...fields, Uint8Array.of(counter));
        const i = hmac(sha512, utf8ToBytes(domain), seed);
        seed.fill(0);
        if (isKey(i.subarray(0, 32))) {
            const out = { key: i.slice(0, 32), chainCode: i.slice(32) };
            i.fill(0);
            return out;
        }
        i.fill(0);
    }
    throw new KeyRootError("invalid-key", "key derivation failed");
};

/**
 * M, THE APP-KEYS MASTER of an account, from P (the vault secret from the passkey; never a V that is not P).
 * `generation`: 0; another gives a master this one does not lead to. The vault's own: the caller wipes it. It is
 * what a terminal is handed (cli-login/terminal-roots.ts), and nothing else of the vault's is.
 */
export const masterFrom = (p: Uint8Array, whose: Whose, generation: number): Uint8Array => {
    if (!Number.isInteger(generation) || generation < 0 || generation > 0xffffffff) throw new KeyRootError("invalid-input", "a generation is a 32-bit number");
    return K(p, "vault secret", whose, KIND.master, u32le(generation));
};

/** E_app, THE PRIVATE EXTENSION of `app` (its account number) under the master. The caller wipes it. */
export const extensionOf = (m: Uint8Array, whose: Whose, app: bigint): Uint8Array => K(m, "the master", whose, KIND.extension, u64le(numbered(app, "the app")));

/** THE PRIVATE KEY of the app's PLAIN key under `label`. For the vault alone, to use and wipe. */
export const plainPrivate = (e: Uint8Array, whose: Whose, app: bigint, label: string): Uint8Array => {
    const fields = [u64le(numbered(app, "the app")), labelled(label)];
    for (let counter = 0; counter < 256; ++counter) {
        const d = K(e, "the extension", whose, KIND.plain, ...fields, Uint8Array.of(counter));
        if (isKey(d)) return d;
        d.fill(0);
    }
    throw new KeyRootError("invalid-key", "key derivation failed");
};

/** THE PRIVATE EXTENDED KEY of the app's extended key under `label`. For the vault alone. */
export const extendedPrivate = (e: Uint8Array, whose: Whose, app: bigint, label: string): Xprv =>
    extendedFrom(e, "the extension", whose, KIND.extended, XKEY_DOMAIN, u64le(numbered(app, "the app")), labelled(label));

/** THE ACCOUNT'S FIRST-CONTACT PRIVATE EXTENDED KEY, from the master. For the vault alone. */
export const firstContactPrivate = (m: Uint8Array, whose: Whose): Xprv => extendedFrom(m, "the master", whose, KIND.firstContact, FIRST_CONTACT_DOMAIN);

/** The public key (compressed, 33 bytes) of a private one. */
export const publicKeyOf = (secret: Uint8Array): Uint8Array => {
    if (!isKey(need(secret, 32, "a private key"))) throw new KeyRootError("invalid-key", "not a key");
    return secp256k1.getPublicKey(secret, true);
};

/** The three BIP32 steps that are a child's selector (a 64-bit number that is not 0). */
export const childPath = appPath;
/** A CHILD'S PUBLIC KEY, by anybody, from a published extended key. For the first-contact key the selector is the app's account number. */
export const childPublic: (xpub: Xpub, selector: bigint) => Uint8Array = appPublic;
/** A CHILD'S PRIVATE KEY. FOR THE VAULT ALONE: with the published extended key it gives that extended key's private key. */
export const childPrivate: (xprv: Xprv, selector: bigint) => Uint8Array = appPrivate;

/**
 * A SECRET OF THE ACCOUNT'S OWN IN AN APP for `context` (1 to 256 bytes: what it is for, and that thing's
 * version): a KDF's output from the app's extension, the same on every device the passkey is used on. It is no key
 * of the curve and nothing of the app's keys can be had from it. This one IS handed to the app's plugin.
 */
export const appSecret = (e: Uint8Array, scope: AppScope, context: Uint8Array): Uint8Array => {
    if (!(context instanceof Uint8Array) || context.length === 0 || context.length > MAX_CONTEXT) throw new KeyRootError("invalid-input", `a context is 1 to ${MAX_CONTEXT} bytes`);
    const info = concatBytes(utf8ToBytes(SECRET_DOMAIN), u64le(numbered(scope.account, "the account")), u64le(numbered(scope.app, "the app")), Uint8Array.of(context.length & 0xff, context.length >>> 8), context);
    return hkdf(sha256, need(e, 32, "the extension"), need(scope.chainId, 32, "chain id"), info, 32);
};
