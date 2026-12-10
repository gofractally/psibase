// A NETWORK'S PICTURE. What a network shows of itself is proven with its
// name as a hash (the plugin's `logo`: the SHA-256, 32 bytes). The bytes
// are handed over by that network's own window when it is looked up
// (./talk.ts) and are a picture here ONLY IF THEY HASH TO THAT; anything
// else is the neutral mark. A picture that passed is kept on this device
// under its hash, so that the network's card shows it afterwards.
//
// (A page of this network cannot fetch `branding.<another network>` when
// a card is drawn: a site's content policy names its hosts beforehand,
// and another network's address is not known beforehand. So a device
// that did not look the network up shows the neutral mark.)

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const KINDS: [string, number[]][] = [
    ["image/png", [0x89, 0x50, 0x4e, 0x47]],
    ["image/jpeg", [0xff, 0xd8, 0xff]],
    ["image/webp", [0x52, 0x49, 0x46, 0x46]],
];
const key = (hash: string) => `relay:logo:${hash.toLowerCase()}`;
type Kept = Pick<Storage, "getItem" | "setItem">;
const store = (): Kept | null => {
    try {
        return window.localStorage;
    } catch {
        return null;
    }
};

/** The picture as an address a page can draw (`data:`), if `bytes` hash to `hash` (hex) and are a PNG, JPEG or WebP; else "". Kept when it is. */
export const provenPicture = async (bytes: Uint8Array, hash: string, kept: Kept | null = store()): Promise<string> => {
    if (!bytes.length || !/^[0-9a-fA-F]{64}$/.test(hash)) return "";
    const kind = KINDS.find(([, magic]) => magic.every((b, at) => bytes[at] === b))?.[0];
    if (!kind) return "";
    const is = hex(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource)));
    if (is !== hash.toLowerCase()) return "";
    let text = "";
    for (const b of bytes) text += String.fromCharCode(b);
    const picture = `data:${kind};base64,${btoa(text)}`;
    try {
        kept?.setItem(key(hash), picture);
    } catch {
        // (No room: the neutral mark later.)
    }
    return picture;
};

/** The picture kept on this device for that hash (it passed when it was kept); "" for none. */
export const keptPicture = (hash: string, kept: Kept | null = store()): string => {
    if (!/^[0-9a-fA-F]{64}$/.test(hash)) return "";
    try {
        const picture = kept?.getItem(key(hash)) ?? "";
        return /^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/.test(picture) ? picture : "";
    } catch {
        return "";
    }
};
