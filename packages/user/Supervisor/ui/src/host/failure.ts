// A failure with a kind. In a file of its own, importing nothing but the
// form of an account's name (the one shared rule: a file of patterns that
// imports nothing), so that the frame's relay does not load the socket's
// codec for one line.
import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";

/** A failure with a kind: `kind: text` (psibase_client_plugin::failure). */
export const failure = (kind: string, text: string) => `${kind}: ${text}`;

/**
 * WHAT IS SAID WHERE THE NODE NO LONGER TAKES THE USER'S TOKEN, in the one sentence: of a read and of a plugin's
 * file it refused (deps.ts), and of the event socket it closed for it (events.ts, ../token-ended.ts). Of the kind
 * `not-signed-in`, which is how the host knows such a failure (host.ts `REFUSED_SIGN_IN`).
 */
export const SIGN_IN_REFUSED = failure("not-signed-in", "the network no longer takes this sign-in");

/**
 * WHAT IS SAID WHERE THE NODE DOES NOT SEND THE HOST OF THIS PAGE LIVE UPDATES: it closed the event socket for what
 * the page that opened it may ask (events.ts, ../socket-closes.ts), which no sign-in changes and which is not tried
 * again. The host's own failure (`host: ...`), in the one sentence: what was subscribed ends with it, once, and the
 * state told is "not live" with it. The close's number and the node's words are in none of it.
 */
export const NO_LIVE_UPDATES = failure("host", "the network does not send this page live updates: what is shown is not live, and signing in again does not change that");

/**
 * WHAT A PLUGIN IS ANSWERED WHERE IT IS ONLY ASKED SOMETHING and does what only a press of the person, or a page of
 * its own, has done (../../../DOCK-APPS.md, section 14): a transaction, a use of the person's key, a request to an
 * outside host, a page or a question put before the person. The host's own failure (`host: ...`), as the legacy
 * path's calls of this frame's own that only ask say it (../supervisor.ts `ownReads`). For the client plugins the
 * rule and this sentence, word for word, are the broker's (rust/psibase_broker/src/show.rs `OnlyReads::Dock`): the
 * host hands the broker the word that a call only reads (host.ts `ClientHost.call`) and passes its refusal on.
 */
export const MAY_ONLY_READ = "this call may only read: the dock asked for itself, with no press of the person behind it";

/**
 * A TRANSACTION THAT LEFT FOR THE NODE AND THEN FAILED: its failure carries `sent: true` beside its text, from where
 * that is known (../supervisor.ts `hostSubmit`: a push passed the door) to the host that asked (host.ts `toldOf`:
 * a background transaction that was sent and not applied is told to the person; one refused before it was sent is
 * not). Across a port it is a member of the message (remote.ts `submitted`).
 */
export const wasSent = (error: unknown): boolean => typeof error === "object" && error !== null && (error as { sent?: unknown }).sent === true;
/** `error`, marked as that of a transaction that was sent (`wasSent`); what is not an object cannot carry the mark and is handed back as it is. */
export const markSent = <T>(error: T): T => {
    if (typeof error === "object" && error !== null) {
        try {
            (error as { sent?: boolean }).sent = true;
        } catch {
            /* an error that takes no member: its text still says what it is */
        }
    }
    return error;
};

/**
 * A REQUEST TO THE NODE THAT FAILED AS A REQUEST (the node was not reached; a 200's body broke off while it came):
 * its failure carries `requestFailed: true` beside its text, from where that is known (deps.ts `send`) to those that
 * put words of their own over a failed read of an ANSWER (pql.ts `graphql`; host.ts `next`). Such a failure says
 * nothing about an answer, and they hand it on as it is. THE TEXT OF A FAILURE DOES NOT SAY IT: only the mark does.
 */
export const failedAsRequest = (error: unknown): boolean => typeof error === "object" && error !== null && (error as { requestFailed?: unknown }).requestFailed === true;

/**
 * THE VAULT WOULD NOT SIGN FOR THE ACCOUNT ON THIS DEVICE (gofractally/psibase#2905): its failure carries `keyNeeded`
 * beside its text, from where that is known (../supervisor.ts `hostSubmit`: the vault's frame answered "locked" or
 * "no-key") to the host that asked (host.ts: the page's call is answered `key-needed` in the host's own sentence, and
 * the dock is told on that page's channel). Across a port it is a member of the message (remote.ts `submitted`).
 * THE TEXT OF A FAILURE DOES NOT SAY IT: only the mark does.
 *
 * `why`: "locked", the account's vault is locked on this device; "no-key", it keeps no key the network takes for the
 * account (none, or one from before the key was replaced elsewhere: the vault says one word for both).
 * `enter`: a request of the vault's frame for its own page, where the browser keeps the vault apart under these pages
 * (gofractally/psibase#2334): passed on as it came, and only in the form of one.
 */
