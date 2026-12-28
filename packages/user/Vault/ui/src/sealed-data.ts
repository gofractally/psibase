// Binary ks/seal and ks/open exchange a PSSZ VaultEnvelope. The version
// selects AES-256-GCM, a 96-bit nonce and a 128-bit authentication tag.
// The authenticated context binds the network, account, app and file name.
import { boundedBytes, fixedBytes, record, u8 } from "../../../../../external/psio/js/src/types";

export const MAX_SEAL = 256 * 1024;
export const VaultEnvelope = record("VaultEnvelope", {
    version: u8,
    nonce: fixedBytes(12),
    ciphertext: boundedBytes(MAX_SEAL + 16),
});
