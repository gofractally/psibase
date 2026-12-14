// A KEY ON THE KEYS SCREEN (manage.ts): its name, and its id.
//
// THE NAME says what the key does, in plain words, and which one it is: the
// chain numbers an account's keys from 0, and the number is shown as "#0"
// ("number 0" reads as "no key").
//
// THE ID is the key's own PUBLIC key, short: the first five characters of
// its text after the part every key of its kind begins with. The text is
// the one the rest of the product shows a public key in, PEM (the admin
// page's keys, a key file): its body is base64 of the key's
// SubjectPublicKeyInfo, which for every key of one curve starts with the
// same bytes (what says "a public key of this curve"), so the short form
// starts inside the key's own point and two keys have two ids.
// Pressing the id shows the whole text.
//
// The chain's record gives a key as PEM or as hex of the same bytes
// (device.ts, `pointOf`): either is read to bytes, and the bytes are
// written as text here, at the screen's edge, and nowhere else.

export type KeyUse = "signing" | "owner";

const USE: Record<KeyUse, string> = {
    signing: "Signing key",
    owner: "Owner key",
};

/** "Signing key #0": what the key does, and its number on the chain. */
export const keyName = (use: KeyUse, seq: bigint): string => `${USE[use]} #${seq}`;

const bytesOf = (key: string): Uint8Array | undefined => {
    try {
        if (key.includes("BEGIN")) return Uint8Array.from(atob(key.replace(/-----[A-Z ]+-----/g, "").replace(/\s+/g, "")), (c) => c.charCodeAt(0));
        if (/^([0-9a-fA-F]{2})+$/.test(key.trim())) return Uint8Array.from(key.trim().match(/.{2}/g)!, (b) => parseInt(b, 16));
    } catch {
        // not base64
    }
    return undefined;
};

export interface KeyId {
    /** The first five characters of the key's own part of its text; "" for what is no key this page reads. */
    short: string;
    /** The whole public key, as PEM (what came, where it is no key this page reads). */
    full: string;
}

export const keyId = (key: string): KeyId => {
    const der = bytesOf(key);
    // A SubjectPublicKeyInfo of a curve point: 33 bytes of point (compressed) or 65, after its header
    if (!der || der.length < 33 + 20) return { short: "", full: key };
    const body = btoa(String.fromCharCode(...der));
    const full = `-----BEGIN PUBLIC KEY-----\n${body.match(/.{1,64}/g)!.join("\n")}\n-----END PUBLIC KEY-----\n`;
    // The key's own part is its point's first number (X): the last 32 bytes
    // of a point written short, the 32 before the last 32 of one written in
    // full. Everything before it (the header, and the byte that says how
    // the point is written) is the same for every key of the kind, or one
    // of two values. base64 is cut where three bytes end: the id starts at
    // the first such place at or after the number's start, so that all
    // five characters are the key's own.
    const uncompressed = der.length >= 65 + 20 && der[der.length - 65] === 0x04;
    const own = uncompressed ? der.length - 64 : der.length - 32;
    const start = Math.ceil(own / 3) * 4;
    return { short: body.slice(start, start + 5), full };
};
