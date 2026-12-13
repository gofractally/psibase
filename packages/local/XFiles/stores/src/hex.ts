// Bytes cross to and from the client plugin as hex text.
const HEX: string[] = Array.from({ length: 256 }, (_, i) =>
    i.toString(16).padStart(2, "0"),
);

export const toHex = (bytes: Uint8Array): string => {
    // In pieces: one string of some megabytes is built from a few thousand.
    const parts: string[] = [];
    for (let at = 0; at < bytes.length; at += 8192) {
        const end = Math.min(at + 8192, bytes.length);
        let piece = "";
        for (let i = at; i < end; i++) piece += HEX[bytes[i]];
        parts.push(piece);
    }
    return parts.join("");
};

const digit = (code: number): number =>
    code <= 57 ? code - 48 : code <= 70 ? code - 55 : code - 87;

export const fromHex = (text: string): Uint8Array => {
    const out = new Uint8Array(text.length >> 1);
    for (let i = 0; i < out.length; i++)
        out[i] =
            (digit(text.charCodeAt(2 * i)) << 4) |
            digit(text.charCodeAt(2 * i + 1));
    return out;
};
