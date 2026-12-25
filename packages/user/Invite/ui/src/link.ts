// An invite's link and its key.
//
// The link is `<the invite service's host>/i/<id in base 36>#<secret>`.
// The SECRET is in the fragment, which a browser sends to no server: the
// network and any robot that previews the link see only which invite it
// is. The secret is 16 random bytes; it is the AES-GCM key that opens the
// invite's own signing key, which the chain keeps sealed beside the invite
// (`iv ‖ ciphertext`, base64url). Whoever has the link has both halves,
// and nobody else has either.

const b64url = (bytes: Uint8Array<ArrayBuffer>) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
export const fromB64url = (text: string): Uint8Array<ArrayBuffer> | undefined => {
    if (!/^[A-Za-z0-9_-]*$/.test(text)) return undefined;
    try {
        return Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
    } catch {
        return undefined;
    }
};
export const toHex = (bytes: Uint8Array<ArrayBuffer>) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
export const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));

/** What a new invite is made of: its id, what the chain is given, and the link's secret. */
export type Made = { id: number; fingerprint: string; sealed: string; secret: string };

const P256 = { name: "ECDSA", namedCurve: "P-256" } as const;

/** A new invite's key, sealed with a new secret. */
export const make = async (): Promise<Made> => {
    const pair = await crypto.subtle.generateKey(P256, true, ["sign", "verify"]);
    const spki = new Uint8Array(await crypto.subtle.exportKey("spki", pair.publicKey));
    const pkcs8 = new Uint8Array(await crypto.subtle.exportKey("pkcs8", pair.privateKey));
    const secret = crypto.getRandomValues(new Uint8Array(16));
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const key = await crypto.subtle.importKey("raw", secret, "AES-GCM", false, ["encrypt"]);
    const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, pkcs8));
    pkcs8.fill(0);
    const whole = new Uint8Array(iv.length + sealed.length);
    whole.set(iv);
    whole.set(sealed, iv.length);
    // (An id nobody has: 32 random bits, never 0.)
    let id = 0;
    while (!id) id = crypto.getRandomValues(new Uint32Array(1))[0];
    return {
        id,
        fingerprint: toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", spki))),
        sealed: b64url(whole),
        secret: b64url(secret),
    };
};

/** The invite's key as the link's holder has it: for signing, and its public half (DER). Undefined if the secret does not open it. */
export const open = async (sealed: string, secret: string): Promise<{ sign: CryptoKey; publicKey: Uint8Array<ArrayBuffer> } | undefined> => {
    const key = fromB64url(secret);
    const whole = fromB64url(sealed);
    if (!key || key.length !== 16 || !whole || whole.length < 13) return undefined;
    try {
        const aes = await crypto.subtle.importKey("raw", key, "AES-GCM", false, ["decrypt"]);
        const pkcs8 = await crypto.subtle.decrypt({ name: "AES-GCM", iv: whole.slice(0, 12) }, aes, whole.slice(12));
        // (Extractable once, to work out the public half; the key that signs is not.)
        const whole_key = await crypto.subtle.importKey("pkcs8", pkcs8, P256, true, ["sign"]);
        const jwk = await crypto.subtle.exportKey("jwk", whole_key);
        const publicKey = await crypto.subtle.importKey("jwk", { kty: jwk.kty, crv: jwk.crv, x: jwk.x, y: jwk.y }, P256, true, ["verify"]);
        return {
            sign: await crypto.subtle.importKey("pkcs8", pkcs8, P256, false, ["sign"]),
            publicKey: new Uint8Array(await crypto.subtle.exportKey("spki", publicKey)),
        };
    } catch {
        return undefined;
    }
};

// The order of the P-256 group, and half of it.
const N = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;
const big = (bytes: Uint8Array<ArrayBuffer>) => bytes.reduce((n, b) => (n << 8n) | BigInt(b), 0n);

/** A signature `r ‖ s` with `s` in the lower half of the group: the only form the chain's verifiers take. */
export const lowS = (signature: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> => {
    const s = big(signature.slice(32));
    if (s <= N / 2n) return signature;
    const out = signature.slice();
    let low = N - s;
    for (let i = 63; i >= 32; i--) {
        out[i] = Number(low & 0xffn);
        low >>= 8n;
    }
    return out;
};

/**
 * The signature of `bytes` with the invite's key: over their SHA-256, as the chain checks it. For a transaction,
 * `bytes` are the 86 bytes whose hash a key signs (the tag, the named block's whole id, the transaction's id:
 * doc/consensus/claims.md, section 3), which create.ts hands it.
 */
export const sign = async (key: CryptoKey, bytes: Uint8Array<ArrayBuffer>): Promise<string> =>
    toHex(lowS(new Uint8Array(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, key, bytes))));

/** The id as a link has it. */
export const address = (id: number) => id.toString(36);

export const linkOf = (origin: string, id: number, secret: string) => `${origin}/i/${address(id)}#${secret}`;
