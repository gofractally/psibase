// WHAT THE PAGE STILL SAYS OF AN ADDRESS ITSELF: the form that sets an
// escrow up (components/set-up-escrow.tsx) reads a tag as a person types
// it. Everything else that was here (which group a row is in, what it is
// called, its terms as marks, what its user can do with it) is the
// wallet's client plugin's now, answered display-ready for the page and
// the terminal alike: Tokens2/client-plugin/src/show.rs, `groups`.

/** From here up a trustee gives the kinds of its escrows their meaning. */
export const FIRST_TRUSTEE_KIND = 16;

/**
 * A tag as the name it is: its bytes as text, where they are 1 to 16
 * bytes of printable text padded with zero bytes (as the wallet's own
 * sub-accounts are tagged). Otherwise nothing.
 */
export const nameOfTag = (tag: string): string | undefined => {
    if (!/^[0-9a-f]{32}$/.test(tag)) return undefined;
    const bytes = tag.match(/../g)!.map((pair) => parseInt(pair, 16));
    let end = bytes.length;
    while (end > 0 && bytes[end - 1] === 0) end--;
    if (end === 0 || bytes.slice(0, end).some((b) => b < 0x20 || b === 0x7f))
        return undefined;
    try {
        return new TextDecoder("utf-8", { fatal: true }).decode(
            new Uint8Array(bytes.slice(0, end)),
        );
    } catch {
        return undefined;
    }
};

/**
 * The tag a name is: its UTF-8 bytes padded to 16 with zero bytes, as 32
 * hex digits. Empty: no tag. `undefined`: not a name that can be a tag.
 */
export const tagOfName = (name: string): string | undefined => {
    const text = name.trim();
    if (text === "") return "";
    if (/^[0-9a-f]{32}$/.test(text)) return text;
    const bytes = new TextEncoder().encode(text);
    if (bytes.length > 16 || bytes.some((b) => b < 0x20 || b === 0x7f))
        return undefined;
    const padded = new Uint8Array(16);
    padded.set(bytes);
    return [...padded].map((b) => b.toString(16).padStart(2, "0")).join("");
};
