// AN ACCOUNT'S KEY ROOTS, AND ITS KEY IN EVERY APP (the owner's ruling of 2026-12-12; README, "Key roots").
//
// An account publishes two EXTENDED PUBLIC KEYS on secp256k1, once, for the account and not for any app: one that
// things are sealed to (`enc`), one that signatures are checked under (`sig`). From a root and an app's account
// number anybody derives the account's public key IN THAT APP by BIP32 public derivation, with nothing asked of the
// account: an account can be written to in an app it has never opened. The holder of the root's private key derives
// the matching private key by BIP32 private derivation.
//
// THE SAME FUNCTIONS, BYTE FOR BYTE, ARE `rust/psibase_app_keys` (the services' tests, the client plugins, the
// terminal). Both are held to the official BIP32 vectors and to one file of vectors of their own
// (`rust/psibase_app_keys/vectors/`); a change here is a change there.
//
//   THE ROOT (private; a HARDENED derivation from the vault secret P, on a path of its own):
//     seed    = HMAC-SHA-256( P, u32le(1) || u8(kind) || chainId[32] || account u64le || u8(counter) )
//               kind 8: the root things are sealed to; 9: the root that signs. (derive.ts's K; kinds 1 to 7 are its.)
//     I       = HMAC-SHA-512( key = "psibase/key-root/v1", seed )
//     d_root  = I[0..32] as a big-endian number (the counter rises from 0 until 1 <= d_root < n);  c_root = I[32..64]
//     XPUB    = serP(d_root * G)[33] || c_root[32]                                   65 bytes: WHAT THE CHAIN HOLDS
//
//   AN APP'S KEY (BIP32, non-hardened steps only): the app's account number is 64 bits and a child index is 31, so
//   the app is a PATH OF THREE steps, the number's bits from the top:
//     i1 = bits 63..42 (22 bits)    i2 = bits 41..21 (21 bits)    i3 = bits 20..0 (21 bits)
//     CKDpub((K, c), i):   I = HMAC-SHA-512( key = c, serP(K) || ser32(i) );  K_i = K + I[0..32]*G;  c_i = I[32..64]
//     CKDpriv((k, c), i):  the same I;                                        k_i = (k + I[0..32]) mod n
//     A step whose I[0..32] >= n, or whose child is the point at infinity (the scalar 0), HAS NO KEY, as BIP32
//     says. BIP32 goes on to the next index there; an app's path is fixed, and the next index is another app's, so
//     here the derivation FAILS (`KeyRootError`, "invalid-child") on both sides alike. It happens to one root and
//     app in 2^127.
//
//   SEALING TO AN APP'S KEY (a KEM; the suite is `psibase-k1-hkdf-sha256-aes256gcm-v1`):
//     eph     = e*G for a fresh e;   Z = x( e * P_app ) = x( d_app * eph )           32 bytes; never given out
//     secret  = HKDF-SHA-256( salt = chainId, ikm = Z,
//                 info = "psibase/vault/app-kem/v1" || account u64le || app u64le || eph[33] || P_app[33] || context )
//     box     = eph[33] || AES-256-GCM( key, nonce, plaintext, aad = context )
//               key[32] || nonce[12] = HKDF-SHA-256( salt = none, ikm = secret, info = "psibase/app-seal/v1" )
//     One `eph` seals one box. The vault gives an app `secret` (a KDF's output, good for that one box), never Z and
//     never d_app.
//
//   SIGNING UNDER AN APP'S KEY (the sig root's child): ECDSA on secp256k1, RFC 6979, low S, r || s (64 bytes), over
//     SHA-256( "psibase/vault/app-sign/v1" || chainId[32] || account u64le || app u64le
//              || u16le(len(context)) || context || digest[32] )
//   so a signature under an app's key is never a signature of anything else.
//
//   A SECRET OF THE ACCOUNT'S OWN IN AN APP (`appSecret`; what an app keeps its own data on a device under):
//     secret  = HKDF-SHA-256( salt = chainId, ikm = d_root[32] || c_root[32]   (the root things are sealed to),
//                 info = "psibase/vault/app-secret/v1" || account u64le || app u64le || u16le(len(context)) || context )
//   From the ROOT and not from the app's child key, and through a KDF: it is no key of the curve, neither scalar
//   can be had from it, and no `decapsulate` or `signFor` makes it (other domains; their key material is a 32-byte
//   shared point or a scalar, this one's is the root's 64 bytes). The same wherever the passkey is; another for
//   every app and every context; it changes only when the root does (another passkey).
//
//   `context` (at most 256 bytes, in both) is THE CALLER'S LABEL: the app's message type and its schema's version.
//   It is in the KEM's info, a box's additional data and the signed bytes, so what was sealed or signed as one kind
//   of message does not open or verify as another.
//
// !!! WHAT IT COSTS, AND THE RULE THAT FOLLOWS. Non-hardened derivation means: THE PUBLISHED ROOT PLUS ANY ONE APP'S
// PRIVATE KEY GIVES THE ROOT'S PRIVATE KEY (`rootFromChild` below is that subtraction; the test holds it up), and
// with it the account's key in every app. So `appPrivate` and `rootPrivate` are for the vault's own use, where the
// key is used and wiped. NOTHING THE VAULT ANSWERS IS ONE OF THEM, and no grant carries one (README).
//
// Nothing in this module stores anything or talks to anyone.
import { secp256k1 } from "@noble/curves/secp256k1";
import { hkdf } from "@noble/hashes/hkdf";
import { hmac } from "@noble/hashes/hmac";
import { sha256 } from "@noble/hashes/sha256";
import { sha512 } from "@noble/hashes/sha512";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import { VAULT_SUITE, accountNumber } from "./derive";

