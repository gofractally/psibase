// A SIGN-UP FINISHED ON THE VAULT'S OWN PAGE (gofractally/psibase#2390), which
// is always a sign-up with an invite (gofractally/psibase#2532; invite.ts:
// the window that opened the page, the invite's own, creates the account).
//
// This module is what the page does that is not on the screen: how the
// answer about the account is read, when it asks once more, and the
// sign-in it signs for the app.
import { sha256 } from "@noble/hashes/sha256";

import { toB64Url } from "../enter/transport";
import { signDigest } from "./account-keys";

export type FinaliseCode =
    | "name-taken"
    | "name-invalid"
    | "ticket-unknown"
    | "ticket-expired"
    | "not-verified"
    | "closed"
    | "no-funds"
    | "not-confirmed"
    | "other-browser"
    | "unreachable"
    | "refused";

/** `detail`: with `refused` only, the chain's own words as the invite's page kept them (invite.ts `readOutcome`): shown behind "Details". */
export type Outcome = { created: true } | { created: false; code: FinaliseCode; detail?: string };

/**
 * HAS THE ACCOUNT MADE, AND ASKS AGAIN ONCE (gofractally/psibase#2512).
 *
 * The sign-up service signs the creation for eight seconds from its head
 * block and holds the request while it waits for the account. One whose
 * transaction missed its window ends `not-confirmed`, and nothing was
 * made; the service signs nothing again by itself. THE NEXT REQUEST with
 * the keys signs anew: so this makes that request, once, before the
 * visitor is told anything. (`again`: false for a try the visitor pressed
 * for themselves, which is one request.)
 *
 * `create`: tells the keys. `standing`: asks where the sign-up stands, with
 * the ticket alone, when the connection was lost (up to three times).
 * `onAgain`: called before the second request.
 */
export const createAccount = async (
    create: () => Promise<Outcome>,
    standing: () => Promise<Outcome>,
    options: { again?: boolean; onAgain?: () => void; pause?: number } = {},
): Promise<Outcome> => {
    const settled = async (first: Outcome): Promise<Outcome> => {
        let outcome = first;
        for (let i = 0; !outcome.created && outcome.code === "unreachable" && i < 3; ++i) {
            await new Promise((r) => setTimeout(r, options.pause ?? 1500));
            outcome = await standing();
        }
        return outcome;
    };
    const outcome = await settled(await create());
    if (outcome.created || outcome.code !== "not-confirmed" || options.again === false) return outcome;
    options.onAgain?.();
    return settled(await create());
};

// --------------------------------------------------------- the sign-in

const postForBytes = async (path: string, json: unknown): Promise<Uint8Array> => {
    const reply = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(json), cache: "no-store" });
    if (!reply.ok) throw new Error(`the network would not pack the sign-in (${reply.status})`);
    return new Uint8Array(await reply.arrayBuffer());
};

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

/**
 * `account`'s sign-in to `app`, signed with its active key before the
 * account exists: one action (`loginSys`, as every sign-in is), never
 * broadcast, good for five minutes and, at the node, once. Returned packed,
 * in base64url, for the slot (transit.ts `login`). The node's own routes on
 * this host do the packing; the digest is signed here.
 */
export const signedLogin = async (account: string, app: string, activePublicHex: string, activeSecret: Uint8Array): Promise<string> => {
    // The network's root host as the node names it (no port): what a sign-in is checked against.
    const named = await fetch("/common/rootdomain", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
    if (typeof named !== "string" || !named) throw new Error("the network did not say its name");
    const rootHost = named;
    const now = Date.now();
    const transaction = {
        tapos: {
            refBlockIndex: 0,
            // (The millisecond it is made in: no two sign-ins are the same bytes.)
            refBlockSuffix: now % 0x1_0000_0000,
            flags: DO_NOT_BROADCAST,
            expiration: new Date(now + LOGIN_SECONDS * 1000).toISOString().replace(/\.\d+Z$/, "Z"),
        },
        actions: [{ sender: account, service: app, method: "loginSys", rawData: hex(loginData(rootHost)) }],
        claims: [{ service: "verify-k1", rawData: activePublicHex }],
    };
    const packed = await postForBytes("/common/pack/Transaction", transaction);
    const proof = signDigest(sha256(packed), activeSecret);
    return toB64Url(await postForBytes("/common/pack/SignedTransaction", { transaction, proofs: [proof] }));
};
