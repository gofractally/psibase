// The terminal's half of signing a terminal in, as this page reads it: the
// link's fragment, the code that is its checksum, the record that is handed
// over and its sealing. Nothing here touches the page or the passkey; the
// contract is the section "Signing in to the terminal client through the
// browser" of doc/src/specifications/app-architecture/client-plugins.md,
// and `cli-login-link.test.ts` holds this file to that section's vector.
import { type Ephemeral, POINT_BYTES, seal } from "./hpke";

/** What goes before the key and the nonce in the code, and before the nonce in the sealing. */
const LABEL = "psibase cli-login v1";
const NONCE_BYTES = 16;
/** The code's letters: no 0, 1, I or O. */
const ALPHABET = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

const ascii = (text: string) => Uint8Array.from(text, (c) => c.charCodeAt(0));

export const toB64Url = (bytes: Uint8Array): string =>
    btoa(Array.from(bytes, (b) => String.fromCharCode(b)).join(""))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");

/** Base64url without padding, and only as `toB64Url` would have written it. */
const fromB64UrlExactly = (text: string, length: number): Uint8Array | undefined => {
    if (!/^[A-Za-z0-9_-]+$/.test(text)) return undefined;
    let bytes: Uint8Array;
    try {
        bytes = Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) =>
            c.charCodeAt(0),
        );
    } catch {
        return undefined;
    }
    return bytes.length === length && toB64Url(bytes) === text ? bytes : undefined;
};

/** What a terminal's link carries. Nothing a person reads is among it. */
export interface TerminalLink {
    /** The terminal's one-time public key: an uncompressed P-256 point. */
    key: Uint8Array;
    nonce: Uint8Array;
    /** The nonce as the link spelled it, which is how it is sent back. */
    n: string;
    /** Where on 127.0.0.1 the terminal listens. */
    port: number;
}

/**
 * Reads `#v=1&k=<K>&p=<port>&n=<N>`. Nothing for anything else: another
 * version, a member missing, twice or unknown, a key that is not a point of
 * the curve, a port outside 1024..65535.
 */
export const parseLink = async (fragment: string): Promise<TerminalLink | undefined> => {
    const params = new URLSearchParams(fragment.replace(/^#/, ""));
    const names = Array.from(params.keys()).sort().join(",");
    if (names !== "k,n,p,v" || params.get("v") !== "1") return undefined;
    const p = params.get("p") ?? "";
    const n = params.get("n") ?? "";
    const key = fromB64UrlExactly(params.get("k") ?? "", POINT_BYTES);
    const nonce = fromB64UrlExactly(n, NONCE_BYTES);
    const port = /^[1-9][0-9]{3,4}$/.test(p) ? Number(p) : 0;
    if (!key || !nonce || port < 1024 || port > 65535 || key[0] !== 4) return undefined;
    try {
        // The import is the check that the point is on the curve.
        await crypto.subtle.importKey(
            "raw",
            key as BufferSource,
            { name: "ECDH", namedCurve: "P-256" },
            false,
            [],
        );
    } catch {
        return undefined;
    }
    return { key, nonce, n, port };
};

/**
 * The code the terminal shows beside its link: the first 40 bits of
 * SHA-256(label || key || nonce || port), eight letters in two groups. It is
 * a checksum of the link and no secret: whoever has the link can work it
 * out. It tells a typing slip, and a link that was changed on the way.
 */
export const codeOf = async (link: TerminalLink): Promise<string> => {
    const data = new Uint8Array([
        ...ascii(LABEL),
        ...link.key,
        ...link.nonce,
        link.port >> 8,
        link.port & 0xff,
    ]);
    const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", data as BufferSource));
    let bits = 0n;
    for (const byte of hash.subarray(0, 5)) bits = (bits << 8n) | BigInt(byte);
    let code = "";
    for (let shift = 35n; shift >= 0n; shift -= 5n) {
        code += ALPHABET[Number((bits >> shift) & 31n)];
    }
    return `${code.slice(0, 4)}-${code.slice(4)}`;
};

/** A code as a person typed it: either case, with or without the hyphen or spaces. */
export const sameCode = (typed: string, code: string): boolean =>
    typed.replace(/[\s-]/g, "").toUpperCase() === code.replace("-", "");

/** What the terminal is handed. */
export interface HandOff {
    /** The network's chain id, hex. */
    chain: string;
    account: string;
    /** The account's signing key, as a base58 (WIF) string. */
    privateKey: string;
    /** After this (seconds since 1970, by the terminal's clock) the terminal refuses it. */
    expires: number;
    /** The account's key roots and its app-keys master (terminal-roots.ts): its keys in every app are derived from them. */
    roots: HandedRoots;
}

/** The account's two ROOT PRIVATE KEYS, each its private key and its chain code (64 bytes, hex), and its APP-KEYS MASTER (32 bytes, hex). */
export interface HandedRoots {
    /** The root things are sealed to. */
    enc: string;
    /** The root that signs. */
    sig: string;
    /** The app-keys master: what opens everything sealed to the account's published keys, in every app. */
    master: string;
}

/** The record's text: JSON, these members, in this order. */
export const recordText = (handOff: HandOff): string =>
    JSON.stringify({
        v: 1,
        chain: handOff.chain,
        account: handOff.account,
        keyType: "secp256k1",
        privateKey: handOff.privateKey,
        expires: handOff.expires,
        roots: { enc: handOff.roots.enc, sig: handOff.roots.sig, master: handOff.roots.master },
    });

/**
 * The record sealed for the terminal of `link` and for this sign-in only
 * (the nonce is part of the sealing), as the text that is posted or pasted.
 * `ephemeral` is for tests.
 */
export const sealRecord = async (
    link: TerminalLink,
    text: string,
    ephemeral?: Ephemeral,
): Promise<string> => {
    const plain = new TextEncoder().encode(text);
    const sealed = await seal(
        link.key,
        new Uint8Array([...ascii(LABEL), ...link.nonce]),
        plain,
        undefined,
        ephemeral,
    );
    plain.fill(0);
    return toB64Url(sealed);
};

/**
 * Where the sealed record is posted: this computer, the terminal's port,
 * and nothing of it taken from anywhere but the port's number.
 */
export const deliveryUrl = (link: TerminalLink): string =>
    `http://127.0.0.1:${link.port}/cli-login`;
