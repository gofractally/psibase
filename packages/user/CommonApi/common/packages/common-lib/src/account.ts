// THE ACCOUNT, for the page of an app: who is signed in, signing in and up,
// switching, signing out, and being told when any of that changes
// (gofractally/psibase#2390). One module, so that no app carries its own
// copy of the sign-in round's details.
//
//     import { account } from "@psibase/common-lib";      // or "/common/account.js"
//
//     await account.ready;                  // the first answer
//     account.current                       // "alice" or null
//     account.accounts                      // ["alice", "bob"]: this app's, to switch among
//     account.on("change", (who) => draw(who));
//     button.onclick = () => account.signIn();
//
// WHAT THIS IS TRUSTED WITH: NOTHING. It runs in the app's page. It holds no
// key, no token and nothing secret, and it cannot change the session: there
// is no call here that does. It does three things only:
//   - it asks its OWN host who the session is for (`/common/whoami`: the
//     session is a cookie the page cannot read, so the node says);
//   - it talks to two frames by the messages they already answer: the
//     vault's (`/enter.html`, for the request a round needs) and the
//     supervisor's (`/signed-in.html`, a yes or no);
//   - it asks the supervisor's frame which accounts THIS app has been
//     entered as in this browser (`accounts`, below): names, for the
//     page's own list of accounts to switch to;
//   - it calls this app's client plugin, by the library's one path for it
//     (`account.call`), AS THE ACCOUNT IT REPORTED: see below;
//   - it asks the supervisor's frame to log THIS app out (`signOut`): the
//     frame does it for the app of this page's origin, and no address
//     logs anyone out (the sign-in page asks, at the one that used to);
//   - it navigates. Signing in, switching and connecting are
//     VISITS to the supervisor's sign-in page, not calls from this page:
//     the device's records, the user's token and the app's session cookie
//     are written there. That page brings the visitor back;
//   - for a switch among the accounts this app has been entered as, it
//     OPENS THE SUPERVISOR'S SWITCHING PAGE IN A WINDOW OF ITS OWN, on the
//     visitor's press, and this page stays as it is: that window asks the
//     visitor, makes the switch and says how it ended (a word and a name).
//     Where the browser opens no window, the same page is visited in this
//     one, as before.
//
// The app in every address is ALWAYS this page's own, read from this page's
// host: nothing here takes an app's name, so a page cannot build a round
// that signs the visitor in or out of another app.
//
// ONE ACCOUNT FROM THE SCREEN TO THE TRANSACTION. A page shows the account
// this module reported. Its app may meanwhile have been entered as another
// (a switch in another tab), and what the page then sent would be done by
// the other account under the first one's name on the screen. So
// `account.call` names the account this module last reported, fixed as the
// call is made, and the supervisor's frame makes the call only as that
// account: otherwise nothing is done, the call rejects with an
// `AccountChangedError` (the page can say "You are now signed in as ..."),
// and listeners are told of the change. A view that keeps the account it
// was drawn for names that one itself (`account.callAs`): a form opened as
// one account is then never sent as another, whatever this module has
// learnt since.
//
// THE ACCOUNTS TO SWITCH AMONG. `account.accounts` is the accounts this app
// has been entered as in this browser, and no others: never the accounts
// the browser knows (an app learns of an account by being entered as it).
// The supervisor's frame answers it for the app of this page's origin
// (`clientPlugin().accounts()`, the `accounts` request), from its own
// record of the accounts connected to the app or, in a browser that keeps
// a framed origin's storage apart (Safari), from the vault's frame under
// this app's pages. Where neither can say it is empty, and
// `account.switchTo()` with no name (the accounts, on the sign-in page) is
// the way to another account. A name in it is only a name: switching to it
// is `switchTo(name)`, a visit the visitor presses for.
//
// Nothing happens when this is imported in a page of its own. The node is
// asked at the first use of `current`, `ready` or `on`; the supervisor's
// frame at the first use of `accounts` or `call`.
//
// IN THE DOCK (a page framed by `home.<network>`; dock.ts says how that is
// known, and it is never by a message's word) two things differ:
//   - the dock's part starts as this is imported (it asks the network
//     nothing: it tells the dock the page's height, route and title);
//   - A ROUND IS NOT MADE BY THIS PAGE. Signing in, switching, managing and
//     signing out are visits to the supervisor's sign-in page, which is a
//     top-level page and refuses to be framed; a frame that went there
//     would show an empty box. The dock is asked instead (`dock.round`),
//     and makes the round at the top, where the person sees whose page
//     asks. This page still holds nothing and changes no session;
//   - THE ACCOUNT IS THE DOCK'S, and this app's own host is not asked
//     (2026-12-10: "being signed in to Home is enough for every app in the
//     dock"). `current` is who the dock said it is signed in as, from the
//     dock's own origin; `call` names that account, and the dock's one
//     supervisor makes the call only as it. Whether this app's host has a
//     session of its own, and for whom, changes nothing here: a page in
//     the dock asks its plugin, never its host as the user
//     (Supervisor/DOCK-APPS.md, 2). Before that day the page told the
//     dock who its own host said (`dock.session`) and the dock asked for
//     one round per app; nothing is told now.
//
// This file imports nothing of the library as it loads, so that a static
// page can have it without the rest (it is also served by itself, as
// `/common/account.js`). The one file it carries is `dock.ts`, which
// imports nothing either: what a page does differently inside the dock.

import { DOCK_APP, type DockRound, dock, returnToDock } from "./dock";

