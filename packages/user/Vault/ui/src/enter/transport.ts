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
//    A frame that HOLDS GRANTS THAT STILL STAND for the app whose pages it
//    is under says so in the request, without naming whose they are:
//
//      request = base64url( u8 version (2) || u8 flags || [65] public half || [16] nonce
//                           || u8 n (1 to 16) || n x [8] tag )
//      tag     = the first 8 bytes of HMAC-SHA-256( key: the nonce,
//                "psibase/vault/enter-held/v1\n" || the account's name )
//      92 to 212 bytes, 123 to 283 characters
//
//    A tag is under this request's own nonce, so it says nothing in any
//    other request, and whoever reads it learns only whether a name they
//    already have is among them. It is a hint as the flag is: a page on
//    the way can take it out or put one in, and the worst of either is a
//    round by the vault's own page. Version 1 says the frame holds nothing.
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
//
// WHAT CROSSES THIS WAY: a grant for an app's pages (grant.ts), what a
// passkey unlocked on the vault's passkey page (passkey/held.ts), and an
// account's signing key for the vault's frame under the sign-in pages (the
// carried key, at the end of this file). Each under a purpose of its own:
// what was sealed as one opens as no other.
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { POINT_BYTES, open as hpkeOpen, seal as hpkeSeal } from "../cli-login/hpke";

export const REQUEST_VERSION = 1;
/** A request that carries tags of the grants its frame holds. */
const HELD_VERSION = 2;
const NONCE_BYTES = 16;
const TAG_BYTES = 8;
/** The most tags a request carries: the accounts whose grants were placed last. */
export const MAX_HELD = 16;
const REQUEST_BYTES = 2 + POINT_BYTES + NONCE_BYTES;
/** A request is this as text: 111 characters with no tags, up to 283 with sixteen. */
export const REQUEST = /^[A-Za-z0-9_-]{111,283}$/;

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
    /** The tags of the accounts whose grants the frame says it holds (`heldTag`). A hint. */
    held?: Uint8Array[];
}

/** The tag, in a request with this `nonce`, of a grant held for `account`. */
export const heldTag = async (nonce: Uint8Array, account: string): Promise<Uint8Array> => {
    const key = await crypto.subtle.importKey("raw", nonce as BufferSource, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
    const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(`psibase/vault/enter-held/v1\n${account}`));
    return new Uint8Array(mac).slice(0, TAG_BYTES);
};

/** Whether `request` says its frame holds a grant for `account`. */
export const saysHeld = async (request: Request, account: string): Promise<boolean> => {
    if (!request.held?.length) return false;
    const tag = await heldTag(request.nonce, account);
    return request.held.some((t) => t.length === TAG_BYTES && t.every((b, i) => b === tag[i]));
};

