// HPKE (RFC 9180) as far as handing a key to a terminal needs it: base
// mode, the sender's side, one message. The suite is one the RFC prints
// test vectors for (its appendix A.3):
//
//   DHKEM(P-256, HKDF-SHA256)   kem_id  0x0010
//   HKDF-SHA256                 kdf_id  0x0001
//   AES-128-GCM                 aead_id 0x0001
//
// Browsers have no HPKE; this is the RFC's text over WebCrypto's ECDH,
// HMAC and AES-GCM, and nothing else. `hpke.test.ts` holds it to the
// RFC's own vector, step by step.

const KEM_ID = 0x0010;
const KDF_ID = 0x0001;
const AEAD_ID = 0x0001;
/** Lengths in bytes: the hash, the KEM's shared secret, the AEAD's key and nonce. */
const NH = 32;
const NSECRET = 32;
const NK = 16;
const NN = 12;
/** An uncompressed P-256 point: 04 || X || Y. */
export const POINT_BYTES = 65;

const ascii = (text: string) => Uint8Array.from(text, (c) => c.charCodeAt(0));
const concat = (...parts: Uint8Array[]) => {
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const part of parts) {
        out.set(part, at);
        at += part.length;
    }
    return out;
};
const i2osp = (value: number, length: number) => {
    const out = new Uint8Array(length);
    for (let i = length - 1; i >= 0; i--) {
        out[i] = value & 0xff;
        value >>>= 8;
    }
    return out;
};

const VERSION = ascii("HPKE-v1");
const KEM_SUITE = concat(ascii("KEM"), i2osp(KEM_ID, 2));
const HPKE_SUITE = concat(
    ascii("HPKE"),
    i2osp(KEM_ID, 2),
    i2osp(KDF_ID, 2),
    i2osp(AEAD_ID, 2),
);

const hmac = async (key: Uint8Array, data: Uint8Array) => {
    const k = await crypto.subtle.importKey(
        "raw",
        key as BufferSource,
        { name: "HMAC", hash: "SHA-256" },
        false,
        ["sign"],
    );
    return new Uint8Array(
        await crypto.subtle.sign("HMAC", k, data as BufferSource),
    );
};

/** HKDF-Extract (RFC 5869). No salt is a salt of zeros, as the RFC says. */
const extract = (salt: Uint8Array, ikm: Uint8Array) =>
    hmac(salt.length ? salt : new Uint8Array(NH), ikm);

/** HKDF-Expand (RFC 5869). */
const expand = async (prk: Uint8Array, info: Uint8Array, length: number) => {
    const out = new Uint8Array(length);
    let block: Uint8Array = new Uint8Array(0);
    for (let at = 0, counter = 1; at < length; counter++) {
        block = await hmac(prk, concat(block, info, Uint8Array.of(counter)));
        out.set(block.subarray(0, Math.min(block.length, length - at)), at);
        at += block.length;
    }
    return out;
};

const labeledExtract = (
    suite: Uint8Array,
    salt: Uint8Array,
    label: string,
    ikm: Uint8Array,
) => extract(salt, concat(VERSION, suite, ascii(label), ikm));

const labeledExpand = (
    suite: Uint8Array,
    prk: Uint8Array,
    label: string,
    info: Uint8Array,
    length: number,
) =>
    expand(
        prk,
        concat(i2osp(length, 2), VERSION, suite, ascii(label), info),
        length,
    );

/** The sender's one-time key pair: the private key, and the public point as it is sent. */
export interface Ephemeral {
    privateKey: CryptoKey;
    publicPoint: Uint8Array;
}

export const newEphemeral = async (): Promise<Ephemeral> => {
    const pair = await crypto.subtle.generateKey(
        { name: "ECDH", namedCurve: "P-256" },
        true,
        ["deriveBits"],
    );
    return {
        privateKey: pair.privateKey,
        publicPoint: new Uint8Array(
            await crypto.subtle.exportKey("raw", pair.publicKey),
        ),
    };
};

/**
 * DHKEM's Encap: the shared secret for the holder of `recipient` (an
 * uncompressed P-256 point), and `enc`, the sender's public point, which
 * goes with the message. A point that is not on the curve is refused by
 * the import.
 */