export { DOCK_APP, dock, type DockHello, withDockReturn, type Peer, type PeerMessage, type PeerErrorCode, type IceServers, PeerError, PEER_MAX_BYTES, ICE_SERVERS_PATH } from "./dock";
// The user's preferences, and an app's settings: for a page that carries this module and not the whole library (the dock).
export { type Appearance, type Scheme, type UserPreferences, keepPreferences, preferences } from "./preferences.ts";
export { type Settings, openSettings } from "./settings.ts";

/** The account the host's session is for; null: nobody; undefined: the node could not be asked. */
type Answer = string | null | undefined;

export type AccountListener = (account: string | null) => void;

/**
 * A call was not made: this app is not entered as the account the page
 * was shown (any more). Nothing was done.
 */
export class AccountChangedError extends Error {
    /** The account the call was made as: what the page was shown. null: nobody. */
    readonly expected: string | null;
    /** Who the node says is signed in now; null: nobody; undefined: it did not say. */
    readonly current: string | null | undefined;
    /** The refusal as it came (a `ClientPluginError`). */
    readonly cause: unknown;
    constructor(expected: string | null, current: string | null | undefined, cause?: unknown) {
        super(
            current === undefined || current === expected
                ? `This app is no longer open as ${expected ?? "a visitor"}. Nothing was done.`
                : current
                  ? `You are now signed in as ${current}. Nothing was done.`
                  : "You are no longer signed in. Nothing was done.",
        );
        this.name = "AccountChangedError";
        this.expected = expected;
        this.current = current;
        this.cause = cause;
    }
}

export interface AccountRound {
    /**
     * Where the visitor comes back to in this app. As it stands: the page
     * they are on, with its query and fragment.
     */
    path?: string;
}

export interface Account {
    /**
     * The account this app's host has a session as, or null: nobody, or not
     * known yet (`ready` says when it is). Only ever what the node answered
     * at `/common/whoami`.
     */
    readonly current: string | null;
    /**
     * The first answer: the account, null for nobody, or undefined when the
     * node could not be asked (`current` is then null, and nothing is
     * concluded from it). It never rejects.
     */
    readonly ready: Promise<string | null | undefined>;
    /**
     * The accounts this app has been entered as in this browser: what a
     * page lists to switch to (`switchTo(name)`). Only this app's, never
     * the browser's other accounts; `current` is among them when it is
     * known to the source. As last answered: empty until the supervisor's
     * frame has answered (it is asked when this is first read), and where
     * it cannot say. `change` listeners are told when the list becomes
     * known or changes, as when the account does, and may read it then.
     * A copy: changing it changes nothing.
     */
    readonly accounts: string[];
    /** Asks the node again, now. The answer as `ready` gives it. */
    refresh(): Promise<string | null | undefined>;
    /**
     * `fn` is called when the account becomes known, when it changes and
     * when it ends; and, for a page that reads `accounts`, when that list
     * becomes known or changes (with the account as it is). While somebody
     * listens, the node is asked again each time the page is shown again
     * (another tab may have changed it).
     */
    on(event: "change", fn: AccountListener): void;
    off(event: "change", fn: AccountListener): void;
    /** To the sign-in page's first screen: a name, then a passkey. */
    signIn(round?: AccountRound): Promise<void>;
    /** Signing up is the same page as signing in: a name that is free is a new account. */
    signUp(round?: AccountRound): Promise<void>;
    /**
     * Switches this app to `name`, one of the accounts it has been entered
     * as before. While the app is entered as an account and `name` is
     * another (one of `accounts`, where the page has read them), by the
     * supervisor's switching page, which
     * says what is happening and asks unless the visitor told it not to
     * for this app: in a window of its own, opened by the press, while
     * this page stays as it is (`change` listeners are told, nothing loads
     * again, and the promise resolves when that window has ended); or,
     * where the browser opens no window, by a visit that brings the
     * visitor back, in two page loads. Otherwise by
     * the sign-in page, which does it without asking again and shows its
     * accounts for any other name. Without a name: the accounts, to choose
     * one or make one (also where a visitor of an app signs in). To a
     * named account only on the visitor's own press.
     */
    switchTo(name?: string, round?: AccountRound): Promise<void>;
    /**
     * Leaves this app's account: the supervisor's frame under this page
     * ends the app's session, and the page goes to the app's first page,
     * as nobody. Where that frame cannot, by a visit to the sign-in page,
     * which asks first.
     */
    signOut(): Promise<void>;
    /** The accounts on this browser, their keys, recovery and security. */
    manage(round?: AccountRound): Promise<void>;
    /**
     * For a public app's page that somebody not signed in to it has opened:
     * if this browser is signed in to the network, the app is entered as
     * that account with no question, and the page loads again. Once per
     * tab. Nothing for a page that has a session, or a browser that is not
     * signed in.
     */
    enterQuietly(): void;
    /**
     * For a page of its own THAT THE NODE NAMES AN ACCOUNT FOR, where the
     * page has found that this device holds nothing to act as that account
     * here (its supervisor's frame says nobody is entered: a browser that
     * dropped what its framed pages had stored). If this browser is signed
     * in to the network, the tab goes through the sign-in page as
     * `enterQuietly` goes, in this page's place, and comes back: with what
     * the page lacked, or as it left where that would have taken a
     * question. ONCE IN A TAB FOR AN ACCOUNT: the round is noted with the
     * account before the page is left, and is not made again while the note
     * names that account (`returnedQuietlyAs`, `returnSettled`). True where
     * the tab is leaving; false where no round is made: the node names
     * nobody or did not say, the page is in a frame, the round was made
     * before, or the supervisor's page does not say that this browser is
     * signed in.
     */
    returnQuietly(round?: AccountRound): Promise<boolean>;
    /** The account the quiet return was last made for in this tab, while that is not settled; null: none. */
    returnedQuietlyAs(): string | null;
    /** The page acts as its account again: the note of the quiet return is let go, and a later one may be made. */
    returnSettled(): void;
    /**
     * One request of this app's client plugin (`clientPlugin().callAs`), made
     * AS `current` as it is when this is called and as nobody else: its
     * result, or a `ClientPluginError` thrown; or, when this app is not
     * entered as that account (any more), an `AccountChangedError`, with
     * nothing done and the listeners told. `service` is this page's own
     * app; a page calls no other.
     */
    call(service: string, method: string, args?: object): Promise<unknown>;
    /**
     * The same, AS `shown`: the account the view that makes the call was
     * drawn for (null: nobody). For a view that keeps what it was drawn
     * for by itself: `call` names `current` as it is at the call, which a
     * view that was drawn earlier and is behind does not show. The page
     * hands in the name its form or its screen was made with, and the call
     * is made as that account or not at all.
     */
    callAs(shown: string | null, service: string, method: string, args?: object): Promise<unknown>;
    /**
     * The addresses the rounds go to, for a link that must be a link (one
     * the visitor may open in another tab). A press goes by the calls
     * above, which carry what the round needs.
     */
    readonly links: {
        signIn(path?: string): string;
        switchTo(name?: string, path?: string): string;
        signOut(): string;
        manage(path?: string): string;
        /** The Profiles app's own page. */
        profile(): string;
        /**
         * The network's front page: the way back from any app. On the base system that is the
         * dock, the address `desktop()` gives; a network with a front page of its own names it here.
         */
        home(): string;
        /** The dock (`home`, gofractally/psibase#2444, an experiment): the account's desktop, on a network that has it. */
        desktop(): string;
    };
}

