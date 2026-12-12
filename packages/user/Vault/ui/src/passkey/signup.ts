// A SIGN-UP FINISHED ON THE VAULT'S OWN PAGE (gofractally/psibase#2390,
// "Signing up belongs to the node's sign-up service").
//
// The node's sign-up service has satisfied itself about the visitor on its
// own pages, where the name was chosen, and sends them here with an opaque
// TICKET, the name, ONE ADDRESS to be told the account's public keys (its
// "finalise" address), and optionally a line for the visitor to read while
// that address answers. This module is what the page does with them that is
// not on the screen: what it accepts, what it sends, how it reads the
// answer, and the sign-in it signs for the app.
//
// WHAT CROSSES: two public keys, the name and the ticket go to the finalise
// address; lines of JSON come back, read as data and shown as text. No code
// of another host runs here, and it is the one address besides the vault's
// own host that this page ever asks.
import { sha256 } from "@noble/hashes/sha256";

import { toB64Url } from "../enter/transport";
import { signDigest } from "./account-keys";

/** The sign-up service's host label: the one host the page may tell. */
const SIGNUP_HOST = "x-signup";

/** The finalise address, if `value` is exactly that of this network's sign-up service. */
export const finaliseAddress = (value: string | null, root: string, protocol: string): string | undefined => {
    try {
        const url = new URL(value ?? "");
        if (url.protocol !== protocol || url.host !== `${SIGNUP_HOST}.${root}`) return undefined;
        if (url.pathname !== "/finalise" || url.search || url.hash || url.username || url.password) return undefined;
        return url.href;
    } catch {
        return undefined;
    }
};

/** A ticket is the service's own: 16 to 128 characters of the base64url alphabet. */
export const isTicket = (value: string | null): value is string => typeof value === "string" && /^[A-Za-z0-9_-]{16,128}$/.test(value);

export const MAX_SAID = 120;

/**
 * A line another host gave for the visitor to read: ONE line of plain
 * text, with nothing in it that is not a printing character, at most
 * `MAX_SAID` characters. It is set as text and never as markup; this only
 * keeps it to a line that cannot take the page over by its length or by
 * characters that hide or reorder what is around it.
 */
export const sanitiseSaid = (value: unknown): string => {
    if (typeof value !== "string") return "";
    const line = value
        // Control characters, line and paragraph separators, and the characters that reorder or hide text.
        // eslint-disable-next-line no-control-regex
        .replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g, " ")
        .replace(/\s+/g, " ")
        .trim();
    return line.length > MAX_SAID ? `${line.slice(0, MAX_SAID - 1)}\u2026` : line;
};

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

export type Outcome = { created: true } | { created: false; code: FinaliseCode };

const CODES: FinaliseCode[] = ["name-taken", "name-invalid", "ticket-unknown", "ticket-expired", "not-verified", "closed", "no-funds", "not-confirmed", "other-browser"];

/** What one line of the answer says: a status to show, the result, or nothing this page reads. */
export const readLine = (line: string, name: string): { status: string } | Outcome | undefined => {
    let said: { status?: unknown; created?: unknown; account?: unknown; error?: unknown; code?: unknown };
    try {
        said = JSON.parse(line);
    } catch {
        return undefined;
    }
    if (!said || typeof said !== "object") return undefined;
    // (Created, and it is the account this page asked for: a line that names another is not an answer to this request.)
    if (said.created === true) return said.account === undefined || said.account === name ? { created: true } : { created: false, code: "refused" };
    if (said.error !== undefined || said.code !== undefined)
        return { created: false, code: CODES.includes(said.code as FinaliseCode) ? (said.code as FinaliseCode) : "refused" };
    if (typeof said.status === "string") return { status: sanitiseSaid(said.status) };
    return undefined;
};

/**
 * Asks the finalise address, and reads its answer line by line as it comes.
 * `body`: the ticket alone asks where that sign-up stands. `onStatus`: each
 * status line, already made safe to show. Never rejects.
 */
export const finalise = async (address: string, body: object, name: string, onStatus: (text: string) => void): Promise<Outcome> => {
    let reply: Response;
    try {
        reply = await fetch(address, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
            // (With the sign-up service's own cookie for this ticket: a ticket counts only in the browser it was
            // issued to, and the service answers this origin, and no other, with credentials.)
            credentials: "include",
            cache: "no-store",
            referrerPolicy: "no-referrer",
        });
    } catch {
        return { created: false, code: "unreachable" };
    }
    if (!reply.ok || !reply.body) return { created: false, code: reply.status === 403 || reply.status === 400 ? "refused" : "unreachable" };
    const reader = reply.body.getReader();
    const decoder = new TextDecoder();
    let rest = "";
    let outcome: Outcome | undefined;
    const take = (line: string) => {
        if (!line.trim() || line.length > 2048) return;
        const said = readLine(line, name);
        if (!said) return;
        if ("status" in said) {
            if (said.status) onStatus(said.status);
        } else outcome = said;
    };
    try {
        for (;;) {
            const { value, done } = await reader.read();
            if (value) rest += decoder.decode(value, { stream: true });
            // (An answer is a few short lines: one that never ends is not read on.)
            if (rest.length > 16 * 1024) break;
            let end: number;
            while ((end = rest.indexOf("\n")) >= 0) {
                take(rest.slice(0, end));
                rest = rest.slice(end + 1);
            }
            if (done) break;
        }
        take(rest);
    } catch {
        // The connection was lost: whatever was read stands; the caller asks where it stands.
    }
    return outcome ?? { created: false, code: "unreachable" };
};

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
