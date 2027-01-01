// Every key the vault can produce, from one secret (gofractally/psibase#2334,
// section 2). Fixed-width binary throughout, as in #2275.
//
//   From the passkey (passkey/account-keys.ts, suite 3; this module has none of it):
//   root      = H(1, W[64])                                        64 bytes; W: this network's seed, made 64 bytes
//                                                                  (a secret key typed in a passkey's place IS the seed)
//   wrap key  = H(7, root[64], account u64le)[0..32]     unlocks V; changes with the passkey
//   P         = H(8, root[64], account u64le)[0..32]     THE VAULT SECRET FROM THE PASSKEY (2026-12-10):
//                                                        the V of every vault made since; the same on
//                                                        every device that has the passkey
//
//   K(key, kind, fields...) = HMAC-SHA-256( key,
//                          u32le(1) || u8(kind) || chainId[32] || account u64le || fields... )
//
//   from V (which never leaves the vault's own page's storage):
//   state key         = K(V, 1)                     encrypts what cannot be derived
//   portable wrap key = K(V, 7)                     in a vault whose V is NOT P (made before
//                       2026-12-10, or restored from a backup file of one): keeps P beside V
//   V_S               = K(V, 4, service u64le)      one service's secret
//   (kind 5 is kept free for a key per account that has no service in it: a
//    host key, K(V, 5), if it is decided on. Nothing makes it today.)
//
//   from V_S (which is what an app's partition is given, and all it is given):
//   fixed sub-seed    = K(V_S, 2, service u64le, u8(len) || name)
//   erasable sub-seed = K(V_S, 3, service u64le, u8(len) || name, e[32])
//   settings key      = K(P_S, 6, service u64le)    32 bytes: encrypts that
//                       app's settings and records that the node stores, so
//                       that the node keeps ciphertext it cannot read. FROM P
//                       (P_S = K(P, 4, service)), so that it is the same on
//                       every device that has the passkey; in a vault made
//                       since 2026-12-10 P is V and P_S is V_S
//
// The per-service step is what lets a browser that keeps a framed origin's
// storage apart per top-level site (gofractally/psibase#2376) hold, under
// one app's pages, what makes that app's keys and nobody else's.
//
// Nothing in this module stores anything or talks to anyone.
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { p256 } from "@noble/curves/p256";
import { hmac } from "@noble/hashes/hmac";
import { sha256 } from "@noble/hashes/sha256";
import { sha512 } from "@noble/hashes/sha512";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";
import { HDKey } from "@scure/bip32";
import { entropyToMnemonic, mnemonicToSeedSync } from "@scure/bip39";
import { wordlist } from "@scure/bip39/wordlists/english";

export const VAULT_SUITE = 1;
export const HARDENED = 0x80000000;
export const MAX_PATH = 32;
export const MAX_NAME = 32;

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
const need = (bytes: Uint8Array, n: number, what: string) => {
    if (!(bytes instanceof Uint8Array) || bytes.length !== n)
        throw new Error(`${what} must be ${n} bytes`);
    return bytes;
};

export { accountNumber };

const numberOf = (name: string, what: string) => {
    const n = accountNumber(name);
    if (n === 0n) throw new Error(`${what} is not an account name`);
    return n;
};

// ----------------------------------------------------------------- from V

/** Where a vault is: a network and an account. */
export interface Scope {
    chainId: Uint8Array;
    account: string;
}

export const K = (key: Uint8Array, what: string, scope: Scope, kind: number, ...fields: Uint8Array[]) =>
    hmac(
        sha256,
        need(key, 32, what),
        concatBytes(
            u32le(VAULT_SUITE),
            Uint8Array.of(kind),
            need(scope.chainId, 32, "chain id"),
            u64le(numberOf(scope.account, "account")),
            ...fields,
        ),
    );

/**
 * WHY `name` IS NO NAME OF A SUB-SEED MADE FROM V (`fixedSubSeed`, `erasableSubSeed`); nothing where it is one: 1 to
 * `MAX_NAME` bytes. THE ONE RULE AND ITS ONE SENTENCE, for where a sub-seed is made (`named`) and for where a request
 * that names one is read (answer.ts `refOf`).
 */
export const nameFault = (name: string): string | undefined => {
    const length = utf8ToBytes(name).length;
    return length === 0 || length > MAX_NAME ? `a sub-seed's name is 1 to ${MAX_NAME} bytes` : undefined;
};

const named = (name: string) => {
    const fault = nameFault(name);
    if (fault) throw new Error(fault);
    const bytes = utf8ToBytes(name);
    return concatBytes(Uint8Array.of(bytes.length), bytes);
};

export const stateKey = (v: Uint8Array, scope: Scope) => K(v, "vault secret", scope, 1);

/** The key P is kept under beside a V that is not P (a vault from before 2026-12-10). */
export const portableWrapKey = (v: Uint8Array, scope: Scope) => K(v, "vault secret", scope, 7);

/**
 * V_S: one service's secret, from V. Everything a service's keys are made
 * from is made from this, so a place that holds V_S can make that service's
 * keys and no other's.
 */
export const serviceSecret = (v: Uint8Array, scope: Scope, service: string) =>
    K(v, "vault secret", scope, 4, u64le(numberOf(service, "service")));

/** A sub-seed that exists for as long as V does. `vs` is the service's own secret (`serviceSecret`). */
export const fixedSubSeed = (vs: Uint8Array, scope: Scope, service: string, name: string) =>
    K(vs, "service secret", scope, 2, u64le(numberOf(service, "service")), named(name));