// ---------------------------------------------------------------------
// Addresses. THE ONE SPELLING of the sign-in page's: nothing else builds
// them.

/** The app this page belongs to, as its host names it. */
const thisApp = () => window.location.hostname.split(".")[0];

/** Another app's origin on this network. */
const originOf = (app: string) => {
    const host = window.location.host;
    return `${window.location.protocol}//${app}.${host.slice(host.indexOf(".") + 1)}`;
};

/** Where the visitor is in this app: what they come back to. */
const here = () =>
    `${window.location.pathname}${window.location.search}${window.location.hash}`;

/**
 * THE ONE PLACE an address of the sign-in page is made for something THE PERSON PRESSED: sign in, sign up,
 * switch account, sign out, keys and security (`links`, and every round that leaves by one of them). Each says
 * so, `asked=1`: the sign-in page never takes a press for a round a page started by itself, which it would send
 * straight back unasked for a minute after such a try (Supervisor sign-in/quiet.ts). The one round that is NOT a
 * press, the quiet entry, makes its own address (`enterIfSignedIn`) and says `quiet=1` instead.
 */
const signInPage = (params: Record<string, string>, path = here()) =>
    `${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ ...params, app: thisApp(), path, asked: "1" })}`;

/**
 * The supervisor's switching page, for a switch among the accounts this app
 * has been entered as (gofractally/psibase#2390):
 * `/switch.html?app=<this app>&account=<name>&path=<path>&n=<one-use value>`.
 * The address carries nothing but names: that page reads who the app is
 * entered as from the supervisor's own records, asks the visitor, and does
 * the switch itself; this page is handed nothing back. `n` makes each
 * address good once: shown again (a reload, Back), that page asks.
 */
const switchPage = (name: string, path = here(), n = oneUse(), popup = false) =>
    `${originOf("supervisor")}/switch.html?${new URLSearchParams({
        app: thisApp(),
        account: name,
        path,
        n,
        // Opened in a window of its own: that page then asks this one who it is (`byWindow`).
        ...(popup ? { popup: "1" } : {}),
    })}`;
const oneUse = () => Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, "0")).join("");

const links: Account["links"] = {
    // `/sign-in.html?app=<this app>&path=<path>`
    signIn: (path) => signInPage({}, path),
    // `/sign-in.html?step=account[&switch=<name>]&app=<this app>&path=<path>`
    switchTo: (name, path) =>
        signInPage(name ? { step: "account", switch: name } : { step: "account" }, path),
    // `/sign-in.html?step=account&intent=guest&app=<this app>&path=/`
    // The sign-in page ASKS there ("Log out of <app>?"): an address logs
    // nobody out by itself. Then to the app's FIRST page, not to where
    // they were: that page may be one a guest cannot see.
    signOut: () => signInPage({ step: "account", intent: "guest" }, "/"),
    // `/sign-in.html?step=manage&app=<this app>&path=<path>`
    manage: (path) => signInPage({ step: "manage" }, path),
    // `https://profiles.<root>/`: the Profiles app's own page
    profile: () => `${originOf("profiles")}/`,
    // `https://home.<root>/`: the network's front page, where the apps are
    // (gofractally/psibase#2438). THE ONE SPELLING of the way back: an app's
    // page that shows it takes it from here. ON THE BASE SYSTEM THE FRONT
    // PAGE AND THE DOCK ARE ONE: it has no other front page, and the
    // network's bare address leads to the dock as well (HttpServer's
    // `frontPageDefault`). The member stays apart from `desktop`, so that a
    // network with a front page of its own names it here.
    home: () => `${originOf(DOCK_APP)}/`,
    // `https://home.<root>/`: the dock, where the open apps are.
    desktop: () => `${originOf(DOCK_APP)}/`,
};

// ---------------------------------------------------------------------
// Who is signed in: what the node says, and nothing else.

const WHOAMI = "/common/whoami";

/**
 * A page that cannot wait for its scripts asks the question itself, in its
 * document, and leaves the answer on its way here (`window.__whoami`, the
 * promise of that `fetch`): the home page does (gofractally/psibase#2315).
 * It is taken only if it is the node's answer to this very question, which
 * a response says of itself (a response made by script has no address), and
 * only once.
 */
