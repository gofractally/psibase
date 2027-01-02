// How keys are written for the chain's services and for `host:crypto`. Nothing here makes a key or signs: the keys made from a passkey
// are made, and used, on the vault's origin (gofractally/psibase#2334).
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import type { KeySpec } from "../../../../Vault/ui/src/passkey/wire";

export { type KeySpec };

export const hexToBytes = (hex: string): Uint8Array =>
    Uint8Array.from(hex.match(/.{2}/g) ?? [], (b) => parseInt(b, 16));

export { bytesToHex };

export const sha256Hex = (data: string | Uint8Array): string =>
    bytesToHex(sha256(typeof data === "string" ? utf8ToBytes(data) : data));

/** A hex SubjectPublicKeyInfo as PEM text, the form the chain's services read in JSON. */
export const publicKeyPem = (spkiHex: string): string => {
    const b64 = btoa(String.fromCharCode(...hexToBytes(spkiHex)));
    return `-----BEGIN PUBLIC KEY-----\n${b64.match(/.{1,64}/g)!.join("\n")}\n-----END PUBLIC KEY-----\n`;
};

/**
 * A key with its sequence as the auth service reads one in an action's JSON: the key as PEM text, the sequence as
 * it stands in the spec (a u64 in decimal text).
 */
export const keySpecJson = (spec: KeySpec): { key: string; seq: string } => ({ key: publicKeyPem(spec.key), seq: spec.seq });

// PKCS#8 header for a secp256k1 private key with no public-key field.
const PKCS8_K1 = Uint8Array.from([
    0x30, 0x3e, 0x02, 0x01, 0x00, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x04,
    0x27, 0x30, 0x25, 0x02, 0x01, 0x01, 0x04, 0x20,
]);

/**
 * A private key the visitor pasted from a key file (imported-key.ts), as a
 * PKCS #8 PEM: the form `host:crypto` takes a key in, to hand it to the
 * vault, which keeps it from then on. Never a key from a passkey: those
 * are made on the vault's origin and do not come to this one.
 */
export const privateKeyPem = (secret: Uint8Array): string => {
    if (secret.length !== 32) throw new Error("private key must be 32 bytes");
    const der = concatBytes(PKCS8_K1, secret);
    const b64 = btoa(String.fromCharCode(...der));
    return `-----BEGIN PRIVATE KEY-----\n${b64.match(/.{1,64}/g)!.join("\n")}\n-----END PRIVATE KEY-----\n`;
};
