// THE NODE ADMIN'S SECRET KEY (gofractally/psibase#3019): 32 bytes that
// stand where a passkey's PRF answer stands, for an admin who has no
// passkey. Made by the page or given by the person, and written and read
// as one line of text in Bitcoin's wallet import format:
//
//    base58( version || the 32 bytes || [0x01] || check[4] )
//
// The definition is libraries/psibase/common/include/psibase/wif.hpp; this
// file follows its rules in its order, and test/admin-key.test.mjs holds it
// to every case of libraries/psibase/common/tests/wif-vectors.json.
// (common-lib has a reader of this format, wif.ts. It is not used here: it
// hashes with a package, in buffers of that package's that cannot be
// wiped, and works on the key as one big number, which cannot be wiped
// either. Here the hash is the browser's and every working copy of the key
// is an array that is zeroed.)
//
// WHAT IS READ. A text is a key if it is the format, whole: the characters
// of the alphabet and no other (white space only at the ends), 37 or 38
// bytes, the check bytes right, a version of 0x80 or 0xEF, the mark for a
// compressed public key 0x01 if there is one, and a number that is not 0
// and is below the secp256k1 group order. The version and the mark are
// checked and then dropped: nothing is made of an admin's key but its 32
// bytes (no public key, so "compressed" says nothing here), and the same
// 32 bytes are the same key in each of the four spellings. Anything else
// is refused, with the first rule it breaks. Hex is never read.
//
// WHAT IS WRITTEN. One spelling: the main network's, with the mark (52
// characters that start with K or L), which is what `wifEncode` writes by
// default in every language here.
//
// NOTHING IS KEPT. This file has no variable at module level, no table that
// can be written to, and no import. A key's bytes are in arrays that the
// caller is handed and wipes (`withKey` does it for a typed key), and every
// working copy made here is zeroed before the function returns. A text
// cannot be wiped: the key's text lives where its caller holds it.

/** The first rule a text breaks, by the name it has in every language (wif.hpp `wifErrorName`). */
export type KeyFault =
    | "bad-character"
    | "bad-length"
    | "bad-checksum"
    | "bad-version"
    | "bad-flag"
    | "bad-secret";

/** What the person is told for each: a sentence, and nothing of what they typed. */
export const KEY_FAULTS: Readonly<Record<KeyFault, string>> = Object.freeze({
    "bad-character":
        "This is not a secret key: it has a character that no secret key has. A secret key is letters and digits only, without 0, O, I and l.",
    "bad-length":
        "This is not a secret key: it is too short or too long. A secret key is 51 or 52 characters, and starts with 5, K or L.",
    "bad-checksum":
        "This secret key has a mistake in it: a character is wrong, missing or added. Copy it again from where you keep it.",
    "bad-version":
        "This is a key of another kind, not a secret key this node takes. A secret key starts with 5, K or L.",
    "bad-flag":
        "This is not a secret key: its ending is not one a secret key has. Copy it again from where you keep it.",
    "bad-secret":
        "This is not a secret key that can be used: the number in it is not one a key can be.",
});

/** A text that is no key, or bytes that are none: `fault` says which rule, `message` is the sentence for it. */
export class AdminKeyError extends Error {
    fault: KeyFault;
    constructor(fault: KeyFault) {
        super(KEY_FAULTS[fault]);
        this.name = "AdminKeyError";
        this.fault = fault;
    }
}

const ALPHABET = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
/** No text of 37 or 38 bytes is longer than this. */
const MAX_TEXT = 52;
const KEY_LENGTH = 32;
const CHECK_LENGTH = 4;
const MAIN_NETWORK = 0x80;
const TEST_NETWORK = 0xef;
const COMPRESSED = 0x01;
/** The order of the secp256k1 group, as text: a key is a number below it. (Never a key; only compared with.) */
const ORDER = "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141";
/** How many draws in a row that are no key are taken for a broken random source (one such draw has a chance of about 2^-128). */
const DRAWS = 4;

/** Whether 32 bytes are a key: not zero, and below the group order (compared from the first byte). */
const usable = (key: Uint8Array): boolean => {
    let zero = true;
    for (let i = 0; i < KEY_LENGTH; ++i) if (key[i] !== 0) zero = false;
    if (zero) return false;
    for (let i = 0; i < KEY_LENGTH; ++i) {
        const limit = parseInt(ORDER.slice(2 * i, 2 * i + 2), 16);
        if (key[i] !== limit) return key[i] < limit;
    }
    return false;
};

/** The first four bytes of SHA-256(SHA-256(body)), by the browser's own hash. */
const checkOf = async (body: Uint8Array<ArrayBuffer>): Promise<Uint8Array> => {
    const once = new Uint8Array(await crypto.subtle.digest("SHA-256", body));
    const twice = new Uint8Array(await crypto.subtle.digest("SHA-256", once));
    once.fill(0);
    return twice.subarray(0, CHECK_LENGTH);
};

/**
 * The 32 bytes of a secret key, from its text. White space (space, tab,
 * CR, LF) at the ends is not part of it. Throws `AdminKeyError` with the
 * first rule the text breaks; what is not a text at all has no length of a
 * key. The caller owns the array, and wipes it.
 */
