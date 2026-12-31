// BYTES IN A HOST CALL, AT THE EDGE WHERE THEY ARE TEXT.
//
// The broker hands a host call to this host as JSON (rust/psibase_broker/src/reflect.rs): a byte value in its
// arguments is one string of hex digits, in either case, or a list of numbers; and the broker reads the bytes of
// an answer as hex. THE BYTES ARE MADE OF AN ARGUMENT AT ONCE, HERE, and hex of an answer only where the call is
// answered: whoever uses these two holds no byte value as text between them.

const HEX = /^(?:[0-9a-fA-F]{2})*$/;

/**
 * The bytes of a host call's argument: a new Uint8Array of them. Undefined: the value is no bytes (hex of half a
 * byte or with another letter in it, a list that holds what is no byte, anything else). The empty text and the
 * empty list are no bytes at all: an array of none.
 */
export const bytesOfCall = (value: unknown): Uint8Array | undefined => {
    if (typeof value === "string") return HEX.test(value) ? Uint8Array.from(value.match(/../g) ?? [], (byte) => parseInt(byte, 16)) : undefined;
    if (Array.isArray(value) && value.every((b) => Number.isInteger(b) && b >= 0 && b <= 255)) return Uint8Array.from(value as number[]);
    return undefined;
};

/** Bytes as a host call's answer carries them: hex in small letters, two a byte. */
export const hexOfBytes = (bytes: Uint8Array): string => {
    let out = "";
    for (const b of bytes) out += (b < 16 ? "0" : "") + b.toString(16);
    return out;
};
