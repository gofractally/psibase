// BYTES AS TEXT, AND BACK: two hex letters for a byte. The dock's page has this one way of writing bytes as text, for
// what a plugin or the vault hands it so and for what it keeps of bytes in a store that holds only text.

/** Bytes as text: two small hex letters each. */
export const toHex = (bytes: Uint8Array): string => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/** The bytes a text of hex letters stands for. It throws for a text that is not that. (A plugin's answer writes bytes in capitals, the vault's in small letters: read either way.) */
export const fromHex = (text: string) => {
    const hex = text.toLowerCase();
    if (hex.length % 2 || /[^0-9a-f]/.test(hex)) throw new Error("not bytes");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};
