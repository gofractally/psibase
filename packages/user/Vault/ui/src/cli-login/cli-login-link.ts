// The terminal's half of signing a terminal in, as this page reads it: the
// link's fragment, THE CODE THAT BINDS AN APPROVAL TO THE TERMINAL THE LINK
// IS FROM, the record that is handed over and its sealing. A record is
// sealed here only for the code that terminal shows, typed by the person
// (`sealForTerminal`): a link somebody else made carries another key, and
// so has another code. Nothing here touches the page or the passkey; the
// contract is the section "Signing in to the terminal client through the
// browser" of doc/src/specifications/app-architecture/client-plugins.md,
// and `cli-login-link.test.ts` holds this file to that section's vector.
import { type Ephemeral, POINT_BYTES, seal } from "./hpke";

/** What goes before the key and the nonce in the code, and before the nonce in the sealing. */
const LABEL = "psibase cli-login v2";
/** The version of the sign-in this page speaks: the link's `v`, and the record's. */
export const VERSION = 2;
const NONCE_BYTES = 16;
/** The code's letters: none that reads as another (no 0 or O, no 1, I or L). 31 of them. */
const ALPHABET = "23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/** The code's length: 12 letters of 31 are 59.4 bits. */
const CODE_LETTERS = 12;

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
    /**
     * The name the terminal says its machine has: letters, digits, `.` and
     * `-`. THE TERMINAL'S OWN WORD, which nothing here can check; the page
     * shows it as that.
     */
    machine: string;
}

/**
 * The version a fragment says it is of, where it says one that is not this
 * page's: the link is from a clpsi that speaks another version of the
 * sign-in, which the page says in words.
 */
export const otherVersion = (fragment: string): string | undefined => {
    const v = new URLSearchParams(fragment.replace(/^#/, "")).get("v");
    return v !== null && /^[0-9]{1,4}$/.test(v) && v !== String(VERSION) ? v : undefined;
};

/**
 * Reads `#v=2&k=<K>&p=<port>&n=<N>&m=<machine>`. Nothing for anything
 * else: another version, a member missing, twice or unknown, a key that is
 * not a point of the curve, a port outside 1024..65535, a machine's name
 * that is not 1 to 63 letters, digits, `.` and `-`.
 */
export const parseLink = async (fragment: string): Promise<TerminalLink | undefined> => {
    const params = new URLSearchParams(fragment.replace(/^#/, ""));
    const names = Array.from(params.keys()).sort().join(",");
    if (names !== "k,m,n,p,v" || params.get("v") !== String(VERSION)) return undefined;
    const machine = params.get("m") ?? "";
    if (!/^[A-Za-z0-9.-]{1,63}$/.test(machine)) return undefined;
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
    return { key, nonce, n, port, machine };
};

/**
 * THE CODE OF A LINK FOR AN ACCOUNT: SHA-256(label || key || nonce || port
 * || the machine's name || the account's name), each name with its length
 * (one byte) before it; its first 8 bytes as a number, modulo 31^12, in
 * base 31: twelve letters in three groups of four.
 * The terminal that made the link shows the same code, and this page never
 * shows it: the person types the terminal's. It is no secret (whoever has
 * the link and the account's name can work it out); what it does is tell
 * the link of the terminal a person is looking at from a link somebody else
 * made, which carries another key.
 */
export const codeOf = async (link: TerminalLink, account: string): Promise<string> => {
    const named = (name: string) => [name.length, ...ascii(name)];
    const data = new Uint8Array([
        ...ascii(LABEL),
        ...link.key,
        ...link.nonce,
        link.port >> 8,
        link.port & 0xff,
        ...named(link.machine),
        ...named(account),
    ]);
    const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", data as BufferSource));
    const base = BigInt(ALPHABET.length);
    let number = 0n;
    for (const byte of hash.subarray(0, 8)) number = (number << 8n) | BigInt(byte);
    number %= base ** BigInt(CODE_LETTERS);
    let code = "";
    for (let i = 0; i < CODE_LETTERS; i++) {
        code = ALPHABET[Number(number % base)] + code;
        number /= base;
    }
    return `${code.slice(0, 4)}-${code.slice(4, 8)}-${code.slice(8)}`;
};

/** A code as a person typed it: either case, with or without the hyphen or spaces. */
export const sameCode = (typed: string, code: string): boolean =>
    typed.replace(/[\s-]/g, "").toUpperCase() === code.replace(/-/g, "");

/**
 * Whether `typed` is the code of the terminal `link` is from, for `account`:
 * asked before the passkey is, so that nothing is touched for a link that
 * is not the terminal's the person is looking at.
 */
export const isTheTerminalsCode = async (
    link: TerminalLink,
    account: string,
    typed: string,
): Promise<boolean> => sameCode(typed, await codeOf(link, account));

/** The code that was typed is not the code of the link's terminal for the account: nothing was sealed. */
export class NotTheTerminalsCode extends Error {
    constructor() {
        super("the code typed is not the code of the terminal this link is from");
    }
}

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
        v: VERSION,
        chain: handOff.chain,
        account: handOff.account,
        keyType: "secp256k1",
        privateKey: handOff.privateKey,
        expires: handOff.expires,
        roots: { enc: handOff.roots.enc, sig: handOff.roots.sig, master: handOff.roots.master },
    });

/**
 * THE ONE WAY A RECORD IS SEALED: for the terminal of `link` (to its key
 * and no other), for this sign-in only (the nonce is part of the sealing),
 * and ONLY IF `typed` IS THAT TERMINAL'S CODE for the record's account.
 * Otherwise `NotTheTerminalsCode`, and nothing is sealed. Gives the text
 * that is posted or pasted. `ephemeral` is for tests.
 */
export const sealForTerminal = async (
    link: TerminalLink,
    typed: string,
    handOff: HandOff,
    ephemeral?: Ephemeral,
): Promise<string> => {
    if (!(await isTheTerminalsCode(link, handOff.account, typed))) throw new NotTheTerminalsCode();
    return sealText(link, recordText(handOff), ephemeral);
};

/** A record's text sealed to the link's key. Not for the page: `sealForTerminal` is. */
const sealText = async (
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
