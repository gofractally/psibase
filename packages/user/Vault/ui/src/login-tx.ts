// AN ACCOUNT'S SIGN-IN TO AN APP, SIGNED ON THE VAULT'S OWN PAGE: one action (`loginSys`, as every sign-in is), never
// broadcast, good for five minutes and, at the node, once. Two pages sign one: the passkey page for an account it
// has just had made (passkey/page.ts), and the page on the way into an app for an account whose key is kept here
// (enter/page.ts, enter/login.ts). What is signed is composed HERE and nowhere else: a caller names an account and
// an app, and never hands in bytes of its own.
import { sha256 } from "@noble/hashes/sha256";

import { toB64Url } from "./enter/transport";
import { signDigest } from "./passkey/account-keys";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const u32le = (n: number) => Uint8Array.of(n & 0xff, (n >>> 8) & 0xff, (n >>> 16) & 0xff, (n >>> 24) & 0xff);

/** `loginSys`'s one argument, the network's root host, as the chain packs it: a record of one string. */
export const loginData = (rootHost: string): Uint8Array => {
    const text = new TextEncoder().encode(rootHost);
    const out = new Uint8Array(8 + text.length);
    out.set(u32le(4), 0);
    out.set(u32le(4), 4);
    out.set(text, 8);
    return out;
};

export const LOGIN_SECONDS = 300;
const DO_NOT_BROADCAST = 1;

/** The sign-in as the node packs it: `account` to `app` on the network named `rootHost`, under the key `publicHex`. */
export const loginTransaction = (account: string, app: string, rootHost: string, publicHex: string, now: number) => ({
    tapos: {
        refBlockIndex: 0,
        // (The millisecond it is made in: no two sign-ins are the same bytes.)
        refBlockSuffix: now % 0x1_0000_0000,
        flags: DO_NOT_BROADCAST,
        expiration: new Date(now + LOGIN_SECONDS * 1000).toISOString().replace(/\.\d+Z$/, "Z"),
    },
    actions: [{ sender: account, service: app, method: "loginSys", rawData: hex(loginData(rootHost)) }],
    claims: [{ service: "verify-k1", rawData: publicHex }],
});

/** What the signing asks of the network: its name, and the packing of what is signed (the node's own routes on this host). */
export interface LoginNet {
    rootHost: () => Promise<string>;
    pack: (path: string, json: unknown) => Promise<Uint8Array>;
}

const net: LoginNet = {
    rootHost: async () => {
        // The network's root host as the node names it (no port): what a sign-in is checked against.
        const named = await fetch("/common/rootdomain", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
        if (typeof named !== "string" || !named) throw new Error("the network did not say its name");
        return named;
    },
    pack: async (path, json) => {
        const reply = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(json), cache: "no-store" });
        if (!reply.ok) throw new Error(`the network would not pack the sign-in (${reply.status})`);
        return new Uint8Array(await reply.arrayBuffer());
    },
};

/**
 * `account`'s sign-in to `app`, signed by `sign` (which is given the digest of the packed transaction and answers the
 * signature, hex r || s, low S, by the secp256k1 key whose public half is `publicHex`). Returned packed, in
 * base64url, for the slot (transit.ts `login`).
 */
export const signedLoginBy = async (account: string, app: string, publicHex: string, sign: (digest: Uint8Array) => string | Promise<string>, on: LoginNet = net): Promise<string> => {
    const transaction = loginTransaction(account, app, await on.rootHost(), publicHex, Date.now());
    const packed = await on.pack("/common/pack/Transaction", transaction);
    const proof = await sign(sha256(packed));
    return toB64Url(await on.pack("/common/pack/SignedTransaction", { transaction, proofs: [proof] }));
};

/** The same, with the account's active key in hand (a new account's, before the account exists). */
export const signedLogin = (account: string, app: string, activePublicHex: string, activeSecret: Uint8Array): Promise<string> =>
    signedLoginBy(account, app, activePublicHex, (digest) => signDigest(digest, activeSecret));
