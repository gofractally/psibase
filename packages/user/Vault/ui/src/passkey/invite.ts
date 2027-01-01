// A SIGN-UP WITH AN INVITE (the invite service's accept page).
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
// NOTHING IS SIGNED HERE FOR THE ACCOUNT ONCE IT EXISTS. The opener is told
// when the keys and the sign-in are left for the app (`done`), and is asked
// nothing after it said the account was created. A window that is not the
// invite service's gets nothing and is told nothing.
import { forPost, notPosted } from "../keystore-wire";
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

const CODES: FinaliseCode[] = ["name-taken", "name-invalid", "ticket-unknown", "ticket-expired", "closed", "no-funds", "not-confirmed", "unreachable", "network-cannot", "no-answer"];

/** What the opener answered, read as data: created, or one of the codes a sign-up knows. */
export const readOutcome = (said: unknown): Outcome => {
    if (!said || typeof said !== "object") return { created: false, code: "refused" };
    const { created, code } = said as { created?: unknown; code?: unknown };
    if (created === true) return { created: true };
    if (CODES.includes(code as FinaliseCode)) return { created: false, code: code as FinaliseCode };
    // (A refusal with no code: the chain's own words, if the opener kept them. Text, bounded here too.)
    const detail = plainDetail((said as { detail?: unknown }).detail);
    return { created: false, code: "refused", ...(detail ? { detail } : {}) };
};

/** The most of the chain's words that is shown. */
export const MAX_DETAIL = 500;

/** What the opener says the chain said, as one line of plain text of at most `MAX_DETAIL` characters; nothing if it is not text. */
export const plainDetail = (said: unknown): string | undefined => {
    if (typeof said !== "string") return undefined;
    // eslint-disable-next-line no-control-regex
    const text = said.replace(/[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2066-\u2069]+/g, " ").replace(/\s+/g, " ").trim();
    if (!text) return undefined;
    return text.length > MAX_DETAIL ? `${text.slice(0, MAX_DETAIL - 1)}…` : text;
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
    // WHAT IS POSTED IS THE WALKED MESSAGE (../keystore-wire.ts `forPost`), as everything this origin posts to another
    // window is: `body` is whatever a caller hands, and an array in it that is a window onto a larger buffer would take
    // that whole buffer across. What the walk cannot look into is not posted, and `tell` throws. `ASK` DOES NOT
    // REJECT: a question that was not posted (the walk refused its body, or the browser the post) has no answer
    // coming, and is answered as its type says of one that does not come, at once. Why is said to the console, in
    // words that hold nothing of the body.
    return {
        ask: (what, body = {}, waitMs = 60_000) =>
            new Promise((resolve) => {
                const n = next++;
                try {
                    const message = forPost({ ...body, invite: 1, n, ask: what });
                    waiting.set(n, resolve);
                    opener.postMessage(message, origin);
                } catch (e) {
                    waiting.delete(n);
                    console.warn("The window that opened this page was not asked:", notPosted(e));
                    return resolve(undefined);
                }
                setTimeout(() => {
                    if (waiting.delete(n)) resolve(undefined);
                }, waitMs);
            }),
        tell: (what, body = {}) => opener.postMessage(forPost({ ...body, invite: 1, n: 0, ask: what }), origin),
    };
};