const askedAhead = (): Promise<Response> | undefined => {
    const held = window as Window & { __whoami?: unknown };
    const ahead = held.__whoami;
    held.__whoami = undefined;
    return ahead instanceof Promise ? (ahead as Promise<Response>) : undefined;
};

const whoami = async (ahead?: Promise<Response>): Promise<Answer> => {
    try {
        let reply = ahead ? await ahead.catch(() => undefined) : undefined;
        if (!(reply instanceof Response) || reply.url !== `${window.location.origin}${WHOAMI}`)
            reply = await fetch(WHOAMI, { cache: "no-store" });
        if (!reply.ok) return undefined;
        const body: unknown = await reply.json();
        if (typeof body !== "object" || body === null) return undefined;
        const said = (body as { account?: unknown }).account;
        if (typeof said === "string") return said || null;
        return said === null ? null : undefined;
    } catch {
        return undefined; // Not known: nothing is concluded.
    }
};

let known = false;
let current: string | null = null;
let first: Promise<Answer> | undefined;
let asking: Promise<Answer> | undefined;
let asked = 0;
const listeners = new Set<AccountListener>();

/** Tells the listeners who is signed in (now, or still). */
const tell = () => {
    for (const fn of [...listeners]) {
        try {
            fn(current);
        } catch (e) {
            console.error("account: a listener threw:", e);
        }
    }
};

/**
 * WHO THE PAGE IS FOR. On a page of its own: who its host's session is for (`whoami`). IN THE DOCK: the dock's
 * account, as the dock said it from its own origin (dock.ts hears nothing else), and this app's host is not asked:
 * the page acts through the dock's one supervisor as that account, whatever session the app's own host has or lacks.
 * Where the browser does not list the page's ancestors (Firefox) the host is asked meanwhile, so that a framed page
 * that turns out not to be in the dock waits for nothing more than the dock's silence.
 */
const who = async (ahead?: Promise<Response>): Promise<Answer> => {
    if (typeof window === "undefined" || window.top === window) return whoami(ahead);
    const fromHost = dock.framed ? undefined : whoami(ahead);
    return (await dock.ready) ? dock.account : (fromHost ?? whoami(ahead));
};

/** Whether this page is in the dock: known at once where the browser lists the page's ancestors, else when the dock has answered. */
const inDock = async (): Promise<boolean> => typeof window !== "undefined" && window.top !== window && (dock.framed || !!(await dock.ready));

/**
 * A round, where this page may make it: for a page of its own, NOW, in the visitor's press (nothing is waited for
 * first). In the dock, the dock is asked for it and this page stays.
 */
const round = (want: DockRound, make: () => Promise<void>): Promise<void> => {
    if (typeof window === "undefined" || window.top === window) return make();
    return inDock().then((yes) => (yes ? dock.round(want) : make()));
};

const take = (answer: Answer): Answer => {
    if (answer === undefined) return answer;
    const changed = !known || answer !== current;
    known = true;
    current = answer;
    // Somebody is signed in here: a later sign-out of this tab starts afresh.
    if (answer) forget(ENTERED_KEY);
    if (changed) {
        tell();
        // Another account: the app may have been entered as one it never was before.
        if (listed) void list();
    }
    return answer;
};

// ---------------------------------------------------------------------
// The accounts this app has been entered as in this browser: what the
// supervisor's frame answers, and nothing else. Asked when a page first
// reads `accounts` (a page that never does is not attached to the frame
// for it), and again when the account changes or the frame says the list
// may have.

let accounts: readonly string[] = [];
/** Whether a page has read `accounts`: only then is the frame asked. */
let listed = false;
let listing: Promise<void> | undefined;
let again = false;

const list = (): Promise<void> => {
    // One question at a time; one that comes while it is out is asked after it.
    if (listing) {
        again = true;
        return listing;
    }
    return (listing = (async () => {
        try {
            const { clientPlugin } = await import("./client-plugin");
            const plugin = clientPlugin();
            if (!listed) {
                listed = true;
                plugin.onSessionChanged(() => void list());
                plugin.onSession(() => void list());
            }
            const now = (await plugin.accounts()).filter((name) => typeof name === "string");
            if (now.length !== accounts.length || now.some((name, i) => name !== accounts[i])) {
                accounts = now;
                if (known) tell();
            }
        } catch {
            // No answer: the list is as it was.
        } finally {
            listing = undefined;
            if (again) {
                again = false;
                void list();
            }
        }
    })());
};

/** One question at a time: whoever asks while one is out gets its answer. */
const ask = (ahead?: Promise<Response>): Promise<Answer> =>
    (asking ??= who(ahead).then((answer) => {
        asking = undefined;
        asked = Date.now();
        return take(answer);
    }));

const start = (): Promise<Answer> => (first ??= ask(askedAhead()));

/** How soon the node is asked again for a page that is shown again. */
const ASK_AGAIN_MS = 30_000;
let watching = false;
/** While somebody listens: another tab may have signed in, switched or signed out meanwhile. */
const watch = () => {
    if (watching) return;
    watching = true;
    const shown = () => {
        if (!listeners.size || document.visibilityState !== "visible") return;
        if (Date.now() - asked < ASK_AGAIN_MS) return;
        void ask();
    };
    document.addEventListener("visibilitychange", shown);
    window.addEventListener("pageshow", shown);
};

