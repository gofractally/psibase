// A REQUEST FROM THE NODE'S ADMIN PAGE FOR THIS PASSKEY'S PUBLIC KEYS FOR AN ACCOUNT (handed-keys.ts is the step).
//
// The admin page of a node (`x-admin.<root>`) sends its person here, in the same tab, for the keys their passkey has
// for an account that no key controls yet (the producer's account of a chain it just made), and wants them back
// with the keys, so that nobody copies and pastes a block:
//
//   in    /sign-in.html?handover=<account>&return=<the admin page>&state=<value>
//   out   <the admin page>#keys=<the one-line block, percent-encoded>&state=<value>
//
// The three names, and the two of the fragment, are HERE and in the admin page's half (XAdmin, ui/src/lib/
// handover-return.ts), and nowhere else. What goes back is what "Copy the keys" copies: public keys.
//
// AN ADDRESS IS WRITTEN BY ANYBODY, so the request is taken only whole and only as follows; anything else and the
// page is its ordinary self, as if the three had not been there:
//
// - `handover` is an account's name;
// - `state` is 16 to 64 characters of A-Z a-z 0-9 _ - (the admin page's own value, handed back untouched);
// - `return` is, to the character, `https://x-admin.<this page's root, port and all>/`: the admin page's one path
//   for a return, no query, no fragment of its own. The fragment that goes back is built here. A sibling of
//   another network, http, a name that only begins like the admin page's, a user name before the host, a path:
//   none of them is that text.
//
//
// AND ONLY IF THIS NODE SAYS ITS ADMIN PAGE HAS THAT REQUEST OUT. A request that is well formed is still only a
// link. The admin page registers its `handover` and `state` with the node before it sends the person, and this page
// asks the node, `GET https://x-admin.<this page's root>/handover/pending?account=..&state=..` (the host worked out
// HERE, never one the link names; no credentials), and goes on only if the answer is 204. A link somebody typed,
// one from another app of this network, one from another site: none of them has a pair the node knows.
//
// The person is never sent anywhere by this: the keys are shown, and a button returns. The three are taken out of
// the address as soon as they are read. A request that is not taken, for any reason, leaves the page its ordinary
// self, with one line said: [`NOT_FROM_ADMIN`].

import { ACCOUNT_NAME } from "./destination";

/** The parameters of the request. */
export const REQUEST = { account: "handover", back: "return", state: "state" } as const;
/** The members of the fragment that goes back. */
export const RETURN = { keys: "keys", state: "state" } as const;
/** The admin page's host label, and its one path for a return. */
export const ADMIN_HOST = "x-admin";
export const ADMIN_RETURN_PATH = "/";

export const STATE = /^[A-Za-z0-9_-]{16,64}$/;

export interface HandoverRequest {
    account: string;
    /** The admin page's address, as checked: `https://x-admin.<root>/`. */
    back: string;
    state: string;
}

// (THE PAIR IS PENDING FOR AS LONG AS THE ADMIN PAGE'S REQUEST IS OUT: until its return is taken, or ten minutes.
// Whoever saw the entry link in that time can open it again and is offered the same keys' step. That gives them
// nothing: the keys shown are their own passkey's, and the one place a return goes is the admin page, which takes
// only its own tab's value, once.)
/** What a request that is not this node's admin page's is told. */
export const NOT_FROM_ADMIN = "This request did not come from this node's admin page.";
/** The node's word on a request: its path on the admin page's host. */
export const PENDING_PATH = "/handover/pending";

/**
 * Where the node is asked whether `request` is one its admin page has out: on the admin page's host of THIS page's
 * network, whatever the link said.
 */
export const pendingAddress = (request: { account: string; state: string }, root: string): string =>
    `https://${ADMIN_HOST}.${root}${PENDING_PATH}?${new URLSearchParams({ account: request.account, state: request.state })}`;

/**
 * Whether the node says the request is its admin page's: 204 and nothing else. Any other answer, and no answer, is
 * no. `ask` is `fetch`; nothing of the visitor's goes with the question.
 */
export const isPending = async (
    request: { account: string; state: string },
    root: string,
    ask: (url: string, init: RequestInit) => Promise<{ status: number }>,
): Promise<boolean> => {
    try {
        const answer = await ask(pendingAddress(request, root), { method: "GET", credentials: "omit", cache: "no-store", redirect: "error" });
        return answer.status === 204;
    } catch {
        return false;
    }
};

/** The one address a return goes to, for a page of the network whose root (host and port) is `root`. */
export const adminReturn = (root: string): string => `https://${ADMIN_HOST}.${root}${ADMIN_RETURN_PATH}`;

/**
 * The request `query` carries, for a page at `protocol` whose network's root (host and port) is `root`; nothing if
 * it carries none, or one that is not whole and exactly as said above.
 */
