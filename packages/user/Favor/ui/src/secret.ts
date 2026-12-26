// A REQUEST'S SECRET AS A PERSON READS, COPIES AND TYPES IT: never hex
// (gofractally/psibase#3127). 51 letters and digits that begin with `3`,
// with a check in them:
//
//     base58( kind || secret[32] || check[4] )
//     check = the first four bytes of SHA-256(SHA-256(kind || secret))
//
// THE FORM IS THE NETWORK'S, not this page's: `rust/psibase/src/secret_text.rs`
// defines it, with its table of kinds and why each rule is what it is, and
// Favor's terminal view writes and reads it with that file. THIS FILE IS A
// SECOND WRITER AND READER of the same form, sharing no code with the first:
// both are held to `libraries/psibase/common/tests/secret-text-vectors.json`
// (secret.test.ts reads it), so a secret copied out of one view is read by
// the other.
//
// It is the form of a private key in Bitcoin's wallet import format with
// another first byte, on purpose: EVERY FIRST BYTE FROM 0x80 UP IS TAKEN FOR
// A PRIVATE KEY'S. A key pasted where a secret belongs is refused and said to
// look like one, BEFORE anything is asked of the plugin: it has gone nowhere.
//
// Between the page and the plugin a secret is its 32 bytes, which the host
// hands a page as 64 hex digits (plugin.ts). Only here are those turned into
// what a person sees, and what a person typed into those.
//
// What this file does not do: keep a secret out of the memory it was in (a
// page cannot), or compare secrets.

const ALPHABET = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
/** Favor's line in the table of kinds: a request's secret. Its texts begin with `3`. */
export const FAVOR_REQUEST = 0x46;
/** The kinds of secret that are written in this form: the table's lines that are not keys. */
export const SECRET_KINDS: readonly number[] = [FAVOR_REQUEST];
/** Every first byte from this one up is a wallet's, for a private key. */
export const KEYS_FROM = 0x80;
/** The length of every text of a secret. */
export const TEXT = 51;
/** The longest text that is read at all: a private key with its flag byte is 52. */
const MAX_TEXT = 52;
/** kind, secret, check */
const BYTES = 1 + 32 + 4;

/**
 * Why a text is not the secret asked for, as the vectors name it: a character this form never has; not the length
 * of one; the check does not fit; a private key (of any wallet); a secret of another kind (its byte); or nothing was
 * read, because what was asked for is not a kind of secret (the byte asked for). Nothing of the text is in it.
 */
export type NotIt = "character" | "length" | "check" | "private-key" | `other:${number}` | `asked:${number}`;

