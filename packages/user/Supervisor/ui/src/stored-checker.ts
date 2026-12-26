// THE ONE PLACE OF THIS PACKAGE THAT TURNS WHAT AN ACCOUNT'S RECORD ANSWERS BESIDE A KEY INTO THE 8 BYTES OF THAT
// KEY'S CLAIM (gofractally/psibase#3275).
//
// A key an auth service has stored for an account (its owner key, the key its devices sign with) is claimed with the
// checker the service holds WITH that key: read from the account's record for the transaction that is signed, never
// a constant of this package and never worked out from the key's type.
//
// THE RECORD'S FORM: beside each key the auth service's record answers `checker`, the id of the code that checks the
// key's signatures, as its 8 bytes in order (./auth-record.ts reads the record; the bytes are held to
// packages/system/AuthSig/test/vectors/record-pql.json). A claim's 8 bytes ARE those 8 bytes. NOTHING ELSE IN THE
// PACKAGE KNOWS THAT: a reader of the record hands on what it answered as it came, and a claim takes its 8 bytes
// from here. No id is turned into an account's name and no name into an id: an account's name here gives nothing.
// (It imports nothing: the sign-in pages take it with them.)

/**
 * The 8 bytes of the claim of a key an account's record holds, as the number they are (a claim's 8 bytes as the
 * host's reader of a transaction gives them: least significant byte first), from what the record answered beside
 * that key. Undefined: the record gave no checker there (nothing, what is not 8 bytes, or 8 zero bytes, which name
 * no code), and NOTHING MAY BE SIGNED for the key: no other checker takes its place.
 */
export const storedChecker = (recorded: unknown): bigint | undefined =>
    recorded instanceof Uint8Array && recorded.length === 8 ? new DataView(recorded.buffer, recorded.byteOffset, 8).getBigUint64(0, true) || undefined : undefined;
