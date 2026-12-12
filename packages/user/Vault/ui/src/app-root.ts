// AN ACCOUNT'S KEY FOR AN APP, WHICH ANYBODY CAN WORK OUT (design: packages/user/Chat/KEYS-DESIGN.md).
//
// An account publishes two ROOT public keys, once, for the account and not for any app: one that things are sealed
// to, one that signatures are checked under. From a root's public key and an app's name anybody derives the
// account's public key IN THAT APP, with nothing asked of the account, so an account can be written to in an app it
// has never opened. The holder of the root's private key derives the matching private key the same way.
//
//   d_root = scalar( K(P, kind, counter) )          kind 8: the root things are sealed to; 9: the root that signs.
//            K is derive.ts's: HMAC-SHA-256(P, u32le(1) || u8(kind) || chainId[32] || account u64le || counter u8).
//            P is the vault secret FROM THE PASSKEY (derive.ts `vaultSecretFrom`), so a root is the same on every
//            device that has the passkey. Never from a V that is not P.
//   P_root = d_root * G                             NIST P-256, compressed SEC1 (33 bytes): what the chain holds.
//
//   t      = scalar( SHA-256( "psibase/app-key/v1" || 0 || u8(role) || chainId[32] || account u64le || app u64le
//                             || P_root[33] || counter u8 ) )
//   P_app  = P_root + t * G                         by anybody
//   d_app  = (d_root + t) mod n                     by the vault alone
//
// scalar(): the 32 bytes as a big-endian number; the counter starts at 0 and rises until 1 <= value < n (and, for
// t, until P_app is not the point at infinity, which is the same as d_app not being 0: both sides see it).
//
// !!! WHAT THIS COSTS. t is public. WHOEVER LEARNS ONE APP'S PRIVATE KEY d_app LEARNS d_root = d_app - t, AND SO
// THE ACCOUNT'S PRIVATE KEY IN EVERY APP (`rootFromAppSecret` below is that subtraction, and the test holds it up).
// So `appSecret` is for the vault's own use, where the key is used and wiped: its result is never returned to an
// app, to a plugin, to Supervisor or to the dock, and is never put anywhere an app's code can read. There is no
// safe "stand-in" that hands an app its d_app.
//
// Nothing in this module stores anything or talks to anyone.
import { p256 } from "@noble/curves/p256";
import { hmac } from "@noble/hashes/hmac";
import { sha256 } from "@noble/hashes/sha256";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import { VAULT_SUITE, accountNumber } from "./derive";

/** What a key is for. The two roots are separate secrets; the role is in the tweak as well. */
export type Role = "seal" | "sign";

/** derive.ts's `K` kinds taken here (1 to 7 are derive.ts's own; 5 is kept free there). */
export const ROOT_KIND: Record<Role, number> = { seal: 8, sign: 9 };
const ROLE_BYTE: Record<Role, number> = { seal: 1, sign: 2 };
const TWEAK_DOMAIN = utf8ToBytes("psibase/app-key/v1");

const N = p256.CURVE.n;
const Point = p256.ProjectivePoint;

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
const bytes32 = (n: bigint) => {
    const out = new Uint8Array(32);
    for (let i = 31; i >= 0; --i) {
        out[i] = Number(n & 0xffn);
        n >>= 8n;
    }
    return out;
};
const need = (bytes: Uint8Array, n: number, what: string) => {
    if (!(bytes instanceof Uint8Array) || bytes.length !== n) throw new Error(`${what} must be ${n} bytes`);
    return bytes;
};
const numberOf = (name: string, what: string) => {
    const n = accountNumber(name);
    if (n === 0n) throw new Error(`${what} is not an account name`);
    return n;
};
const roleOf = (role: Role) => {
    if (role !== "seal" && role !== "sign") throw new Error("a key is for sealing or for signing");
    return role;
};

/** Whose key, in which app, on which network. */
export interface AppScope {
    chainId: Uint8Array;
    account: string;
    app: string;
}

/**
 * A ROOT'S PRIVATE KEY of `account`, from P (the vault secret from the passkey). 32 bytes, a valid P-256 scalar.
 * The caller wipes it. The vault's own, like P.
 */