/** Which root: the one things are sealed to, or the one that signs. They are separate secrets. */
export type RootKind = "enc" | "sig";

/** derive.ts's `K` kinds taken here (1 to 7 are derive.ts's own; 5 is kept free there). */
export const ROOT_KIND: Record<RootKind, number> = { enc: 8, sig: 9 };
export const ROOT_DOMAIN = "psibase/key-root/v1";
export const KEM_DOMAIN = "psibase/vault/app-kem/v1";
export const SEAL_DOMAIN = "psibase/app-seal/v1";
export const SIGN_DOMAIN = "psibase/vault/app-sign/v1";
export const SECRET_DOMAIN = "psibase/vault/app-secret/v1";
/** The suite a row of the chain names: this file's, whole. */
export const SUITE = 1;
/** An extended public key as the chain holds it: the compressed point, then the chain code. */
export const XPUB_LEN = 65;
/** The most bytes of an app's own context in a KEM's info and a box's additional data. */
export const MAX_CONTEXT = 256;

const N = secp256k1.CURVE.n;
const Point = secp256k1.ProjectivePoint;

export type KeyRootCode = "invalid-child" | "invalid-key" | "invalid-input";
/** Why a key could not be made or used. `invalid-child`: BIP32's "this child has no key". */
export class KeyRootError extends Error {
    constructor(
        public code: KeyRootCode,
        message: string,
    ) {
        super(message);
    }
}

/** A private extended key: the vault's alone. */
export interface Xprv {
    key: Uint8Array;
    chainCode: Uint8Array;
}
/** A public extended key: what anybody has. */
export interface Xpub {
    key: Uint8Array;
    chainCode: Uint8Array;
}

