// TAKING THE PRODUCER'S ACCOUNT WITHOUT A PASTE: this page sends the person
// to the network's sign-in page for their passkey's keys for the account,
// and the sign-in page sends them back here with the keys.
//
//   out   https://supervisor.<root>/sign-in.html?handover=<account>&return=<this page>&state=<value>
//   back  <this page>#keys=<the one-line block, percent-encoded>&state=<value>
//
// The names of the three parameters and of the two members of the fragment
// are HERE, and in the sign-in page's half (Supervisor, sign-in/handover-
// request.ts), and nowhere else. The block is the one a person can paste
// (lib/handover-block.ts): public keys, nothing secret.
//
// WHAT COMES BACK IS A LINK, AND ANYBODY CAN WRITE A LINK. It is taken only
// if this tab asked for it: `state` is a value this page made for the
// request (32 random bytes), kept in the tab's own storage with the
// account's name and the time, and a return is taken only if it carries
// exactly that value, within ten minutes, for that account. It is taken
// ONCE: the value is forgotten when it is matched. Taking it sets nothing
// on the chain: the page shows the keys' short ids, which it works out
// itself from the keys, and the hand-over is the admin's own press.
//
// THE PATH OF THIS PAGE THAT A RETURN COMES TO is its root, "/", with no
// query: the sign-in page returns nowhere else of this host. (This page's
// own places are in the fragment, which the return replaces: main.tsx reads
// the return before the router does and puts the router's place back.)
//
// Nothing here reads `window`: the page gives its storage, its clock and
// its random bytes (test/handover-return.test.mjs gives its own).
import { type HandoverBlock, parseReturnedBlock } from "./handover-block.ts";

/** The sign-in page's parameters of the request. */
export const REQUEST = { account: "handover", back: "return", state: "state" } as const;
/** The members of the fragment a return carries. */
export const RETURN = { keys: "keys", state: "state" } as const;
/** The path of this page a return comes to. */
export const RETURN_PATH = "/";
/**
 * This node's own word for the request, which the sign-in page asks for
 * before it offers anything (x-admin, HandoverRequestRow): the admin page
 * registers the pair before it sends the person, and ends it when the
 * return is taken.
 */
export const BEGIN_PATH = "/handover/begin";
export const FINISH_PATH = "/handover/finish";
/** The sign-in page, on the supervisor's host. */
export const SIGN_IN_PATH = "/sign-in.html";
/** How long a request may wait for its return. */
export const REQUEST_LASTS_MS = 10 * 60 * 1000;

/** What a link that this tab did not ask for is told. */
export const NOT_ASKED_HERE = "This link did not come from a request made on this page.";

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
const KEY = "x-admin.handover-request";

/**
 * THE ADMIN'S TOUCH, TAKEN AT THE TAKE PRESS (the press is the admin's consent to the hand-over): the node's vault
 * signs as the producer's account only after a touch of the admin's passkey, each time (rust/node/psinode/VAULT.md,
 * sections 2 and 4), and a touch is a challenge of the node's with the passkey's unlock secret in a box only the
 * node can open. It is good ONCE and for five minutes (the vault's rule, unchanged). What is kept here is that
 * nonce and box, with the request, in this tab's session storage on the admin page's own origin, until the return
 * uses it or the request is replaced; a touch older than [`TOUCH_LASTS_MS`] is not used.
 */
export interface HeldTouch {
    nonce: string;
    box: string;
}
/** (The vault keeps a challenge five minutes; a touch is not offered to it in its last half minute.) */
export const TOUCH_LASTS_MS = 4.5 * 60 * 1000;

interface Kept {
    account: string;
    state: string;
    at: number;
    touch?: HeldTouch;
}

const base64url = (bytes: Uint8Array): string =>
    btoa(String.fromCharCode(...bytes))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");

/**
 * Starts a request for `account`'s keys: remembers it in `store` (the
 * tab's), in place of any earlier one, and gives the address of the sign-in
 * page to go to. `signIn`: the sign-in page's origin; `own`: this page's.
 */
export const requestKeys = (how: {
    store: Store;
    random: (bytes: Uint8Array) => Uint8Array;
    now: number;
    account: string;
    signIn: string;
    own: string;
    /** The admin's touch, taken at this press, where the node's vault wants one. */
    touch?: HeldTouch;
}): string => {
    const state = base64url(how.random(new Uint8Array(32)));
    how.store.setItem(KEY, JSON.stringify({ account: how.account, state, at: how.now, ...(how.touch ? { touch: how.touch } : {}) } satisfies Kept));
    const query = new URLSearchParams({
        [REQUEST.account]: how.account,
        [REQUEST.back]: `${how.own}${RETURN_PATH}`,
        [REQUEST.state]: state,
    });
    return `${how.signIn}${SIGN_IN_PATH}?${query}`;
};

