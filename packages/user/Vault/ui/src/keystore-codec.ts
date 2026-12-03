// How the keys of the key store are written: private keys as PKCS #8,
// public keys as SubjectPublicKeyInfo, on secp256k1 or P-256. Pure: no
// storage and nothing of the browser. Shared with Supervisor, which reads
// the public half of a key a plugin hands it and signs with a key a caller
// passes for one signature (gofractally/psibase#2334).
import { p256 } from "@noble/curves/p256";
import { secp256k1 } from "@noble/curves/secp256k1";
import { bytesToHex, concatBytes, hexToBytes } from "@noble/hashes/utils";

export type Curve = "k1" | "r1";

export interface PrivateKey {
    curve: Curve;
    /** The scalar, 32 bytes big-endian. */
    secret: Uint8Array;
}

const curves = { k1: secp256k1, r1: p256 } as const;

// The curves' object identifiers, as they stand in DER.
const OID: Record<Curve, string> = { k1: "2b8104000a", r1: "2a8648ce3d030107" };

// SubjectPublicKeyInfo up to the point, for an uncompressed point.
const SPKI_UNCOMPRESSED: Record<Curve, Uint8Array> = {
    k1: hexToBytes("3056301006072a8648ce3d020106052b8104000a034200"),
    r1: hexToBytes("3059301306072a8648ce3d020106082a8648ce3d030107034200"),
};

// PKCS #8 for a key with no public-key field, up to the scalar.
const PKCS8: Record<Curve, Uint8Array> = {
    k1: hexToBytes("303e020100301006072a8648ce3d020106052b8104000a042730250201010420"),
    r1: hexToBytes("3041020100301306072a8648ce3d020106082a8648ce3d030107042730250201010420"),
};

const curveOf = (der: Uint8Array): Curve => {
    const hex = bytesToHex(der);
    if (hex.includes(OID.k1)) return "k1";
    if (hex.includes(OID.r1)) return "r1";
    throw new Error("not a secp256k1 or P-256 key");
};

/** The bytes inside a PEM's armor. */
export const pemBody = (pem: string): Uint8Array => {
    const body = /-----BEGIN [A-Z ]+-----([\s\S]*?)-----END [A-Z ]+-----/.exec(pem)?.[1];
    if (body === undefined) throw new Error("not a PEM file");
    return Uint8Array.from(atob(body.replace(/\s+/g, "")), (c) => c.charCodeAt(0));
};

const pem = (label: string, der: Uint8Array): string =>
    `-----BEGIN ${label}-----\n${btoa(String.fromCharCode(...der)).match(/.{1,64}/g)!.join("\n")}\n-----END ${label}-----\n`;

/** A PKCS #8 DER private key (with or without its public-key field). */
export const parsePkcs8 = (der: Uint8Array): PrivateKey => {
    const curve = curveOf(der);
    // ECPrivateKey ::= SEQUENCE { version 1, privateKey OCTET STRING (32), ... }
    const hex = bytesToHex(der);
    const at = hex.indexOf("0201010420");
    if (at < 0) throw new Error("not a PKCS #8 elliptic-curve private key");
    const secret = hexToBytes(hex.slice(at + 10, at + 10 + 64));
    if (secret.length !== 32 || !curves[curve].utils.isValidPrivateKey(secret))
        throw new Error("not a valid private key");
    return { curve, secret };
};

/** A private key as PKCS #8 DER, without the public-key field. */
export const toPkcs8 = (key: PrivateKey): Uint8Array => concatBytes(PKCS8[key.curve], key.secret);

/** A DER SubjectPublicKeyInfo, its point compressed or not: the curve and the compressed point (hex). */
export const parseSpki = (der: Uint8Array): { curve: Curve; point: string } => {
    const curve = curveOf(der);
    const uncompressed = der.length >= 65 && der[der.length - 65] === 0x04 && der[der.length - 66] === 0x00;
    const raw = uncompressed ? der.subarray(der.length - 65) : der.subarray(der.length - 33);
    // Checked to be a point of the curve, and written one way.
    return { curve, point: curves[curve].ProjectivePoint.fromHex(raw).toHex(true) };
};

/**
 * The name a key is kept under: its curve and compressed point. It does not
 * depend on how whoever names the key wrote it.
 */
export const idOfPublic = (spkiDer: Uint8Array): string => {
    const { curve, point } = parseSpki(spkiDer);
    return `${curve}:${point}`;
};

export const idOfPrivate = (key: PrivateKey): string =>
    `${key.curve}:${bytesToHex(curves[key.curve].getPublicKey(key.secret, true))}`;

/** The public key as SubjectPublicKeyInfo DER with an uncompressed point: the form the chain's plugins compare. */
export const publicSpki = (key: PrivateKey): Uint8Array =>
    concatBytes(SPKI_UNCOMPRESSED[key.curve], curves[key.curve].getPublicKey(key.secret, false));

/** `publicSpki` in PEM armor. */
export const publicPem = (key: PrivateKey): string => pem("PUBLIC KEY", publicSpki(key));

/** Signs a 32-byte digest: r || s, 64 bytes, in the low-S form, the only one the verifiers accept. */
export const signDigest = (key: PrivateKey, digest: Uint8Array): Uint8Array => {
    if (digest.length !== 32) throw new Error("a digest is 32 bytes");
    return curves[key.curve].sign(digest, key.secret, { lowS: true }).toCompactRawBytes();
};

/**
 * Whether `signature` (r || s, low S) is one over `digest` by `key`: checked
 * under the key's public half, by one who holds the key and wants to know
 * that another holder of it signed.
 */
export const signedBy = (key: PrivateKey, digest: Uint8Array, signature: Uint8Array): boolean => {
    if (digest.length !== 32 || signature.length !== 64) return false;
    try {
        return curves[key.curve].verify(signature, digest, curves[key.curve].getPublicKey(key.secret, true), { lowS: true });
    } catch {
        return false;
    }
};