const u32le = (v: number) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, v, true);
    return b;
};
const u32be = (v: number) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, v, false);
    return b;
};
const u64le = (v: bigint) => {
    const b = new Uint8Array(8);
    new DataView(b.buffer).setBigUint64(0, v, true);
    return b;
};
const big = (bytes: Uint8Array) => BigInt("0x" + Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(""));
const bytes32 = (n: bigint) => {
    const out = new Uint8Array(32);
    for (let i = 31; i >= 0; --i) {
        out[i] = Number(n & 0xffn);
        n >>= 8n;
    }
    return out;
};
const need = (bytes: Uint8Array, n: number, what: string) => {
    if (!(bytes instanceof Uint8Array) || bytes.length !== n) throw new KeyRootError("invalid-input", `${what} must be ${n} bytes`);
    return bytes;
};
const numberOf = (name: string, what: string) => {
    const n = accountNumber(name);
    if (n === 0n) throw new KeyRootError("invalid-input", `${what} is not an account name`);
    return n;
};
const scalarOf = (secret: Uint8Array, what: string) => {
    const d = big(need(secret, 32, what));
    if (d < 1n || d >= N) throw new KeyRootError("invalid-key", `${what} is not a key`);
    return d;
};
/** A compressed point of the curve that is not the point at infinity, or an error. */
const pointOf = (key: Uint8Array, what: string) => {
    need(key, 33, what);
    if (key[0] !== 2 && key[0] !== 3) throw new KeyRootError("invalid-key", `${what} is not a compressed point`);
    try {
        const point = Point.fromHex(key);
        point.assertValidity();
        return point;
    } catch {
        throw new KeyRootError("invalid-key", `${what} is not a point of the curve`);
    }
};

// -------------------------------------------------------------- the roots

/**
 * A ROOT'S PRIVATE EXTENDED KEY of `account`, from P (the vault secret from the passkey; never a V that is not P).
 * The vault's own, like P: the caller wipes both halves.
 */
export const rootPrivate = (p: Uint8Array, chainId: Uint8Array, account: string, kind: RootKind): Xprv => {
    if (kind !== "enc" && kind !== "sig") throw new KeyRootError("invalid-input", "a root is the one sealed to or the one that signs");
    const head = concatBytes(u32le(VAULT_SUITE), Uint8Array.of(ROOT_KIND[kind]), need(chainId, 32, "chain id"), u64le(numberOf(account, "account")));
    for (let counter = 0; counter < 256; ++counter) {
        const seed = hmac(sha256, need(p, 32, "vault secret"), concatBytes(head, Uint8Array.of(counter)));
        const i = hmac(sha512, utf8ToBytes(ROOT_DOMAIN), seed);
        seed.fill(0);
        const d = big(i.subarray(0, 32));
        if (d >= 1n && d < N) {
            const out = { key: i.slice(0, 32), chainCode: i.slice(32) };
            i.fill(0);
            return out;
        }
        i.fill(0);
    }
    throw new KeyRootError("invalid-key", "key derivation failed");
};

/** The public extended key of a private one. */
export const publicOf = (xprv: Xprv): Xpub => {
    scalarOf(xprv.key, "the private key");
    return { key: secp256k1.getPublicKey(xprv.key, true), chainCode: need(xprv.chainCode, 32, "chain code").slice() };
};

/** A root as the chain holds it: 65 bytes. */
export const encodeXpub = (xpub: Xpub): Uint8Array => concatBytes(need(xpub.key, 33, "public key"), need(xpub.chainCode, 32, "chain code"));

/** A root read from the chain, CHECKED before anything is made from it: 65 bytes, a point of the curve. */
export const decodeXpub = (bytes: Uint8Array): Xpub => {
    need(bytes, XPUB_LEN, "a root");
    pointOf(bytes.subarray(0, 33), "a root's key");
    return { key: bytes.slice(0, 33), chainCode: bytes.slice(33) };
};

// --------------------------------------------------------- BIP32's steps

export const HARDENED = 0x80000000;

const checkIndex = (index: number) => {
    if (!Number.isInteger(index) || index < 0 || index > 0xffffffff) throw new KeyRootError("invalid-input", "a child index is a 32-bit number");
};

/** What one step adds, from I: BIP32's validity rule for I[0..32]. */
const tweakOf = (i: Uint8Array): bigint => {
    const t = big(i.subarray(0, 32));
    if (t >= N) throw new KeyRootError("invalid-child", "this child has no key (BIP32: I_L is not below the order)");
    return t;
};