export const rootSecret = (p: Uint8Array, chainId: Uint8Array, account: string, role: Role): Uint8Array => {
    const head = concatBytes(u32le(VAULT_SUITE), Uint8Array.of(ROOT_KIND[roleOf(role)]), need(chainId, 32, "chain id"), u64le(numberOf(account, "account")));
    for (let counter = 0; counter < 256; ++counter) {
        const candidate = hmac(sha256, need(p, 32, "vault secret"), concatBytes(head, Uint8Array.of(counter)));
        const d = big(candidate);
        if (d >= 1n && d < N) return candidate;
        candidate.fill(0);
    }
    throw new Error("Key derivation failed");
};

/** The public key of a private key: compressed SEC1, 33 bytes. What the chain holds of a root. */
export const publicOf = (secret: Uint8Array): Uint8Array => p256.getPublicKey(need(secret, 32, "private key"), true);

/** A compressed point of the curve, or an error: a root read from the chain is checked before anything is made from it. */
const pointOf = (rootPublic: Uint8Array) => {
    need(rootPublic, 33, "root public key");
    if (rootPublic[0] !== 2 && rootPublic[0] !== 3) throw new Error("a root public key is a compressed point");
    const point = Point.fromHex(rootPublic);
    point.assertValidity();
    return point;
};

/**
 * The tweak of `scope.app` under a root, and the app's public key: public, by anybody. The counter is raised past
 * a value that is not a scalar and past the one tweak in 2^256 that would give no key at all.
 */
const tweaked = (rootPublic: Uint8Array, scope: AppScope, role: Role) => {
    const root = pointOf(rootPublic);
    const head = concatBytes(
        TWEAK_DOMAIN,
        Uint8Array.of(0, ROLE_BYTE[roleOf(role)]),
        need(scope.chainId, 32, "chain id"),
        u64le(numberOf(scope.account, "account")),
        u64le(numberOf(scope.app, "app")),
        rootPublic,
    );
    for (let counter = 0; counter < 256; ++counter) {
        const t = big(sha256(concatBytes(head, Uint8Array.of(counter))));
        if (t < 1n || t >= N) continue;
        const point = root.add(Point.BASE.multiply(t));
        if (point.equals(Point.ZERO)) continue;
        return { t, point };
    }
    throw new Error("Key derivation failed");
};

/** t: the number added to a root to give the app's key. Public. 32 bytes, big-endian. */
export const appTweak = (rootPublic: Uint8Array, scope: AppScope, role: Role): Uint8Array => bytes32(tweaked(rootPublic, scope, role).t);

/**
 * THE ACCOUNT'S PUBLIC KEY IN AN APP, from the root the chain holds for the account: compressed SEC1, 33 bytes.
 * Anybody can make it; the account need never have opened the app.
 */
export const appPublic = (rootPublic: Uint8Array, scope: AppScope, role: Role): Uint8Array => tweaked(rootPublic, scope, role).point.toRawBytes(true);

/**
 * THE ACCOUNT'S PRIVATE KEY IN AN APP, from the root's private key. FOR THE VAULT ALONE, to use and wipe: whoever
 * is given this has the root (`rootFromAppSecret`) and with it the account's key in every app.
 */
export const appSecret = (rootSecretKey: Uint8Array, scope: AppScope, role: Role): Uint8Array => {
    const d = big(need(rootSecretKey, 32, "root private key"));
    if (d < 1n || d >= N) throw new Error("the root private key is not a key");
    // (The tweak is made from the root's PUBLIC key, so that both sides make the same one.)
    const { t } = tweaked(publicOf(rootSecretKey), scope, role);
    return bytes32((d + t) % N);
};

/**
 * WHAT A LEAKED APP KEY GIVES AWAY: the root's private key, from one app's private key and what everybody knows.
 * Nothing calls this but the test that keeps the fact in view; it is here so that nobody has to rediscover it.
 */
export const rootFromAppSecret = (appSecretKey: Uint8Array, rootPublic: Uint8Array, scope: AppScope, role: Role): Uint8Array => {
    const { t } = tweaked(rootPublic, scope, role);
    return bytes32((((big(need(appSecretKey, 32, "app private key")) - t) % N) + N) % N);
};
