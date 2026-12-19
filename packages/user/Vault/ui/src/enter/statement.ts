// A STATEMENT that an app is entered as an account NOW, for a frame of the
// vault that already holds that account's grant under the app's pages
// (gofractally/psibase#2334, #2376).
//
// Entering an app as an account the app's pages already have the keys of
// needs nothing fetched: the frame there has only to be told WHO, so that
// it names that account's grant as the one placed last (kept.ts) and
// Supervisor's frame beside it follows. Nothing on the way can be trusted
// to tell it: the entering page relays every message of the round and is on
// the app's origin. So the telling is signed with the account's own signing
// key, by the vault's frame in Supervisor's sign-in page, which keeps that
// key for the account's logins (passkey/ops.ts `pk/enter-as`), and the frame
// under the app verifies it under the key in the grant it holds
// (enter/frame.ts). It travels where a sealed grant travels: the address
// fragment of the app's entering page, and no request.
//
//   statement = "s1." || base64url(
//       "psibase/enter-as/v1\n"      20 bytes
//       [32]   chain id
//       name   app                   (u8 length, then that many bytes; 1 to 24)
//       name   account
//       [16]   the nonce of the request this answers
//       u64le  time                  (seconds since 1970, when it was signed)
//       [64]   signature             r || s, low S, by the account's signing
//                                    key over SHA-256 of everything before it )
//   142 bytes and the two names: at most 254 characters after the "s1."
//
// A sealed grant is base64url and has no "." in it: the two are told apart
// by the first three characters.
//
// WHAT EACH PART IS FOR. The nonce is the frame's own, of the one request
// it has pending, and that request is dropped when an answer to it has been
// looked at: a statement is good once, in one partition. The account is
// inside what is signed: a page cannot turn it into another's. The app and
// the chain are inside too: a statement made for one app's pages says
// nothing under another's. The time bounds how long one that was never
// delivered can lie about.
//
// AND ONE THING BESIDES, because a hostile page can hand the SAME request
// to two rounds and hold back the first round's statement: the signer leaves
// the statement's hash with the node for the vault's host, in the slot the
// sealed one-time key of a grant is left in (transit.ts), and the frame
// takes it and compares. That slot holds one value and gives it up once, so
// of all the answers made for a browser only the last can be delivered, be
// it a statement or a grant.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { fromB64Url, toB64Url } from "./transport";

const PREFIX = "s1.";
const HEAD = new TextEncoder().encode("psibase/enter-as/v1\n");
const NAME = accountNamePattern;
const NONCE_BYTES = 16;
const SIGNATURE_BYTES = 64;
/** A statement is believed for this long after it was signed, and not from further ahead than a clock may be off. */
export const GOOD_FOR_S = 300;
export const AHEAD_S = 60;

export interface Stated {
    chainId: Uint8Array;
    app: string;
    account: string;
    nonce: Uint8Array;
    /** Seconds since 1970. */
    time: number;
}

/** Whether `value`, from an entering page, is put as a statement (and not as a sealed grant). */
export const isStatement = (value: string): boolean => value.startsWith(PREFIX);

/** The bytes that are signed. */
export const statedBytes = (s: Stated): Uint8Array => {
    if (s.chainId.length !== 32) throw new Error("a chain id is 32 bytes");
    if (!appNamePattern.test(s.app) || !NAME.test(s.account)) throw new Error("not an app and an account");
    if (s.nonce.length !== NONCE_BYTES) throw new Error("a request's nonce is 16 bytes");
    if (!Number.isSafeInteger(s.time) || s.time < 0) throw new Error("a statement's time is a whole number of seconds");
    const app = new TextEncoder().encode(s.app);
    const account = new TextEncoder().encode(s.account);
    const out = new Uint8Array(HEAD.length + 32 + 1 + app.length + 1 + account.length + NONCE_BYTES + 8);
    let at = 0;
    const put = (b: Uint8Array) => {
        out.set(b, at);
        at += b.length;
    };
    put(HEAD);
    put(s.chainId);
    put(Uint8Array.of(app.length));
    put(app);
    put(Uint8Array.of(account.length));
    put(account);
    put(s.nonce);
    new DataView(out.buffer).setBigUint64(at, BigInt(s.time), true);
    return out;
};

/** What is signed: SHA-256 of `statedBytes`. */
export const digestOf = async (stated: Uint8Array): Promise<Uint8Array> => new Uint8Array(await crypto.subtle.digest("SHA-256", stated as BufferSource));

export const encodeStatement = (stated: Uint8Array, signature: Uint8Array): string => {
    if (signature.length !== SIGNATURE_BYTES) throw new Error("a signature is 64 bytes");
    const out = new Uint8Array(stated.length + SIGNATURE_BYTES);
    out.set(stated);
    out.set(signature, stated.length);
    return PREFIX + toB64Url(out);
};

/**
 * What `value` states, the bytes that were signed and the signature; nothing
 * if it is not a statement of this form to the last byte. Nothing is
 * believed by this: the caller checks every field and the signature.
 */
export const decodeStatement = (value: string): { stated: Stated; signed: Uint8Array; signature: Uint8Array } | undefined => {
    if (!isStatement(value) || value.length > 400) return undefined;
    let bytes: Uint8Array;
    try {
        bytes = fromB64Url(value.slice(PREFIX.length));
    } catch {
        return undefined;
    }
    let at = 0;
    const take = (n: number) => {
        if (at + n > bytes.length) throw new Error("cut short");
        const out = bytes.slice(at, at + n);
        at += n;
        return out;
    };
    try {
        const head = take(HEAD.length);
        if (!head.every((b, i) => b === HEAD[i])) return undefined;
        const chainId = take(32);
        const text = new TextDecoder("utf-8", { fatal: true });
        const app = text.decode(take(take(1)[0]));
        const account = text.decode(take(take(1)[0]));
        if (!appNamePattern.test(app) || !NAME.test(account)) return undefined;
        const nonce = take(NONCE_BYTES);
        const seconds = new DataView(take(8).buffer).getBigUint64(0, true);
        if (seconds > BigInt(Number.MAX_SAFE_INTEGER)) return undefined;
        const signed = bytes.slice(0, at);
        const signature = take(SIGNATURE_BYTES);
        if (at !== bytes.length) return undefined;
        return { stated: { chainId, app, account, nonce, time: Number(seconds) }, signed, signature };
    } catch {
        return undefined;
    }
};

/** What the signer leaves with the node for the frame to compare (transit.ts, slot `key`): the statement's hash, marked as one. */
export const transitOf = async (statement: string): Promise<string> =>
    PREFIX + toB64Url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(statement))));