/** BIP32 CKDpub: non-hardened indexes only. */
export const ckdPub = (parent: Xpub, index: number): Xpub => {
    checkIndex(index);
    if (index >= HARDENED) throw new KeyRootError("invalid-input", "a hardened child cannot be made from a public key");
    const point = pointOf(parent.key, "the parent key");
    const i = hmac(sha512, need(parent.chainCode, 32, "chain code"), concatBytes(parent.key, u32be(index)));
    return ckdPubWith(point, i);
};

/** The rest of CKDpub once I is known. Apart so that the two "no key" cases can be tested with an I that has them. */
export const ckdPubWith = (parent: InstanceType<typeof Point>, i: Uint8Array): Xpub => {
    const t = tweakOf(need(i, 64, "I"));
    const child = t === 0n ? parent : parent.add(Point.BASE.multiply(t));
    if (child.equals(Point.ZERO)) throw new KeyRootError("invalid-child", "this child has no key (BIP32: the point at infinity)");
    return { key: child.toRawBytes(true), chainCode: i.slice(32) };
};

/** BIP32 CKDpriv. THE VAULT ALONE holds what it returns; the caller wipes it. */
export const ckdPriv = (parent: Xprv, index: number): Xprv => {
    checkIndex(index);
    const k = scalarOf(parent.key, "the parent key");
    const data = index >= HARDENED ? concatBytes(Uint8Array.of(0), parent.key, u32be(index)) : concatBytes(secp256k1.getPublicKey(parent.key, true), u32be(index));
    const i = hmac(sha512, need(parent.chainCode, 32, "chain code"), data);
    data.fill(0);
    try {
        return ckdPrivWith(k, i);
    } finally {
        i.fill(0);
    }
};

/** The rest of CKDpriv once I is known (see `ckdPubWith`). */
export const ckdPrivWith = (parent: bigint, i: Uint8Array): Xprv => {
    const t = tweakOf(need(i, 64, "I"));
    const child = (parent + t) % N;
    if (child === 0n) throw new KeyRootError("invalid-child", "this child has no key (BIP32: the key is zero)");
    return { key: bytes32(child), chainCode: i.slice(32) };
};

// ------------------------------------------------------------- an app

/** The three child indexes that are an app: its account number's bits from the top, 22, 21 and 21 of them. */
export const appPath = (app: bigint): [number, number, number] => {
    if (typeof app !== "bigint" || app <= 0n || app >= 1n << 64n) throw new KeyRootError("invalid-input", "an app is an account's number");
    return [Number(app >> 42n), Number((app >> 21n) & 0x1fffffn), Number(app & 0x1fffffn)];
};

/** An app's account number, from its name. */
export const appNumber = (app: string): bigint => numberOf(app, "the app");

/**
 * THE ACCOUNT'S PUBLIC KEY IN AN APP, from a root the chain holds for the account: compressed, 33 bytes. Anybody can
 * make it; the account need never have opened the app.
 */
export const appPublic = (root: Xpub, app: bigint): Uint8Array => appPath(app).reduce(ckdPub, root).key;

/**
 * THE ACCOUNT'S PRIVATE KEY IN AN APP, from the root's private key. FOR THE VAULT ALONE, to use and wipe: whoever is
 * given this has the root (`rootFromChild`) and with it the account's key in every app.
 */
export const appPrivate = (root: Xprv, app: bigint): Uint8Array => {
    let node = root;
    for (const index of appPath(app)) {
        const next = ckdPriv(node, index);
        if (node !== root) {
            node.key.fill(0);
            node.chainCode.fill(0);
        }
        node = next;
    }
    node.chainCode.fill(0);
    return node.key;
};

/**
 * WHAT A LEAKED CHILD GIVES AWAY: the parent's private key, from one child's private key and the parent's PUBLIC
 * extended key. Nothing calls this but the test that keeps the fact in view.
 */
