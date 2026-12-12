// A SIGN-UP WITH A GIFT INVITE (the invite service's accept page).
//
// The invite service's own page, at `invite.<network>/i/<id>`, holds the
// invite's link and opens this page in a window of its own, on a press.
// Nothing of the invite comes here: the passkey, the vault and the
// account's keys are made exactly as in any sign-up (page.ts `signUp`, the
// same code), and where a sign-up tells the sign-up service's finalise
// address, this one tells THE WINDOW THAT OPENED IT, which must be a page
// of the invite service of this network: it is given the name and the two
// PUBLIC keys, creates the account with the invite's own credential, and
// answers in the words a finalise address answers in.
//
// ONE THING MORE IS SIGNED HERE, for the account this visit made and no
// other: the new account's first transaction, by which it takes the gift
// that waits for it. The opener gives the two actions' packed arguments;
// this page fixes everything else (the sender is the new account, the
// service is `tokens`, the methods are `accept` and `transfer`, at most
// one of each, in that order), signs with the account's active key and
// hands the signed bytes back for the opener to send. A window that is not
// the invite service's gets nothing and is told nothing.
import { sha256 } from "@noble/hashes/sha256";

import { toB64Url } from "../enter/transport";
import { signDigest } from "./account-keys";
import type { FinaliseCode, Outcome } from "./signup";

/** The invite service's host label: the one opener this page speaks to. */
export const INVITE_HOST = "invite";

export const inviteOrigin = (root: string, protocol: string) => `${protocol}//${INVITE_HOST}.${root}`;

/** The invite's address, if `value` is exactly one of this network's invite service. */
export const inviteAddress = (value: string | null, root: string, protocol: string): URL | undefined => {
    try {
        const url = new URL(value ?? "");
        if (url.origin !== inviteOrigin(root, protocol)) return undefined;
        if (!/^\/i\/[0-9a-z]{1,7}$/.test(url.pathname) || url.search || url.hash || url.username || url.password) return undefined;
        return url;
    } catch {
        return undefined;
    }
};

const CODES: FinaliseCode[] = ["name-taken", "name-invalid", "ticket-unknown", "ticket-expired", "closed", "no-funds", "not-confirmed", "unreachable"];

/** What the opener answered, read as data: created, or one of the codes a sign-up knows. */
export const readOutcome = (said: unknown): Outcome => {
    if (!said || typeof said !== "object") return { created: false, code: "refused" };
    const { created, code } = said as { created?: unknown; code?: unknown };
    if (created === true) return { created: true };
    return { created: false, code: CODES.includes(code as FinaliseCode) ? (code as FinaliseCode) : "refused" };
};

export type ClaimAction = { method: string; rawData: string };

/** The two actions of a claim, if what the opener gave is that and nothing else. */
export const readClaim = (said: unknown): ClaimAction[] | undefined => {
    const actions = (said as { actions?: unknown } | null)?.actions;
    if (!Array.isArray(actions) || actions.length !== 2) return undefined;
    const out: ClaimAction[] = [];
    for (const [i, method] of ["accept", "transfer"].entries()) {
        const action = actions[i] as { method?: unknown; rawData?: unknown } | null;
        if (!action || action.method !== method || typeof action.rawData !== "string") return undefined;
        if (!/^(?:[0-9a-f]{2}){1,512}$/.test(action.rawData)) return undefined;
        out.push({ method, rawData: action.rawData });
    }
    return out;
};

export type Channel = {
    /** Asks the opener one thing and waits for its answer to it; undefined if none comes in time. */
    ask(what: string, body?: object, waitMs?: number): Promise<unknown>;
    /** Tells the opener one thing; no answer is waited for. */
    tell(what: string, body?: object): void;
};

/**
 * The opener, if there is one. Every message goes to the invite service's
 * origin and nowhere else (the browser delivers it only there), and only a
 * message from that origin, from the opener's own window, is an answer.
 */
export const openChannel = (origin: string, opener: Window | null = window.opener): Channel | undefined => {
    if (!opener) return undefined;
    let next = 1;
    const waiting = new Map<number, (said: unknown) => void>();
    window.addEventListener("message", (event) => {
        if (event.origin !== origin || event.source !== opener) return;
        const said = event.data as { invite?: unknown; n?: unknown } | null;
        if (!said || said.invite !== 1 || typeof said.n !== "number") return;
        waiting.get(said.n)?.(said);
        waiting.delete(said.n);
    });
    return {
        ask: (what, body = {}, waitMs = 60_000) =>
            new Promise((resolve) => {
                const n = next++;
                waiting.set(n, resolve);
                setTimeout(() => {
                    if (waiting.delete(n)) resolve(undefined);
                }, waitMs);
                opener.postMessage({ ...body, invite: 1, n, ask: what }, origin);
            }),
        tell: (what, body = {}) => opener.postMessage({ ...body, invite: 1, n: 0, ask: what }, origin),
    };
};

const postForBytes = async (path: string, json: unknown): Promise<Uint8Array> => {
    const reply = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(json), cache: "no-store" });
    if (!reply.ok) throw new Error(`the network would not pack the transaction (${reply.status})`);
    return new Uint8Array(await reply.arrayBuffer());
};

/**
 * `account`'s first transaction: it accepts the token of its gift and takes
 * the gift, signed with its active key. Packed, in base64url. The node's
 * own routes on this host do the packing; the digest is signed here.
 */
export const signedClaim = async (account: string, actions: ClaimAction[], activePublicHex: string, activeSecret: Uint8Array): Promise<string> => {
    const tapos: unknown = await fetch("/common/tapos/head", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
    const { refBlockIndex, refBlockSuffix } = (tapos ?? {}) as { refBlockIndex?: unknown; refBlockSuffix?: unknown };
    if (typeof refBlockIndex !== "number" || typeof refBlockSuffix !== "number") throw new Error("the network did not say where its chain is");
    const transaction = {
        tapos: { refBlockIndex, refBlockSuffix, flags: 0, expiration: new Date(Date.now() + 60_000).toISOString().replace(/\.\d+Z$/, "Z") },
        actions: actions.map(({ method, rawData }) => ({ sender: account, service: "tokens", method, rawData })),
        claims: [{ service: "verify-k1", rawData: activePublicHex }],
    };
    const packed = await postForBytes("/common/pack/Transaction", transaction);
    const proof = signDigest(sha256(packed), activeSecret);
    return toB64Url(await postForBytes("/common/pack/SignedTransaction", { transaction, proofs: [proof] }));
};
