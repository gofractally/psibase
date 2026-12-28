// Key derivation for passkey accounts (gofractally/psibase#2275, section 4; gofractally/psibase#2554).
// Suite 3. Every input is fixed-width binary; every result of H is 64 bytes.
//
//   H(purpose, fields...) = SHA-512( u32le(3) || u8(purpose) || chainId[32] || fields... )
//
//   THE SEED S, WHAT EVERYTHING OF ONE PERSON ON ONE NETWORK IS MADE OF: 32 bytes that are a secp256k1 key number
//   (above 0, below the group's order n), arrived at in one of three ways:
//     a passkey that answers  : S = H(11, answer[32])[0..32]     (`seedOf`: this network's seed of the passkey;
//                               `answer` is the passkey's answer to its ONE input, `prfInput()`)
//     a secret key, typed     : S = the 32 bytes the text holds   (secret-key.ts: the text is a WIF)
//     a passkey's password    : S = 32 random bytes               (fallback.ts: a passkey that answers nothing works
//                               together with a password, which is written as a secret key is)
//   32 bytes that are no key number (0, or n and above: about 1 in 2^128) are made one as every key number here is
//   made (signer-rules.ts): (them mod (n - 1)) + 1 (`asSeed`). Nothing is tried a second time.
//   A SECRET KEY IS THE SEED OF ONE NETWORK AS IT IS WRITTEN (secret-key.ts `exportedSecretKey`): it opens the
//   person's accounts on this network without the passkey, and nothing of theirs on any other (a passkey's seed is
//   another on every network; the same text typed elsewhere is the seed there of accounts nobody has).
//   W    = SHA-512( "psibase/vault/passkey-secret/v1\n" || S[32] )   64 bytes (`widened`)
//   root = H(1, W[64])                                               64 bytes (`rootFrom`; `rootOfSeed` is both)
//   (Purpose 10 is reserved and is not used here.)
//   owner seed    = H(3, root[64],      account u64le, ownerSeq  u64le)    64 bytes
//   active seed   = H(4, ownerSeed[64], account u64le, activeSeq u64le)    64 bytes
//   guest seed    = H(2, root[64])                                         64 bytes
//   type seed     = H(9, seed[64], typeLabel u64le)                        64 bytes: ONE seed's key of ONE type.
//                   `typeLabel` is the type's label (`TYPE_LABEL`): the account number of the service that verified
//                   keys of the type when this derivation was fixed. A LABEL, FOR GOOD: it is not what a claim names
//                   its checker by, and it never follows the code that account holds (gofractally/psibase#3275)
//   private key   = the type's own rule, from the type seed alone (signer-rules.ts)
//
//   The root's other uses, each the LEADING 32 BYTES of its H:
//   list locator  = H(5, root[64])[0..32]            list key     = H(6, root[64])[0..32]
//   vault wrap    = H(7, root[64], account u64le)[0..32]
//   vault secret  = H(8, root[64], account u64le)[0..32]     (P: derive.ts and the app keys start from it)
//
// `account` is the account's binary number, not its name. An account's keys and the guest key are secp256k1 keys
// today: type seed under `TYPE_LABEL.k1`, then signer-rules.ts `secp256k1PrivateKey`.
//
// The root and the owner seed exist only while a passkey prompt is being
// acted on. Nothing in this module stores anything.
import { accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { sha512 } from "@noble/hashes/sha512";
import { bytesToHex, concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import { ORDER, reduceWide, secp256k1PrivateKey } from "./signer-rules";

export const SUITE = 3;

/** How long W, a root and every seed below the root are. */
export const WIDE = 64;

/** How long a network's seed S is: what a secret key holds. */
export const SEED = 32;

/**
 * The passkey's PRF input: constant, so one passkey always gives one secret. It is the ONE input asked of the
 * passkey (WebAuthn's `prf` extension, `eval.first`).
 */
export const prfInput = (): Uint8Array => utf8ToBytes("psibase/prf/application-key/v1");

const PASSKEY_SECRET_LABEL = utf8ToBytes("psibase/vault/passkey-secret/v1\n");

/**
 * W OF A SEED: the seed's 32 bytes, made 64. W is never shown and never typed: what is shown and typed is the seed
 * (a secret key). The caller wipes `seed`.
 */
export const widened = (seed: Uint8Array): Uint8Array => sha512(concatBytes(PASSKEY_SECRET_LABEL, need(seed, SEED, "a seed")));

const PURPOSE = {
    root: 1,
    guest: 2,
    owner: 3,
    active: 4,
    listLocator: 5,
    listKey: 6,
    vaultWrap: 7,
    vaultSecret: 8,
    typeSeed: 9,
    // (10 is reserved.)
    seed: 11,
} as const;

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
const need = (bytes: Uint8Array, n: number, what: string) => {
    if (!(bytes instanceof Uint8Array) || bytes.length !== n) {
        throw new Error(`${what} must be ${n} bytes`);
    }
    return bytes;
};

const H = (chainId: Uint8Array, purpose: number, ...fields: Uint8Array[]) =>
    sha512(
        concatBytes(
            u32le(SUITE),
            Uint8Array.of(purpose),
            need(chainId, 32, "chain id"),
            ...fields,
        ),
    );

/** A use of the root that is a 32-byte secret or locator: the leading 32 bytes of its H; the rest is wiped. */
const leading32 = (wide: Uint8Array): Uint8Array => {
    const out = wide.slice(0, 32);
    wide.fill(0);
    return out;
};

/**
 * 32 BYTES AS A SEED. A seed is written as a secret key, and that text holds a secp256k1 key number: above 0 and
 * below the group's order n. All but about 1 in 2^128 of 32 bytes are one, and are the seed as they are (a copy).
 * The rest (0, or n and above) are made one by the rule every key number here is made by (signer-rules.ts
 * `reduceWide`): (them mod (n - 1)) + 1.
 */
export const asSeed = (bytes: Uint8Array): Uint8Array => {
    let value = 0n;
    for (const byte of need(bytes, SEED, "a seed")) value = (value << 8n) | BigInt(byte);
    return value > 0n && value < ORDER.secp256k1 ? bytes.slice() : reduceWide(bytes, ORDER.secp256k1, SEED);
};

/**
 * THE SEED OF A PASSKEY ON ONE NETWORK: the leading 32 bytes of H(11, answer), as a seed (`asSeed`). `answer`: the
 * 32 bytes the passkey gave to its one input. One passkey has a seed of its own on each network, so a secret key
 * shown on one opens nothing of the passkey's on another. The caller wipes `answer`.
 */
export const seedOf = (chainId: Uint8Array, answer: Uint8Array): Uint8Array => {
    const first = leading32(H(chainId, PURPOSE.seed, need(answer, 32, "a passkey's answer")));
    try {
        return asSeed(first);
    } finally {
        first.fill(0);
    }
};

/** THE ROOT ON ONE NETWORK, FROM W. `secret`: W, a seed made 64 bytes (`widened`). */
export const rootFrom = (chainId: Uint8Array, secret: Uint8Array) =>
    H(chainId, PURPOSE.root, need(secret, WIDE, "W"));

/**
 * THE ROOT OF A SEED ON ONE NETWORK: H(1, W) of the seed's W, which is wiped. The one way to a root from a passkey's
 * seed, from a secret key typed in place of a passkey (secret-key.ts) and from a passkey's password (fallback.ts).
 * The caller wipes `seed`.
 */
export const rootOfSeed = (chainId: Uint8Array, seed: Uint8Array): Uint8Array => {
    const w = widened(seed);
    try {
        return rootFrom(chainId, w);
    } finally {
        w.fill(0);
    }
};

export const ownerSeed = (
    chainId: Uint8Array,
    root: Uint8Array,
    account: bigint,
    ownerSeq: bigint,
) =>
    H(
        chainId,
        PURPOSE.owner,
        need(root, WIDE, "root"),
        u64le(account),
        u64le(ownerSeq),
    );
export const activeSeed = (
    chainId: Uint8Array,
    owner: Uint8Array,
    account: bigint,
    activeSeq: bigint,
) =>
    H(
        chainId,
        PURPOSE.active,
        need(owner, WIDE, "owner seed"),
        u64le(account),
        u64le(activeSeq),
    );

/** One seed's key of one type: `typeLabel` is the type's label (`TYPE_LABEL`), a number that never changes. */
export const typeSeed = (chainId: Uint8Array, seed: Uint8Array, typeLabel: bigint) =>
    H(chainId, PURPOSE.typeSeed, need(seed, WIDE, "seed"), u64le(typeLabel));

/** The secp256k1 private key (32 bytes) of a seed: its type seed under `TYPE_LABEL.k1`, by that type's rule. */
const k1KeyOf = (chainId: Uint8Array, seed: Uint8Array): Uint8Array => {
    const type = typeSeed(chainId, seed, TYPE_LABEL.k1);
    try {
        return secp256k1PrivateKey(type);
    } finally {
        type.fill(0);
    }
};

/** The guest key: the root's one use that signs. A secp256k1 private key, 32 bytes. */
export const guestSecret = (chainId: Uint8Array, root: Uint8Array) => {
    const seed = H(chainId, PURPOSE.guest, need(root, WIDE, "root"));
    try {
        return k1KeyOf(chainId, seed);
    } finally {
        seed.fill(0);
    }
};

/** The account's owner private key (secp256k1, 32 bytes). */
export const ownerSecret = (
    chainId: Uint8Array,
    root: Uint8Array,
    account: bigint,
    ownerSeq: bigint,
) => {
    const seed = ownerSeed(chainId, root, account, ownerSeq);
    try {
        return k1KeyOf(chainId, seed);
    } finally {
        seed.fill(0);
    }
};

/**
 * The account's active private key (secp256k1, 32 bytes). It comes from the owner SEED, which is made here from
 * the root and wiped: an owner private key does not lead to it.
 */
export const activeSecret = (
    chainId: Uint8Array,
    root: Uint8Array,
    account: bigint,
    ownerSeq: bigint,
    activeSeq: bigint,
) => {
    const owner = ownerSeed(chainId, root, account, ownerSeq);
    const seed = activeSeed(chainId, owner, account, activeSeq);
    try {
        return k1KeyOf(chainId, seed);
    } finally {
        owner.fill(0);
        seed.fill(0);
    }
};

export const listLocator = (chainId: Uint8Array, root: Uint8Array) =>
    leading32(H(chainId, PURPOSE.listLocator, need(root, WIDE, "root")));
export const listKey = (chainId: Uint8Array, root: Uint8Array) =>
    leading32(H(chainId, PURPOSE.listKey, need(root, WIDE, "root")));

/**
 * The key an account's vault secret is wrapped under
 * (gofractally/psibase#2334, section 2). The vault is given this and
 * nothing else of what the passkey unlocked.
 */
export const vaultWrapKey = (chainId: Uint8Array, root: Uint8Array, account: bigint) =>
    leading32(H(chainId, PURPOSE.vaultWrap, need(root, WIDE, "root"), u64le(account)));

/**
 * THE VAULT SECRET V OF AN ACCOUNT, FROM ITS PASSKEY (decided 2026-12-10; the
 * Vault's README, "V comes from the passkey"): the leading 32 bytes of
 * H(8, root, account). The same
 * on every device that has the passkey, with nothing fetched from anywhere.
 * A vault made from now on has this as its V; a vault from before keeps the
 * V it has and holds this beside it (session.ts `openWith`). Made where the
 * wrap key is made, while the passkey's prompt is up, and wiped with it.
 */
export const vaultSecretOf = (chainId: Uint8Array, root: Uint8Array, account: bigint) =>
    leading32(H(chainId, PURPOSE.vaultSecret, need(root, WIDE, "root"), u64le(account)));

export { accountNumber };

// ------------------------------------------------- account name -> number
// As psibase::AccountNumber: the one statement of it is packages/shared-ui/lib/account-codec.ts (imported above).

/**
 * THE KEY TYPES' LABELS IN THE DERIVATION (`typeSeed`): each is the account NUMBER of the service that verified keys
 * of the type when the derivation was fixed.
 *
 * THESE NUMBERS NEVER CHANGE (gofractally/psibase#3275): every key of every account is made of them. They are
 * labels and nothing else. They are NOT what a claim names its checker by: that is the hash of the code a checker
 * account holds NOW, which the host answers and which is another whenever the code is replaced (signing.ts
 * `claimChecker`). Nothing that forms a claim reads this, and nothing the host answers comes here.
 *
 * WRITTEN HERE ON PURPOSE, AND READ FROM NO TABLE: not from common-lib verifier.ts either, whose default checker
 * account for a type may one day be another. If these read it, every key of every account would change with it.
 * Held by checker-label.test.ts (the numbers, against the vectors) and derivation-v3.test.ts (the keys made of them).
 */
export const TYPE_LABEL = {
    /** secp256k1 */
    k1: accountNumber("verify-k1"),
    /** P-256 */
    r1: accountNumber("verify-r1"),
    /** P-384 */
    p384: accountNumber("verify-384"),
} as const;

// ------------------------------------------------------------------ keys

// DER SubjectPublicKeyInfo header for a compressed secp256k1 point.
const SPKI_K1_COMPRESSED = Uint8Array.from([
    0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
    0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00,
]);

// PKCS#8 header for a secp256k1 private key with no public-key field.
const PKCS8_K1 = Uint8Array.from([
    0x30, 0x3e, 0x02, 0x01, 0x00, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x04,
    0x27, 0x30, 0x25, 0x02, 0x01, 0x01, 0x04, 0x20,
]);

/** Hex DER SubjectPublicKeyInfo (compressed point) of a private key. */
export const publicKeyHex = (secret: Uint8Array): string =>
    bytesToHex(
        concatBytes(SPKI_K1_COMPRESSED, secp256k1.getPublicKey(secret, true)),
    );

/** A hex SubjectPublicKeyInfo as PEM text, the form the chain's services read in JSON. */
export const publicKeyPem = (spkiHex: string): string => {
    const b64 = btoa(String.fromCharCode(...hexToBytes(spkiHex)));
    return `-----BEGIN PUBLIC KEY-----\n${b64.match(/.{1,64}/g)!.join("\n")}\n-----END PUBLIC KEY-----\n`;
};

/** A private key as a PKCS#8 PEM, for the supervisor's key store only. */
export const privateKeyPem = (secret: Uint8Array): string => {
    const der = concatBytes(PKCS8_K1, need(secret, 32, "private key"));
    const b64 = btoa(String.fromCharCode(...der));
    return `-----BEGIN PRIVATE KEY-----\n${b64.match(/.{1,64}/g)!.join("\n")}\n-----END PRIVATE KEY-----\n`;
};

// PKCS#8 for a secp256k1 key whose ECPrivateKey carries the public key, which
// the command-line tool requires:
//   SEQ { 0, SEQ { ecPublicKey, secp256k1 },
//         OCTET STRING { SEQ { 1, OCTET STRING key[32], [1] BIT STRING point[33] } } }
// The point is written compressed. A signer claims the public key in the form
// it finds in the file, and the chain compares that claim byte for byte with
// the stored key, which is the compressed form (publicKeyHex above).
const PKCS8_K1_FULL_HEAD = Uint8Array.from([
    0x30, 0x64, 0x02, 0x01, 0x00, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x04,
    0x4d, 0x30, 0x4b, 0x02, 0x01, 0x01, 0x04, 0x20,
]);
const PKCS8_K1_FULL_PUB = Uint8Array.from([0xa1, 0x24, 0x03, 0x22, 0x00]);

/**
 * A private key as a key file for use outside the browser: PKCS#8 PEM with
 * the public key included.
 */
export const exportedKeyPem = (secret: Uint8Array): string => {
    const der = concatBytes(
        PKCS8_K1_FULL_HEAD,
        need(secret, 32, "private key"),
        PKCS8_K1_FULL_PUB,
        secp256k1.getPublicKey(secret, true),
    );
    const b64 = btoa(String.fromCharCode(...der));
    return `-----BEGIN PRIVATE KEY-----\n${b64.match(/.{1,64}/g)!.join("\n")}\n-----END PRIVATE KEY-----\n`;
};

/** Signs a 32-byte digest; returns hex r || s, low-S. */
export const signDigest = (digest: Uint8Array, secret: Uint8Array): string =>
    secp256k1.sign(need(digest, 32, "digest"), secret, { lowS: true }).toCompactHex();

/** Signs sha256(utf8(message)). */
export const signText = (message: string, secret: Uint8Array): string =>
    signDigest(sha256(utf8ToBytes(message)), secret);

export const sha256Hex = (data: string | Uint8Array): string =>
    bytesToHex(sha256(typeof data === "string" ? utf8ToBytes(data) : data));

export const hexToBytes = (hex: string): Uint8Array =>
    Uint8Array.from(hex.match(/.{2}/g) ?? [], (b) => parseInt(b, 16));

export { bytesToHex };

/** The keys of one account, as the chain stores them. */
export interface KeySpec {
    key: string;
    seq: string;
}

export interface AccountKeys {
    owner: KeySpec;
    active: KeySpec;
    /** The owner private key. Use it and let it go; never store it. */
    ownerSecret: Uint8Array;
    /** The active private key, for the supervisor's key store. */
    activePem: string;
}

/** Both keys of `name` under `root`, or an error for a name with no number. */
export const accountKeys = (
    chainId: Uint8Array,
    root: Uint8Array,
    name: string,
    ownerSeq: bigint,
    activeSeq: bigint,
): AccountKeys => {
    const account = accountNumber(name);
    if (account === 0n) throw new Error(`${name} is not a valid account name.`);
    const owner = ownerSecret(chainId, root, account, ownerSeq);
    const active = activeSecret(chainId, root, account, ownerSeq, activeSeq);
    try {
        return {
            owner: { key: publicKeyHex(owner), seq: ownerSeq.toString() },
            active: { key: publicKeyHex(active), seq: activeSeq.toString() },
            ownerSecret: owner,
            activePem: privateKeyPem(active),
        };
    } finally {
        active.fill(0);
    }
};