export const encap = async (ephemeral: Ephemeral, recipient: Uint8Array) => {
    if (recipient.length !== POINT_BYTES || recipient[0] !== 4)
        throw new Error("not an uncompressed P-256 point");
    const theirs = await crypto.subtle.importKey(
        "raw",
        recipient as BufferSource,
        { name: "ECDH", namedCurve: "P-256" },
        false,
        [],
    );
    const dh = new Uint8Array(
        await crypto.subtle.deriveBits(
            { name: "ECDH", public: theirs },
            ephemeral.privateKey,
            256,
        ),
    );
    const enc = ephemeral.publicPoint;
    const prk = await labeledExtract(
        KEM_SUITE,
        new Uint8Array(0),
        "eae_prk",
        dh,
    );
    const sharedSecret = await labeledExpand(
        KEM_SUITE,
        prk,
        "shared_secret",
        concat(enc, recipient),
        NSECRET,
    );
    dh.fill(0);
    prk.fill(0);
    return { enc, sharedSecret };
};

/** The key schedule for base mode (no pre-shared key): the AEAD's key and its first nonce. */
export const keySchedule = async (
    sharedSecret: Uint8Array,
    info: Uint8Array,
) => {
    const none = new Uint8Array(0);
    const pskIdHash = await labeledExtract(HPKE_SUITE, none, "psk_id_hash", none);
    const infoHash = await labeledExtract(HPKE_SUITE, none, "info_hash", info);
    // mode_base is 0.
    const context = concat(Uint8Array.of(0), pskIdHash, infoHash);
    const secret = await labeledExtract(HPKE_SUITE, sharedSecret, "secret", none);
    const key = await labeledExpand(HPKE_SUITE, secret, "key", context, NK);
    const baseNonce = await labeledExpand(
        HPKE_SUITE,
        secret,
        "base_nonce",
        context,
        NN,
    );
    secret.fill(0);
    return { key, baseNonce };
};

/**
 * Seals one message to `recipient`: `enc || ciphertext || tag`, which only
 * the holder of the recipient's private key opens, and only with the same
 * `info`. One message under each key, so the nonce is the base nonce.
 * `ephemeral` is for tests; in use it is made here and forgotten.
 */
export const seal = async (
    recipient: Uint8Array,
    info: Uint8Array,
    plaintext: Uint8Array,
    aad: Uint8Array = new Uint8Array(0),
    ephemeral?: Ephemeral,
): Promise<Uint8Array> => {
    const { enc, sharedSecret } = await encap(
        ephemeral ?? (await newEphemeral()),
        recipient,
    );
    const { key, baseNonce } = await keySchedule(sharedSecret, info);
    sharedSecret.fill(0);
    const aes = await crypto.subtle.importKey(
        "raw",
        key as BufferSource,
        "AES-GCM",
        false,
        ["encrypt"],
    );
    key.fill(0);
    const sealed = new Uint8Array(
        await crypto.subtle.encrypt(
            {
                name: "AES-GCM",
                iv: baseNonce as BufferSource,
                additionalData: aad as BufferSource,
                tagLength: 128,
            },
            aes,
            plaintext as BufferSource,
        ),
    );
    return concat(enc, sealed);
};

/**
 * Opens what `seal` made, with the recipient's private key (which may be one
 * the browser will not export: only a shared secret is asked of it) and its
 * public point. Throws if it does not open: another key, another `info`,
 * another `aad`, or a changed message.
 */
export const open = async (
    recipientPrivate: CryptoKey,
    recipientPublic: Uint8Array,
    info: Uint8Array,
    sealed: Uint8Array,
    aad: Uint8Array = new Uint8Array(0),
): Promise<Uint8Array> => {
    if (sealed.length < POINT_BYTES + 16) throw new Error("too short to be a sealed message");
    const enc = sealed.slice(0, POINT_BYTES);
    if (enc[0] !== 4) throw new Error("not an uncompressed P-256 point");
    const theirs = await crypto.subtle.importKey("raw", enc as BufferSource, { name: "ECDH", namedCurve: "P-256" }, false, []);
    const dh = new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: theirs }, recipientPrivate, 256));
    const prk = await labeledExtract(KEM_SUITE, new Uint8Array(0), "eae_prk", dh);
    const sharedSecret = await labeledExpand(KEM_SUITE, prk, "shared_secret", concat(enc, recipientPublic), NSECRET);
    dh.fill(0);
    prk.fill(0);
    const { key, baseNonce } = await keySchedule(sharedSecret, info);
    sharedSecret.fill(0);
    const aes = await crypto.subtle.importKey("raw", key as BufferSource, "AES-GCM", false, ["decrypt"]);
    key.fill(0);
    return new Uint8Array(
        await crypto.subtle.decrypt(
            { name: "AES-GCM", iv: baseNonce as BufferSource, additionalData: aad as BufferSource, tagLength: 128 },
            aes,
            sealed.slice(POINT_BYTES) as BufferSource,
        ),
    );
};