/** A sub-seed that is gone once `e` is forgotten. */
export const erasableSubSeed = (
    vs: Uint8Array,
    scope: Scope,
    service: string,
    name: string,
    e: Uint8Array,
) => K(vs, "service secret", scope, 3, u64le(numberOf(service, "service")), named(name), need(e, 32, "e"));

/**
 * The settings key of one account in one app: 32 bytes for encrypting that
 * app's settings and records where the node stores them (through
 * Supervisor), so that the node keeps ciphertext it cannot read. `vs` IS
 * THE APP'S SECRET UNDER P (`serviceSecret(P, …)`), not under a V that is
 * not P: the key is then the same on every device that has the passkey
 * (session.ts `settingsKeyOf` is the one place that chooses).
 */
export const settingsKey = (vs: Uint8Array, scope: Scope, service: string) =>
    K(vs, "service secret", scope, 6, u64le(numberOf(service, "service")));

// ---------------------------------------------------------------- suites

export const SUITES = ["bip39-bip32-k1-v1", "slip10-p256-v1"] as const;
export type Suite = (typeof SUITES)[number];

/**
 * WHY `suite` IS NO SUITE; nothing where it is one of the two words. EACH SENTENCE IS TRUE OF WHAT CAME: what names
 * none (no text, or an empty one) is told that a key names its suite; any other text that is neither of the two is
 * named as it came (one blank is such a text, and a text of any length is named whole). THE ONE RULE AND ITS
 * SENTENCES, for where a request's key is read (answer.ts `refOf`) and for where a key is made (core.ts `secret`).
 */
export const suiteFault = (suite: unknown): string | undefined => {
    if (typeof suite !== "string" || suite === "") return "a key names its suite";
    return (SUITES as readonly string[]).includes(suite) ? undefined : `unsupported suite ${suite}`;
};

/**
 * WHY `path` IS NO PATH; nothing where it is one: a list of at most `MAX_PATH` components, each a whole number from 0
 * to 2^32 - 1. THE ONE RULE AND ITS SENTENCES, for where a key is derived (`checkPath`) and for where a request that
 * names one is read (answer.ts `refOf`). EACH SENTENCE IS TRUE OF WHAT CAME: what is no list (text and nothing among
 * them) is told that a path is one, and only a list is told how many components it may have.
 */
export const pathFault = (path: unknown): string | undefined => {
    if (!Array.isArray(path)) return "a path is a list of whole numbers";
    if (path.length > MAX_PATH) return `a path has at most ${MAX_PATH} components`;
    for (const step of path) if (!Number.isInteger(step) || step < 0 || step > 0xffffffff) return "a path component is a 32-bit number";
    return undefined;
};

const checkPath = (path: number[]) => {
    const fault = pathFault(path);
    if (fault) throw new Error(fault);
};

/** The 24 words a `bip39-bip32-k1-v1` sub-seed is. */
export const phraseOf = (subSeed: Uint8Array) =>
    entropyToMnemonic(need(subSeed, 32, "sub-seed"), wordlist);

/**
 * `bip39-bip32-k1-v1`: the sub-seed is the entropy of a 24-word BIP39
 * phrase; that phrase's seed (no passphrase) is the BIP32 master seed on
 * secp256k1. So the hierarchy can be restored in any wallet from its words.
 */
export const bip32Master = (subSeed: Uint8Array): HDKey =>
    HDKey.fromMasterSeed(mnemonicToSeedSync(phraseOf(subSeed)));

export const bip32Derive = (master: HDKey, path: number[]): HDKey => {
    checkPath(path);
    let key = master;
    for (const step of path) key = key.deriveChild(step);
    return key;
};

// SLIP-0010 on NIST P-256. A candidate that is not a valid key is retried
// as the standard says, without moving to another index.

const P256_N = p256.CURVE.n;
const big = (bytes: Uint8Array) =>
    BigInt("0x" + Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(""));
const bytes32 = (n: bigint) => {
    const out = new Uint8Array(32);
    for (let i = 31; i >= 0; --i) {
        out[i] = Number(n & 0xffn);
        n >>= 8n;
    }
    return out;
};

export interface Slip10Key {
    key: Uint8Array;
    chainCode: Uint8Array;
}

export const slip10P256Master = (subSeed: Uint8Array): Slip10Key => {
    let seed = need(subSeed, 32, "sub-seed") as Uint8Array;
    for (;;) {
        const i = hmac(sha512, utf8ToBytes("Nist256p1 seed"), seed);
        const k = big(i.slice(0, 32));
        if (k !== 0n && k < P256_N) return { key: i.slice(0, 32), chainCode: i.slice(32) };
        seed = i;
    }
};

export const slip10P256Derive = (master: Slip10Key, path: number[]): Slip10Key => {
    checkPath(path);
    let node = master;
    for (const step of path) {
        let data =
            step >= HARDENED
                ? concatBytes(Uint8Array.of(0), node.key, u32be(step))
                : concatBytes(p256.getPublicKey(node.key, true), u32be(step));
        for (;;) {
            const i = hmac(sha512, node.chainCode, data);
            const il = big(i.slice(0, 32));
            const child = (il + big(node.key)) % P256_N;
            if (il < P256_N && child !== 0n) {
                node = { key: bytes32(child), chainCode: i.slice(32) };
                break;
            }
            data = concatBytes(Uint8Array.of(1), i.slice(32), u32be(step));
        }
    }
    return node;
};