export const readHandoverRequest = (query: URLSearchParams, protocol: string, root: string): HandoverRequest | undefined => {
    const account = query.get(REQUEST.account);
    const back = query.get(REQUEST.back);
    const state = query.get(REQUEST.state);
    if (account === null || back === null || state === null) return undefined;
    // (Each of the three once: a second `return` is not chosen between.)
    for (const name of Object.values(REQUEST)) if (query.getAll(name).length !== 1) return undefined;
    if (protocol !== "https:" || root === "") return undefined;
    if (!ACCOUNT_NAME.test(account) || account.endsWith("-")) return undefined;
    if (!STATE.test(state)) return undefined;
    if (back !== adminReturn(root)) return undefined;
    // (And as a browser reads it, so that the text and the place it names cannot differ.)
    let read: URL;
    try {
        read = new URL(back);
    } catch {
        return undefined;
    }
    if (read.protocol !== "https:" || read.host !== `${ADMIN_HOST}.${root}` || read.username !== "" || read.password !== "") return undefined;
    if (read.pathname !== ADMIN_RETURN_PATH || read.search !== "" || read.hash !== "") return undefined;
    return { account, back, state };
};

/**
 * Whether `query` is a request at all: it names `handover`. Then the three are taken out of the address. `return`
 * and `state` by themselves are other steps' (the vault's step is sent on with a `return`; a provider's sign-in
 * comes back with a `state`) and are left exactly as they are.
 */
export const mentionsHandover = (query: URLSearchParams): boolean => query.has(REQUEST.account);

/** `query` without the request. */
export const withoutHandover = (query: URLSearchParams): URLSearchParams => {
    const kept = new URLSearchParams(query);
    for (const name of Object.values(REQUEST)) kept.delete(name);
    return kept;
};

/** Where the return button goes: the admin page, with the keys' block and the admin page's own value in the fragment. */
export const returnAddress = (request: HandoverRequest, block: string): string =>
    `${request.back}#${RETURN.keys}=${encodeURIComponent(block)}&${RETURN.state}=${request.state}`;

/** The words of the offer and of the return. `root`: the network's root, as the person sees it. */
export const handoverWords = (account: string, root: string) => ({
    asked: `The node's admin page asked for ${account}'s public keys`,
    /** The hand-over screen's heading, what it is for, and (small) where the tab goes after. */
    title: `Take ${account} with your passkey`,
    detail: `Make a passkey for ${account} on this device. You then return to the admin page to finish.`,
    returns: `Returns to ${ADMIN_HOST}.${root}`,
    /** Under "Returning to the admin page…", with the two short ids. */
    ready: `${account}'s passkey is ready`,
    back: `Return to ${ADMIN_HOST}.${root}`,
    /** The first press: a passkey is made, and the button says so. Nothing is asked of the device before a press. */
    make: `Make a passkey for ${account}`,
    /** The other: the device is asked for a passkey it has for the network. */
    use: "Use a passkey I already have",
    /** After a making that was closed or failed: the same press again. */
    again: "Try again",
    notMade: "No passkey was made.",
    notUsed: "No passkey was used.",
    /** While the keys are on their way back to the admin page, by themselves. */
    returning: "Returning to the admin page…",
});

/** How long the two short ids are shown before the tab goes back to the admin page: long enough to read. */
export const RETURNS_AFTER_MS = 1500;

/**
 * WHETHER THE HAND-OVER'S BUTTONS ARE OFFERED, on what the chain says of the account's key record, read BEFORE
 * anything is offered: an account a key controls is offered nothing (the ordinary page). `unreadable`: the chain
 * did not let this visitor read it (a node that asks visitors to sign in answers nobody without a session): the
 * buttons are offered on the node's word that its admin page asked, and the record is read again, with the
 * session the passkey gives, before any key is shown or sent (account.ts).
 */
export type KeyRecord = "none" | "keyed" | "unreadable";
export const offersHandover = (pending: boolean, record: KeyRecord): boolean => pending && record !== "keyed";


// THE REQUEST IS KEPT FOR THIS TAB while the step it asks for is reached, and no longer. The step is not one page
// load: a visitor with no passkey of the network's makes one on the vault's page first, the step is then loaded,
// and its own press visits the vault's page again; the address was cleared at the first of these. What is kept is
// the account and the admin page's value, in the tab's session storage, for ten minutes at most; it is dropped
// when the person returns, when the node no longer says the request is out, and when the page refuses it. Every
// load that would offer anything asks the node again first ([`isPending`]).
type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
const KEPT = "psibase.sign-in.handover";
export const KEPT_FOR_MS = 10 * 60 * 1000;

export const keepRequest = (store: Store, request: HandoverRequest, now: number) => {
    try {
        store.setItem(KEPT, JSON.stringify({ account: request.account, state: request.state, at: now, making: false }));
    } catch {
        // nothing is kept: the step, when it is reached, offers the keys with no way back but Copy
    }
};
export const forgetRequest = (store: Store) => {
    try {
        store.removeItem(KEPT);
    } catch {
        // nothing was kept
    }
};
/**
 * THE PASSKEY THE KEYS COME FROM IS ONE THIS BROWSER ALREADY HAS FOR THE NETWORK, if it has one: the step asks the
 * device for it first, and makes one only when the device has none. (A passkey made anew each time would give other
 * keys each time: the person who took the account twice would hand over the keys of one visit and sign in with the
 * passkey of the other.) `making`: the device was asked and had none, and a passkey is now being made for this
 * request: noted, so that a visit to the vault's page that comes back with nothing is told apart: after the ask,
 * one is made; after the making, the step stops.
 */