export type Returned =
    /** The fragment is not a return: the page's own place. */
    | { is: "nothing" }
    /** A return this tab did not ask for, or asked for too long ago, or for another account: nothing of it is shown. */
    | { is: "refused"; words: string }
    /**
     * The keys this tab asked for: the block, as text and as read; the request's own value; and the admin's touch
     * taken when it was asked, if it is still good.
     */
    | { is: "keys"; text: string; block: HandoverBlock; state: string; touch?: HeldTouch };

const kept = (store: Store): Kept | undefined => {
    try {
        const said: unknown = JSON.parse(store.getItem(KEY) ?? "null");
        if (typeof said !== "object" || said === null) return undefined;
        const { account, state, at, touch } = said as Partial<Kept>;
        if (typeof account !== "string" || typeof state !== "string" || state === "" || typeof at !== "number") return undefined;
        const held = touch && typeof touch.nonce === "string" && typeof touch.box === "string" ? { nonce: touch.nonce, box: touch.box } : undefined;
        return { account, state, at, ...(held ? { touch: held } : {}) };
    } catch {
        return undefined;
    }
};

/**
 * What the page's fragment (`#...`, as `location.hash` gives it) is: not a
 * return at all; a return that is refused; or the keys this tab asked for.
 * A return that is taken is taken once: the request is forgotten.
 */
export const takeReturn = (how: { store: Store; now: number; fragment: string }): Returned => {
    const text = how.fragment.startsWith("#") ? how.fragment.slice(1) : how.fragment;
    // (The page's own places begin with "/": `#/configuration`.)
    if (text === "" || text.startsWith("/")) return { is: "nothing" };
    const members = new URLSearchParams(text);
    if (!members.has(RETURN.keys) && !members.has(RETURN.state)) return { is: "nothing" };
    const refused: Returned = { is: "refused", words: NOT_ASKED_HERE };
    const asked = kept(how.store);
    const state = members.get(RETURN.state);
    const keys = members.get(RETURN.keys);
    // No request of this tab, or another's value: the request this tab may
    // have made is left as it is (a link from elsewhere does not use it up).
    if (!asked || !state || state !== asked.state) return refused;
    // It is this tab's request, and this is its one use.
    how.store.removeItem(KEY);
    if (how.now - asked.at > REQUEST_LASTS_MS || how.now < asked.at) return refused;
    if (!keys) return refused;
    try {
        const touch = asked.touch && how.now - asked.at <= TOUCH_LASTS_MS ? asked.touch : undefined;
        return { is: "keys", text: keys, block: parseReturnedBlock(keys, asked.account), state: asked.state, ...(touch ? { touch } : {}) };
    } catch {
        // (Not the block, or keys for another account than was asked for.)
        return refused;
    }
};

/** The page's own place a return comes to: a page of its own, with nothing else on it (pages/handover-page.tsx). */
export const PLACE_AFTER_RETURN = "#/handover";
export const HANDOVER_PLACE = "/handover";

/**
 * THE HAND-OVER IS SENT AT MOST ONCE FOR A REQUEST: the page that finishes by itself asks here before it sends, and
 * is told yes once for each value. (The request itself is used up when its return is taken, so a reload of the
 * return's address finds nothing to send; this holds within one load, where a page may be drawn twice.)
 */
const sent = new Set<string>();
export const mayFinish = (state: string): boolean => {
    if (sent.has(state)) return false;
    sent.add(state);
    return true;
};

/** Where "Open Home as <account>" goes: the network's sign-in page, for Home, with the name given. */
export const homeAs = (signIn: string, account: string): string =>
    `${signIn}${SIGN_IN_PATH}?${new URLSearchParams({ app: "home", path: "/", step: "account", intent: "login", name: account })}`;

/**
 * AS THE PAGE IS LOADED, before its router reads the fragment: what the
 * fragment is ([`takeReturn`]); and if it is a return, taken or refused,
 * the address bar is given the page's own place in its stead, so that the
 * keys and the value are in no address, no history entry and no reload.
 */
export const takeReturnOnLoad = (how: {
    store: Store;
    now: number;
    location: Pick<Location, "hash" | "pathname" | "search">;
    history: Pick<History, "replaceState">;
}): Returned => {
    const returned = takeReturn({ store: how.store, now: how.now, fragment: how.location.hash });
    if (returned.is !== "nothing") how.history.replaceState(null, "", `${how.location.pathname}${how.location.search}${PLACE_AFTER_RETURN}`);
    return returned;
};

// What the load found, for the page that shows it (configuration/producer-
// account.tsx): held in memory, shown once.
let found: Returned = { is: "nothing" };
export const setReturned = (returned: Returned) => void (found = returned);
export const returned = (): Returned => found;
/** The return has been shown and acted on, or put aside. */
export const forgetReturned = () => void (found = { is: "nothing" });