// ---------------------------------------------------------------------
// THE REQUEST A SIGN-IN ROUND NEEDS, asked for before the visitor leaves.
//
// In a browser that keeps a framed origin's storage apart under each site,
// this app's pages get their keys sealed to a request of the vault's frame
// UNDER THIS APP'S PAGES (gofractally/psibase#2334, #2380). A visitor the
// node sends to the app's entering page has one from there. A round begun
// from the app's own page has none, and went to the entering page for one
// in its middle or at its end: two loads, or four. So, when the visitor
// presses (and never before: nothing is fetched for a visitor who has not
// asked), this does what the entering page does first: it holds the
// vault's frame (`/enter.html`), asks it to make ready (`enter/begin`), and
// carries the request to the sign-in page unread. The frame's contract is
// the entering page's: `v: 1`, an id of this page's, the vault's origin and
// the frame's own window only, one answer. The return is the entering
// page's too (the sign-in page posts there when it was opened with a
// request), so the other half is the node's as ever.
//
// NO ANSWER: the plain address, and the round as before. That is so when
// the frame does not answer in time, when it answers anything else, when
// the app's content policy does not let the vault be framed (said by the
// browser at once, and not waited for), and in a page that is itself
// framed (the vault's frame answers a top-level page only).
const REQUEST_WAIT_MS = 2500;

const enterRequest = (): Promise<string | undefined> =>
    new Promise((resolve) => {
        if (window.top !== window) {
            resolve(undefined);
            return;
        }
        const vault = originOf("vault");
        const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
        const frame = document.createElement("iframe");
        frame.hidden = true;
        frame.title = "";
        frame.setAttribute("aria-hidden", "true");
        let over = false;
        const end = (request?: string) => {
            if (over) return;
            over = true;
            clearTimeout(timer);
            window.removeEventListener("message", heard);
            document.removeEventListener("securitypolicyviolation", refused);
            // (What the frame made is kept in the vault's storage, not in the frame: a page that
            // stays, and asks again later, does not gather frames.)
            frame.remove();
            resolve(request);
        };
        const heard = (event: MessageEvent) => {
            if (event.origin !== vault || event.source !== frame.contentWindow) return;
            const answer = event.data as { v?: unknown; id?: unknown; type?: unknown; request?: unknown } | null;
            if (!answer || answer.v !== 1 || answer.id !== id) return;
            end(
                answer.type === "enter/begun" && typeof answer.request === "string" && /^[A-Za-z0-9._~-]{1,512}$/.test(answer.request)
                    ? answer.request
                    : undefined,
            );
        };
        // This page's policy does not let the vault be framed: no frame, so no answer to wait for.
        const refused = (event: SecurityPolicyViolationEvent) => {
            if (event.effectiveDirective === "frame-src" && event.blockedURI.startsWith(vault)) end();
        };
        window.addEventListener("message", heard);
        document.addEventListener("securitypolicyviolation", refused);
        // (A press is not kept waiting for a frame that does not come.)
        const timer = setTimeout(() => end(), REQUEST_WAIT_MS);
        frame.addEventListener(
            "load",
            () => {
                if (!over) frame.contentWindow?.postMessage({ v: 1, id, type: "enter/begin" }, vault);
            },
            { once: true },
        );
        frame.src = `${vault}/enter.html`;
        document.body.append(frame);
    });

// ---------------------------------------------------------------------
// Leaving for a round.

/** The round the visitor pressed for, while it is on its way. */
let pressed: Promise<void> | undefined;
let restored = false;
/** The vault's frame keeps ONE request for this app: they are asked for one after another, and the last made is the one carried. */
let requests: Promise<string | undefined> = Promise.resolve(undefined);
const requestInTurn = () => (requests = requests.then(enterRequest));

/**
 * Leaves this page for `address`, with the request first where `request`
 * says so.
 *
 * One round at a time: a second press while the first is on its way is
 * that same round. A round nobody pressed for (`quiet`) gives way to one
 * somebody did. A page the browser brings back as it was (Back) may leave
 * again.
 */
const leave = (address: string, how: { request: boolean; quiet?: boolean }): Promise<void> => {
    if (!restored) {
        restored = true;
        window.addEventListener("pageshow", (event) => {
            if (event.persisted) pressed = undefined;
        });
    }
    const go = async () => {
        const request = how.request ? await requestInTurn() : undefined;
        if (how.quiet && pressed) return;
        const to = request ? `${address}&${new URLSearchParams({ enter: request })}` : address;
        // (A quiet round takes this page's place: nothing of it is left in the tab's history.)
        if (how.quiet) window.location.replace(to);
        else window.location.assign(to);
    };
    return how.quiet ? go() : (pressed ??= go());
};

// ---------------------------------------------------------------------
// A SWITCH IN A WINDOW OF ITS OWN (gofractally/psibase#2390): this page
// does not unload.
//
// A browser opens a window for a page only while the visitor's press is
// being handled, so `window.open` is called in the press itself, with
// nothing waited for before it. What the press needs to know is therefore
// what the page KNOWS ALREADY: that the app is entered as an account (the
// node's answer, which any page that shows who is signed in has), and, if
// the page has read `accounts`, that the name is one of them. A page that
// lists the app's accounts from somewhere else (the shared menu of a page
// on the legacy supervisor does, and is not given a second frame for it)
// has not read them here: the window is opened for the name it gives, and
// the switching page, which trusts no list of a page's anyway, checks it
// against the supervisor's own record and hands the switch back if the
// app was never entered as that account. A page that does not know yet
// who is signed in goes by a visit, as before.
//
// THE VAULT'S REQUEST IS NOT MADE BEFORE THE PRESS, though it could be,
// and was at first. The vault's frames keep ONE pending request for an
// app's pages, and a newer one takes its place: another tab of the app
// makes one, and so does the vault's signing frame whenever it has to
// answer "no key". A request made when the page loaded was, often enough,
// no longer the pending one when the visitor pressed, and the statement
// that answered it was then (rightly) not believed. So it is made when the
// window, loaded, says hello: a moment before it is used. The window does
// not wait on it to show its question or to say what it is doing, so
// nothing is seen of the time it takes.
//
// The window's address carries names and a one-use value. When the
// switching page says hello, this page answers at once, and only the very
// window it opened, only when the message's origin is the supervisor's,
// and to the supervisor's origin only: that answer is how the switching
// page learns, from the browser, which page opened it. The request follows
// in a message of its own when the vault's frame has made it. The outcome
// comes back the same way (`switched`, `stayed`, or `fallback`: the
// switching page could not vouch for the switch from a window, and the
// round is made in this one), and the node is asked who is signed in
// either way: a window the visitor closed changed nothing, and the answer
// says so.
//
// NO WINDOW (the browser blocked it, or has none to give: an embedded
// browser): `window.open` answers nothing or throws, at once, and the
// switch goes by a visit in this window, as before.

