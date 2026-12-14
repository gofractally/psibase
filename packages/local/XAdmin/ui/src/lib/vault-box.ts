// The page's half of the node's vault (gofractally/psibase#2395;
// rust/node/psinode/VAULT.md section 2): the unlock secret from the
// passkey's PRF output, and that secret in a box only the node's challenge
// key opens. The node's half, and the authority for every byte here, is
// rust/node/psinode-vault/src/lib.rs (`PRF_SALT`, `UNLOCK_INFO`,
// `box_key`, `seal_box_with`); test/vault-box.test.mjs holds this file to
// that crate's vectors.
//
// Pure functions over WebCrypto. Bytes in and bytes out: nothing here
// turns a secret into text, writes it anywhere or keeps it.

const text = (value: string) => new TextEncoder().encode(value);

/** A copy that is its own whole buffer, which is what WebCrypto is given. */
const own = (value: Uint8Array) => {
    const copy = new Uint8Array(new ArrayBuffer(value.length));
    copy.set(value);
    return copy;
};

const join = (...parts: Uint8Array[]) => {
    const out = new Uint8Array(
        new ArrayBuffer(
            parts.reduce((length, part) => length + part.length, 0),
        ),
    );
    let at = 0;
    for (const part of parts) {
        out.set(part, at);
        at += part.length;
    }
    return out;
};

/** What the page asks the passkey for at a sign-in, as `prf.eval.first`. */
export const PRF_INPUT: Uint8Array = text("psibase node vault v1");

const UNLOCK_INFO = text("psibase node vault unlock v1");
const UNLOCK_BOX = text("psibase node vault unlock box v1");

const SECRET_LENGTH = 32;
const CHALLENGE_NONCE_LENGTH = 32;
const POINT_LENGTH = 65;
const UNCOMPRESSED = 0x04;
const BOX_NONCE_LENGTH = 12;

const P256 = { name: "ECDH", namedCurve: "P-256" } as const;

/** HKDF-SHA256 (RFC 5869), 32 bytes. */
const hkdf32 = async (
    ikm: Uint8Array<ArrayBuffer>,
    salt: Uint8Array<ArrayBuffer>,
    info: Uint8Array<ArrayBuffer>,
) => {
    const key = await crypto.subtle.importKey("raw", ikm, "HKDF", false, [
        "deriveBits",
    ]);
    return new Uint8Array(
        await crypto.subtle.deriveBits(
            { name: "HKDF", hash: "SHA-256", salt, info },
            key,
            256,
        ),
    );
};

/**
 * The unlock secret of a passkey, from its PRF output for [`PRF_INPUT`]:
 * HKDF-SHA256(prf, salt empty, info "psibase node vault unlock v1"). The
 * PRF output itself goes nowhere else.
 */
export const unlockSecret = async (prf: Uint8Array): Promise<Uint8Array> => {
    if (!(prf instanceof Uint8Array) || prf.length !== SECRET_LENGTH) {
        throw new Error("the passkey's answer is not 32 bytes");
    }
    const ikm = own(prf);
    try {
        return await hkdf32(
            ikm,
            new Uint8Array(new ArrayBuffer(0)),
            UNLOCK_INFO,
        );
    } finally {
        ikm.fill(0);
    }
};

/** The node's challenge: a P-256 public key of its own and a nonce, good once. */
export interface VaultChallenge {
    /** 65 bytes: 0x04, x, y. */
    publicKey: Uint8Array;
    /** 32 bytes. */
    nonce: Uint8Array;
}

/**
 * For a test against the node's fixed vector ONLY: the sender's key and the
 * box's nonce. The page never passes this; both are then made fresh.
 */
export interface SealVector {
    ephemeral?: CryptoKeyPair;
    iv?: Uint8Array;
}

/**
 * The unlock secret in a box to the node's challenge: the sender's fresh
 * P-256 point (65 bytes, uncompressed), a nonce (12), and AES-256-GCM of
 * the secret (32 bytes and the 16-byte tag) with the challenge's nonce as
 * associated data, under HKDF-SHA256(ECDH x coordinate, salt = the
 * challenge's nonce, info = "psibase node vault unlock box v1" then the
 * sender's point then the node's point). 125 bytes.
 */
export const sealToChallenge = async (
    secret: Uint8Array,
    challenge: VaultChallenge,
    vector?: SealVector,
): Promise<Uint8Array> => {
    if (!(secret instanceof Uint8Array) || secret.length !== SECRET_LENGTH) {
        throw new Error("an unlock secret is 32 bytes");
    }
    const { publicKey, nonce } = challenge;
    if (
        !(nonce instanceof Uint8Array) ||
        nonce.length !== CHALLENGE_NONCE_LENGTH
    ) {
        throw new Error("the node's challenge nonce is not 32 bytes");
    }
    if (
        !(publicKey instanceof Uint8Array) ||
        publicKey.length !== POINT_LENGTH ||
        publicKey[0] !== UNCOMPRESSED
    ) {
        throw new Error(
            "the node's challenge key is not an uncompressed P-256 point",
        );
    }
    if (
        vector?.iv !== undefined &&
        (!(vector.iv instanceof Uint8Array) ||
            vector.iv.length !== BOX_NONCE_LENGTH)
    ) {
        throw new Error("a box's nonce is 12 bytes");
    }

    const context = own(nonce);
    const recipient = own(publicKey);
    // A point that is not on the curve is refused here, by WebCrypto.
    const to = await crypto.subtle.importKey("raw", recipient, P256, false, []);
    const sender =
        vector?.ephemeral ??
        (await crypto.subtle.generateKey(P256, false, ["deriveBits"]));
    const from = new Uint8Array(
        await crypto.subtle.exportKey("raw", sender.publicKey),
    );
    if (from.length !== POINT_LENGTH || from[0] !== UNCOMPRESSED) {
        throw new Error("the sender's key is not a P-256 key");
    }
    const iv =
        vector?.iv !== undefined
            ? own(vector.iv)
            : crypto.getRandomValues(
                  new Uint8Array(new ArrayBuffer(BOX_NONCE_LENGTH)),
              );

    const shared = new Uint8Array(
        await crypto.subtle.deriveBits(
            { name: "ECDH", public: to },
            sender.privateKey,
            256,
        ),
    );
    const plaintext = own(secret);
    let keyBytes: Uint8Array<ArrayBuffer> | undefined;
    try {
        keyBytes = await hkdf32(
            shared,
            context,
            join(UNLOCK_BOX, from, recipient),
        );
        const key = await crypto.subtle.importKey(
            "raw",
            keyBytes,
            "AES-GCM",
            false,
            ["encrypt"],
        );
        // The ciphertext with its 16-byte tag after it
        const sealed = new Uint8Array(
            await crypto.subtle.encrypt(
                {
                    name: "AES-GCM",
                    iv,
                    additionalData: context,
                    tagLength: 128,
                },
                key,
                plaintext,
            ),
        );
        return join(from, iv, sealed);
    } finally {
        shared.fill(0);
        keyBytes?.fill(0);
        plaintext.fill(0);
    }
};
