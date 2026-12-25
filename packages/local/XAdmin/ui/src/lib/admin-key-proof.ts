// WHAT IS MADE FROM THE NODE ADMIN'S SECRET KEY, AND ITS PROOF
// (gofractally/psibase#3019).
//
// The key is 32 bytes (src/lib/admin-key.ts reads them from its text).
// TWO things are made from them, each by HKDF-SHA256 with the 32 bytes as
// the input, no salt, and a label of its own:
//
//   the unlock secret   "psibase node vault unlock v1"
//       (vault-box.ts, `unlockSecret`: the very call that takes a passkey's
//       answer). It goes to the node's vault, in a box only the node's
//       challenge key opens, and is what unlocks the vault.
//
//   the sign-in key     "psibase node admin key sign-in v1"
//       A P-256 private key: the label and one more byte, a counter from 0,
//       until the 32 bytes that come out are a number of the curve (not
//       zero, below its order); nothing is reduced or changed to fit. Its
//       public half is what the node keeps of an admin who is a key, as it
//       keeps a passkey's public key, and its signature is what signs the
//       admin in.
//
// NEITHER IS THE 32 BYTES THEMSELVES, AND NEITHER IS MADE FROM THE OTHER:
// the sign-in key is made from the key, not from the unlock secret. So the
// node, which is shown the unlock secret, cannot make the sign-in key from
// it, and what the node keeps for the sign-in (a public key) opens nothing
// in the vault. THE 32 BYTES NEVER LEAVE THE PAGE: what is sent is the
// unlock secret in its box, the public half, and a signature.
//
// The one definition, with its numbers, is the test `admin_key_vectors` of
// rust/node/psinode-vault (admin-key-vectors.json beside it), which this
// file, x-admin's check (`keyProofHolds`, AdminLogin.cpp) and the node's
// test are all held to; test/admin-key-proof.test.mjs holds this file.
//
// THE PROOF (`keyProof`, the one place on the page that makes it). A
// signature by the sign-in key over
//
//   "psibase node admin key proof v1" 00 purpose 00 host 00 challenge 00
//   SHA-256(box)
//
// purpose: "enroll" or "sign-in"; host: the admin host as the node named it
// with the challenge; challenge: the node's one-time challenge, as the text
// it sent; box: the unlock secret's box that goes in the same request (the
// hash of nothing if none goes). ECDSA with SHA-256, r then s, 64 bytes. A
// proof is therefore good for one challenge of one node, for the one thing
// it was asked for, and with the one box it was sent with.
//
// The arithmetic on the curve is not this file's: `Curve` is handed in
// (the page's is src/lib/admin-key-curve.ts). The private number exists in
// an array of this file's from the moment it is made until the proof is,
// and is wiped then, whatever happened. Nothing here turns a secret into
// text, writes it anywhere or keeps it: this file has no variable at
// module level, and it imports nothing: only the browser's own crypto.

export const SIGN_IN_INFO = "psibase node admin key sign-in v1";
export const PROOF_INFO = "psibase node admin key proof v1";

const KEY_LENGTH = 32;
const POINT_LENGTH = 65;
const SIGNATURE_LENGTH = 64;
/** The order of the P-256 group, big-endian. */
const ORDER = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";
/** What stands before the point in a P-256 public key's DER SubjectPublicKeyInfo. */
const SPKI_PREFIX = "3059301306072a8648ce3d020106082a8648ce3d030107034200";

/** The two operations on P-256 that a proof needs. */
export interface Curve {
    /**
     * The public point of a private key: 65 bytes (0x04, x, y). `scalar`:
     * 32 bytes, big-endian, a number of the curve; it is the caller's
     * array, which the caller wipes: nothing of it is to be kept.
     */
    publicPoint(scalar: Uint8Array): Uint8Array | Promise<Uint8Array>;
    /** ECDSA with SHA-256 over `message`, by the private key: r then s, 32 bytes each. */
    sign(scalar: Uint8Array, message: Uint8Array): Uint8Array | Promise<Uint8Array>;
}

/** What a proof is for. */
export interface ProofFor {
    purpose: "enroll" | "sign-in";
    /** The admin host: THIS PAGE'S OWN host name, never one taken from an answer (src/lib/admin-key-route.ts). */
    host: string;
    /** The node's challenge, as the text it sent. */
    challenge: string;
    /** The unlock secret's box that goes with the proof, if one does. */
    box?: Uint8Array;
}

export interface KeyProof {
    /** The sign-in key's public half: DER SubjectPublicKeyInfo, 91 bytes, as the node keeps a passkey's. */
    publicKey: Uint8Array;
    /** r then s, 64 bytes. */
    signature: Uint8Array;
}

const unhex = (text: string) => {
    const out = new Uint8Array(new ArrayBuffer(text.length / 2));
    for (let i = 0; i < out.length; i += 1)
        out[i] = Number.parseInt(text.slice(2 * i, 2 * i + 2), 16);
    return out;
};

