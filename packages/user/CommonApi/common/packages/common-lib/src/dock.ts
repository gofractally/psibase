// AN APP'S PAGE INSIDE THE DOCK (gofractally/psibase#2444). What a builder
// of an app's page needs is in packages/user/Supervisor/DOCK-APPS.md.
//
// The dock is one top-level page of the network's own (`home.<network>`,
// packages/user/Home) that shows the account, the apps and, one day, every
// approval, and runs each app's page in a frame beside itself. This file is
// what an app's page does differently there, in one place so that every
// app has it:
//   (a) it tells the dock its height, its route and its title, and takes a
//       route from the dock;
//   (b) it hides the chrome the dock now provides (anything the page marks
//       `data-dock-hide`: its own account menu, its link home);
//   (c) it never navigates the top window, and what would have left the
//       page is asked of the dock instead: a round of signing in, a link to
//       another app (the dock shows that app), a link that opens a tab of
//       its own (the dock opens it: for a place of one of the network's
//       apps, this app's included, the tab is at the dock's own address
//       for that place, never at the app's own).
//
// WHEN A PAGE IS "IN THE DOCK", AND WHY A HOSTILE PARENT CANNOT MAKE IT SO.
// Never because a message said so. Two things decide, both the browser's:
//   1. THE NODE SAID WHO MAY FRAME THIS PAGE. An app that runs in the dock
//      is served with `frame-ancestors 'self' home.<network>` (its site's
//      content policy, set on chain). The browser then refuses to draw the
//      page under any other parent: a page of another site that frames it
//      gets an empty box, and this script does not run at all.
//   2. THE BROWSER SAID WHO IS ABOVE. Where it lists the page's ancestors
//      (`location.ancestorOrigins`: Chromium, Safari), the page is in the
//      dock only if that list is exactly the dock's origin, once or twice:
//      one ancestor, the top-level page, at `home.<network>`; or two, where
//      the page's parent is a frame of the dock's own origin under that
//      top-level page. Where it does not
//      (Firefox), the page is in the dock when the dock's word for this
//      load (below) arrives from its parent's window whose origin, as the
//      browser reports it, is the dock's.
// A parent that is not the dock therefore fails twice: the browser does
// not draw the page under it (1), and nothing it sends is from the dock's
// origin (2). An app that sets a looser `frame-ancestors` for itself still
// gets (2). The content of a message never changes the mode; it carries
// only what the dock shows (a route to go to) and who the dock is signed
// in as (a name: the ONE account for every app's page there, which the
// account module reports as the page's own and names in every call).
//
// WHAT THE PAGE TELLS THE DOCK is addressed to the dock's origin only (the
// browser delivers it to no other), and is what the page shows anyway: how
// tall it is, where in the app it is, its title. Nothing of the session.
//
// THE WORD OF THIS LOAD. The dock makes each app's frame, but it cannot see
// which document is in it: a page can load another address in its own
// frame. So for each load THE DOCK STARTS (the frame's first address, and
// each page it loads there at the app's asking) it makes a fresh random
// word, and hands it to the document of that load only, as
// `{ dock: 1, type: "word", word }` addressed to the app's origin (the
// browser hands it to no document of another origin). THE PAGE'S HELLO
// CARRIES THE WORD BACK, WITH THE PATH THE DOCUMENT LOADED WITH:
// `{ dock: 1, type: "hello", word, path }`, path being pathname, query and
// fragment as they were when this file was first read (a page that tidies
// its own address as it starts, with `history.replaceState`, is still the
// page the dock loaded, and says the address the dock knows). The dock takes as the app's
// greeting only a hello from the frame's window, at the app's origin, with
// the word of the load it started and the path it loaded. A page therefore
// SAYS NO HELLO OF ITS OWN: one without the word could not be told from a
// hello of the document that was there before.
// AS IT STARTS, in a frame, the library asks for the word once
// (`{ dock: 1, type: "ask-word" }`), so that the page is greeted when its
// script runs and not when its last picture has arrived; the dock also
// posts the word at the frame's load. Whichever arrives first is answered,
// with ONE hello: a document is one load, and any word after the first is
// not answered. A document the frame loaded by itself is given no word by
// the dock, asked or not, and is never greeted.
//
// WHO LOADS A PAGE IN THE FRAME: THE DOCK. A framed page does not load
// another address in its frame by itself. Where it would (a route the dock
// names on a page that does not move within itself, a press on a plain
// link to another page of the app, `dock.go`), it asks the dock:
// `{ dock: 1, type: "go", path }`, and the dock loads that path of the
// app in the frame, or answers `{ dock: 1, type: "refused", path, why }`,
// which the page shows in words (`refusedSentence`).
//
// This file imports only preferences.ts (the user's preferences, which import
// nothing), so that the account module (`account.ts`, also served by itself)
// can carry it.
import { type Scheme, type UserPreferences, dockSaidPreferences, preferences, readPreferences, startPreferences } from "./preferences.ts";

/** The dock's account. ONE NAME, said here only for every page (the node's side: Sites.cpp's and the apps' content policies). */
export const DOCK_APP = "home";

/** What goes between an app's page and the dock: every message is `{ dock: 1, type, ... }`. */
export const DOCK_PROTOCOL = 1;

/** What the dock said when the page said hello. */
export interface DockHello {
    /** Who the dock is signed in as: a name, or null. The page's own session is its host's to say. */
    account: string | null;
    /**
     * The dock holds the one supervisor frame for every app, and this page's requests of its client plugin go
     * to the dock instead of a frame of its own (client-plugin.ts). True whenever somebody is signed in there.
     */
    supervisor: boolean;
    /** The preferences of the dock's account (preferences.ts), which this page has taken. A dock from before 2026-12-10 says none. */
    preferences?: UserPreferences;
    /** The scheme those come to on this device. */
    scheme?: DockScheme;
    /** What this dock carries to the supervisor's frame for a page beside calls (client-plugin.ts): `seal`. A dock from before says none. */
    carries?: string[];
    /** Whether the dock is showing this page to the person as it answers (`dock.visible`, below). */
    shown?: boolean;
}

/** (The name this had while the dock had one look; it is `Scheme` of preferences.ts.) */
export type DockScheme = Scheme;

/** Why the dock did not load a page in the frame (`refused`), as the dock names it. */
export type DockRefusedWhy = "bad-path" | "not-your-slot" | "keys-slot" | "approval-open" | "busy";

const REFUSED: Record<DockRefusedWhy, string> = {
    "bad-path": "That address is not a page of this app, so it was not opened.",
    "not-your-slot": "This page is not the one shown for this app here, so it cannot open another page.",
    "keys-slot": "Account & keys stays on its own page. Nothing else is opened in its place.",
    "approval-open": "A request is waiting for your answer. Answer it or close it, then try again.",
    busy: "Another page is still being opened here. Try again in a moment.",
};
const REFUSED_OTHER = "That page was not opened here.";

/** The dock's refusal in a sentence a person can read. A reason this library does not know: the general sentence. */
export const refusedSentence = (why: unknown): string => (typeof why === "string" && Object.prototype.hasOwnProperty.call(REFUSED, why) ? REFUSED[why as DockRefusedWhy] : REFUSED_OTHER);

/** The dock did not load `path` in this page's frame. `message` is the sentence; `why` is the dock's own name for the reason. */
export class DockRefused extends Error {
    readonly why: string;
    readonly path: string;
    constructor(path: string, why: unknown) {
        super(refusedSentence(why));
        this.name = "DockRefused";
        this.why = typeof why === "string" ? why.slice(0, 40) : "refused";
        this.path = path;
    }
}

const ENROLL_WHYS = ["not-sign-up-app", "no-sign-up-app", "signed-in", "not-in-front", "bad-name", "bad-request", "bad-resume", "busy", "not-read", "no-enrollment", "bad-method", "bad-data"] as const;
/** Why the dock refused `dock.enroll`, `dock.enrollment` or `dock.activate`, as the dock names it. */
export type DockEnrollWhy = (typeof ENROLL_WHYS)[number];
const ENROLL_REFUSED = "Home did not take this request.";
const ENROLL_UNREAD = "Home's answer could not be read.";

/**
 * The dock refused `dock.enroll`, `dock.enrollment` or `dock.activate`. `message` is the dock's own sentence, for the
 * person (this library's general one where the dock gave none); `why` is the dock's name for the reason, or "refused"
 * for a reason this library does not know.
 */
export class DockEnrollRefused extends Error {
    readonly why: DockEnrollWhy | "refused";
    constructor(why: unknown, words: unknown) {
        super(typeof words === "string" && words ? words.slice(0, 300) : ENROLL_REFUSED);
        this.name = "DockEnrollRefused";
        this.why = ENROLL_WHYS.includes(why as DockEnrollWhy) ? (why as DockEnrollWhy) : "refused";
    }
}

const ENROLL_CAUSES = ["taken", "held", "not-read", "no-secret", "not-made", "kept-apart", "other-keys"] as const;
/**
 * Why a round ended, as the dock names it (`DockEnrollment`'s `cause`). `other-keys`:
 * a vault was made, and the chain holds a record of the name's keys that is not that vault's two, each the first of
 * its kind. NOT A REFUSAL'S `why`: `not-read` and `not-made` name refusals too (`DockEnrollWhy`; a refused
 * `submitSigned`), and stand for other things there. A CAUSE THIS LIBRARY DOES NOT KNOW REACHES THE APP AS `not-made`,
 * with the dock's own words (`dock.enrollment`). `kept-apart` IS ALSO GIVEN WHERE THE SIGN-IN PAGE NEVER CAME TO TAKE
 * THE REQUEST and no page of its origin has left its mark in this browser yet, with nothing kept apart: an app adds
 * no advice of its own by it.
 */
export type DockEnrollCause = (typeof ENROLL_CAUSES)[number];