export const rootFromChild = (child: Uint8Array, parent: Xpub, index: number): Uint8Array => {
    const i = hmac(sha512, parent.chainCode, concatBytes(parent.key, u32be(index)));
    return bytes32((((big(need(child, 32, "child key")) - big(i.subarray(0, 32))) % N) + N) % N);
};

// ---------------------------------------------------------------- the KEM

/** Whose key, in which app, on which network: what a secret and a signature are bound to. */
export interface AppScope {
    chainId: Uint8Array;
    account: bigint;
    app: bigint;
}

const scopeOf = (scope: AppScope) => {
    need(scope.chainId, 32, "chain id");
    for (const n of [scope.account, scope.app]) if (typeof n !== "bigint" || n <= 0n || n >= 1n << 64n) throw new KeyRootError("invalid-input", "an account's number is asked for");
    return scope;
};
const contextOf = (context: Uint8Array) => {
    if (!(context instanceof Uint8Array) || context.length > MAX_CONTEXT) throw new KeyRootError("invalid-input", `a context is at most ${MAX_CONTEXT} bytes`);
    return context;
};

const kemSecret = (z: Uint8Array, scope: AppScope, eph: Uint8Array, appKey: Uint8Array, context: Uint8Array): Uint8Array =>
    hkdf(sha256, z, scopeOf(scope).chainId, concatBytes(utf8ToBytes(KEM_DOMAIN), u64le(scope.account), u64le(scope.app), eph, appKey, contextOf(context)), 32);

/** x( secret * point ): the raw shared value. Never returned by anything that answers a caller. */
const shared = (secret: Uint8Array, point: Uint8Array): Uint8Array => secp256k1.getSharedSecret(secret, point, true).slice(1);

/**
 * THE SENDER'S HALF: a secret for one box to `appKey` (the account's public key in the app), and what the receiver
 * needs to make it again. `ephemeral`: 32 fresh random bytes, used once (a scalar; the caller wipes it).
 */
export const encapsulate = (appKey: Uint8Array, scope: AppScope, context: Uint8Array, ephemeral: Uint8Array): { eph: Uint8Array; secret: Uint8Array } => {
    pointOf(appKey, "the app's key");
    scalarOf(ephemeral, "the one-time key");
    const eph = secp256k1.getPublicKey(ephemeral, true);
    const z = shared(ephemeral, appKey);
    try {
        return { eph, secret: kemSecret(z, scope, eph, appKey, context) };
    } finally {
        z.fill(0);
    }
};

/** THE RECEIVER'S HALF, in the vault: the same secret from the app's PRIVATE key. `eph` is checked to be a point. */
export const decapsulate = (appSecret: Uint8Array, scope: AppScope, context: Uint8Array, eph: Uint8Array): Uint8Array => {
    scalarOf(appSecret, "the app's key");
    pointOf(eph, "the one-time key");
    const z = shared(appSecret, eph);
    try {
        return kemSecret(z, scope, eph, secp256k1.getPublicKey(appSecret, true), context);
    } finally {
        z.fill(0);
    }
};

// ------------------------------------------------- an app's own secret

const u16le = (v: number) => Uint8Array.of(v & 0xff, (v >> 8) & 0xff);

/**
 * A SECRET OF THE ACCOUNT'S OWN IN AN APP, for `context` (1 to 256 bytes): the formula is at the top of this file.
 * IN THE VAULT, from the private extended key of the root things are sealed to. A KDF's output: what an app is
 * given, and nothing a key can be had from.
 */
export const appSecret = (root: Xprv, scope: AppScope, context: Uint8Array): Uint8Array => {
    scopeOf(scope);
    if (contextOf(context).length === 0) throw new KeyRootError("invalid-input", "a context is at least one byte");
    scalarOf(root.key, "the root's key");
    const ikm = concatBytes(root.key, need(root.chainCode, 32, "chain code"));
    try {
        return hkdf(sha256, ikm, scope.chainId, concatBytes(utf8ToBytes(SECRET_DOMAIN), u64le(scope.account), u64le(scope.app), u16le(context.length), context), 32);
    } finally {
        ikm.fill(0);
    }
};

