// The P-256 arithmetic of a secret key's proof (src/lib/admin-key-proof.ts, `Curve`), by Node's own crypto: for
// the page's unit tests, which cannot load the library the page signs with (no packages are installed where
// they run). What the page computes itself (the scalar, the message, the public key's encoding, the wiping) is
// the page's own code in those tests; only the two curve operations are stood in for.
import crypto from "node:crypto";

const b64 = (bytes) => Buffer.from(bytes).toString("base64url");

/** `seen`: every array a scalar was handed over in, to be looked at afterwards (each must be zeros). */
export const nodeCurve = () => {
    const seen = [];
    const point = (scalar) => {
        const key = crypto.createECDH("prime256v1");
        key.setPrivateKey(Buffer.from(scalar));
        return new Uint8Array(key.getPublicKey());
    };
    return {
        seen,
        publicPoint: async (scalar) => {
            seen.push(scalar);
            return point(scalar);
        },
        sign: async (scalar, message) => {
            seen.push(scalar);
            const q = point(scalar);
            const key = crypto.createPrivateKey({ format: "jwk", key: { kty: "EC", crv: "P-256", d: b64(scalar), x: b64(q.subarray(1, 33)), y: b64(q.subarray(33)) } });
            return new Uint8Array(crypto.sign("sha256", message, { key, dsaEncoding: "ieee-p1363" }));
        },
    };
};

/** Whether `signature` (r then s) is over `message` by the key whose public half is `spki` (DER). */
export const verifies = (spki, message, signature) => {
    try {
        return crypto.verify("sha256", message, { key: crypto.createPublicKey({ key: Buffer.from(spki), format: "der", type: "spki" }), dsaEncoding: "ieee-p1363" }, Buffer.from(signature));
    } catch {
        return false;
    }
};