/** Whether this page knows enough, now, to switch to `name` in a window of its own. */
const couldSwitch = (name: string) => known && !!current && name !== current && (!listed || accounts.includes(name)) && window.top === window;

/** How often a window that was opened is looked at, to see that the visitor closed it. */
const CLOSED_MS = 300;

/**
 * Opens the switching page for `name` in a window of its own, NOW (called
 * in the visitor's press, before anything is waited for). Nothing if the
 * browser gave no window: the caller then goes by a visit. Otherwise the
 * round, which ends when the window says how it ended or is closed.
 */
const byWindow = (name: string, path?: string): Promise<void> | undefined => {
    const supervisor = originOf("supervisor");
    const n = oneUse();
    let opened: Window | null = null;
    try {
        opened = window.open(switchPage(name, path, n, true), "_blank", "popup,width=480,height=640");
    } catch {
        opened = null;
    }
    if (!opened) return undefined;
    // (This page's word to the supervisor's frame that it asked for this switch: `askedToSwitch`. Not waited for:
    // the window looks for the frame's note for a moment, and asks the visitor if none comes.)
    void askedToSwitch(name, n);
    const popup = opened;
    return new Promise<void>((resolve) => {
        let greeted = false;
        let over = false;
        const end = (outcome: string) => {
            if (over) return;
            over = true;
            clearInterval(watch);
            window.removeEventListener("message", heard);
            pressed = undefined;
            // To the round in this window, from the start, with a request of its own.
            if (outcome === "fallback") return resolve(leave(links.switchTo(name, path), { request: true }));
            // Switched, stayed or closed: the node says who is signed in (asked afresh, not an answer that was already on its way).
            void (asking ?? Promise.resolve()).then(() => ask()).then(() => resolve());
        };
        const heard = (event: MessageEvent) => {
            if (event.origin !== supervisor || event.source !== popup) return;
            const said = event.data as { type?: unknown; v?: unknown; n?: unknown; outcome?: unknown } | null;
            if (!said || said.v !== 1 || said.n !== n) return;
            if (said.type === "psibase/switch-hello") {
                // Once: who this page is, at once; then the vault's request, made now.
                if (greeted) return;
                greeted = true;
                const post = (message: object) => {
                    try {
                        popup.postMessage({ v: 1, n, ...message }, supervisor);
                    } catch {
                        // The window is gone.
                    }
                };
                post({ type: "psibase/switch-opener" });
                void requestInTurn().then((made) => post({ type: "psibase/switch-request", request: made ?? null }));
            } else if (said.type === "psibase/switch-outcome" && typeof said.outcome === "string") end(said.outcome);
        };
        window.addEventListener("message", heard);
        // Closed: by the visitor, or by itself a moment before its last word arrives here, which is waited for once more.
        let closed = false;
        const watch = setInterval(() => {
            if (!popup.closed) return;
            if (closed) end("closed");
            closed = true;
        }, CLOSED_MS);
    });
};

// ---------------------------------------------------------------------
// The quiet check. Someone signed in on this browser who has no session at
// this app yet (they signed in at another app and came by the network's
// name) is not a stranger. The supervisor's origin knows whether this
// browser is signed in; a small page of it, framed unseen, says yes or no
// (never who). On a yes the browser goes through the sign-in page, which
// enters this app as that account with no prompt and comes back. Tried once
// per tab, so a browser that cannot be entered stays on the page it has;
// and not at all in a tab the visitor signed out in.

const ENTERED_KEY = "psibase.account.entered-quietly.v1";
const SIGNED_IN_WAIT_MS = 10_000;

const forget = (key: string) => {
    try {
        window.sessionStorage.removeItem(key);
    } catch {
        // Nothing was kept.
    }
};

/**
 * THE APP ITSELF ASKS FOR A SWITCH: said to the supervisor's frame under this page, which knows which app's page
 * asks (it reads this page's origin) and notes the switch for the switching page. "Don't ask again" for this app
 * is honoured there only for a switch so noted: the switching page's address, which any page of any site can
 * write, is not this app asking. Resolves when the frame has answered, or after a moment if it does not.
 */
const SWITCH_INTENT_WAIT_MS = 2000;
const askedToSwitch = async (name: string, n: string): Promise<boolean> => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
        const { clientPlugin } = await import("./client-plugin");
        return await Promise.race([clientPlugin().switchIntent(name, n), new Promise<boolean>((resolve) => (timer = setTimeout(() => resolve(false), SWITCH_INTENT_WAIT_MS)))]);
    } catch {
        return false;
    } finally {
        clearTimeout(timer);
    }
};

/** How long the supervisor's frame is given to log this app out before the sign-in page is visited for it. */
const SIGN_OUT_WAIT_MS = 20_000;
let signingOut: Promise<void> | undefined;

