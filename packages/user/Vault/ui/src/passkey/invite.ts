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
// (The methods' numbers from psio's own codec, and this one module of the shared library, from their sources: neither imports anything of a page.)
import { methodToNumber } from "../../../../../../external/psio/js/src/compress-name";
import { SEQUENCED_FLAG, packSignedTransaction, packTransaction, whatAKeySigns } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { toB64Url } from "../enter/transport";
import { accountNumber, hexToBytes, signDigest } from "./account-keys";
import { type AskCheckers, type AskHead, accountOf, claimChecker, oneSignatureBudget } from "./signing";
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

const TOKENS = accountNumber("tokens");
/** The two methods a claim is made of (`readClaim` lets no other through), by their numbers. */
const METHOD: { [method: string]: bigint } = { accept: methodToNumber("accept"), transfer: methodToNumber("transfer") };

/**
 * `account`'s first transaction: it accepts the token of its gift and takes
 * the gift, signed with its active key. Packed, in base64url.
 *
 * IT IS PACKED AND SIGNED HERE (doc/consensus/claims.md, sections 2, 3 and
 * 8): the node packs nothing of it. The one thing asked of the node is its
 * signing head (`head`: signing.ts), once: the block to name, the head's
 * time, and the pair the budget for the one signature is counted in. The key
 * signs `signedHash`: the transaction's id together with the WHOLE id of the
 * block it names, and the signing is handed that same head, so a header
 * built from one head is never signed with another's block.
 *
 * IT IS SEQUENCED (gofractally/psibase#2512). Its first action's sender is
 * the NEW ACCOUNT, which exists by now (the opener created it and said so
 * before this is asked for) and has sent nothing: its last sequence is 0,
 * and its keys are in this window and nowhere else, so no other
 * transaction of it can take the sequence. The sequence is the head
 * block's time in seconds; this computer's clock is not read. Nothing is
 * asked of the person here (the passkey was used before; the active key is
 * in hand), but the signed bytes are not sent from here: they go back to
 * the opener's window, which sends them when it gets to it. A sequenced
 * transaction is good for 120 blocks after the block it names, so that
 * hand-over cannot outlast it, as the ten seconds of the other mode could.
 *
 * THE CLAIM'S CHECKER (gofractally/psibase#3275). The new account's key
 * is proven here for the first time: its claim names the hash of the code
 * that the default checker account of the key's type holds NOW, which this
 * page's host answers (`checkers`: signing.ts), read with the head, for
 * this signing and no other. A host whose list has no entry for it: this
 * chain cannot check that type of key, and nothing is signed.
 *
 * BY THE TABLE THIS KEY IS A STORED ONE by now (the account exists, and
 * its auth service stored the key with the hash of the code that checked it
 * when the account was made). The list's hash and the stored one differ
 * only if the checker's code was replaced between the account's making
 * and this claim; then the node refuses the claim, nothing is signed
 * again here, and the gift goes on waiting for the account. This reading
 * moves to the account's record (`storedChecker`) when the record's form
 * for it is given.
 */
export const signedClaim = async (account: string, actions: ClaimAction[], activePublicHex: string, activeSecret: Uint8Array, head: AskHead, checkers: AskCheckers): Promise<string> => {
    const sender = accountOf(account);
    // (The head, then which code checks the key: each once, and nothing else is asked.)
    const at = await head();
    const claimBudget = oneSignatureBudget(at);
    const verifier = claimChecker(await checkers(), "secp256k1");
    const packed = packTransaction({
        tapos: { expiration: at.headTime, flags: SEQUENCED_FLAG, refBlockIndex: at.refBlockIndex, claimBudget },
        actions: actions.map(({ method, rawData }) => ({ sender, service: TOKENS, method: METHOD[method], rawData: hexToBytes(rawData) })),
        claims: [{ verifier, rawData: hexToBytes(activePublicHex) }],
    });
    const { signedHash } = await whatAKeySigns(packed, at);
    return toB64Url(packSignedTransaction(packed, [hexToBytes(signDigest(signedHash, activeSecret))]));
};