/**
 * WHAT BECAME OF A NEW ACCOUNT'S ROUND (`dock.enrollment`). `none`: no round of this app is open in this tab.
 * `made`: a passkey, a vault and the keys exist for `name`, and no first transaction of the new account is under way
 * (`dock.activate`): none was begun, or the one that was begun was not applied. WITH `words`: one was not applied,
 * and `words` say so, for the person. The dock gives them with ONE answer (with a later one too only where the tab's
 * store did not take the write that lets them go). `sent`: the first transaction was begun, and the chain's record
 * of the name does not hold the two keys. `active`: it holds them. `cancelled`: this round ended and gives the app no
 * account to finish. In nearly every end no vault was made; the ends where one was are in DOCK-APPS.md, section 16;
 * `cause` names why, for the app, and `words` say it, for the person; said once, and `none` after it. `request`: the
 * bytes this app gave `dock.enroll`. `owner`, `active`: the new account's two PUBLIC keys, each as the chain holds a
 * key (`SubjectPublicKeyInfo` bytes). No other key reaches the app.
 */
export type DockEnrollment =
    | { state: "none" }
    | { state: "made"; name: string; request: Uint8Array; owner: Uint8Array; active: Uint8Array; words?: string }
    | { state: "sent" | "active"; name: string; request: Uint8Array; owner: Uint8Array; active: Uint8Array }
    | { state: "cancelled"; name: string; request: Uint8Array; cause: DockEnrollCause; words: string };

/** A round of the account's that an app's page cannot make inside a frame: the dock makes it, at the top. */
export type DockRound = "sign-in" | "switch" | "manage" | "sign-out";

const here = () => `${window.location.pathname}${window.location.search}${window.location.hash}`;

/**
 * The network's own host, out of the host of one of its pages (`<app>.<network>`): the host less its first name.
 * Undefined where the page's host is not an app's: a bare name (`localhost`) or an address (`127.0.0.1`, `[::1]`)
 * has no network above it, so there is no dock for it and the page goes by its own document. (A NAMED root host,
 * `net.example`, cannot be told from an app's host by its name. No page of ours is served there: the node sends
 * the root host on to the network's front page, which is the dock's own host until the network sets another.)
 */
export const networkHost = (host: string): string | undefined => {
    const name = host.replace(/:\d+$/, "");
    if (!name.includes(".") || /^[0-9.]+$/.test(name) || name.includes(":") || name.startsWith(".") || name.endsWith(".")) return undefined;
    const rest = host.slice(host.indexOf(".") + 1);
    return rest.replace(/:\d+$/, "") ? rest : undefined;
};

const originOfApp = (app: string, at: { protocol: string; host: string } = window.location) => {
    const network = networkHost(at.host);
    return network ? `${at.protocol}//${app}.${network}` : undefined;
};

/** The dock's origin on this network. Undefined: this page's host is not an app's host on a network (see `networkHost`), and there is no dock for it. */
export const dockOrigin = (at: { protocol: string; host: string } = window.location) => originOfApp(DOCK_APP, at);

/**
 * The browser's own word on whether this page is framed by the dock:
 * true or false where it lists the page's ancestors; undefined where it
 * does not (then the hello decides). A page that is not framed: false.
 *
 * TRUE FOR EXACTLY TWO LISTS, AND FOR NO OTHER. The dock's origin alone:
 * the dock's top page is this page's parent. And the dock's origin twice:
 * this page's parent is a frame of the dock's own origin, made by the
 * dock's top page, which is the top. That is how the dock draws a frame
 * that shows one stored action: a supervisor frame inside such a document
 * counts three ancestors, and is given nothing (Supervisor host/origin.ts
 * `underDock`, which takes exactly two). It is NOT "some ancestor is the
 * dock's": a page of another origin between the dock and this one, the
 * dock under another site's page, and the dock's origin three times are
 * each false.
 */
export const framedByDock = (w: Pick<Window, "parent" | "location"> & { self?: unknown } = window): boolean | undefined => {
    if (w.parent === (w as unknown)) return false;
    const above = w.location.ancestorOrigins as DOMStringList | undefined;
    if (!above) return undefined;
    const dockAt = dockOrigin(w.location);
    if (dockAt === undefined || above[0] !== dockAt) return false;
    return above.length === 1 || (above.length === 2 && above[1] === dockAt);
};

/**
 * THE WAY BACK TO THE DOCK. An app is entered as an account at the
 * supervisor's sign-in page, which is a top-level page and brings the
 * visitor back to the APP's own address. When the dock sent the visitor
 * there (the app was not open as the dock's account yet), the address it
 * asked to come back to carries this mark, and the app's page, loaded at
 * the top with it, goes on to the dock at the same place in the app.
 * The mark does nothing else: the only place it leads is the dock's own
 * origin on this network, showing this same app at this same path, and
 * a page inside a frame ignores it.
 */
export const DOCK_RETURN = "dock-return";

/**
 * WHETHER THIS PAGE MAY TAKE THE TAB SOMEWHERE WITHOUT A PRESS (to be entered again at the sign-in page, say): only
 * a page of its own. A framed page never does: in the dock the account is the dock's and there is nothing to be
 * entered for; under any other parent the sign-in page refuses to be framed,
 * and the frame would be left an empty box.
 */
export const ownsTab = (w: { top?: unknown } = window): boolean => w.top === w;

/** An app's address with the mark: where the dock asks the sign-in page to bring the visitor back to. */
export const withDockReturn = (path: string): string => {
    const at = path.indexOf("#");
    const before = at < 0 ? path : path.slice(0, at);
    return `${before}${before.includes("?") ? "&" : "?"}${DOCK_RETURN}=1${at < 0 ? "" : path.slice(at)}`;
};

/**
 * THIS APP'S ADDRESS IN THE DOCK for a path of its own: `https://home.<network>/@<app><path>#<hash>`. WHAT A PERSON IS
 * HANDED (an invite link, a permalink) IS THIS, never the app's own origin: an address of the app's own host opened
 * where that host has no session is sent round by the node and loses what follows `#` on the way; the dock's address
 * keeps it. `path` begins with `/` and may carry a query; `hash` is what follows `#` (with or without the `#`).
 * `at`: the app's own page (its host is `<app>.<network>`).
 */
