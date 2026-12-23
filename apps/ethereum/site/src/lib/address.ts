// AN ETHEREUM ADDRESS AND A HEX VALUE, as the page shows them: whole, with
// `0x`. The plugin says an address as 40 hex digits in lower case; a person
// compares it with what an Ethereum wallet shows, which is the checksum
// form (EIP-55: a letter is a capital where the hash of the address says
// so), so that is the form shown. The hash is Keccak-256, from the one
// library of the page that is not React's.
import { keccak_256 } from "@noble/hashes/sha3";

/** The address `digits` (40 hex digits, with or without `0x`) in the checksum form, with `0x`. What is not an address is shown as it was said. */
export const addressText = (digits: string): string => {
    const lower = digits.replace(/^0x/i, "").toLowerCase();
    if (!/^[0-9a-f]{40}$/.test(lower)) return digits;
    const hash = keccak_256(new TextEncoder().encode(lower));
    let out = "0x";
    for (let at = 0; at < 40; at++) {
        const nibble = at % 2 === 0 ? hash[at >> 1] >> 4 : hash[at >> 1] & 15;
        out += nibble >= 8 ? lower[at].toUpperCase() : lower[at];
    }
    return out;
};

/** The bytes of an answer (a coin's contract, an address) as their hex digits, in lower case. */
export const hexOfBytes = (bytes: Uint8Array): string => [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");

/** Hex digits (a call's data, a block's hash) as Ethereum's tools write them: `0x` and lower case. */
export const hexText = (hex: string): string => `0x${hex.replace(/^0x/i, "").toLowerCase()}`;