/**
 * The supervisor's small page, framed unseen, is asked whether this browser
 * is signed in. `said`: its answer, as that is heard. When its time is over
 * it is taken to have said no (after an answer too: a no then changes
 * nothing for whoever heard the answer).
 */
const askSignedIn = (said: (yes: boolean) => void) => {
    const supervisor = originOf("supervisor");
    const frame = document.createElement("iframe");
    frame.hidden = true;
    frame.title = "";
    frame.setAttribute("aria-hidden", "true");
    const done = (yes: boolean) => {
        window.removeEventListener("message", heard);
        frame.remove();
        said(yes);
    };
    const heard = (event: MessageEvent) => {
        if (
            event.origin !== supervisor ||
            event.source !== frame.contentWindow ||
            event.data?.type !== "PSIBASE_SIGNED_IN"
        )
            return;
        done(event.data.signedIn === true);
    };
    window.addEventListener("message", heard);
    setTimeout(() => done(false), SIGNED_IN_WAIT_MS);
    frame.src = `${supervisor}/signed-in.html`;
    document.body.append(frame);
};

/**
 * The sign-in page's address for a round nobody pressed for (`quiet=1`):
 * this browser is signed in, and if the round would take a question the
 * visitor is sent back to this page instead.
 */
const quietPage = (path = window.location.pathname + window.location.search) =>
    `${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ app: thisApp(), path, quiet: "1" })}`;

const enterIfSignedIn = () => {
    try {
        if (window.sessionStorage.getItem(ENTERED_KEY)) return;
    } catch {
        return; // Nowhere to note that it was tried: not tried.
    }
    askSignedIn((yes) => {
        if (!yes) return;
        window.sessionStorage.setItem(ENTERED_KEY, "1");
        // (With the request, as a press has it: this browser is signed in.
        // Nobody asked to be signed in: if it takes a question, the visitor
        // is sent back to this page instead (`quiet`).)
        void leave(quietPage(), { request: true, quiet: true });
    });
};

// ---------------------------------------------------------------------
// The quiet return. The node names an account for this page, and the page
// has found that this device holds nothing to act as it here: a browser
// that keeps a framed page's storage apart dropped what the frames under
// this page had stored (Safari does when it ends), while the session's
// cookie and the supervisor's and the vault's own pages' storage stayed.
// What is missing is given by the same round a sign-in ends with, so the
// tab makes that round by itself: the quiet one, which asks nothing and
// comes straight back where a question would be needed.
//
// ITS OWN NOTE, NAMING THE ACCOUNT. The quiet entry's note (`ENTERED_KEY`)
// is let go whenever the node names an account (`take`), and this round is
// made exactly while it does: under that note every return to the page
// would start the round again. This one is kept until the page says it is
// settled (`returnSettled`: it acts as the account again), and holds back
// only a round for the account it names.

const RETURNED_KEY = "psibase.account.returned-quietly.v1";

const returnedAs = (): string | null => {
    try {
        return window.sessionStorage.getItem(RETURNED_KEY) || null;
    } catch {
        return null;
    }
};

const returnIfSignedIn = async (to?: AccountRound): Promise<boolean> => {
    // (A page of its own only: a round is made at the top of a tab, and in the dock it is the dock's.)
    if (typeof window === "undefined" || window.top !== window) return false;
    const now = known ? current : await start();
    if (!now) return false;
    try {
        if (window.sessionStorage.getItem(RETURNED_KEY) === now) return false;
    } catch {
        return false; // Nowhere to note that it was tried: not tried.
    }
    if (!(await new Promise<boolean>(askSignedIn))) return false;
    try {
        // (Noted before the page is left: the page that comes back reads it.)
        window.sessionStorage.setItem(RETURNED_KEY, now);
    } catch {
        return false;
    }
    await leave(quietPage(to?.path), { request: true, quiet: true });
    return true;
};

/**
 * One request of this app's client plugin, made as `expected` and as nobody
 * else (`account.call`, `account.callAs`).
 */
const callAs = async (expected: string | null, service: string, method: string, args?: object): Promise<unknown> => {
    if (service !== thisApp())
        throw new Error(`A page calls its own app's client plugin (${thisApp()}), not ${service}'s.`);
    // The one path the library has for it; asked for only now, so that
    // a page that never calls loads none of it.
    const { clientPlugin } = await import("./client-plugin");
    try {
        return await clientPlugin().callAs(expected, method, args ?? {});
    } catch (e) {
        // Refused for the account's sake: by the supervisor's frame
        // (the host the page is attached to runs as somebody else), by
        // the session ending under the call, or by the supervisor when
        // the transaction was to be signed (the app is no longer
        // entered as its user). The node is asked who it is now, which
        // tells the listeners, and the page is given an error it can
        // show. Anything else is the call's own failure, as it came.
        const failure = e as { code?: unknown; message?: unknown } | null;
        const refused = failure?.code === "another-account";
        const maybe = failure?.code === "session-ended" || /\bnot-signed-in\b/.test(String(failure?.message ?? ""));
        if (!refused && !maybe) throw e;
        const now = await ask();
        if (refused || (now !== undefined && now !== expected)) throw new AccountChangedError(expected, now, e);
        throw e;
    }
};

// ---------------------------------------------------------------------

