// WHAT A SEALED BLOCK IS (session.ts `sealBytes`, `openBytes`): ONE PACKED RECORD, and no other form.
//
//   version     one byte. 1: AES-256-GCM, a nonce of 12 bytes, the tag of 16 bytes after the ciphertext.
//   nonce       12 bytes, new for every sealing.
//   ciphertext  the ciphertext and its tag: at most MAX_SEAL + 16 bytes.
//
// What the block is bound to (the network, the account, the app, the name) is not in it: session.ts `sealAad`.
//
// THE TERMINAL'S VAULT WRITES AND READS THE SAME BYTES (rust/psibase_vault/src/sealing.rs `VaultEnvelope`), so that
// a block sealed by either opens in the other. The record is the format library's to pack and to read: no byte of
// it is placed by hand here, and none there.
import { boundedBytes, fixedBytes, record, u8 } from "../../../../../external/psio/js/src/types";

/** The most that is sealed in one call: settings, not files. */
export const MAX_SEAL = 256 * 1024;
/** The one version there is. */
export const SEAL_VERSION = 1;
/** Under version 1: the nonce's size and the tag's. */
export const SEAL_NONCE = 12;
export const SEAL_TAG = 16;

export const VaultEnvelope = record("VaultEnvelope", {
    version: u8,
    nonce: fixedBytes(SEAL_NONCE),
    ciphertext: boundedBytes(MAX_SEAL + SEAL_TAG),
});

/**
 * The most a sealed block is: the largest record, worked out of the record by the format library. WHO FOLLOWS IT:
 * Supervisor ui src/host/seal.ts `SEALED_CAP` is this constant, by import. Home ui src/carry.ts `SEAL_HEX` is the
 * figure written out (twice it, in hex characters), with a test of the figure there.
 */
export const MAX_SEALED = Number(VaultEnvelope.maxEncodedSize);