export const readKey = async (text: unknown): Promise<Uint8Array> => {
    if (typeof text !== "string") throw new AdminKeyError("bad-length");
    const trimmed = text.replace(/^[ \t\r\n]+|[ \t\r\n]+$/g, "");
    for (let i = 0; i < trimmed.length; ++i)
        if (ALPHABET.indexOf(trimmed[i]) < 0) throw new AdminKeyError("bad-character");
    if (trimmed.length === 0 || trimmed.length > MAX_TEXT) throw new AdminKeyError("bad-length");

    // The text as a number in base 58, worked out byte by byte (the last
    // byte is the lowest), with one zero byte for each leading "1".
    const number = new Uint8Array(new ArrayBuffer(MAX_TEXT));
    let length = 0;
    let bytes: Uint8Array<ArrayBuffer> | undefined;
    try {
        for (let i = 0; i < trimmed.length; ++i) {
            let carry = ALPHABET.indexOf(trimmed[i]);
            for (let at = 0; at < length; ++at) {
                carry += number[at] * 58;
                number[at] = carry & 0xff;
                carry >>= 8;
            }
            while (carry > 0) {
                number[length++] = carry & 0xff;
                carry >>= 8;
            }
        }
        let zeros = 0;
        while (zeros < trimmed.length && trimmed[zeros] === "1") ++zeros;
        const size = zeros + length;
        if (size !== 1 + KEY_LENGTH + CHECK_LENGTH && size !== 1 + KEY_LENGTH + 1 + CHECK_LENGTH)
            throw new AdminKeyError("bad-length");
        bytes = new Uint8Array(new ArrayBuffer(size));
        for (let at = 0; at < length; ++at) bytes[size - 1 - at] = number[at];

        const body = bytes.subarray(0, size - CHECK_LENGTH);
        const check = await checkOf(body);
        for (let i = 0; i < CHECK_LENGTH; ++i)
            if (check[i] !== bytes[size - CHECK_LENGTH + i]) throw new AdminKeyError("bad-checksum");
        if (body[0] !== MAIN_NETWORK && body[0] !== TEST_NETWORK) throw new AdminKeyError("bad-version");
        if (body.length === 1 + KEY_LENGTH + 1 && body[1 + KEY_LENGTH] !== COMPRESSED)
            throw new AdminKeyError("bad-flag");
        if (!usable(body.subarray(1, 1 + KEY_LENGTH))) throw new AdminKeyError("bad-secret");
        return body.slice(1, 1 + KEY_LENGTH);
    } finally {
        number.fill(0);
        bytes?.fill(0);
    }
};

/**
 * The text of a key: the main network's spelling with the mark, 52
 * characters that start with K or L. Throws `AdminKeyError("bad-secret")`
 * for what is not 32 bytes that are a key. The array is not changed.
 */
export const writeKey = async (key: Uint8Array): Promise<string> => {
    if (!(key instanceof Uint8Array) || key.length !== KEY_LENGTH || !usable(key))
        throw new AdminKeyError("bad-secret");
    const size = 1 + KEY_LENGTH + 1 + CHECK_LENGTH;
    const bytes = new Uint8Array(new ArrayBuffer(size));
    try {
        bytes[0] = MAIN_NETWORK;
        bytes.set(key, 1);
        bytes[1 + KEY_LENGTH] = COMPRESSED;
        bytes.set(await checkOf(bytes.subarray(0, size - CHECK_LENGTH)), size - CHECK_LENGTH);
        // Divided by 58 until nothing is left: each remainder is a character, the last one first. (The first
        // byte is the version, which is not zero: there is no leading zero to write as "1".)
        let text = "";
        let from = 0;
        while (from < size) {
            let remainder = 0;
            for (let at = from; at < size; ++at) {
                const value = remainder * 256 + bytes[at];
                bytes[at] = Math.floor(value / 58);
                remainder = value % 58;
            }
            text = ALPHABET[remainder] + text;
            while (from < size && bytes[from] === 0) ++from;
        }
        return text;
    } finally {
        bytes.fill(0);
    }
};

/**
 * A new key: 32 bytes from the browser's secure random source, and from
 * nothing else. A draw that is no key (zero, or not below the group order)
 * is wiped and drawn again; a source that gives none in a few draws is
 * broken, and is said to be. `random` is the browser's unless a test gives
 * another. The caller owns the array, and wipes it.
 */
export const makeKey = (
    random: (bytes: Uint8Array<ArrayBuffer>) => unknown = (bytes) => crypto.getRandomValues(bytes),
): Uint8Array => {
    for (let draw = 0; draw < DRAWS; ++draw) {
        const key = new Uint8Array(new ArrayBuffer(KEY_LENGTH));
        random(key);
        if (usable(key)) return key;
        key.fill(0);
    }
    throw new Error("This browser's random numbers cannot be trusted: no secret key was made.");
};

/** The text of a new key, for the screen that shows it once. The bytes it was written from are wiped here. */
export const newKeyText = async (
    random?: (bytes: Uint8Array<ArrayBuffer>) => unknown,
): Promise<string> => {
    const key = makeKey(random);
    try {
        return await writeKey(key);
    } finally {
        key.fill(0);
    }
};

/**
 * What every screen sends a typed key through. The text is read FIRST: a
 * text that is no key is refused here, and `use` (a request to the node)
 * is never reached with it. `use` is given the 32 bytes once, and they are
 * wiped when it is over, whether it answered, refused or threw.
 */
export const withKey = async <T>(
    text: unknown,
    use: (key: Uint8Array) => T | Promise<T>,
): Promise<T> => {
    const key = await readKey(text);
    try {
        return await use(key);
    } finally {
        key.fill(0);
    }
};
