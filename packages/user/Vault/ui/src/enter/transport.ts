// How something reaches a frame of the vault that does not share the
// storage of the vault's own page (gofractally/psibase#2334, "the form
// chosen", and the message contract of section 2d).
//
// 1. THE FRAME makes a one-time P-256 key pair. The private half stays in
//    the frame's own storage as a key the browser will not export. The
//    public half goes out in a REQUEST: one opaque string that the pages in
//    between carry byte for byte.
//
//      request = base64url( u8 version (1) || u8 flags || [65] public half || [16] nonce )
//      flags   bit 0: the frame already sees the vault's own page's storage
//              ("storage is shared here": a hint, never relied on)
//      83 bytes, 111 characters of A-Z a-z 0-9 - _
//
// 2. THE VAULT'S OWN PAGE seals what it sends under a random one-time key
//    (AES-256-GCM), and seals THAT KEY to the request's public half (HPKE,
//    as the terminal hand-off does: cli-login/hpke.ts). The sealed message
//    goes back in an address fragment; the sealed key is left with the node
//    for the vault's host (transit.ts), where only a request of the vault's
//    own code can take it, once.
//
//      sealed message = base64url( u8 version (1) || [12] iv || ciphertext and tag )
//      sealed key     = base64url( HPKE( public half, info, the 32-byte key ) )     (65 + 32 + 16 bytes)
//      both bound to  = `purpose`, the request's bytes, and `context`
//
// 3. THE FRAME takes the sealed key, opens it with its private half, opens
//    the message, and deletes the private half.
//
// Opening takes three things together: the private half (in that frame's
// storage only), the sealed key (which only vault code can take, and which
// is sealed), and the message. The node holds a sealed key. A page in
// between holds at most a sealed message. A request made by anything but
// the vault's frame leads nowhere: its maker cannot take the sealed key.
import { POINT_BYTES, open as hpkeOpen, seal as hpkeSeal } from "../cli-login/hpke";

export const REQUEST_VERSION = 1;
const NONCE_BYTES = 16;
const REQUEST_BYTES = 2 + POINT_BYTES + NONCE_BYTES;
/** A request is exactly this as text. */
export const REQUEST = /^[A-Za-z0-9_-]{111}$/;

export const toB64Url = (bytes: Uint8Array) => {
    let binary = "";
    for (const b of bytes) binary += String.fromCharCode(b);
    return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
};
export const fromB64Url = (value: string): Uint8Array => {
    if (!/^[A-Za-z0-9_-]*$/.test(value)) throw new Error("not base64url");
    const binary = atob(value.replace(/-/g, "+").replace(/_/g, "/"));
    return Uint8Array.from(binary, (c) => c.charCodeAt(0));
};

export interface Request {
    /** The frame's one-time public half: an uncompressed P-256 point. */
    publicHalf: Uint8Array;
    nonce: Uint8Array;
    /** The frame says it sees the vault's own page's storage. A hint. */
    shared: boolean;
}

export const encodeRequest = (r: Request): string => {
    if (r.publicHalf.length !== POINT_BYTES || r.publicHalf[0] !== 4) throw new Error("not an uncompressed P-256 point");
    if (r.nonce.length !== NONCE_BYTES) throw new Error("a request's nonce is 16 bytes");
    const out = new Uint8Array(REQUEST_BYTES);
    out[0] = REQUEST_VERSION;
    out[1] = r.shared ? 1 : 0;
    out.set(r.publicHalf, 2);
    out.set(r.nonce, 2 + POINT_BYTES);
    return toB64Url(out);
};

/** The request in `value`; nothing if it is not one (another version, another length, flags this code does not know). */
export const decodeRequest = (value: unknown): Request | undefined => {
    if (typeof value !== "string" || !REQUEST.test(value)) return undefined;
    let bytes: Uint8Array;
    try {
        bytes = fromB64Url(value);
    } catch {
        return undefined;
    }
    if (bytes.length !== REQUEST_BYTES || bytes[0] !== REQUEST_VERSION || bytes[1] > 1 || bytes[2] !== 4) return undefined;
    return { publicHalf: bytes.slice(2, 2 + POINT_BYTES), nonce: bytes.slice(2 + POINT_BYTES), shared: bytes[1] === 1 };
};

/** A new one-time key pair for a frame: the private half cannot be exported. */
export const newRequestKey = async (): Promise<{ privateKey: CryptoKey; publicHalf: Uint8Array; nonce: Uint8Array }> => {
    const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, false, ["deriveBits"]);
    return {
        privateKey: pair.privateKey,
        publicHalf: new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey)),
        nonce: crypto.getRandomValues(new Uint8Array(NONCE_BYTES)),
    };
};

const ascii = (s: string) => new TextEncoder().encode(s);
const concat = (...parts: Uint8Array[]) => {
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) {
        out.set(p, at);
        at += p.length;
    }
    return out;
};

/**
 * What both seals are bound to: what this is for, the request it answers
 * (so the frame's nonce is in it), and what the two ends must agree on
 * besides (the app, for a grant).
 */
const bound = (purpose: string, request: Request, context: string) =>
    concat(ascii(`psibase/vault/transport/v1\n${purpose}\n${context}\n`), request.publicHalf, request.nonce);

export interface Sealed {
    /** For the address fragment. */
    message: string;
    /** For the node to keep until the frame takes it (transit.ts). */
    key: string;
}

/** Seals `plaintext` for the frame that made `request`. */
export const sealFor = async (request: Request, purpose: string, context: string, plaintext: Uint8Array): Promise<Sealed> => {
    const info = bound(purpose, request, context);
    const raw = crypto.getRandomValues(new Uint8Array(32));
    try {
        const aes = await crypto.subtle.importKey("raw", raw as BufferSource, "AES-GCM", false, ["encrypt"]);
        const iv = crypto.getRandomValues(new Uint8Array(12));
        const ciphertext = new Uint8Array(
            await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: info as BufferSource }, aes, plaintext as BufferSource),
        );
        const key = await hpkeSeal(request.publicHalf, info, raw);
        return { message: toB64Url(concat(Uint8Array.of(1), iv, ciphertext)), key: toB64Url(key) };
    } finally {
        raw.fill(0);
    }
};

/**
 * Opens what `sealFor` made, in the frame that made the request. Throws if
 * anything is not as it was sealed: another frame's key, another purpose or
 * context, a changed message or key.
 */
export const openWith = async (
    privateKey: CryptoKey,
    request: Request,
    purpose: string,
    context: string,
    sealed: Sealed,
): Promise<Uint8Array> => {
    const info = bound(purpose, request, context);
    const message = fromB64Url(sealed.message);
    if (message.length < 1 + 12 + 16 || message[0] !== 1) throw new Error("not a sealed message this vault reads");
    const raw = await hpkeOpen(privateKey, request.publicHalf, info, fromB64Url(sealed.key));
    try {
        if (raw.length !== 32) throw new Error("not a one-time key");
        const aes = await crypto.subtle.importKey("raw", raw as BufferSource, "AES-GCM", false, ["decrypt"]);
        return new Uint8Array(
            await crypto.subtle.decrypt(
                { name: "AES-GCM", iv: message.slice(1, 13) as BufferSource, additionalData: info as BufferSource },
                aes,
                message.slice(13) as BufferSource,
            ),
        );
    } finally {
        raw.fill(0);
    }
};
