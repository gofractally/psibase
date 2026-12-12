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
//       its own (the dock opens it).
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
//      dock only if that list is exactly the dock's origin: one ancestor,
//      the top-level page, at `home.<network>`. Where it does not
//      (Firefox), the page says hello to its parent WITH THE DOCK'S ORIGIN
//      AS THE ONLY ONE THAT MAY RECEIVE IT, and is in the dock when an
//      answer arrives from its parent's window whose origin, as the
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

/** A round of the account's that an app's page cannot make inside a frame: the dock makes it, at the top. */
export type DockRound = "sign-in" | "switch" | "manage" | "sign-out";

const here = () => `${window.location.pathname}${window.location.search}${window.location.hash}`;

/**
 * The network's own host, out of the host of one of its pages (`<app>.<network>`): the host less its first name.
 * Undefined where the page's host is not an app's: a bare name (`localhost`) or an address (`127.0.0.1`, `[::1]`)
 * has no network above it, so there is no dock for it and the page goes by its own document. (A NAMED root host,
 * `net.example`, cannot be told from an app's host by its name. No page of ours is served there: the node sends
 * the root host on to `www.<network>`.)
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
 */
export const framedByDock = (w: Pick<Window, "parent" | "location"> & { self?: unknown } = window): boolean | undefined => {
    if (w.parent === (w as unknown)) return false;
    const above = w.location.ancestorOrigins as DOMStringList | undefined;
    if (!above) return undefined;
    const dockAt = dockOrigin(w.location);
    return dockAt !== undefined && above.length === 1 && above[0] === dockAt;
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

/** A top-level page whose address carries the mark goes to the dock, at this app and this path less the mark. `true`: it is leaving. */
export const returnToDock = (w: Pick<Window, "location" | "top"> & { self?: unknown } = window): boolean => {
    try {
        if (w.top !== (w as unknown)) return false;
        const query = new URLSearchParams(w.location.search);
        if (!query.has(DOCK_RETURN)) return false;
        query.delete(DOCK_RETURN);
        const rest = query.toString();
        const host = w.location.host;
        const app = host.slice(0, host.indexOf("."));
        w.location.replace(`${w.location.protocol}//${DOCK_APP}.${host.slice(host.indexOf(".") + 1)}/@${app}${w.location.pathname}${rest ? `?${rest}` : ""}${w.location.hash}`);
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
    /** Shown to the person or not (`makeVisibility`): made when first asked, by whichever copy of this file is asked. */
    visibility?: Visibility;
}
const known = (): Known => {
    const held = window as Window & { __psibaseDock?: Known };
    return (held.__psibaseDock ??= { inDock: false, hello: null, lastHeight: 0, windows: new Map(), nextWindow: 1 });
};
const HELLO_WAIT_MS = 3000;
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
            if (said.type === "hello") {
                // (Where the browser listed no ancestors, this answer is what says the parent is the dock.)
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
                // A page that moves within itself says how (`onRoute`); any other loads the address, in this frame.
                if (state.routeHandler) state.routeHandler(said.path);
                else window.location.assign(said.path);
            }
        });
        // The browser said so: in the dock now, before anything is drawn twice.
        if (framed === true) enter();
        post({ type: "hello" });
        const timer = setTimeout(() => end(framed === true ? { account: null, supervisor: false } : null), HELLO_WAIT_MS);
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

export const dock = {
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
     * other (Home `desk.ts` `appMayLeave`). A link with `target="_top"` to this app's own host does the same.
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
     * NOTHING, since 2026-12-10. It told the dock who this app's own host says is signed in, and the dock asked for
     * one round per app ("Open <App> as <you>") when that was not its account. The dock's account now serves every
     * app in it and the dock acts on no such word; kept so that a page built against the older library still loads.
     */
    session(_account: string | null) {
        // Not told: see above.
    },
};
