// P-256 FROM A PRIVATE KEY HELD AS BYTES: its public point, and an ECDSA
// signature over a digest. For a page that makes a P-256 key from a secret
// of its own and must not turn it into text on the way (the other
// functions of this library take a private key as its text:
// key-conversions.ts). First used by the node admin's secret key
// (gofractally/psibase#3019; packages/local/XAdmin/ui/src/lib/
// admin-key-curve.ts), whose vectors test/p256.test.mjs holds this to.
//
// WHAT IS WIPED AND WHAT IS NOT. The private key is the caller's array and
// is not changed here; the copies this file makes of it (the array the
// curve library is given, and the library's own big number) are zeroed
// before a function returns or throws. The library's working values while
// it multiplies and signs (its nonce generator's state, the nonce, their
// intermediate big numbers) are its own and cannot be reached to be
// zeroed: they are left to the collector. Nothing is kept at module level
// but the curve's public parameters.
import elliptic from "elliptic";

let p256: elliptic.ec | undefined = undefined;
const curve = (): elliptic.ec => (p256 ??= new elliptic.ec("p256"));

const KEY_LENGTH = 32;

/** One use of a private key by the library: the copies are zeroed after it. */
const withKey = <T>(scalar: Uint8Array, use: (pair: elliptic.ec.KeyPair) => T): T => {
    if (!(scalar instanceof Uint8Array) || scalar.length !== KEY_LENGTH)
        throw new Error("a P-256 private key is 32 bytes");
    const bytes = Array.from(scalar);
    let pair: elliptic.ec.KeyPair | undefined;
    try {
        pair = curve().keyFromPrivate(bytes);
        // The library takes any number and reduces it; a private key is one
        // that needs no reducing and is not zero.
        const taken = pair.getPrivate().toArray("be", KEY_LENGTH);
        const same = taken.every((b, i) => b === bytes[i]);
        const zero = taken.every((b) => b === 0);
        taken.fill(0);
        if (!same || zero) throw new Error("not a P-256 private key");
        return use(pair);
    } finally {
        bytes.fill(0);
        const number = pair?.getPrivate() as unknown as { words?: number[] } | undefined;
        number?.words?.fill(0);
    }
};

/** The public point of a P-256 private key (32 bytes, big-endian): 65 bytes, 0x04 then x then y. */
export function p256PublicPoint(scalar: Uint8Array): Uint8Array {
    return withKey(scalar, (pair) => {
        const point = pair.getPublic();
        return Uint8Array.from([
            0x04,
            ...point.getX().toArray("be", KEY_LENGTH),
            ...point.getY().toArray("be", KEY_LENGTH),
        ]);
    });
}

/**
 * An ECDSA signature by a P-256 private key over `digest` (32 bytes: the
 * SHA-256 of what is signed): r then s, 32 bytes each, s in its low form.
 * The nonce is the library's deterministic one (from the key and the
 * digest), so nothing depends on the page's randomness.
 */
export function p256SignDigest(scalar: Uint8Array, digest: Uint8Array): Uint8Array {
    if (!(digest instanceof Uint8Array) || digest.length !== 32)
        throw new Error("a SHA-256 digest is 32 bytes");
    return withKey(scalar, (pair) => {
        const signature = pair.sign(Array.from(digest), { canonical: true });
        return Uint8Array.from([
            ...signature.r.toArray("be", KEY_LENGTH),
            ...signature.s.toArray("be", KEY_LENGTH),
        ]);
    });
}