export const noteMaking = (store: Store, making = true) => {
    try {
        const kept = JSON.parse(store.getItem(KEPT) ?? "null");
        // (`chose`: the person pressed one of the hand-over screen's two buttons: what follows goes on by itself.)
        if (kept && typeof kept === "object") store.setItem(KEPT, JSON.stringify({ ...kept, making, chose: true }));
    } catch {
        // nothing was kept
    }
};
/**
 * THE PERSON CHOSE, on the hand-over's first screen, to make a passkey or to use one: from there the keys are read
 * and the tab goes back to the admin page with no further press here. (Somebody who was already signed in was
 * shown no such screen: they press "Show this passkey's keys" first.)
 */
/**
 * ONCE. The choice carries ONE automatic reading of the keys, and is spent by it: read and cleared together, before
 * the passkey is asked for. A reading that comes back with nothing (the prompt closed at the vault's page) then
 * lands on the step's own offer, "Show this passkey's keys", with its press: it is not begun again by itself. And
 * a later visit to the step in the same tab, while the request is still out, begins nothing by itself either.
 */
export const takeChosen = (store: Store): boolean => {
    try {
        const kept = JSON.parse(store.getItem(KEPT) ?? "null");
        if (!kept || typeof kept !== "object" || kept.chose !== true) return false;
        store.setItem(KEPT, JSON.stringify({ ...kept, chose: false }));
        return true;
    } catch {
        return false;
    }
};
/**
 * WHAT THE AUTOMATIC READING OF THE KEYS READS FROM: what the passkey unlocked AT THE PRESS (the making, or the one
 * use of a passkey the device has), which the vault still keeps for this tab under its handle. The keys are then
 * worked out by the vault's frame from that, and the person is not sent to the vault's page, nor asked for the
 * passkey, a second time. It is used only if the vault still keeps it and it is the very passkey the browser was
 * signed in with a moment ago (`session`: that session's public key); anything else gives nothing, and the reading
 * asks for the passkey as it did before (the fallback, and the step's own "Show this passkey's keys").
 *
 * `handle`: the tab's note of what a passkey last unlocked (passkey.ts `lastHandle`); `byHandle`: what the vault
 * keeps under it (`unlockedByHandle`). A handle means nothing outside the vault; nothing secret is read here.
 */
export const heldForKeys = async <U extends { guest: { publicKey: string } }>(how: {
    handle: string | undefined;
    byHandle: (handle: string) => Promise<U | undefined>;
    session: string;
}): Promise<U | undefined> => {
    if (!how.handle) return undefined;
    const held = await how.byHandle(how.handle).catch(() => undefined);
    return held && held.guest.publicKey === how.session ? held : undefined;
};
export const hasChosen = (store: Store): boolean => {
    try {
        return JSON.parse(store.getItem(KEPT) ?? "null")?.chose === true;
    } catch {
        return false;
    }
};
export const isMaking = (store: Store): boolean => {
    try {
        return JSON.parse(store.getItem(KEPT) ?? "null")?.making === true;
    } catch {
        return false;
    }
};

/**
 * The request this tab keeps for `account`, IF THE NODE STILL SAYS IT IS OUT: asked on every load that would offer
 * anything. What is kept and is too old, or that the node no longer vouches for, is removed here.
 */
export const askedNow = async (
    store: Store,
    account: string,
    now: number,
    protocol: string,
    root: string,
    ask: (url: string, init: RequestInit) => Promise<{ status: number }>,
): Promise<HandoverRequest | undefined> => {
    const kept = keptRequest(store, account, now, protocol, root);
    if (kept && (await isPending(kept, root, ask))) return kept;
    forgetRequest(store);
    return undefined;
};

/** THE RETURN, on the person's press: what the tab kept is removed, and this is where the tab goes. */
export const returnNow = (store: Store, request: HandoverRequest, block: string): string => {
    forgetRequest(store);
    return returnAddress(request, block);
};

/**
 * The request this tab keeps for `account`, as it would be read from an address now (so, for this page's own admin
 * page and no other): nothing if there is none, it is for another account, it is too old, or it is not whole.
 */
export const keptRequest = (store: Store, account: string, now: number, protocol: string, root: string): HandoverRequest | undefined => {
    let kept: { account?: unknown; state?: unknown; at?: unknown };
    try {
        kept = JSON.parse(store.getItem(KEPT) ?? "null") ?? {};
    } catch {
        return undefined;
    }
    if (typeof kept !== "object" || kept.account !== account || typeof kept.state !== "string" || typeof kept.at !== "number") return undefined;
    if (now < kept.at || now - kept.at > KEPT_FOR_MS) return undefined;
    return readHandoverRequest(new URLSearchParams({ [REQUEST.account]: account, [REQUEST.back]: adminReturn(root), [REQUEST.state]: kept.state }), protocol, root);
};