const K = new Uint32Array([
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);
const rotr = (x: number, n: number) => (x >>> n) | (x << (32 - n));

/**
 * SHA-256 (FIPS 180-4), at once: the check of a text is read where a form is read, which is not a place that can
 * wait for the browser's own. A few dozen bytes at a time; secret.test.ts holds it to Node's. NOT FOR 512 MB OR
 * MORE: the high half of the length it writes is left zero.
 */
export const sha256 = (data: Uint8Array): Uint8Array => {
    const padded = new Uint8Array((((data.length + 8) >> 6) + 1) << 6);
    padded.set(data);
    padded[data.length] = 0x80;
    const view = new DataView(padded.buffer);
    view.setUint32(padded.length - 4, (data.length << 3) >>> 0);
    const h = new Uint32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
    const w = new Uint32Array(64);
    for (let block = 0; block < padded.length; block += 64) {
        for (let i = 0; i < 16; i++) w[i] = view.getUint32(block + 4 * i);
        for (let i = 16; i < 64; i++) {
            const s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >>> 3);
            const s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >>> 10);
            w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
        }
        let [a, b, c, d, e, f, g, hh] = h;
        for (let i = 0; i < 64; i++) {
            const t1 = (hh + (rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) >>> 0;
            const t2 = ((rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) >>> 0;
            [hh, g, f, e, d, c, b, a] = [g, f, e, (d + t1) >>> 0, c, b, a, (t1 + t2) >>> 0];
        }
        [a, b, c, d, e, f, g, hh].forEach((value, i) => (h[i] = (h[i] + value) >>> 0));
    }
    const out = new Uint8Array(32);
    h.forEach((value, i) => new DataView(out.buffer).setUint32(4 * i, value));
    return out;
};

const check = (payload: Uint8Array) => sha256(sha256(payload)).subarray(0, 4);

/**
 * The text of a secret of the kind `kind`, which is a line of the table that is not a key (`SECRET_KINDS`). Any
 * other byte is the caller's mistake and throws: nothing written here can be imported into a wallet, and no kind is
 * in use that the table does not have.
 */
export const secretText = (kind: number, secret: Uint8Array): string => {
    if (!SECRET_KINDS.includes(kind)) throw new Error(`${kind} is not a kind of secret that is written as text`);
    if (secret.length !== 32) throw new Error("a secret is 32 bytes");
    const bytes = new Uint8Array(BYTES);
    bytes[0] = kind;
    bytes.set(secret, 1);
    bytes.set(check(bytes.subarray(0, 33)), 33);
    let number = 0n;
    for (const byte of bytes) number = (number << 8n) | BigInt(byte);
    // (No leading zero byte to write as a "1": no secret's kind is 0x00.)
    let text = "";
    for (; number > 0n; number /= 58n) text = ALPHABET[Number(number % 58n)] + text;
    return text;
};

/**
 * What a pasted line has at its ends that is no part of it: Unicode's white space (so the no-break space too) and
 * the characters of no width that copying out of a page or a message leaves (U+200B to U+200F, U+2060, U+FEFF).
 * Anywhere else in the text each of them is a wrong character.
 */
const ENDS = "\\t-\\r \\u0085\\u00a0\\u1680\\u2000-\\u200f\\u2028\\u2029\\u202f\\u205f\\u2060\\u3000\\ufeff";
const AT_THE_ENDS = new RegExp(`^[${ENDS}]+|[${ENDS}]+$`, "g");
const inner = (typed: string) => typed.replace(AT_THE_ENDS, "");
/** Nothing was typed: nothing at all, or only what a pasted line has at its ends. */
export const blank = (typed: string): boolean => inner(typed) === "";

/**
 * Reads the text of a secret of the kind `expecting`, and gives its 32 bytes, or why it is not one. `expecting` is
 * one of `SECRET_KINDS`; for any other byte NOTHING IS READ ("asked:<byte>"): this never gives the bytes of a
 * private key, whatever it is asked for. A text of another kind is never read as this one.
 */
export const secretFromText = (expecting: number, typed: string): { secret: Uint8Array } | { not: NotIt } => {
    if (!SECRET_KINDS.includes(expecting)) return { not: `asked:${expecting}` };
    const digits: number[] = [];
    for (const character of inner(typed)) {
        const digit = ALPHABET.indexOf(character);
        if (digit < 0) return { not: "character" };
        digits.push(digit);
    }
    // (FOR THE WORK ONLY, and so told by no test: a longer text is more than 38 bytes whatever it says, and would be
    // refused as "length" below, after as much arithmetic as a person cared to paste.)
    if (digits.length > MAX_TEXT) return { not: "length" };
    let number = 0n;
    for (const digit of digits) number = number * 58n + BigInt(digit);
    // The bytes are the number without its leading zeros, preceded by one zero byte for each leading "1" of the text.
    const body: number[] = [];
    for (; number > 0n; number >>= 8n) body.unshift(Number(number & 0xffn));
    let zeros = 0;
    while (zeros < digits.length && digits[zeros] === 0) ++zeros;
    const bytes = new Uint8Array(zeros + body.length);
    bytes.set(body, zeros);
    if (bytes.length !== BYTES && bytes.length !== BYTES + 1) return { not: "length" };
    const payload = bytes.subarray(0, bytes.length - 4);
    const sum = check(payload);
    if (!sum.every((byte, i) => byte === bytes[payload.length + i])) return { not: "check" };
    // One byte more than a secret: only a private key with the flag for its compressed public key has that form.
    if (bytes.length === BYTES + 1) return { not: payload[0] >= KEYS_FROM && payload[33] === 0x01 ? "private-key" : "length" };
    if (payload[0] >= KEYS_FROM) return { not: "private-key" };
    if (payload[0] !== expecting) return { not: `other:${payload[0]}` };
    return { secret: payload.slice(1, 33) };
};

// ---- Favor's own: a request's secret, between the plugin's hex digits and what a person sees ----

/** A request's secret as its maker reads it and hands it on, from the 64 hex digits the plugin gives (either case). */
export const secretWritten = (hex: string): string => {
    if (!/^[0-9a-fA-F]{64}$/.test(hex)) throw new Error("a secret is 32 bytes");
    return secretText(FAVOR_REQUEST, Uint8Array.from(hex.match(/../g)!, (pair) => parseInt(pair, 16)));
};

/** Why what a person typed is not a request's secret: the sentence for them, which has nothing of what was typed in it. */
export class NotASecret extends Error {
    /**
     * It looks like a private key. The sentence says "It was not sent anywhere; keep it to yourself", so whoever
     * read it keeps nothing of it either: the box it was typed in is emptied.
     */
    constructor(
        words: string,
        readonly privateKey: boolean,
    ) {
        super(words);
    }
}

/**
 * What a person typed or pasted as a request's secret (or a link carried), as the 64 hex digits the plugin takes,
 * in lower case; or it throws why it is not one (`NotASecret`). Here, and nowhere else in the page, a secret is
 * read from text, and BEFORE anything is asked of the plugin. The sentences are the terminal view's.
 */
export const secretOf = (typed: string): string => {
    const read = secretFromText(FAVOR_REQUEST, typed);
    if ("secret" in read) return Array.from(read.secret, (byte) => byte.toString(16).padStart(2, "0")).join("");
    switch (read.not) {
        case "private-key":
            throw new NotASecret("That looks like a private key, not a request's secret. It was not sent anywhere; keep it to yourself.", true);
        case "character":
        case "length":
            throw new NotASecret("That is not a request's secret: one is 51 letters and digits and begins with 3.", false);
        case "check":
            throw new NotASecret("That is not a request's secret: a character in it is wrong or missing.", false);
        default:
            // (Whole and well formed, and not Favor's.)
            throw new NotASecret("That is not a request's secret: it is a code of some other kind.", false);
    }
};
