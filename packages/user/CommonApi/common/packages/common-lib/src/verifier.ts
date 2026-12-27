// Which ACCOUNTS hold the code that checks signatures made with which kind
// of key: THE ONE TABLE of it in JavaScript.
//
// Each checker account handles one kind of key. A kind of key has a default
// checker account and may have others that are allowed for it. Every page
// that needs a checker account's name asks here and keeps no list of its
// own. This mirrors psibase/verifier.hpp (C++) and psibase::verifier (Rust);
// the three must agree.
//
// WHAT AN ANSWER OF THIS FILE IS, AND IS NOT (gofractally/psibase#3275). It
// is the NAME of an account. A claim does not carry it: a claim carries the
// 32 bytes of the hash of the code that checks the key. For a new key that
// is the hash in the `/common/checkers` entry of the type's DEFAULT account
// here (checkers.ts `checkerOf`), read when the claim is signed; for a key an
// auth service has stored it is the hash stored with the key. The name is
// what an entry is looked up by and what a person is shown, never more.

export type VerifiedKeyType = "secp256k1" | "secp256r1" | "secp384r1";

// AlgorithmIdentifier { id-ecPublicKey, namedCurve }
const algorithms: { [K in VerifiedKeyType]: number[] } = {
    secp256k1: [
        0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
        0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a,
    ],
    secp256r1: [
        0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
        0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07,
    ],
    secp384r1: [
        0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
        0x05, 0x2b, 0x81, 0x04, 0x00, 0x22,
    ],
};

// The bytes of one coordinate of a point of the type's curve.
const coordinateSize: { [K in VerifiedKeyType]: number } = {
    secp256k1: 32,
    secp256r1: 32,
    secp384r1: 48,
};

// The verifiers allowed for each key type, the default first.
const verifiers: { [K in VerifiedKeyType]: readonly string[] } = {
    secp256k1: ["verify-k1"],
    secp256r1: ["verify-r1", "verify-br1"],
    secp384r1: ["verify-384"],
};

const keyTypes = Object.keys(verifiers) as VerifiedKeyType[];

function isKeyOfType(spki: Uint8Array, type: VerifiedKeyType): boolean {
    const algorithm = algorithms[type];
    // outer SEQUENCE header, algorithm, BIT STRING header with zero unused bits
    const header = 2 + algorithm.length + 3;
    // an uncompressed point (a tag byte and two coordinates) or a compressed
    // one (a tag byte and one)
    const coordinate = coordinateSize[type];
    if (
        spki.length !== header + 1 + 2 * coordinate &&
        spki.length !== header + 1 + coordinate
    )
        return false;
    const pointSize = spki.length - header;
    if (spki[0] !== 0x30 || spki[1] !== spki.length - 2) return false;
    if (!algorithm.every((byte, i) => spki[2 + i] === byte)) return false;
    const bits = 2 + algorithm.length;
    return (
        spki[bits] === 0x03 &&
        spki[bits + 1] === pointSize + 1 &&
        spki[bits + 2] === 0x00
    );
}

/** The type of the key whose DER SubjectPublicKeyInfo is `spki`, if a
 * verifier exists for it and it is encoded as that verifier requires:
 * exactly the fixed encoding for the curve, holding an uncompressed or a
 * compressed point. */
export function verifiedKeyType(spki: Uint8Array): VerifiedKeyType | undefined {
    return keyTypes.find((type) => isKeyOfType(spki, type));
}

/** The verifiers allowed for keys of this type, the default first. */
export function allowedVerifiersForKeyType(
    type: VerifiedKeyType,
): readonly string[] {
    return verifiers[type];
}

/** The default verifier for keys of this type. */
export function verifierForKeyType(type: VerifiedKeyType): string {
    return verifiers[type][0];
}

/** Every checker account of the table as one list: each type's allowed
 * accounts in the table's order, the default first within a type. The
 * same table read another way, for a place that asks "is this the name of
 * a key's checker account at all" (no evidence names one). */
export function checkerAccounts(): readonly string[] {
    return keyTypes.flatMap((type) => verifiers[type]);
}

/** The default verifier for the key whose DER SubjectPublicKeyInfo is
 * `spki`: the account whose `/common/checkers` entry gives the hash a new
 * claim for this key carries. Undefined if no verifier accepts the key. */
export function verifierFor(spki: Uint8Array): string | undefined {
    const type = verifiedKeyType(spki);
    return type && verifiers[type][0];
}

/** The verifiers allowed for the key whose DER SubjectPublicKeyInfo is
 * `spki`, the default first. Empty if no verifier accepts the key. */
export function allowedVerifiers(spki: Uint8Array): readonly string[] {
    const type = verifiedKeyType(spki);
    return type ? verifiers[type] : [];
}

/** Whether `service` is one of the verifiers allowed for this key. */
export function isAllowedVerifier(service: string, spki: Uint8Array): boolean {
    return allowedVerifiers(spki).includes(service);
}

/** `verifierFor`, for a place that must have the account (whose
 * `/common/checkers` entry is then taken): throws if there is no verifier. */
export function requireVerifierFor(spki: Uint8Array): string {
    const result = verifierFor(spki);
    if (!result) throw new Error("unsupported public key");
    return result;
}
