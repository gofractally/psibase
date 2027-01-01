// THE ONE PLACE OF THIS PACKAGE THAT TURNS WHAT AN ACCOUNT'S RECORD ANSWERS BESIDE A KEY INTO THE VERIFIER OF THAT
// KEY'S CLAIM (gofractally/psibase#3275).
//
// A key an auth service has stored for an account (its owner key, the key its devices sign with) is claimed with the
// checker the service holds WITH that key: read from the account's record for the transaction that is signed, never
// a constant of this package and never worked out from the key's type.
//
// THE RECORD'S FORM: beside each key the auth service's record answers `checker`, the hash of the code that checks
// the key's signatures: all 32 bytes of it, in order (the Vault page's auth-record.ts reads the record). A claim's verifier IS
// those 32 bytes. NOTHING ELSE IN THE PACKAGE KNOWS THAT: a reader of the record hands on what it answered as it
// came, and a claim takes its verifier from here. No hash is turned into an account's name and no name into a hash:
// an account's name here gives nothing. No part of the 32 bytes is read by itself.
// (It imports nothing: the sign-in pages take it with them.)

/** A hash of code, in bytes. */
const HASH_BYTES = 32;

/**
 * The verifier of the claim of a key an account's record holds: the 32 bytes the record answered beside that key,
 * as a copy of its own. Undefined: the record gave no checker there (nothing, what is not 32 bytes, or 32 zero
 * bytes, which name no code; a hash with any other byte names code, its first bytes zero or not), and NOTHING MAY
 * BE SIGNED for the key: no other checker takes its place.
 */
export const storedChecker = (recorded: unknown): Uint8Array | undefined =>
    recorded instanceof Uint8Array && recorded.length === HASH_BYTES && recorded.some((byte) => byte !== 0) ? recorded.slice() : undefined;

/**
 * A HASH AS TEXT, THE ONE FORM OF THIS PACKAGE: two hex digits for each byte, in small letters, so 64 for a hash.
 * A set holds hashes as this text (bytes in a set are compared by which array they are, not by what they hold), and
 * two hashes are the same only where all of it is the same.
 */
export const hashText = (hash: Uint8Array): string => Array.from(hash, (byte) => byte.toString(16).padStart(2, "0")).join("");
