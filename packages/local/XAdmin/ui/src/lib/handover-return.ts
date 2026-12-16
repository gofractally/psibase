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
// ONCE: the value is forgotten when it is matched.
//
// WHAT THIS TAB KEEPS IS THE ACCOUNT, THE VALUE AND WHEN THE REQUEST RUNS
// OUT, AND NOTHING ELSE. The admin's consent (a touch of their passkey at
// the Take press) is given to the node at that press and spent there
// (x-admin, POST /handover/begin): nothing of it is kept in this page, its
// storage or its address, so nothing a script or another tab finds here
// can have the node's vault do anything. At the return the page hands the
// node the block as it came (POST /handover/complete); the node checks
// it, writes the transaction and signs it, and the page pushes the bytes
// it is given (lib/handover-finish.ts).
//
// THE KEYS THAT CAME BACK ARE KEPT BY THE TAB UNTIL THE HAND-OVER IS DONE, for
// ten minutes at most: the block as it came (public keys and their proofs)
// with the request's value. A tab that is loaded again before the
// hand-over went through (a reload, a browser that restores its tabs) is
// then on the same page with the same keys, where one press finishes it,
// and not back among the settings. Nothing in it can be used for anything
// but that: the node signs for these keys only under an admin's touch.
// They are kept no longer when the hand-over is done ([`forgetKeys`]), when
// the admin presses "Cancel" or signs out ([`forgetHandover`]), and ten
// minutes after they came back, wherever the page then is ([`forgetOld`]).
//
// THE PATH OF THIS PAGE THAT A RETURN COMES TO is its root, "/", with no
// query: the sign-in page returns nowhere else of this host. (This page's
// own places are in the fragment, which the return replaces: main.tsx reads
// the return before the router does and puts the router's place back.)
//
// Nothing here reads `window`: the page gives its storage, its clock and
// its random bytes (test/handover-return.test.mjs gives its own).
import { OneKeyTwice, type ReturnedBlock, parseReturnedBlock } from "./handover-block.ts";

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
export const COMPLETE_PATH = "/handover/complete";
export const FINISH_PATH = "/handover/finish";
/** The sign-in page, on the supervisor's host. */
export const SIGN_IN_PATH = "/sign-in.html";
/** How long a request may wait for its return. */
export const REQUEST_LASTS_MS = 10 * 60 * 1000;

/** What a link that this tab did not ask for is told. */
export const NOT_ASKED_HERE = "This link did not come from a request made on this page.";

/**
 * What a return of THIS tab's own request is told when its two keys are one key: it did come from a request made
 * here, and nothing was done with it.
 */
export const SAME_KEY_TWICE = "The passkey returned the same key twice, so nothing was handed over.";

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
const KEY = "x-admin.handover-request";
/** The keys that came back, until the hand-over is done. */
const BACK = "x-admin.handover-returned";
interface KeptBack {
    account: string;
    state: string;
    /** The block, as it came. */
    text: string;
    expires: number;
}