export type KeyNeeded = { why: "locked" | "no-key"; enter?: string };
/** A request of the vault's frame as the sign-in page takes one. What is not one is not passed on. */
const ENTER_REQUEST = /^[A-Za-z0-9._~-]{1,512}$/;
/** What `said` is as a `KeyNeeded`; undefined: it is not one. An `enter` that is not in form is left out. */
export const asKeyNeeded = (said: unknown): KeyNeeded | undefined => {
    if (typeof said !== "object" || said === null) return undefined;
    const { why, enter } = said as { why?: unknown; enter?: unknown };
    if (why !== "locked" && why !== "no-key") return undefined;
    return { why, ...(typeof enter === "string" && ENTER_REQUEST.test(enter) ? { enter } : {}) };
};
/** The mark of `error` (`markKeyNeeded`); undefined: it carries none. */
export const keyNeededOf = (error: unknown): KeyNeeded | undefined => (typeof error === "object" && error !== null ? asKeyNeeded((error as { keyNeeded?: unknown }).keyNeeded) : undefined);
/** `error`, marked as the vault's refusal to sign for the account on this device; what is not an object cannot carry the mark and is handed back as it is. */
export const markKeyNeeded = <T>(error: T, why: KeyNeeded["why"], enter?: string): T => {
    if (typeof error === "object" && error !== null) {
        try {
            (error as { keyNeeded?: KeyNeeded }).keyNeeded = { why, ...(enter === undefined ? {} : { enter }) };
        } catch {
            /* an error that takes no member: its text still says what it is */
        }
    }
    return error;
};

/**
 * AN APP IS NOT ENTERED AS THE ACCOUNT IN THIS BROWSER, so the check before a transaction is signed refused it
 * (./consent.ts, its three refusals of that kind): the failure carries `notEntered` beside its text, from where the
 * check was made (`checkSubmit`: in the host, in the frame that signs, on the key store's side) to the host that
 * asked (host.ts: the page's call is answered `not-entered` in the host's own sentence, with these fields). Across a
 * port it is a member of the message (remote.ts `submitted`). THE TEXT OF A FAILURE DOES NOT SAY IT: only the mark
 * does, so that nobody reads the two names out of a sentence.
 *
 * `app`: the app WHOSE SESSION WAS ASKED and is not the account's (in the dock: the dock's one session for every
 * app). `account`: the account. `why`: which of the check's three it was: "page", the session of the page that
 * asked; "joined", a service whose plugin joined the transaction; "standing", the app that keeps the standing
 * permission.
 */
export type NotEntered = { app: string; account: string; why: "page" | "joined" | "standing" };
/**
 * What `said` is as a `NotEntered`; undefined: it is not one. ONLY A WELL-FORMED ONE IS ONE: `app` and `account` are
 * account names by the one shared rule, and `why` is one of the three. Only the three members are taken: whatever
 * else stands beside them is left out.
 */
export const asNotEntered = (said: unknown): NotEntered | undefined => {
    if (typeof said !== "object" || said === null) return undefined;
    const { app, account, why } = said as { app?: unknown; account?: unknown; why?: unknown };
    if (typeof app !== "string" || !isAccountName(app) || typeof account !== "string" || !isAccountName(account)) return undefined;
    if (why !== "page" && why !== "joined" && why !== "standing") return undefined;
    return { app, account, why };
};
/** The mark of `error` (`markNotEntered`); undefined: it carries none, or what it carries is not one. */
export const notEnteredOf = (error: unknown): NotEntered | undefined => (typeof error === "object" && error !== null ? asNotEntered((error as { notEntered?: unknown }).notEntered) : undefined);
/** `error`, marked as the check's refusal because `said.app` is not entered as `said.account` (a copy of the three members); what is not an object cannot carry the mark and is handed back as it is. */
export const markNotEntered = <T>(error: T, said: NotEntered): T => {
    if (typeof error === "object" && error !== null) {
        try {
            (error as { notEntered?: NotEntered }).notEntered = { app: said.app, account: said.account, why: said.why };
        } catch {
            /* an error that takes no member: its text still says what it is */
        }
    }
    return error;
};
