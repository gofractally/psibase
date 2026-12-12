// The 80-byte header a direct proof is: everything fixed but the time
// (bytes 68..72) and the nonce (76..80). The merkle root field (36..68)
// IS the commitment (psi.md "A direct proof"). Bytes, never hex.

export const HEADER_LEN = 80;
const ROOT_AT = 36;
const TIME_AT = 68;
const NONCE_AT = 76;

/** A header for a commitment, with a time and a nonce of 0. */
export function headerFor(commitment: Uint8Array): Uint8Array {
    if (commitment.length !== 32) throw new Error("a commitment is 32 bytes");
    const header = new Uint8Array(HEADER_LEN);
    header[0] = 1; // version 1, as a bitcoin header's; nothing reads it
    header.set(commitment, ROOT_AT);
    return header;
}

/** The same header with another time field: another run of 2^32 nonces. */
export function withTime(header: Uint8Array, time: number): Uint8Array {
    const out = header.slice();
    new DataView(out.buffer).setUint32(TIME_AT, time >>> 0, true);
    return out;
}

export function withNonce(header: Uint8Array, nonce: number): Uint8Array {
    const out = header.slice();
    new DataView(out.buffer).setUint32(NONCE_AT, nonce >>> 0, true);
    return out;
}

/** Hashes one proof takes on average at a target (32 bytes, most significant first): 2^256 / (target + 1). */
export function expectedHashes(target: Uint8Array): number {
    let value = 0;
    for (const byte of target) value = value * 256 + byte;
    return 2 ** 256 / (value + 1);
}

export function hex(bytes: Uint8Array): string {
    return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}