export const encodeRequest = (r: Request): string => {
    if (r.publicHalf.length !== POINT_BYTES || r.publicHalf[0] !== 4) throw new Error("not an uncompressed P-256 point");
    if (r.nonce.length !== NONCE_BYTES) throw new Error("a request's nonce is 16 bytes");
    const held = r.held ?? [];
    if (held.length > MAX_HELD || held.some((t) => t.length !== TAG_BYTES)) throw new Error("a request carries at most 16 tags of 8 bytes");
    const out = new Uint8Array(REQUEST_BYTES + (held.length ? 1 + held.length * TAG_BYTES : 0));
    out[0] = held.length ? HELD_VERSION : REQUEST_VERSION;
    out[1] = r.shared ? 1 : 0;
    out.set(r.publicHalf, 2);
    out.set(r.nonce, 2 + POINT_BYTES);
    if (held.length) {
        out[REQUEST_BYTES] = held.length;
        held.forEach((t, i) => out.set(t, REQUEST_BYTES + 1 + i * TAG_BYTES));
    }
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
    if (bytes.length < REQUEST_BYTES || bytes[1] > 1 || bytes[2] !== 4) return undefined;
    const held: Uint8Array[] = [];
    if (bytes[0] === HELD_VERSION) {
        const n = bytes[REQUEST_BYTES];
        if (!(n >= 1 && n <= MAX_HELD) || bytes.length !== REQUEST_BYTES + 1 + n * TAG_BYTES) return undefined;
        for (let i = 0; i < n; ++i) held.push(bytes.slice(REQUEST_BYTES + 1 + i * TAG_BYTES, REQUEST_BYTES + 1 + (i + 1) * TAG_BYTES));
    } else if (bytes[0] !== REQUEST_VERSION || bytes.length !== REQUEST_BYTES) return undefined;
    return {
        publicHalf: bytes.slice(2, 2 + POINT_BYTES),
        nonce: bytes.slice(2 + POINT_BYTES, REQUEST_BYTES),
        shared: bytes[1] === 1,
        ...(held.length ? { held } : {}),
    };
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

// ------------------------------------------ the sign-in pages' own copy
//
// THE CARRIED KEY (gofractally/psibase#3252): what the vault's own page
// hands the vault's frame under Supervisor's sign-in pages, in a browser
// that keeps that frame's storage apart. That frame signs an account's
// sign-in to an app, and a sign-up, which makes the passkey on the vault's
// own page, puts no key under it. What is handed over is the account's
// ACTIVE signing key and the epoch it was handed on at, and nothing else of
// the account: not what a passkey unlocked, not the owner key, not the
// vault's secret. It is sealed as everything here is (`sealFor`), under
// the purpose below and the account's name, to a request that frame made
// for that account.
//
// THE ENCODING IS VERSIONED AND CLOSED, as a grant's is (grant.ts):
//
//     u8        1
//     [32]      chain id
//     name      account            (u8 length, then that many bytes; 1 to 24)
//     u32le     epoch              (the account's, when the key was handed on)
//     u8        curve of the signing key: 1 = secp256k1, 2 = P-256
//     [32]      the account's signing (active) key

/** The purpose a carried key is sealed under: a grant, or what a passkey unlocked, does not open as one. */
export const CARRIED_KEY = "sign-in-key";
const CARRIED_VERSION = 1;

export interface CarriedKey {
    chainId: Uint8Array;
    account: string;
    /** The account's epoch when the key was handed on (epoch.ts). */
    epoch: number;
    curve: "k1" | "r1";
    /** The active key's scalar, 32 bytes. The holder wipes it. */
    secret: Uint8Array;
}

export const encodeCarriedKey = (k: CarriedKey): Uint8Array => {
    if (!(k.chainId instanceof Uint8Array) || k.chainId.length !== 32) throw new Error("a carried key's chain id is 32 bytes");
    if (!accountNamePattern.test(k.account)) throw new Error("a carried key is for an account");
    if (!Number.isInteger(k.epoch) || k.epoch < 0 || k.epoch > 0xffffffff) throw new Error("a carried key's epoch is a 32-bit number");
    if (!(k.secret instanceof Uint8Array) || k.secret.length !== 32) throw new Error("a signing key is 32 bytes");
    const name = ascii(k.account);
    const epoch = new Uint8Array(4);
    new DataView(epoch.buffer).setUint32(0, k.epoch, true);
    return concat(Uint8Array.of(CARRIED_VERSION), k.chainId, Uint8Array.of(name.length), name, epoch, Uint8Array.of(k.curve === "k1" ? 1 : 2), k.secret);
};

/** What `encodeCarriedKey` wrote. Throws for anything else: another version, a field cut short, bytes after the last. */
export const decodeCarriedKey = (bytes: Uint8Array): CarriedKey => {
    let at = 0;
    const take = (n: number) => {
        if (at + n > bytes.length) throw new Error("a carried key that is cut short");
        const out = bytes.slice(at, at + n);
        at += n;
        return out;
    };
    if (take(1)[0] !== CARRIED_VERSION) throw new Error("a carried key of a version this vault does not read");
    const chainId = take(32);
    const account = new TextDecoder("utf-8", { fatal: true }).decode(take(take(1)[0]));
    if (!accountNamePattern.test(account)) throw new Error("a carried key that is for no account");
    const epoch = new DataView(take(4).buffer).getUint32(0, true);
    const curve = take(1)[0];
    if (curve !== 1 && curve !== 2) throw new Error("a carried key of a curve this vault does not know");
    const secret = take(32);
    if (at !== bytes.length) throw new Error("a carried key with more in it than its version has");
    return { chainId, account, epoch, curve: curve === 1 ? "k1" : "r1", secret };
};
