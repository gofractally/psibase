// A KEY ON THE KEYS SCREEN (manage.ts): its name, and its id.
//
// THE NAME says what the key does, in plain words, and which one it is: the
// chain numbers an account's keys from 0, and the number is shown as "#0"
// ("number 0" reads as "no key").
//
// THE ID is the one every screen shows for the key, for two people to
// compare by eye: the first 8 hex characters of SHA-256 over the key's DER
// SubjectPublicKeyInfo bytes, lowercase, as two groups of four
// ("3fa9 c17e"). The bytes are the key's as the chain holds it (its point
// compressed, as stored), not the key written some other way.
// THE SAME RULE as `shortIdOf` in handed-keys.ts (the "Recover" offer's
// hand-over screen) and the admin page's Producer account block: the two
// are to become one function when both are on one line.
// Pressing the id shows the whole key, as PEM (the text the rest of the
// product shows a public key in: the admin page's keys, a key file).
//
// The chain's record gives a key as PEM or as hex of the same bytes
// (device.ts, `pointOf`): either is read to bytes, and the bytes are
// written as text here, at the screen's edge, and nowhere else.

import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";

export type KeyUse = "signing" | "owner";

const USE: Record<KeyUse, string> = {
    signing: "Signing key",
    owner: "Owner key",
};

/** "Signing key #0": what the key does, and its number on the chain. */
export const keyName = (use: KeyUse, seq: bigint): string => `${USE[use]} #${seq}`;

const bytesOf = (key: string): Uint8Array | undefined => {
    try {
        if (key.includes("BEGIN")) return Uint8Array.from(atob(key.replace(/-----[A-Z ]+-----/g, "").replace(/\s+/g, "")), (c) => c.charCodeAt(0));
        if (/^([0-9a-fA-F]{2})+$/.test(key.trim())) return Uint8Array.from(key.trim().match(/.{2}/g)!, (b) => parseInt(b, 16));
    } catch {
        // not base64
    }
    return undefined;
};

export interface KeyId {
    /** "3fa9 c17e": the key's short id; "" for what is no key this page reads. */
    short: string;
    /** The whole public key, as PEM (what came, where it is no key this page reads). */
    full: string;
}

export const keyId = (key: string): KeyId => {
    const der = bytesOf(key);
    // A SubjectPublicKeyInfo of a curve point: 33 bytes of point (compressed) or 65, after its header
    if (!der || der.length < 33 + 20) return { short: "", full: key };
    const body = btoa(String.fromCharCode(...der));
    const full = `-----BEGIN PUBLIC KEY-----\n${body.match(/.{1,64}/g)!.join("\n")}\n-----END PUBLIC KEY-----\n`;
    const id = bytesToHex(sha256(der)).slice(0, 8);
    return { short: `${id.slice(0, 4)} ${id.slice(4)}`, full };
};