export const account: Account = {
    get current() {
        void start();
        return current;
    },
    get ready() {
        return start();
    },
    get accounts() {
        if (!listed && !listing) void list();
        return [...accounts];
    },
    refresh: () => (first ? ask() : start()),
    on(event, fn) {
        if (event !== "change") return;
        listeners.add(fn);
        watch();
        // (Known already: said now, as it would have been.)
        if (known) {
            const now = current;
            queueMicrotask(() => {
                if (listeners.has(fn) && current === now) fn(now);
            });
        } else void start();
    },
    off(event, fn) {
        if (event === "change") listeners.delete(fn);
    },
    signIn: (to) => round("sign-in", () => leave(links.signIn(to?.path), { request: true })),
    signUp: (to) => round("sign-in", () => leave(links.signIn(to?.path), { request: true })),
    switchTo: (name, to) => round("switch", () => switchHere(name, to)),
    signOut: () => round("sign-out", signOutHere),
    manage: (to) => round("manage", () => leave(links.manage(to?.path), { request: false })),
    enterQuietly: () =>
        void start().then(async (answer) => {
            // Only for a page the node says nobody is signed in to, and never in the dock (the account there is the dock's).
            if (answer === null && !(await inDock())) enterIfSignedIn();
        }),
    returnQuietly: (to) => returnIfSignedIn(to),
    returnedQuietlyAs: () => returnedAs(),
    returnSettled: () => forget(RETURNED_KEY),
    call: async (service, method, args) => {
        // WHOM THE PAGE WAS SHOWN, fixed now, before anything is waited
        // for: what this module last reported. (Nothing reported yet: the
        // first answer, which is what the page is about to be shown.)
        let expected: string | null;
        if (known) expected = current;
        else {
            const answer = await start();
            if (answer === undefined) throw new Error("The node did not say who is signed in. Nothing was done.");
            expected = answer;
        }
        return callAs(expected, service, method, args);
    },
    callAs: (shown, service, method, args) => callAs(shown, service, method, args),
    links,
};

const switchHere: Account["switchTo"] = (name, to) => {
    // A switch needs a click (the owner's rule, 2026-11-30: "a switch
    // requires a click... still gameable, but better than nothing").
    // This is the gameable kind: the page's own library refuses to
    // switch unless the browser says the user has just acted on this
    // page. An app that wants to cheat can go to the sign-in page's
    // address itself; nothing on that side can tell a click from a
    // script, since the sign-in page is reached by a navigation. A
    // browser that does not report activation is taken at its word.
    const activation = (navigator as Navigator & { userActivation?: { isActive: boolean } }).userActivation;
    if (name && activation && !activation.isActive)
        return Promise.reject(new Error("An account is switched by its user, with a click."));
    if (!name) return leave(links.switchTo(undefined, to?.path), { request: true });
    // IN A WINDOW OF ITS OWN, and this page stays: when it is known as
    // the visitor presses that this app is entered as another account
    // (and, where the accounts have been read, that `name` is one of
    // them), the supervisor's switching page is opened now, in this
    // press (`byWindow`). No window, or that not known yet: as follows.
    if (pressed) return pressed;
    if (couldSwitch(name)) {
        const inWindow = byWindow(name, to?.path);
        if (inWindow) return (pressed = inWindow);
    }
    // BY A VISIT, IN TWO LOADS, where nothing has to be fetched: this app is
    // entered as an account now, and `name` is another of the accounts
    // it has been entered as (`accounts`: the supervisor's frame is
    // asked now if no page has read the list yet). The supervisor's
    // switching page does it. In every other case the sign-in page's
    // round, which that page also falls back to by itself. The request
    // goes with both: where a framed origin's storage is kept apart,
    // the switch ends at this app's entering page, which needs it.
    // (One round at a time, as `leave` has it: a second press while
    // this one finds out is this one.)
    return (pressed ??= (async () => {
        const now = known ? current : await start();
        if (now && name !== now && !listed) await list();
        const toSwitchPage = !!now && name !== now && accounts.includes(name);
        const n = oneUse();
        // (Said to the supervisor's frame first: the switching page skips its question only for a switch this
        // page asked that frame for. No answer in time: the visit is made all the same, and the page asks.)
        if (toSwitchPage) await askedToSwitch(name, n);
        const address = toSwitchPage ? switchPage(name, to?.path, n) : links.switchTo(name, to?.path);
        pressed = undefined;
        return leave(address, { request: true });
    })());
};

const signOutHere = (): Promise<void> => {
    // The visitor asked to be signed out here: this tab is not then
    // entered by itself again (`enterQuietly`).
    try {
        window.sessionStorage.setItem(ENTERED_KEY, "1");
    } catch {
        // Not kept.
    }
    // BY THE SUPERVISOR'S FRAME UNDER THIS PAGE, which knows which
    // app's page asks (it reads this page's origin), with no visit:
    // an ADDRESS that logs out is any site's to send a visitor to, so
    // the sign-in page only asks at it. Done: to this app's FIRST
    // page, not to where they were (that page may be one a guest
    // cannot see). Not done (a frame that does not answer it, or could
    // not, or took too long): the sign-in page, which asks the visitor
    // and does it on their press. One at a time, as `leave` has it.
    return (signingOut ??= (async () => {
        let done = false;
        let timer: ReturnType<typeof setTimeout> | undefined;
        try {
            const { clientPlugin } = await import("./client-plugin");
            done = await Promise.race([clientPlugin().signOut(), new Promise<boolean>((resolve) => (timer = setTimeout(() => resolve(false), SIGN_OUT_WAIT_MS)))]);
        } catch {
            done = false;
        } finally {
            clearTimeout(timer);
        }
        signingOut = undefined;
        if (!done) return leave(links.signOut(), { request: false });
        window.location.assign("/");
        // (As `leave`: nothing more happens on this page.)
        return new Promise<void>(() => undefined);
    })());
};

// In a frame, the dock's part: started as this is imported (it asks the network nothing). And the way back to the
// dock for a page the dock sent through the sign-in page (dock.ts `returnToDock`).
if (typeof window !== "undefined") {
    if (window.top !== window) void dock.ready;
    else returnToDock();
}