const own = (value: Uint8Array) => {
    const copy = new Uint8Array(new ArrayBuffer(value.length));
    copy.set(value);
    return copy;
};

const join = (...parts: Uint8Array[]) => {
    const out = new Uint8Array(
        new ArrayBuffer(parts.reduce((length, part) => length + part.length, 0)),
    );
    let at = 0;
    for (const part of parts) {
        out.set(part, at);
        at += part.length;
    }
    return out;
};

const sha256 = async (bytes: Uint8Array) =>
    new Uint8Array(await crypto.subtle.digest("SHA-256", own(bytes)));

/** HKDF-SHA256 (RFC 5869) with no salt, 32 bytes: as `hkdf32` of the node's vault, and of vault-box.ts. */
const hkdf32 = async (input: Uint8Array<ArrayBuffer>, info: Uint8Array<ArrayBuffer>) => {
    const key = await crypto.subtle.importKey("raw", input, "HKDF", false, ["deriveBits"]);
    return new Uint8Array(
        await crypto.subtle.deriveBits(
            { name: "HKDF", hash: "SHA-256", salt: new Uint8Array(new ArrayBuffer(0)), info },
            key,
            256,
        ),
    );
};

/** Whether 32 bytes are a private key of the curve: not zero, and below its order. */
const isScalar = (bytes: Uint8Array): boolean => {
    if (bytes.length !== KEY_LENGTH || bytes.every((b) => b === 0)) return false;
    const order = unhex(ORDER);
    for (let i = 0; i < KEY_LENGTH; i += 1)
        if (bytes[i] !== order[i]) return bytes[i] < order[i];
    return false;
};

/**
 * The first of `draw(0)`, `draw(1)`, ... (a counter of one byte) that is a
 * private key of the curve, as `derive_key` of the node's vault chooses it.
 * Each one that is not is wiped.
 */
export const scalarFrom = async (
    draw: (counter: number) => Promise<Uint8Array>,
): Promise<Uint8Array> => {
    for (let counter = 0; counter < 256; counter += 1) {
        const bytes = await draw(counter);
        if (isScalar(bytes)) return bytes;
        bytes.fill(0);
    }
    throw new Error("No sign-in key could be made from this secret key.");
};

/** The sign-in key's private number, from the key's 32 bytes. The caller wipes it. */
const signInScalar = (key: Uint8Array): Promise<Uint8Array> =>
    scalarFrom(async (counter) => {
        const input = own(key);
        try {
            return await hkdf32(
                input,
                join(new TextEncoder().encode(SIGN_IN_INFO), Uint8Array.of(counter)),
            );
        } finally {
            input.fill(0);
        }
    });

/** What a proof signs. */
export const proofMessage = async (
    purpose: string,
    host: string,
    challenge: string,
    box?: Uint8Array,
): Promise<Uint8Array> => {
    const end = Uint8Array.of(0);
    const text = (part: string) => new TextEncoder().encode(part);
    return join(
        text(PROOF_INFO),
        end,
        text(purpose),
        end,
        text(host),
        end,
        text(challenge),
        end,
        await sha256(box ?? new Uint8Array(0)),
    );
};

/** The admin's identifier at the node: SHA-256 of the public key, which stands where a passkey's credential id stands. */
export const keyIdentifier = (publicKey: Uint8Array): Promise<Uint8Array> =>
    sha256(publicKey);

/**
 * THE PROOF THAT THE VISITOR HOLDS THE ADMIN'S KEY: the sign-in key's
 * public half, and its signature over what the proof is for. `key` is the
 * key's 32 bytes and is left as it is (whoever read it wipes it); the
 * private number made from it is wiped here. Nothing of either is in what
 * is returned or thrown.
 */
export const keyProof = async (
    key: Uint8Array,
    said: ProofFor,
    curve: Curve,
): Promise<KeyProof> => {
    if (!(key instanceof Uint8Array) || key.length !== KEY_LENGTH)
        throw new Error("The secret key was not read: nothing was sent.");
    const message = await proofMessage(said.purpose, said.host, said.challenge, said.box);
    const scalar = await signInScalar(key);
    try {
        const point = await curve.publicPoint(scalar);
        if (!(point instanceof Uint8Array) || point.length !== POINT_LENGTH || point[0] !== 0x04)
            throw new Error("The secret key's public half could not be made: nothing was sent.");
        const signature = await curve.sign(scalar, message);
        if (!(signature instanceof Uint8Array) || signature.length !== SIGNATURE_LENGTH)
            throw new Error("The secret key's signature could not be made: nothing was sent.");
        return { publicKey: join(unhex(SPKI_PREFIX), point), signature: own(signature) };
    } finally {
        scalar.fill(0);
    }
};
