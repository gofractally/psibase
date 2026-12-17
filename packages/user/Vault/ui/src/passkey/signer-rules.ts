// THE IN-MODULE RULE OF EACH KEY TYPE (gofractally/psibase#2554): a private key from a TYPE SEED and nothing else.
//
// A type seed is 64 bytes (account-keys.ts `typeSeed`: one seed, one key type). Each function below takes ONLY
// that, so that it can be lifted out, unchanged, into the loadable signer module of its key type. Nothing here
// knows a network, an account, a purpose or a passkey, and nothing here imports a curve: an order is a number.
//
//   stream(n)        = the first n bytes of SHA-512(typeSeed || u8(0)) || SHA-512(typeSeed || u8(1)) || ...
//   secp256k1, P-256 : d = (int_be(stream(48)) mod (n - 1)) + 1, as 32 bytes big-endian
//   P-384            : d = (int_be(stream(72)) mod (n - 1)) + 1, as 48 bytes big-endian
//
// The stream is 128 bits (P-384: 192 bits) wider than the order, so the reduction's bias is below 2^-128, and the
// result is never 0 and always below n: every type seed gives a private key, with no counter and nothing tried again.
//
// (Big-integer arithmetic of the language: not constant-time. The seeds are in this page's memory with the keys.)
import { sha512 } from "@noble/hashes/sha512";
import { concatBytes } from "@noble/hashes/utils";

const TYPE_SEED_LENGTH = 64;

const stream = (typeSeed: Uint8Array, n: number): Uint8Array => {
    if (!(typeSeed instanceof Uint8Array) || typeSeed.length !== TYPE_SEED_LENGTH) throw new Error(`a type seed must be ${TYPE_SEED_LENGTH} bytes`);
    const blocks: Uint8Array[] = [];
    for (let i = 0; i * 64 < n; ++i) blocks.push(sha512(concatBytes(typeSeed, Uint8Array.of(i))));
    const all = concatBytes(...blocks);
    const out = all.slice(0, n);
    all.fill(0);
    for (const block of blocks) block.fill(0);
    return out;
};

/**
 * `wide` (big-endian, wider than the order) as a private key of a group of order `order`, `size` bytes big-endian:
 * (wide mod (order - 1)) + 1. Never 0, always below the order.
 */
export const reduceWide = (wide: Uint8Array, order: bigint, size: number): Uint8Array => {
    let value = 0n;
    for (const byte of wide) value = (value << 8n) | BigInt(byte);
    let d = (value % (order - 1n)) + 1n;
    const out = new Uint8Array(size);
    for (let i = size - 1; i >= 0; --i) {
        out[i] = Number(d & 0xffn);
        d >>= 8n;
    }
    return out;
};

/** The orders of the three groups. */
export const ORDER = {
    secp256k1: 0xfffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141n,
    p256: 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n,
    p384: 0xffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973n,
} as const;

const rule = (order: bigint, size: number, wideLength: number) => (typeSeed: Uint8Array): Uint8Array => {
    const wide = stream(typeSeed, wideLength);
    try {
        return reduceWide(wide, order, size);
    } finally {
        wide.fill(0);
    }
};

/** secp256k1 (the `verify-k1` service's keys): the private key of a type seed, 32 bytes. */
export const secp256k1PrivateKey = rule(ORDER.secp256k1, 32, 48);

/** P-256 (the `verify-r1` service's keys): the private key of a type seed, 32 bytes. */
export const p256PrivateKey = rule(ORDER.p256, 32, 48);

/** P-384 (the `verify-384` service's keys): the private key of a type seed, 48 bytes. */
export const p384PrivateKey = rule(ORDER.p384, 48, 72);
