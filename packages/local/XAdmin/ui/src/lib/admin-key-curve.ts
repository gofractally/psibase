// THE PAGE'S P-256, FOR THE PROOF OF AN ADMIN'S SECRET KEY
// (gofractally/psibase#3019): `Curve` of src/lib/admin-key-proof.ts, by the
// curve library the page already has through @psibase/common-lib (its
// p256.ts).
//
// WHY A LIBRARY AND NOT THE BROWSER'S OWN CRYPTO. The sign-in key is a
// number made from the secret key; what is needed of it is its public
// point and a signature. WebCrypto signs with a private key it was given
// together with its public point (JWK), or in a PKCS#8 structure whose
// public part its specification leaves optional but which browsers are
// not all known to take without it; and it has no call that gives the
// public point of a private number. So the multiplication is done here.
//
// WHAT THAT COSTS, PLAINLY. The private number is in JavaScript memory
// while the two calls run: in the caller's array, which the caller wipes
// (`keyProof`), and in the library's own copies, of which the ones that
// can be reached are zeroed by p256.ts. The library's working values (its
// nonce generator's state, intermediate big numbers) cannot be reached and
// are left to the collector. The arithmetic is not constant-time. All of
// it happens in this page, once per use of the key, and nothing of it is
// kept.
//
// The library is loaded when a key is first used, not with the page: a
// visitor who signs in by passkey never loads it.
import type { Curve } from "./admin-key-proof.ts";

const library = () => import("@psibase/common-lib");

export const pageCurve: Curve = Object.freeze({
    publicPoint: async (scalar: Uint8Array) =>
        (await library()).p256PublicPoint(scalar),
    sign: async (scalar: Uint8Array, message: Uint8Array) => {
        const signed = new Uint8Array(new ArrayBuffer(message.length));
        signed.set(message);
        const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", signed));
        return (await library()).p256SignDigest(scalar, digest);
    },
});