export const appAddressInDock = (path: string, hash = "", at: { protocol: string; host: string } = window.location): string => {
    const host = at.host;
    const app = host.slice(0, host.indexOf("."));
    const after = hash.replace(/^#/, "");
    return `${at.protocol}//${DOCK_APP}.${host.slice(host.indexOf(".") + 1)}/@${app}${path.startsWith("/") ? path : `/${path}`}${after ? `#${after}` : ""}`;
};

/** A top-level page whose address carries the mark goes to the dock, at this app and this path less the mark. `true`: it is leaving. */
export const returnToDock = (w: Pick<Window, "location" | "top"> & { self?: unknown } = window): boolean => {
    try {
        if (w.top !== (w as unknown)) return false;
        const query = new URLSearchParams(w.location.search);
        if (!query.has(DOCK_RETURN)) return false;
        query.delete(DOCK_RETURN);
        const rest = query.toString();
        w.location.replace(appAddressInDock(`${w.location.pathname}${rest ? `?${rest}` : ""}`, w.location.hash, w.location));
        return true;
    } catch {
        return false;
    }
};

/**
 * AN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS. Called first thing by an app's page, before it draws, asks or
 * frames anything: where the page is the top of its tab (not in any frame), the tab goes to Home with this same app
 * open at this same place (`appAddressInDock`: the app's name from this page's own host, and its path, query and
 * what follows `#`, less the dock's mark), in place of this page. `true`: the page is leaving and does nothing more.
 * The page then draws no "Sign in", makes no frame of the supervisor's, and uses no account or key at its own
 * address. What is carried is a place and nothing else: Home decides what opens (only an installed app, only a local
 * path) and nothing in an address acts.
 *
 * `false`, and the page goes on: in a frame (Home's; under any other parent nothing is taken anywhere either, see
 * `ownsTab`), on a host with no network above it (`networkHost`: there is no Home for it), and Home's own page.
 */
export const onlyInHome = (w: Pick<Window, "location" | "top"> & { self?: unknown } = window): boolean => {
    try {
        if (w.top !== (w as unknown)) return false;
        const host = w.location.host;
        if (!networkHost(host) || host.slice(0, host.indexOf(".")) === DOCK_APP) return false;
        const query = new URLSearchParams(w.location.search);
        query.delete(DOCK_RETURN);
        const rest = query.toString();
        w.location.replace(appAddressInDock(`${w.location.pathname}${rest ? `?${rest}` : ""}`, w.location.hash, w.location));
        return true;
    } catch {
        return false;
    }
};

type RouteHandler = (path: string) => void;

/**
 * A WINDOW OF ANOTHER NETWORK that this page asked for (`dock.window`). In
 * the dock the page never holds the window: the dock asks the person,
 * opens it and passes the messages. On a page of its own, this library
 * opens it on the person's press. Either way what is sent goes to that
 * address's origin only, and what is heard came from that window at that
 * origin, as the browser reports them.
 */
export interface DockWindow {
    /** Sends `data` to that page (structured-cloned, as `postMessage` does). */
    post(data: unknown): void;
    /** Hears what that page sends. Returns how to stop hearing. */
    onMessage(handler: (data: unknown) => void): () => void;
    /** Closes it. */
    close(): void;
    /** Resolves when it is closed, by this page or by the person. */
    closed: Promise<void>;
}
type Opened = { resolve(w: DockWindow): void; reject(e: Error): void; handlers: Set<(data: unknown) => void>; closed: () => void; made?: DockWindow };

/** The address a page may ask for: https, of another network than this one, with no name or password in it. */
const outsideOrigin = (href: string): string | undefined => {
    try {
        const to = new URL(href);
        const root = window.location.host.slice(window.location.host.indexOf(".") + 1);
        if (to.protocol !== "https:" || to.username || to.password || to.host === root || to.host.endsWith(`.${root}`)) return undefined;
        return to.origin;
    } catch {
        return undefined;
    }
};

/**
 * SHOWN TO THE PERSON OR NOT: one question, asked in one place (`dock.visible`, `dock.onVisibility`, `dock.every`).
 *
 * WHY A PAGE CANNOT ANSWER IT ITSELF. The dock keeps the page of every app a person opened, each in its own frame,
 * and draws only the one in front (the others are `display: none`). The browser's own word, `document.visibilityState`,
 * is about the TAB: in a frame that is not drawn it still says "visible", and timers there run at full rate. So a
 * page that paused itself by the document's word alone went on working behind another app (Mining hashed on).
 * Only the dock knows which app is in front, and it says so: in its hello (`shown`), and in a `shown` message
 * whenever that changes (another app comes to the front, this one comes back, the whole dock's tab is hidden or
 * shown again).
 *
 * THE ANSWER: the page's own document is visible AND, in the dock, the dock has not said it is in the back. On a
 * page of its own there is no dock, and the same question is the document's alone. Before the dock has said
 * anything the document's word stands (the dock makes a frame for the app it is bringing to the front).
 *
 * Made with the document it listens to so that it is tested without a browser.
 */
export interface Visibility {
    /** Whether the page is shown to the person now. */
    visible(): boolean;
    /** Tells `handler` of every change, with the new answer. Returns how to stop. */
    on(handler: (visible: boolean) => void): () => void;
    /** The dock's word: this page is in front and the dock's own tab is shown (true), or not (false). */
    dockSaid(shown: boolean): void;
}
export const makeVisibility = (doc: { visibilityState: string; addEventListener(type: "visibilitychange", listener: () => void): void }): Visibility => {
    let dockShown: boolean | undefined;
    const handlers = new Set<(visible: boolean) => void>();
    const now = () => doc.visibilityState === "visible" && dockShown !== false;
    let last = now();
    const changed = () => {
        const next = now();
        if (next === last) return;
        last = next;
        for (const handler of [...handlers]) {
            try {
                handler(next);
            } catch (error) {
                // One listener's fault is not the others'.
                console.error(error);
            }
        }
    };
    doc.addEventListener("visibilitychange", changed);
    return {
        visible: now,
        on: (handler) => (handlers.add(handler), () => void handlers.delete(handler)),
        dockSaid: (shown) => {
            dockShown = shown;
            changed();
        },
    };
};

/**
 * PERIODIC WORK THAT STOPS WHILE THE PAGE IS NOT SHOWN (`dock.every`): `work` runs every `ms` while the page is
 * shown to the person; while it is not, nothing runs and no timer is kept; when the page is shown again `work` runs
 * once at once (what was missed is caught up in one go) and the period starts again. Returns how to stop.
 *
 * ONE RUN AT A TIME, kept here so that no caller writes it again: where `work` returns a promise (a read of the
 * chain), a turn that comes while the last one has not settled is skipped, a tick's and the one on return alike
 * (the read under way is the answer; the next tick asks again). Work that returns nothing is never held.
 *
 * A RUN THAT NEVER ENDS DOES NOT HOLD THE WORK FOR GOOD: a promise that has not settled after `HELD_TURNS` turns
 * were skipped for it (so for that many periods) is given up, which is said once in the console, and the next turn
 * runs the work again. (Its answer, if it ever comes, frees nothing and holds nothing: each run is its own.)
 *
 * WORK THAT THROWS does not stop the period: the fault is said (thrown on from a tick; logged from the turn on
 * return and for a promise that is rejected), and the next tick still comes, on return as on any tick.
 */
/** How many turns are skipped for a run that has not ended, before it is given up. */
export const HELD_TURNS = 5;
export const everyWhileVisible = (
    page: Pick<Visibility, "visible" | "on">,
    ms: number,
    work: () => unknown,
    clock: { set(run: () => void, ms: number): unknown; clear(timer: unknown): void } = { set: (run, every) => setInterval(run, every), clear: (timer) => clearInterval(timer as ReturnType<typeof setInterval>) },
): (() => void) => {
    let timer: unknown;
    /** The run under way (each has a number of its own), and the turns skipped for it. */
    let under: number | undefined;
    let runs = 0;
    let skipped = 0;
    const turn = () => {
        if (under !== undefined) {
            if (++skipped <= HELD_TURNS) return;
            console.error(new Error(`dock.every: the work has not ended after ${HELD_TURNS} periods of ${ms} ms; it is run again`));
        }
        under = undefined;
        skipped = 0;
        const made = work() as { then?: unknown } | null | undefined;
        if (!made || typeof made.then !== "function") return;
        const mine = ++runs;
        under = mine;
        // (Only its own end frees the turn: a run that was given up and ends later does not free the one after it.)
        const over = () => {
            if (under !== mine) return;
            under = undefined;
            skipped = 0;
        };
        // (A read that failed is said, as a listener's fault is above: taking its end here would otherwise hide it.)
        (made as PromiseLike<unknown>).then(over, (error) => {
            over();
            console.error(error);
        });
    };
    const run = () => {
        clock.clear(timer);
        timer = clock.set(turn, ms);
    };
    const pause = () => {
        clock.clear(timer);
        timer = undefined;
    };
    if (page.visible()) run();
    const stop = page.on((visible) => {
        if (!visible) return pause();
        // (The period starts again whatever the catch-up does: a throw here must not leave the page with no timer.)
        try {
            turn();
        } finally {
            run();
        }
    });
    return () => {
        stop();
        pause();
    };
};

/**
 * What this page knows of the dock. ONE for the page, on its window: the library and the account module each carry
 * a copy of this file, and both must see one answer and tell the dock once.
 */
interface Known {
    started?: Promise<DockHello | null>;
    inDock: boolean;
    hello: DockHello | null;
    routeHandler?: RouteHandler;
    lastHeight: number;
    /** The pages of another network this page asked the dock for, by this page's own number for each. */
    windows: Map<number, Opened>;
    nextWindow: number;
    /** What this page asked of the introducer through the dock, and who hears what arrives (`dock.peer`). */
    peer?: PeerState;
    /** What this page asked the dock to load in its frame and has no answer to yet (`go`), by path. */
    going?: Map<string, { reject(e: DockRefused): void; timer: ReturnType<typeof setTimeout> }[]>;
    /** The word of this document's load, once the dock gave it: the one hello carried it. */
    word?: string;
    /** The path this document loaded with: read once, as this file was first read. */
    loadedAt?: string;
    /** What this page asked the dock to load before its hello was said: asked right after the hello. */
    goAfterHello?: string[];
    /** Who the page has shown a refusal to, in place of this library's own line. */
    refusedHandler?: (refusal: DockRefused) => void;
    /** Shown to the person or not (`makeVisibility`): made when first asked, by whichever copy of this file is asked. */
    visibility?: Visibility;
    /** What this page asked the dock about hosts outside the network, by this page's own number for each (`dock.hosts`). */
    hosts?: HostsState;
}
const known = (): Known => {
    const held = window as Window & { __psibaseDock?: Known };
    return (held.__psibaseDock ??= { inDock: false, hello: null, lastHeight: 0, windows: new Map(), nextWindow: 1, loadedAt: here() });
};
// (THE PATH THE DOCUMENT LOADED WITH is read as what this page knows of the dock is first made: now, as the module
// is read, before anything of the page's own has run that could rewrite the address.)
if (typeof window !== "undefined") known();
const HELLO_WAIT_MS = 3000;
/** How long the dock may take to load what it was asked (`go`) or to refuse, before the page says it was not opened. */
const GO_WAIT_MS = 5000;
const MAX_WORD = 128;
const visibility = (): Visibility => (known().visibility ??= makeVisibility(document));
/** For a page that is not in a browser (a test, a server's render): shown, and never told otherwise. */
const NO_PAGE: Pick<Visibility, "visible" | "on"> = { visible: () => true, on: () => () => undefined };
/** The page's answer, with the dock's part started (its `shown` word is heard from then on). */
const shownOrNot = (): Pick<Visibility, "visible" | "on"> => {
    if (typeof window === "undefined") return NO_PAGE;
    void start();
    return visibility();
};

const post = (message: object) => {
    try {
        // To the dock's origin only: the browser hands it to no other page.
        const to = dockOrigin();
        if (to) window.parent.postMessage({ dock: DOCK_PROTOCOL, ...message }, to);
    } catch {
        // No parent to tell.
    }
};

/**
 * THE PAGE'S OWN ICON, where it carries one in itself (`<link rel="icon" href="data:image/…">`): told to the dock,
 * which shows it beside the app's name in place of a letter. Only an image that is IN the page (a `data:` address
 * of an SVG or a PNG, of modest size): the dock asks no host for an icon, so one that is a file is not told.
 */
const ownIcon = (): string | undefined => {
    const href = document.querySelector<HTMLLinkElement>('link[rel~="icon"]')?.getAttribute("href") ?? "";
    return /^data:image\/(svg\+xml|png)[;,]/.test(href) && href.length <= 8192 ? href : undefined;
};

const reportRoute = (how: "load" | "moved") => {
    const icon = how === "load" ? ownIcon() : undefined;
    post({ type: "route", path: here(), title: document.title, how, ...(icon ? { icon } : {}) });
};

const reportHeight = () => {
    const height = Math.ceil(Math.max(document.documentElement.scrollHeight, document.body?.scrollHeight ?? 0));
    if (height === known().lastHeight) return;
    known().lastHeight = height;
    post({ type: "height", height });
};

/**
 * THE DOCK'S REFUSAL, SHOWN. To the page's own handler where it set one (`dock.onRefused`); otherwise one line at
 * the top of the page, which goes at a press or after a while. (Made by script and styled through the element's own
 * `style`: a page's content policy need not allow an inline style sheet.)
 */
const showRefused = (refusal: DockRefused) => {
    const state = known();
    if (state.refusedHandler) return void state.refusedHandler(refusal);
    try {
        document.querySelector("[data-dock-refused]")?.remove();
        const line = document.createElement("div");
        line.setAttribute("data-dock-refused", refusal.why);
        line.setAttribute("role", "alert");
        line.textContent = refusal.message;
        Object.assign(line.style, { position: "fixed", top: "8px", left: "8px", right: "8px", zIndex: "2147483647", padding: "10px 14px", borderRadius: "8px", background: "#3b1d1d", color: "#ffe9e9", font: "14px/1.4 system-ui, sans-serif", boxShadow: "0 4px 18px rgba(0,0,0,.35)", cursor: "pointer" });
        const away = () => line.remove();
        line.addEventListener("click", away);
        setTimeout(away, 8000);
        (document.body ?? document.documentElement).append(line);
    } catch {
        // No document to say it in.
    }
};

/** The dock's word on something this page asked it to load: every `go` that waits for that path is refused. */
const refusedHeard = (path: string, why: unknown) => {
    const state = known();
    const waiting = state.going?.get(path);
    state.going?.delete(path);
    const refusal = new DockRefused(path, why);
    if (!waiting?.length) return showRefused(refusal);
    for (const asked of waiting) {
        clearTimeout(asked.timer);
        asked.reject(refusal);
    }
};

/**
 * This app's own address as a path, or undefined: an address of another origin, or not an address.
 *
 * `samePage`: a place on the page that is shown now, which a browser goes to without loading anything: the same
 * path and query WITH A FRAGMENT. AN EMPTY FRAGMENT IS ONE (`href="#"`: the page's first view, or its top): the
 * address then ends in `#`, which `hash` does not say (it is "" for that address and for one with no fragment at
 * all), so the address's own text is read, and the path of such a place keeps the `#`. Without it the address
 * names the page loaded afresh, which is another load. (What the dock is asked for is as it always was: an empty
 * fragment after ANOTHER page's path is not sent.)
 */
const ownPath = (href: string): { path: string; samePage: boolean } | undefined => {
    try {
        const at = window.location;
        const to = new URL(href, `${at.origin}${at.pathname}${at.search}${at.hash}`);
        if (to.origin !== at.origin) return undefined;
        const fragment = to.hash || (to.href.endsWith("#") ? "#" : "");
        const samePage = to.pathname === at.pathname && to.search === at.search && fragment !== "";
        return { path: `${to.pathname}${to.search}${samePage ? fragment : to.hash}`, samePage };
    } catch {
        return undefined;
    }
};

/**
 * ANOTHER PAGE OF THIS APP, IN THIS FRAME: asked of the dock, which loads it (this document is then gone, and the
 * promise with it). Rejects with a `DockRefused` when the dock refuses, or says nothing in `GO_WAIT_MS`.
 */
const askGo = (path: string): Promise<void> =>
    new Promise<void>((_resolve, reject) => {
        const state = known();
        const going: NonNullable<Known["going"]> = (state.going ??= new Map());
        const asked = {
            reject,
            timer: setTimeout(() => {
                const waiting = going.get(path)?.filter((other) => other !== asked) ?? [];
                if (waiting.length) going.set(path, waiting);
                else going.delete(path);
                reject(new DockRefused(path, "no-answer"));
            }, GO_WAIT_MS),
        };
        going.set(path, [...(going.get(path) ?? []), asked]);
        // NOT BEFORE THE HELLO: until the page has greeted, the dock does not take it for the page of its slot and
        // refuses (a page that sends the visitor on as it starts would be refused every time). Asked right after
        // the hello, which the dock therefore hears first.
        if (state.word === undefined) (state.goAfterHello ??= []).push(path);
        else post({ type: "go", path });
    });

/** The same, for what nobody awaits (a link, the dock's own route): a refusal is shown. */
const goShown = (path: string) => void askGo(path).catch((refusal: DockRefused) => showRefused(refusal));

/** Everything the page does differently in the dock, once it is known to be there. */
const enter = () => {
    known().inDock = true;
    document.documentElement.dataset.dock = "1";
    // (The look: the user's preferences, taken as preferences.ts was read; the dock's hello says its account's.)
    startPreferences();
    // (b) What the dock provides is not shown twice. Made by script: a page's content policy need not allow an inline style.
    try {
        const sheet = new CSSStyleSheet();
        sheet.replaceSync("html[data-dock] [data-dock-hide]{display:none!important}");
        document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    } catch {
        // A browser without it: the page's own style sheet may say the same.
    }
    // (a) Height: the frame is made as tall as the page, so that there is one scroll bar, the dock's.
    const measure = () => reportHeight();
    try {
        const sizes = new ResizeObserver(measure);
        sizes.observe(document.documentElement);
        if (document.body) sizes.observe(document.body);
        new MutationObserver(measure).observe(document.documentElement, { childList: true, subtree: true, attributes: true, characterData: true });
    } catch {
        // Told once, below.
    }
    window.addEventListener("load", measure);
    measure();
    // (a) Route and title: told now, and whenever the page moves within itself.
    reportRoute("load");
    const moved = () => queueMicrotask(() => reportRoute("moved"));
    for (const name of ["pushState", "replaceState"] as const) {
        const original = window.history[name].bind(window.history);
        window.history[name] = (...args: Parameters<History["pushState"]>) => {
            original(...args);
            moved();
        };
    }
    window.addEventListener("popstate", moved);
    window.addEventListener("hashchange", moved);
    const title = document.querySelector("title");
    if (title) new MutationObserver(moved).observe(title, { childList: true, characterData: true, subtree: true });
    // (c) A link to another page of this network would load it INSIDE this frame, where it is refused (only this
    // app's pages may be framed here) or wrong (another app under this app's name in the dock). The dock opens it.
    document.addEventListener(
        "click",
        (event) => {
            if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            const link = (event.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
            if (!link || link.hasAttribute("download")) return;
            let to: URL;
            try {
                to = new URL(link.href);
            } catch {
                return;
            }
            // A link that opens a tab of its own: the frame may open no window (its sandbox), so the dock is asked
            // to. It opens one only while the press that asked is fresh, as a browser does for any page.
            const ownTab = link.target === "_blank";
            // A page of this app that is shown at the top of the tab and never in a frame (`target="_top"`): the
            // frame may not move the tab (its sandbox), so the dock is asked to (`dock.leave`).
            if (to.origin === window.location.origin && link.target === "_top") {
                event.preventDefault();
                return post({ type: "leave", href: to.href });
            }
            if (to.origin === window.location.origin && !ownTab) return;
            if (to.protocol !== "https:" && to.protocol !== "http:") return;
            const root = window.location.host.slice(window.location.host.indexOf(".") + 1);
            const app = to.protocol === window.location.protocol && to.host.endsWith(`.${root}`) ? to.host.slice(0, to.host.length - root.length - 1) : "";
            event.preventDefault();
            if (app && !app.includes(".") && to.origin !== window.location.origin && !ownTab) post({ type: "open-app", app, path: `${to.pathname}${to.search}${to.hash}` });
            else post({ type: "open-link", href: to.href });
        },
        true,
    );
    // (c) A PLAIN LINK TO ANOTHER PAGE OF THIS APP would load it in this frame by the page's own doing. The dock
    // loads it (`go`). Heard on the window AFTER the page's own handlers: a press the page handled itself (it moves
    // within itself and said so with `preventDefault`) is the page's. A place on this same page (a fragment) is
    // no other page and is left to the browser, as are a download and a link that names another window.
    window.addEventListener("click", (event) => {
        if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        const link = (event.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
        if (!link || link.hasAttribute("download") || (link.target && link.target !== "_self")) return;
        const to = ownPath(link.href);
        if (!to || to.samePage) return;
        event.preventDefault();
        goShown(to.path);
    });
};

/**
 * Starts the dock's part for this page, once: nothing for a page that is
 * not framed. Resolves with what the dock said, or null: not in the dock.
 */
const start = (): Promise<DockHello | null> => {
    if (typeof window === "undefined") return Promise.resolve(null);
    const state = known();
    return (state.started ??= new Promise<DockHello | null>((resolve) => {
        const framed = framedByDock();
        if (framed === false) return resolve(null);
        const origin = dockOrigin();
        // (A host that is not an app's on a network: no dock, whatever frames it.)
        if (!origin) return resolve(null);
        let over = false;
        let timer: ReturnType<typeof setTimeout> | undefined;
        const end = (said: DockHello | null) => {
            if (over) return;
            over = true;
            clearTimeout(timer);
            state.hello = said;
            resolve(said);
        };
        window.addEventListener("message", (event: MessageEvent) => {
            // The dock's window and the dock's origin, both as the browser reports them. Nothing else is heard.
            if (event.source !== window.parent || event.origin !== origin) return;
            const said = event.data as { dock?: unknown; type?: unknown; account?: unknown; path?: unknown; supervisor?: unknown; scheme?: unknown; preferences?: unknown; carries?: unknown; shown?: unknown; id?: unknown; why?: unknown; data?: unknown } | null;
            if (!said || said.dock !== DOCK_PROTOCOL) return;
            // The introducer's, through the dock: the answer to something this page asked, or a blob for this app.
            if (typeof said.type === "string" && said.type.startsWith("peer-")) return void (state.inDock && peerHeard(peerState(), said));
            // A host outside the network: the dock's answer to something this page asked (`dock.hosts`).
            if (typeof said.type === "string" && said.type.startsWith("host-")) return void (state.inDock && hostsHeard(hostsState(), said));
            // A page of another network this page asked for: the dock's word on what became of it, and its messages.
            if (typeof said.type === "string" && said.type.startsWith("window-") && typeof said.id === "number") {
                const asked = state.windows.get(said.id);
                if (!asked) return;
                if (said.type === "window-opened" && !asked.made) asked.resolve((asked.made = viaDock(said.id, asked)));
                else if (said.type === "window-message") for (const handler of [...asked.handlers]) handler(said.data);
                else if (said.type === "window-refused" || said.type === "window-closed") {
                    state.windows.delete(said.id);
                    asked.reject(new Error(typeof said.why === "string" ? said.why : "not opened"));
                    asked.closed();
                }
                return;
            }
            if (said.type === "word") {
                // THE WORD OF THIS LOAD: answered with the page's hello, which carries it. (Where the browser listed
                // no ancestors, that the dock's window at the dock's origin said it is what says the parent is the dock.)
                const word = (said as { word?: unknown }).word;
                if (typeof word !== "string" || !word || word.length > MAX_WORD) return;
                // ONE HELLO FOR THIS DOCUMENT: the dock's answer to `ask-word` and the word it posts at the load are
                // the same word, and a word after the first is not this document's.
                if (state.word !== undefined) return;
                state.word = word;
                if (!state.inDock) enter();
                post({ type: "hello", word, path: state.loadedAt ?? here() });
                for (const path of state.goAfterHello?.splice(0) ?? []) post({ type: "go", path });
                return;
            }
            // The dock did not load what this page asked it to.
            if (said.type === "refused") return void (state.inDock && typeof said.path === "string" && refusedHeard(said.path, said.why));
            if (said.type === "hello") {
                if (!state.inDock) enter();
                const account = typeof said.account === "string" && said.account ? said.account : null;
                // THE USER'S PREFERENCES, as the dock's Settings keep them for its account. (A dock from before them
                // said only a scheme: that scheme is the appearance.)
                const chosen = said.preferences && typeof said.preferences === "object" ? readPreferences(said.preferences) : said.scheme === "dark" || said.scheme === "light" ? readPreferences({ appearance: said.scheme }) : undefined;
                if (chosen) dockSaidPreferences(chosen);
                const carries = Array.isArray(said.carries) ? said.carries.filter((a): a is string => typeof a === "string").slice(0, 16) : undefined;
                // WHETHER THE DOCK IS SHOWING THIS PAGE (a page loaded in the back is told so here, before it starts anything).
                const shown = typeof said.shown === "boolean" ? said.shown : undefined;
                if (shown !== undefined) visibility().dockSaid(shown);
                const told: DockHello = { account, supervisor: said.supervisor === true, ...(chosen ? { preferences: chosen, scheme: preferences.scheme } : {}), ...(carries ? { carries } : {}), ...(shown !== undefined ? { shown } : {}) };
                if (over) state.hello = told;
                end(told);
            } else if (said.type === "shown" && state.inDock && typeof said.shown === "boolean") {
                // The dock brought another app to the front, or this one back, or its own tab was hidden or shown.
                visibility().dockSaid(said.shown);
            } else if (said.type === "preferences" && state.inDock && said.preferences && typeof said.preferences === "object") {
                // The person chose in the dock's Settings: this page takes it now (preferences.ts tells its listeners).
                dockSaidPreferences(said.preferences);
            } else if (said.type === "route" && state.inDock && typeof said.path === "string" && said.path.startsWith("/") && !said.path.startsWith("//")) {
                if (said.path === here()) return;
                // A page that moves within itself says how (`onRoute`). For any other the page at that address is
                // another document: the dock loads it in this frame (`go`); this page does not.
                if (state.routeHandler) state.routeHandler(said.path);
                else goShown(said.path);
            }
        });
        // The browser said so: in the dock now, before anything is drawn twice.
        if (framed === true) enter();
        // NO HELLO IS SAID HERE: the word of this load is asked for, once, and the hello answers it.
        post({ type: "ask-word" });
        timer = setTimeout(() => end(framed === true ? { account: null, supervisor: false } : null), HELLO_WAIT_MS);
    }));
};

/** What a page holds of a page of another network that THE DOCK opened for it: nothing but its own number for it. */
const viaDock = (id: number, asked: Opened): DockWindow => {
    let done: () => void = () => undefined;
    const closed = new Promise<void>((resolve) => (done = resolve));
    const before = asked.closed;
    asked.closed = () => {
        before();
        done();
    };
    return {
        post: (data) => post({ type: "window-post", id, data }),
        onMessage: (handler) => (asked.handlers.add(handler), () => void asked.handlers.delete(handler)),
        close: () => post({ type: "window-close", id }),
        closed,
    };
};

/**
 * ON A PAGE OF ITS OWN: this page opens the window itself, on the person's press (`dock.window` is called inside
 * the click handler, and opens before it awaits anything). What is sent goes to that window at its own origin;
 * what is heard came from that window at that origin. The window is told which app asks in answer to the first
 * thing it says, as the dock tells it. (That window can reach this page as its opener: see DOCK-APPS.md.)
 */
const ownWindow = (href: string, origin: string): Promise<DockWindow> => {
    const opened = window.open(href, "_blank");
    if (!opened) return Promise.reject(new Error("the browser did not open a window"));
    const handlers = new Set<(data: unknown) => void>();
    const app = window.location.host.slice(0, window.location.host.indexOf("."));
    let named = false;
    let done: () => void = () => undefined;
    const closed = new Promise<void>((r) => (done = r));
    const hear = (event: MessageEvent) => {
        if (event.source !== opened || event.origin !== origin) return;
        if (!named) {
            named = true;
            opened.postMessage({ dock: DOCK_PROTOCOL, type: "from", app }, origin);
        }
        for (const handler of [...handlers]) handler(event.data);
    };
    window.addEventListener("message", hear);
    const end = () => {
        clearInterval(watch);
        window.removeEventListener("message", hear);
        done();
    };
    const watch = setInterval(() => {
        if (opened.closed) end();
    }, 500);
    return Promise.resolve({
        post: (data) => opened.postMessage(data, origin),
        onMessage: (handler) => (handlers.add(handler), () => void handlers.delete(handler)),
        close: () => {
            opened.close();
            end();
        },
        closed,
    });
};

/**
 * FOR A PAGE THE DOCK FRAMES THAT IS NOT AN APP'S PAGE (the network's sign-in page at its manage step, "Account &
 * keys": Supervisor `sign-in/in-dock.ts`), which keeps its own few words with the dock and starts none of the rest
 * of this file: what the dock said of the user's preferences in its hello (`preferences`) or since (a `preferences`
 * message). The page itself decides that it is in the dock's frame and that the dock said it.
 */
export const takeDockPreferences = (said: unknown) => {
    if (typeof window === "undefined" || !said || typeof said !== "object") return;
    dockSaidPreferences(said);
};

// ---------------------------------------------------------------------
// THE PEER INTRODUCER, through the dock (`dock.peer`).
//
// Two accounts that are both online find each other WITHOUT A TRANSACTION: each account's profile names its
// preferred provider (a node), the dock holds the account's one connection to that node's introducer (the
// node-local service `x-intro`), and a small sealed blob (an offer and an answer of a direct connection, say) is
// passed from the one's dock to the other's. Nothing is stored and no block is touched.
//
// AN ADDRESS IS (account, app, instance). What this app's page sends reaches the SAME app's page of the other
// account and no other app's: the dock says which app a blob is from, by the frame it made for it (never by
// anything a page said), and hands a blob for an app to that app's frame only. A page cannot send as another app.
// AN INSTANCE is one dock's connection (a browser profile, an installed app, a terminal): the node gives it an id
// when it connects, new each time. A blob sent with no instance goes to EVERY instance of the account; what
// arrives says which instance sent it (`PeerMessage.instance`, the node's word), so that an answer or a follow-up
// can go to that one. A page never says its own instance. It is a routing label, not a key.
//
// WHAT A BLOB IS: a message envelope of THIS APP'S PUBLISHED MESSAGE SCHEMA (the file `/message-schema` of the
// app's site; rust/psibase_client_plugin `message`). The dock reads the envelope's header and passes only a type
// the schema names, sealed where the schema says sealed; it never reads the body. Anything else is refused:
// `bad-envelope`, `unknown-type`, `no-schema`.
//
// A CALL is a request whose type the schema pairs with a reply type. A request may reach several instances, so
// `call` hears 0..N replies, each with who sent it; the dock never picks among them. A reply is passed only for a
// request that waits for it (`unsolicited-reply`), to the instance that asked.
//
// ONLY IN THE DOCK. A page at its own address has no introducer: every call rejects with a `PeerError` whose code
// is "not-in-dock". There is no second way.
//
// WHAT THE OTHER SIDE'S DOCK DOES WITH A BLOB (Home ui/src/peer.ts): from one of the account's contacts, or in
// answer to something the account's app just sent: handed to the app. From anybody else: a few are let through
// per sender (a request), the rest dropped, and the sender is told nothing either way. `isPresent` is answered
// only by the dock of an account that has the asker in its contacts; for everybody else it is `false`, as for an
// account that is away. An asker whose own account is frozen by its owner asks nobody: the node passes its
// question on to no one, and `isPresent` rejects (`frozen`) where the dock hears the node say so before it has
// answered `false`. The blob should be sealed by the app for the account it is for: the node passes it on and
// could read what is not.

/** The most bytes of one blob (the node's `maxIntroBlob`). */
export const PEER_MAX_BYTES = 4096;
/**
 * WHERE A NODE WILL SAY ITS STUN AND TURN SERVERS. NOT ASKED TODAY (`ICE_SERVERS_LIVE` is false: no node answers
 * it yet, and `iceServers` gives empty lists without a request). The one place the address is written.
 */
export const ICE_SERVERS_PATH = "/common/ice-servers";
export const ICE_SERVERS_LIVE = false;

/** What `iceServers` gives: the servers a direct connection may try. Today: none. */
export interface IceServers {
    stun: string[];
    turn: { urls: string | string[]; username: string; credential: string; /** Seconds since 1970: until when the credential holds. */ expires: number }[];
}

export type PeerErrorCode =
    /** This page is not in the dock: it has no introducer. */
    | "not-in-dock"
    /** The dock in front has no introducer (an older dock), or its node has none. */
    | "unavailable"
    /** Nobody is signed in at the dock. */
    | "signed-out"
    /** Not an account's name, or not bytes. */
    | "bad-arguments"
    /** More than `PEER_MAX_BYTES`. */
    | "too-large"
    /** Too many, too fast: try again in a moment. */
    | "rate"
    /** That account's provider is another node, which this dock cannot reach yet. */
    | "unreachable"
    /** Not a message envelope, or one that names another app than this page's. */
    | "bad-envelope"
    /** This app's published message schema has no such type (at that version), or the type is sealed and was sent clear, or clear and says sealed. */
    | "unknown-type"
    /** This app publishes no message schema (`/message-schema` of its site): it sends nothing. */
    | "no-schema"
    /** A call's reply that no request waits for (none came, it is answered already, its time is over), or one with no instance named. */
    | "unsolicited-reply"
    /** The instance named is no connection of that account here now. */
    | "no-instance"
    /** The node said the signed-in account is frozen by its owner: nothing was sent. */
    | "frozen";

export class PeerError extends Error {
    readonly code: PeerErrorCode;
    constructor(code: PeerErrorCode, message: string) {
        super(message);
        this.name = "PeerError";
        this.code = code;
    }
}

/** A blob from `from` (the node's word for the account, never the blob's), for this app. */
export interface PeerMessage {
    from: string;
    /** Which instance of `from` sent it (the node's word): what `send(…, instance)` answers that one connection with. */
    instance: string;
    data: Uint8Array;
}

/** A call that was made: its replies as they come, and all of them when it is over (its time is up, or `close`). */
export interface PeerCall {
    /** Every reply that came, each with who sent it. The dock picks none: the app does. */
    replies: Promise<PeerMessage[]>;
    /** Over now: `replies` resolves with what came. */
    close(): void;
}

export interface Peer {
    /**
     * THIS APP IS HERE for the account the dock is signed in as: from now, and while this page stays open, blobs
     * for (account, this app) are handed to it, and the account's contacts may learn that it is here. Resolves
     * once the dock has taken it. Blobs the dock held for this app while it was closed arrive right after.
     */
    present(): Promise<void>;
    /** No longer here: nothing more is handed to this page. (Closing the page does the same.) */
    absent(): void;
    /**
     * Whether `account` is here for THIS app now. Answered `true` only by the dock of an account that has the
     * dock's account in ITS contacts; `false` for everybody else, for an account that is away, and when no answer
     * came in a few seconds. Says nothing of any other app. REJECTS with a `PeerError` where the question itself is
     * refused. By this library or by the dock: `not-in-dock`, `signed-out`, `bad-arguments`, `unavailable` (one
     * reason: this page has not said `present()`). By the node, where the dock hears so within those few seconds:
     * `rate` (too many, too fast), `frozen` (the dock's own account is frozen by its owner).
     */
    isPresent(account: string): Promise<boolean>;
    /**
     * Passes `bytes` (at most `PEER_MAX_BYTES`) to `account`'s page of THIS app, if it is here. Resolves when the
     * node took it: NOT when, or whether, anybody received it (that is not said, to anyone). An answer comes, if
     * one does, to `onMessage`. Makes this page present first if it is not.
     */
    send(account: string, bytes: Uint8Array, instance?: string): Promise<void>;
    /**
     * Sends a call's request (an envelope with a call's id, of a type this app's schema declares as a request) to
     * every instance of `account`, or to the one named, and hears the replies: `onReply` for each as it comes,
     * `replies` for all of them when the call is over. Zero replies is not an error.
     */
    call(account: string, bytes: Uint8Array, options?: { instance?: string; onReply?(reply: PeerMessage): void }): PeerCall;
    /** This page's own instance id, as the node gave it to the dock's connection (it changes when the dock connects again). */
    instance(): Promise<string>;
    /** Hears the blobs for this app. Returns how to stop hearing. Say `present()` to be sent any. */
    onMessage(handler: (message: PeerMessage) => void): () => void;
    /** The STUN and TURN servers a direct connection may try: see `ICE_SERVERS_PATH`. Today: empty lists. */
    iceServers(): Promise<IceServers>;
}

type PeerWaits = { resolve(value: unknown): void; reject(why: Error): void; timer: ReturnType<typeof setTimeout>; onReply?(reply: PeerMessage): void };
export interface PeerState {
    waiting: Map<number, PeerWaits>;
    nextId: number;
    handlers: Set<(message: PeerMessage) => void>;
    presented?: Promise<void>;
    /** The dock's word for this page's instance, and who waits for the first. */
    instance?: string;
    instanceWaits?: ((instance: string) => void)[];
}
const peerState = (): PeerState => (known().peer ??= { waiting: new Map(), nextId: 1, handlers: new Set() });

/** How long an answer of the dock's is waited for. */
export const PEER_WAIT_MS = 15_000;
const PEER_CODES: ReadonlySet<string> = new Set(["unavailable", "signed-out", "bad-arguments", "too-large", "rate", "unreachable", "bad-envelope", "unknown-type", "no-schema", "unsolicited-reply", "no-instance", "frozen"]);
/** How long a call is waited for: the dock's own time for one (Home ui/src/peer-calls.ts `CALL_MS`) and a little. */
export const PEER_CALL_WAIT_MS = 20_000;
const INSTANCE_ID = /^[0-9a-f]{16}$/;
const instanceSaid = (state: PeerState, instance: unknown) => {
    if (typeof instance !== "string" || !INSTANCE_ID.test(instance)) return;
    state.instance = instance;
    for (const waits of state.instanceWaits?.splice(0) ?? []) waits(instance);
};
const ACCOUNT_NAME = /^(?=.{1,24}$)[a-z0-9]+(?:-[a-z0-9]+)*$/;

/** What the dock said to this page about the introducer (already known to be the dock's word). */
export const peerHeard = (state: PeerState, said: { type?: unknown; id?: unknown; ok?: unknown; value?: unknown; code?: unknown; message?: unknown; from?: unknown; data?: unknown; instance?: unknown }) => {
    if (said.type === "peer-instance") return instanceSaid(state, said.instance);
    if (said.type === "peer-message" || said.type === "peer-call-reply") {
        if (typeof said.from !== "string" || !(said.data instanceof Uint8Array) || typeof said.instance !== "string" || !INSTANCE_ID.test(said.instance)) return;
        const message = { from: said.from, instance: said.instance, data: said.data };
        // (A reply to a call this page made goes to the call, and to nobody else.)
        if (said.type === "peer-call-reply") return void (typeof said.id === "number" && state.waiting.get(said.id)?.onReply?.(message));
        for (const handler of [...state.handlers]) handler(message);
        return;
    }
    if (said.type !== "peer-reply" || typeof said.id !== "number") return;
    const waits = state.waiting.get(said.id);
    if (!waits) return;
    state.waiting.delete(said.id);
    clearTimeout(waits.timer);
    if (said.ok === true) waits.resolve(said.value);
    else waits.reject(new PeerError(typeof said.code === "string" && PEER_CODES.has(said.code) ? (said.code as PeerErrorCode) : "unavailable", typeof said.message === "string" ? said.message.slice(0, 200) : "not done"));
};

/**
 * The introducer as a page has it. `hello`: what the dock said to this page (null: the page is not in the dock);
 * `post`: to the dock, and to nobody else.
 */
export const peerOf = (deps: { hello(): Promise<DockHello | null>; post(message: object): void; state(): PeerState; ice?(): Promise<IceServers> }): Peer => {
    const ready = async () => {
        const hello = await deps.hello();
        if (!hello) throw new PeerError("not-in-dock", "this page is not in the dock: an app reaches other accounts only through the dock");
        if (!hello.carries?.includes("peer")) throw new PeerError("unavailable", "this dock has no introducer");
        if (!hello.account) throw new PeerError("signed-out", "nobody is signed in");
    };
    const ask = <T>(op: string, more: object = {}, call?: { onReply(reply: PeerMessage): void; made(id: number): void }): Promise<T> =>
        ready().then(
            () =>
                new Promise<T>((resolve, reject) => {
                    const state = deps.state();
                    const id = state.nextId++;
                    const timer = setTimeout(
                        () => {
                            state.waiting.delete(id);
                            reject(new PeerError("unavailable", "the dock did not answer"));
                        },
                        call ? PEER_CALL_WAIT_MS : PEER_WAIT_MS,
                    );
                    state.waiting.set(id, { resolve: resolve as (value: unknown) => void, reject, timer, onReply: call?.onReply });
                    call?.made(id);
                    deps.post({ type: "peer", op, id, ...more });
                }),
        );
    const instanceNamed = (instance: string | undefined) => {
        if (instance !== undefined && (typeof instance !== "string" || !INSTANCE_ID.test(instance))) throw new PeerError("bad-arguments", "not an instance's id");
        return instance === undefined ? {} : { instance };
    };
    const named = (account: string) => {
        if (typeof account !== "string" || !ACCOUNT_NAME.test(account) || account.endsWith("-")) throw new PeerError("bad-arguments", "not an account's name");
    };
    const peer: Peer = {
        present() {
            const state = deps.state();
            return (state.presented ??= ask<unknown>("present").then(
                (instance) => instanceSaid(state, instance),
                (why) => {
                    state.presented = undefined;
                    throw why;
                },
            ));
        },
        absent() {
            const state = deps.state();
            if (!state.presented) return;
            state.presented = undefined;
            deps.post({ type: "peer", op: "absent" });
        },
        async isPresent(account) {
            named(account);
            return (await ask<unknown>("is-present", { account })) === true;
        },
        async send(account, bytes, instance) {
            named(account);
            if (!(bytes instanceof Uint8Array)) throw new PeerError("bad-arguments", "not bytes");
            if (bytes.length > PEER_MAX_BYTES) throw new PeerError("too-large", `more than ${PEER_MAX_BYTES} bytes are not passed on`);
            const to = instanceNamed(instance);
            await peer.present();
            // (A copy: what the page holds is its own to change after.)
            await ask<void>("send", { account, data: bytes.slice(), ...to });
        },
        call(account, bytes, options = {}) {
            const heard: PeerMessage[] = [];
            let made: number | undefined;
            let closed = false;
            const close = () => {
                closed = true;
                if (made !== undefined) deps.post({ type: "peer", op: "call-close", id: deps.state().nextId++, account, call: made });
            };
            const replies = (async () => {
                named(account);
                if (!(bytes instanceof Uint8Array)) throw new PeerError("bad-arguments", "not bytes");
                if (bytes.length > PEER_MAX_BYTES) throw new PeerError("too-large", `more than ${PEER_MAX_BYTES} bytes are not passed on`);
                const to = instanceNamed(options.instance);
                await peer.present();
                await ask<unknown>(
                    "call",
                    { account, data: bytes.slice(), ...to },
                    {
                        onReply: (reply) => {
                            heard.push(reply);
                            options.onReply?.(reply);
                        },
                        made: (id) => {
                            made = id;
                            if (closed) close();
                        },
                    },
                );
                return heard;
            })();
            return { replies, close };
        },
        async instance() {
            await peer.present();
            const state = deps.state();
            if (state.instance) return state.instance;
            return new Promise<string>((resolve) => (state.instanceWaits ??= []).push(resolve));
        },
        onMessage(handler) {
            const state = deps.state();
            state.handlers.add(handler);
            return () => void state.handlers.delete(handler);
        },
        async iceServers() {
            await ready();
            return deps.ice ? deps.ice() : { stun: [], turn: [] };
        },
    };
    return peer;
};

/** The node's own word on its STUN and TURN servers, once a node has one (`ICE_SERVERS_LIVE`). */
const nodeIce = async (): Promise<IceServers> => {
    const none: IceServers = { stun: [], turn: [] };
    if (!ICE_SERVERS_LIVE) return none;
    try {
        const reply = await fetch(ICE_SERVERS_PATH, { cache: "no-store" });
        if (!reply.ok) return none;
        const said = (await reply.json()) as { stun?: unknown; turn?: unknown } | null;
        const text = (v: unknown): v is string => typeof v === "string" && v.length <= 256;
        return {
            stun: Array.isArray(said?.stun) ? said.stun.filter(text).slice(0, 8) : [],
            turn: Array.isArray(said?.turn)
                ? said.turn
                      .filter((t: { urls?: unknown; username?: unknown; credential?: unknown; expires?: unknown } | null): t is IceServers["turn"][number] => !!t && (text(t.urls) || (Array.isArray(t.urls) && t.urls.every(text))) && text(t.username) && text(t.credential) && typeof t.expires === "number")
                      .slice(0, 8)
                : [],
        };
    } catch {
        return none;
    }
};

/**
 * A HOST OUTSIDE THE NETWORK (`dock.hosts`): THE PERSON'S APPROVAL, asked by the dock in its own bar, for this app
 * and one domain; an app cannot approve a domain for itself. THE DOCK MAKES NO REQUEST TO A HOST: a request is made
 * by the app's plugin (`host::outside`), through the supervisor, for a host on the person's list there
 * (packages/local/XFiles/XFILES.md, "Reaching a host: one path").
 */
/** Why the dock gave no answer: `not-approved` (the person has not said yes, or took it back), `refused` (not something the dock does), `failed` (no answer came), `no-dock` (this page is not in the dock). */
export type HostRefusal = "not-approved" | "refused" | "failed" | "no-dock";
export class HostRefused extends Error {
    readonly reason: HostRefusal;
    constructor(reason: HostRefusal, message: string) {
        super(message);
        this.name = "HostRefused";
        this.reason = reason;
    }
}
export interface HostsState {
    next: number;
    waiting: Map<number, { allowed?: (yes: boolean) => void; refused: (error: HostRefused) => void; timer?: ReturnType<typeof setTimeout> }>;
}
const hostsState = (): HostsState => (known().hosts ??= { next: 1, waiting: new Map() });
const REFUSALS: readonly string[] = ["not-approved", "refused", "failed"];
/** What the dock said about a host (`host-allowed`, `host-refused`), for the question with that number. Exported for its test. */
export const hostsHeard = (state: HostsState, said: { type?: unknown; id?: unknown; allowed?: unknown; status?: unknown; state?: unknown; body?: unknown; size?: unknown; reason?: unknown; why?: unknown }) => {
    if (typeof said.id !== "number") return;
    const asked = state.waiting.get(said.id);
    if (!asked) return;
    state.waiting.delete(said.id);
    clearTimeout(asked.timer);
    if (said.type === "host-allowed" && asked.allowed) return asked.allowed(said.allowed === true);
    asked.refused(new HostRefused(REFUSALS.includes(said.reason as string) ? (said.reason as HostRefusal) : "refused", typeof said.why === "string" ? said.why : "the dock did not answer that"));
};
/** `dock.hosts`, over what it needs of the page (so that it is tested without one). */
export const hostsOf = (deps: { hello: () => Promise<unknown>; inDock: () => boolean; post: (message: object) => void; state: () => HostsState }) => {
    const ask = async <T>(message: object, take: (waiting: HostsState["waiting"] extends Map<number, infer W> ? W : never, resolve: (value: T) => void) => void, waitMs?: number): Promise<T> => {
        if (!(await deps.hello()) || !deps.inDock()) throw new HostRefused("no-dock", "a host outside this network is reached through Home: open this app in Home");
        const state = deps.state();
        const id = state.next++;
        return new Promise<T>((resolve, reject) => {
            const waiting: Parameters<typeof take>[0] = { refused: reject };
            take(waiting, resolve);
            if (waitMs)
                waiting.timer = setTimeout(() => {
                    if (state.waiting.delete(id)) reject(new HostRefused("failed", "no answer from Home"));
                }, waitMs);
            state.waiting.set(id, waiting);
            deps.post({ type: "host", id, ...message });
        });
    };
    return {
        /**
         * WHETHER THIS APP MAY CONTACT `domain` THROUGH THE DOCK. `ask: true` (inside the person's press on "add
         * this host"): where the account has not approved it, the dock asks the person in its own bar, and this
         * resolves with their answer. `ask: false`: what the account's settings say now; nothing is shown.
         */
        allow: (domain: string, options: { ask?: boolean } = {}): Promise<boolean> => ask<boolean>({ op: "allow", domain, ask: options.ask === true }, (waiting, resolve) => (waiting.allowed = resolve)),
    };
};

/**
 * ONE QUESTION OF THE DOCK WITH A PORT OF ITS OWN FOR THE ONE ANSWER (`dock.enroll`, `dock.enrollment`,
 * `dock.activate`): posted to the dock's origin only, and only from a page the dock frames at the top of its tab.
 * Resolves with what the dock answered, as it came. NO CLOCK RUNS ON IT: a dock that answers nothing leaves the
 * promise open for as long as this page lives.
 */
const askDock = async (message: object): Promise<unknown> => {
    const target = dockOrigin();
    // (At the top of its own tab a page has no dock: `start` says so.)
    if (!target || window.parent !== window.top || !(await start())) throw Error("Open this app in Home.");
    return new Promise((resolve) => {
        const { port1, port2 } = new MessageChannel();
        window.parent.postMessage({ dock: DOCK_PROTOCOL, ...message }, target, [port2]);
        // (Heard only once the question is posted: where it could not be posted the promise rejects with the
        // browser's own error, and no port is left listening. An answer cannot come before this: it waits in the port.)
        port1.onmessage = ({ data }) => {
            port1.close();
            resolve(data);
        };
    });
};

export const dock = {
    /** Submit an independently signed transaction. Home asks the user before forwarding it.
     * Prefer a client plugin's ordinary transaction API for user actions. No key is supplied.
     * WHILE NOBODY IS SIGNED IN the call is posted too, and Home's answer decides: it sends only the one
     * transaction of the host's sign-up app for a new account (`enroll`), with nobody asked. Rejects with an
     * `Error` whose `message` is Home's words; where Home named its reason, the error has it as `why`. */
    async submitSigned(proof: Uint8Array): Promise<{ status: number; applied: boolean; error?: string }> {
        if (!(proof instanceof Uint8Array) || !proof.length || proof.length > 16384)
            throw Error("Expected a signed transaction of at most 16 KiB.");
        const signed = new Uint8Array(proof);
        const target = dockOrigin();
        if (!target || window.parent !== window.top || window === window.top || !(await start()))
            throw Error("Open this app in Home.");
        return new Promise((resolve, reject) => {
            const { port1, port2 } = new MessageChannel();
            const timer = setTimeout(() => {
                port1.close();
                reject(Error("No confirmation. It may still have gone through: look before trying again."));
            }, 100000);
            port1.onmessage = ({ data }) => {
                clearTimeout(timer);
                port1.close();
                if (!Number.isInteger(data?.status) || !data.status)
                    return reject(Object.assign(Error(data?.error || "Home did not confirm this transaction."), typeof data?.why === "string" ? { why: data.why.slice(0, 40) } : {}));
                resolve({ status: data.status, applied: data.applied === true, error: data.error });
            };
            window.parent.postMessage({ dock: DOCK_PROTOCOL, type: "submit-signed", signed }, target,
                [port2, signed.buffer]);
        });
    },
    /**
     * FOR THE HOST'S SIGN-UP APP, WHILE NOBODY IS SIGNED IN: a passkey, a vault and the keys are to be made for the
     * new account `name`. `request`: this app's own value for the round, 16 to 128 bytes, which `enrollment` hands
     * back (a copy is posted). `resume`: the path of this app the tab comes back to, at most 512 characters.
     * WHERE THE DOCK BEGINS THE ROUND IT ANSWERS NOTHING AND TAKES THE TAB to the network's sign-in page: the
     * promise then never settles. It only ever REJECTS: with a `DockEnrollRefused` where the dock refuses, and
     * with an `Error` on a page the dock does not frame or for an answer that is no refusal.
     */
    async enroll(asks: { name: string; request: Uint8Array; resume: string }): Promise<never> {
        const said = (await askDock({ type: "enroll", name: asks.name, request: asks.request instanceof Uint8Array ? new Uint8Array(asks.request) : asks.request, resume: asks.resume })) as { ok?: unknown; why?: unknown; words?: unknown } | null;
        throw said?.ok === false ? new DockEnrollRefused(said.why, said.words) : Error(ENROLL_UNREAD);
    },
    /**
     * FOR THE HOST'S SIGN-UP APP, WHILE NOBODY IS SIGNED IN, FOR THE ROUND `enroll` BEGAN IN THIS TAB AND A VAULT WAS
     * MADE IN: the new account's first transaction is to be signed and sent, with ONE ACTION OF THIS APP'S OWN SERVICE
     * in it. `method`: that action's name. `data`: its packed arguments, at most 1024 bytes. `request`: the bytes
     * this app gave `enroll` for the round. (A copy of `request` and of `data` is posted.)
     * WHERE THE DOCK BEGINS IT, IT ANSWERS NOTHING AND TAKES THE TAB to the network's sign-in page: the promise then
     * never settles. While nobody is signed in, `enrollment` says what became of it (`sent`, `active`, `made` with
     * words, `cancelled`). It only ever REJECTS: with a `DockEnrollRefused` where the dock refuses, and with an
     * `Error` on a page the dock does not frame or for an answer that is no refusal.
     */
    async activate(asks: { request: Uint8Array; method: string; data: Uint8Array }): Promise<never> {
        const copied = (bytes: unknown) => (bytes instanceof Uint8Array ? new Uint8Array(bytes) : bytes);
        const said = (await askDock({ type: "activate", request: copied(asks.request), method: asks.method, data: copied(asks.data) })) as { ok?: unknown; why?: unknown; words?: unknown } | null;
        throw said?.ok === false ? new DockEnrollRefused(said.why, said.words) : Error(ENROLL_UNREAD);
    },
    /**
     * WHAT BECAME OF THE ROUND `enroll` BEGAN IN THIS TAB (see `DockEnrollment`). The dock is asked each time:
     * nothing is kept here. Rejects with a `DockEnrollRefused` where the dock refuses, and with an `Error` on a
     * page the dock does not frame or for an answer that is none of those shapes (a state this library does not
     * know, a key that is not bytes, words that are no text). A `cancelled` answer whose cause is none of
     * `DockEnrollCause`, or that has none, is no such answer: it resolves as cancelled with the cause `not-made`
     * and the dock's words.
     */
    async enrollment(): Promise<DockEnrollment> {
        const said = (await askDock({ type: "enrollment" })) as { ok?: unknown; why?: unknown; words?: unknown; state?: unknown; name?: unknown; request?: unknown; owner?: unknown; active?: unknown; cause?: unknown } | null;
        if (said?.ok === false) throw new DockEnrollRefused(said.why, said.words);
        if (said?.state === "none") return { state: "none" };
        if (typeof said?.name === "string" && said.request instanceof Uint8Array) {
            if (said.owner instanceof Uint8Array && said.active instanceof Uint8Array) {
                const round = { name: said.name, request: said.request, owner: said.owner, active: said.active };
                if (said.state === "sent" || said.state === "active") return { state: said.state, ...round };
                // (`made`, and the words of a first transaction that was not applied where the dock gives any.)
                if (said.state === "made" && said.words === undefined) return { state: "made", ...round };
                if (said.state === "made" && typeof said.words === "string") return { state: "made", ...round, words: said.words };
            }
            // (A cause this library does not know, or none: the round is cancelled all the same, and `not-made` is the
            // cause that stands for anything else. The dock's words say it to the person.)
            if (said.state === "cancelled" && typeof said.words === "string")
                return { state: "cancelled", name: said.name, request: said.request, cause: ENROLL_CAUSES.includes(said.cause as DockEnrollCause) ? (said.cause as DockEnrollCause) : "not-made", words: said.words };
        }
        throw Error(ENROLL_UNREAD);
    },
    /** The dock's account name. */
    app: DOCK_APP,
    /** Whether this page is in the dock, as known now: at once where the browser lists the page's ancestors. */
    get framed(): boolean {
        void start();
        return typeof window !== "undefined" && known().inDock;
    },
    /** What the dock said to this page's hello; null: this page is not in the dock. */
    get ready(): Promise<DockHello | null> {
        return start();
    },
    /** The scheme this page is drawn in (`preferences.scheme`); undefined: this page is not in the dock. */
    get scheme(): DockScheme | undefined {
        return typeof window !== "undefined" && known().inDock ? preferences.scheme : undefined;
    },
    /** Who the dock is signed in as, as it last said. */
    get account(): string | null {
        return typeof window === "undefined" ? null : (known().hello?.account ?? null);
    },
    /**
     * WHETHER THIS PAGE IS SHOWN TO THE PERSON NOW. Ask this, never `document.visibilityState` or `document.hidden`:
     * in the dock a page behind another app is not drawn and the document still says "visible" (see `Visibility`).
     * On a page of its own it is the document's own answer. AN APP DOES NO PERIODIC WORK WHILE THIS IS FALSE
     * (DOCK-APPS.md, "Shown or not").
     */
    visible(): boolean {
        return shownOrNot().visible();
    },
    /** Tells `handler` whenever that changes: `false` to stop what repeats, `true` to read once and go on. Returns how to stop hearing. */
    onVisibility(handler: (visible: boolean) => void): () => void {
        return shownOrNot().on(handler);
    },
    /**
     * `work` every `ms` WHILE THE PAGE IS SHOWN: nothing runs while it is not, and when it is shown again `work`
     * runs once at once and the period starts again. In place of `setInterval` for anything a page repeats (a
     * refresh, a clock it draws). One run at a time: where `work` returns a promise, a turn that comes before it
     * has settled is skipped (no guard of the caller's own is needed). Work that throws does not stop the period.
     * Returns how to stop.
     */
    every(ms: number, work: () => unknown): () => void {
        return everyWhileVisible(shownOrNot(), ms, work);
    },
    /** For a page that moves within itself: how it goes to a route the dock names (Back, a link from another app). */
    onRoute(handler: RouteHandler) {
        known().routeHandler = handler;
    },
    /**
     * ANOTHER PAGE OF THIS APP, in place of this one (what `location.assign` is on a page of its own). In the dock
     * the frame does not load it itself: the dock is asked and loads it, and this document is gone. Rejects with a
     * `DockRefused` (its `message` is a sentence for the person) when the address is not this app's, when the dock
     * refuses, or when the dock does not answer. A place on this same page (a fragment) is gone to at once.
     */
    go(href: string): Promise<void> {
        const to = ownPath(href);
        if (!to) return Promise.reject(new DockRefused(String(href).slice(0, 200), "bad-path"));
        const self = () => {
            window.location.assign(to.path);
            return Promise.resolve();
        };
        if (window.parent === window || to.samePage) return self();
        if (known().inDock) return askGo(to.path);
        // Framed, and not known to be in the dock yet (a browser that lists no ancestors): the dock's word decides.
        return start().then((hello) => (hello && known().inDock ? askGo(to.path) : self()));
    },
    /**
     * THIS PAGE, LOADED AGAIN (what `location.reload` is on a page of its own). In the dock the frame does not load
     * itself again, which would be a load the dock did not start: the dock is asked to load the page's current
     * address, and this document is gone. Rejects with a `DockRefused` as `go` does.
     */
    reload(): Promise<void> {
        if (window.parent !== window && known().inDock) return askGo(here());
        const self = () => {
            window.location.reload();
            return Promise.resolve();
        };
        if (window.parent === window) return self();
        // Framed, and not known to be in the dock yet (a browser that lists no ancestors): the dock's word decides.
        return start().then((hello) => (hello && known().inDock ? askGo(here()) : self()));
    },
    /** Who is shown the dock's refusal to load a page (a link, a route of the dock's), in place of this library's own line. */
    onRefused(handler: (refusal: DockRefused) => void) {
        known().refusedHandler = handler;
    },
    /** Asks the dock to open another app. */
    open(app: string, path = "/") {
        post({ type: "open-app", app, path });
    },
    /**
     * A WINDOW OF ANOTHER NETWORK, to exchange messages with (see `DockWindow`). `href`: an `https` address that
     * is not this network's. CALL IT INSIDE THE PERSON'S PRESS. On a page of its own the window is opened at
     * once. In the dock it resolves once the person pressed Open in the dock's own bar, and rejects if they did
     * not, if the browser opened nothing, or if another such window is open. One at a time.
     */
    window(href: string): Promise<DockWindow> {
        const origin = outsideOrigin(href);
        if (!origin) return Promise.reject(new Error("not an address of another network"));
        // At the top of its own host: now, while the press that asked is fresh.
        if (window.parent === window) return ownWindow(href, origin);
        return start().then((hello) => {
            if (!hello || !known().inDock) throw new Error("this page is framed by a page that is not the dock: no window is opened");
            const state = known();
            const id = state.nextWindow++;
            return new Promise<DockWindow>((resolve, reject) => {
                state.windows.set(id, { resolve, reject, handlers: new Set(), closed: () => undefined });
                post({ type: "window", id, href });
            });
        });
    },
    /**
     * THE TAB GOES TO A PAGE OF THIS APP'S OWN that is shown at the top and never in a frame (an invite's accept
     * page). At the top of its own tab that is a plain move. In the dock the frame may not move the tab (its
     * sandbox): the dock is asked, and goes for the app in front, to an address of that app's own host and no
     * other, AND ONLY FOR AN APP WHOSE HOST KEEPS AN ADDRESS OF ITS OWN (Home `desk.ts` `appMayLeave`: an invitation's
     * page). Every other app is used in Home and never at its own address: for it the dock shows the page named as a
     * place of the app, in this frame (`leaveInDock`). A link with `target="_top"` to this app's own host does the same.
     */
    leave(href: string) {
        const to = new URL(href, window.location.href);
        if (to.origin !== window.location.origin) return;
        if (window.parent === window) return void window.location.assign(to.href);
        post({ type: "leave", href: to.href });
    },
    /** Asks the dock for a round of the account's, which it makes at the top (`account.ts`). */
    round(want: DockRound) {
        post({ type: "account", want });
    },
    /**
     * THE PEER INTRODUCER (see `Peer`): this app's page and the same app's page of another account, both online,
     * pass each other a small sealed blob through their docks, with no transaction. Only in the dock.
     */
    peer: peerOf({ hello: () => start(), post: (message) => post(message), state: () => peerState(), ice: nodeIce }),
    /** A HOST OUTSIDE THE NETWORK: the person's approval for this app, asked by the dock. Only in the dock. */
    hosts: hostsOf({ hello: () => start(), inDock: () => known().inDock, post: (message) => post(message), state: () => hostsState() }),
    /**
     * NOTHING, since 2026-12-10. It told the dock who this app's own host says is signed in, and the dock asked for
     * one round per app ("Open <App> as <you>") when that was not its account. The dock's account now serves every
     * app in it and the dock acts on no such word; kept so that a page built against the older library still loads.
     */
    session(_account: string | null) {
        // Not told: see above.
    },
};