/** What the tab keeps of a request: nothing that can be used for anything but matching its return. */
interface Kept {
    account: string;
    state: string;
    /** When the request runs out (milliseconds since 1970). */
    expires: number;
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
}): string => {
    const state = base64url(how.random(new Uint8Array(32)));
    how.store.setItem(KEY, JSON.stringify({ account: how.account, state, expires: how.now + REQUEST_LASTS_MS } satisfies Kept));
    // (A new request: keys that came back for an earlier one are not finished any more.)
    how.store.removeItem(BACK);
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
    /** The keys this tab asked for: the block, as text and as read; and the request's own value. */
    | { is: "keys"; text: string; block: ReturnedBlock; state: string };

/** A request that was not started after all (the node refused it, the passkey was not touched): forgotten. */
export const forgetRequest = (store: Store) => void store.removeItem(KEY);

const kept = (store: Store): Kept | undefined => {
    try {
        const said: unknown = JSON.parse(store.getItem(KEY) ?? "null");
        if (typeof said !== "object" || said === null) return undefined;
        const { account, state, expires } = said as Partial<Kept>;
        if (typeof account !== "string" || typeof state !== "string" || state === "" || typeof expires !== "number") return undefined;
        return { account, state, expires };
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
    if (how.now > asked.expires || how.now < asked.expires - REQUEST_LASTS_MS) return refused;
    if (!keys) return refused;
    try {
        const block = parseReturnedBlock(keys, asked.account);
        how.store.setItem(BACK, JSON.stringify({ account: asked.account, state: asked.state, text: keys, expires: how.now + REQUEST_LASTS_MS } satisfies KeptBack));
        return { is: "keys", text: keys, block, state: asked.state };
    } catch (e) {
        // (This tab's own request, answered with one key for both: said as what it is.)
        if (e instanceof OneKeyTwice) return { is: "refused", words: SAME_KEY_TWICE };
        // (Not the block, or keys for another account than was asked for.)
        return refused;
    }
};

/** The page's own place a return comes to: a page of its own, with nothing else on it (pages/handover-page.tsx). */
export const PLACE_AFTER_RETURN = "#/handover";
export const HANDOVER_PLACE = "/handover";

/**
 * THE TAB LOADED AGAIN AT THE HAND-OVER'S PAGE before the hand-over was done: the keys that came back, as they were
 * taken, for ten minutes from then. Nothing at any other place of the page, after that time, or once the hand-over
 * is done ([`forgetKeys`]).
 */
export const keysTakenBefore = (how: { store: Store; now: number; fragment: string }): Returned => {
    if (how.fragment !== PLACE_AFTER_RETURN) return { is: "nothing" };
    try {
        const said: unknown = JSON.parse(how.store.getItem(BACK) ?? "null");
        if (typeof said !== "object" || said === null) return { is: "nothing" };
        const { account, state, text, expires } = said as Partial<KeptBack>;
        if (typeof account !== "string" || typeof state !== "string" || typeof text !== "string" || typeof expires !== "number") throw new Error("not what was kept");
        if (how.now > expires || how.now < expires - REQUEST_LASTS_MS) throw new Error("too old");
        return { is: "keys", text, block: parseReturnedBlock(text, account), state };
    } catch {
        how.store.removeItem(BACK);
        return { is: "nothing" };
    }
};
/** The hand-over is done: the keys that came back are kept no longer. */
export const forgetKeys = (store: Store) => void store.removeItem(BACK);

/** "Cancel", and sign-out: nothing of a hand-over is kept by the tab, neither a request nor keys that came back. */
export const forgetHandover = (store: Store) => {
    store.removeItem(KEY);
    store.removeItem(BACK);
};

/**
 * TEN MINUTES AFTER THEY CAME BACK the keys are kept no longer, wherever the page is: asked as the page is loaded
 * and while it is open (main.tsx). What is kept that cannot be read goes too.
 */
export const forgetOld = (store: Store, now: number) => {
    const text = store.getItem(BACK);
    if (text === null) return;
    try {
        const { expires } = JSON.parse(text) as Partial<KeptBack>;
        if (typeof expires === "number" && now <= expires && now >= expires - REQUEST_LASTS_MS) return;
    } catch {
        // (Not what this page keeps.)
    }
    store.removeItem(BACK);
};

/**
 * SIGN-OUT: the node's sign-out, and then, whether or not the node was reached, nothing of a hand-over is kept by
 * the tab (admin-login/gate.tsx).
 */
export const signOutForgetting = (signOut: () => Promise<void>, store: Store | undefined) => async (): Promise<void> => {
    try {
        await signOut();
    } finally {
        if (store) forgetHandover(store);
    }
};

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
    forgetOld(how.store, how.now);
    const returned = takeReturn({ store: how.store, now: how.now, fragment: how.location.hash });
    if (returned.is !== "nothing") how.history.replaceState(null, "", `${how.location.pathname}${how.location.search}${PLACE_AFTER_RETURN}`);
    // (Nothing in the address: the tab may be loaded again on the hand-over's page, with keys taken before.)
    else return keysTakenBefore({ store: how.store, now: how.now, fragment: how.location.hash });
    return returned;
};

// What the load found, for the page that shows it (configuration/producer-
// account.tsx): held in memory, shown once.
let found: Returned = { is: "nothing" };
export const setReturned = (returned: Returned) => void (found = returned);
export const returned = (): Returned => found;
/** The return has been shown and acted on, or put aside. */
export const forgetReturned = () => void (found = { is: "nothing" });