// ---------------------------------------------------------------- a box

const boxKey = async (secret: Uint8Array) => {
    const okm = hkdf(sha256, need(secret, 32, "the secret"), undefined, utf8ToBytes(SEAL_DOMAIN), 44);
    const key = await crypto.subtle.importKey("raw", okm.slice(0, 32) as BufferSource, "AES-GCM", false, ["encrypt", "decrypt"]);
    const nonce = okm.slice(32);
    okm.fill(0);
    return { key, nonce };
};

/** The box of `plaintext` under a KEM secret: the ciphertext and its tag, with `context` authenticated. One box a secret. */
export const boxSeal = async (secret: Uint8Array, context: Uint8Array, plaintext: Uint8Array): Promise<Uint8Array> => {
    const { key, nonce } = await boxKey(secret);
    return new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce as BufferSource, additionalData: contextOf(context) as BufferSource }, key, plaintext as BufferSource));
};

/** What a box held. Throws if it was changed, or the secret or the context is another. */
export const boxOpen = async (secret: Uint8Array, context: Uint8Array, box: Uint8Array): Promise<Uint8Array> => {
    const { key, nonce } = await boxKey(secret);
    try {
        return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: nonce as BufferSource, additionalData: contextOf(context) as BufferSource }, key, box as BufferSource));
    } catch {
        throw new KeyRootError("invalid-input", "not sealed to this key, app and context, or changed");
    }
};

/** `eph || box`: a note sealed to the account's key in an app. */
export const sealTo = async (appKey: Uint8Array, scope: AppScope, context: Uint8Array, plaintext: Uint8Array, ephemeral: Uint8Array): Promise<Uint8Array> => {
    const { eph, secret } = encapsulate(appKey, scope, context, ephemeral);
    try {
        return concatBytes(eph, await boxSeal(secret, context, plaintext));
    } finally {
        secret.fill(0);
    }
};

// -------------------------------------------------------------- signing

/**
 * What is signed for `digest` under an app's key: bound to the network, the account, the app and the caller's
 * `context` (the app's message type and its schema's version: a signature made for one kind of message is not one
 * of another). The context's length is written before it, so no context runs into the digest.
 */
export const signedDigest = (scope: AppScope, context: Uint8Array, digest: Uint8Array): Uint8Array =>
    sha256(
        concatBytes(
            utf8ToBytes(SIGN_DOMAIN),
            scopeOf(scope).chainId,
            u64le(scope.account),
            u64le(scope.app),
            Uint8Array.of(contextOf(context).length & 0xff, context.length >>> 8),
            context,
            need(digest, 32, "a digest"),
        ),
    );

/** In the vault: r || s, 64 bytes, low S, RFC 6979. Checked against the public key before it is returned. */
export const signFor = (appSecret: Uint8Array, scope: AppScope, context: Uint8Array, digest: Uint8Array): Uint8Array => {
    scalarOf(appSecret, "the app's key");
    const message = signedDigest(scope, context, digest);
    const signature = secp256k1.sign(message, appSecret, { lowS: true }).toCompactRawBytes();
    if (!secp256k1.verify(signature, message, secp256k1.getPublicKey(appSecret, true), { lowS: true })) throw new Error("the signature did not verify");
    return signature;
};

/** By anybody: whether `signature` is the account's, in the app, for `context`, over `digest`. A high S is refused. */
export const verifyFor = (appKey: Uint8Array, scope: AppScope, context: Uint8Array, digest: Uint8Array, signature: Uint8Array): boolean => {
    try {
        pointOf(appKey, "the app's key");
        if (!(signature instanceof Uint8Array) || signature.length !== 64) return false;
        return secp256k1.verify(signature, signedDigest(scope, context, digest), appKey, { lowS: true });
    } catch {
        return false;
    }
};
