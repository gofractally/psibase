// AN APP'S PAGE INSIDE THE DOCK (gofractally/psibase#2444, an experiment).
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
// in as (a name, which the page compares with what ITS OWN host answers
// at `/common/whoami` and acts on only by asking the dock back).
//
// WHAT THE PAGE TELLS THE DOCK is addressed to the dock's origin only (the
// browser delivers it to no other), and is what the page shows anyway: how
// tall it is, where in the app it is, its title. Nothing of the session.
//
// This file imports nothing, so that the account module (`account.ts`,
// also served by itself) can carry it.

/** The dock's account. ONE NAME, said here only for every page (the node's side: Sites.cpp's and the apps' content policies). */
export const DOCK_APP = "home";

/** What goes between an app's page and the dock: every message is `{ dock: 1, type, ... }`. */
export const DOCK_PROTOCOL = 1;

/** What the dock said when the page said hello. */
export interface DockHello {
    /** Who the dock is signed in as: a name, or null. The page's own session is its host's to say. */
    account: string | null;
    /**
     * A spike: the dock holds the one supervisor frame for every app, and this page's requests of its client
     * plugin go to the dock instead of a frame of its own (client-plugin.ts).
     */
    supervisor: boolean;
}

/** A round of the account's that an app's page cannot make inside a frame: the dock makes it, at the top. */
export type DockRound = "sign-in" | "switch" | "manage" | "sign-out";

const here = () => `${window.location.pathname}${window.location.search}${window.location.hash}`;

const originOfApp = (app: string) => {
    const host = window.location.host;
    return `${window.location.protocol}//${app}.${host.slice(host.indexOf(".") + 1)}`;
};

/** The dock's origin on this network. */
export const dockOrigin = () => originOfApp(DOCK_APP);

/**
 * The browser's own word on whether this page is framed by the dock:
 * true or false where it lists the page's ancestors; undefined where it
 * does not (then the hello decides). A page that is not framed: false.
 */
export const framedByDock = (w: Pick<Window, "parent" | "location"> & { self?: unknown } = window): boolean | undefined => {
    if (w.parent === (w as unknown)) return false;
    const above = w.location.ancestorOrigins as DOMStringList | undefined;
    if (!above) return undefined;
    const host = w.location.host;
    return above.length === 1 && above[0] === `${w.location.protocol}//${DOCK_APP}.${host.slice(host.indexOf(".") + 1)}`;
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
 * What this page knows of the dock. ONE for the page, on its window: the library and the account module each carry
 * a copy of this file, and both must see one answer and tell the dock once.
 */
interface Known {
    started?: Promise<DockHello | null>;
    inDock: boolean;
    hello: DockHello | null;
    routeHandler?: RouteHandler;
    lastHeight: number;
}
const known = (): Known => {
    const held = window as Window & { __psibaseDock?: Known };
    return (held.__psibaseDock ??= { inDock: false, hello: null, lastHeight: 0 });
};
const HELLO_WAIT_MS = 3000;

const post = (message: object) => {
    try {
        // To the dock's origin only: the browser hands it to no other page.
        window.parent.postMessage({ dock: DOCK_PROTOCOL, ...message }, dockOrigin());
    } catch {
        // No parent to tell.
    }
};

const reportRoute = (how: "load" | "moved") => post({ type: "route", path: here(), title: document.title, how });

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
            const said = event.data as { dock?: unknown; type?: unknown; account?: unknown; path?: unknown; supervisor?: unknown } | null;
            if (!said || said.dock !== DOCK_PROTOCOL) return;
            if (said.type === "hello") {
                // (Where the browser listed no ancestors, this answer is what says the parent is the dock.)
                if (!state.inDock) enter();
                const account = typeof said.account === "string" && said.account ? said.account : null;
                const told = { account, supervisor: said.supervisor === true };
                if (over) state.hello = told;
                end(told);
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
    /** Who the dock is signed in as, as it last said. */
    get account(): string | null {
        return typeof window === "undefined" ? null : (known().hello?.account ?? null);
    },
    /** For a page that moves within itself: how it goes to a route the dock names (Back, a link from another app). */
    onRoute(handler: RouteHandler) {
        known().routeHandler = handler;
    },
    /** Asks the dock to open another app. */
    open(app: string, path = "/") {
        post({ type: "open-app", app, path });
    },
    /** Asks the dock for a round of the account's, which it makes at the top (`account.ts`). */
    round(want: DockRound) {
        post({ type: "account", want });
    },
    /** Tells the dock who this app's host says is signed in, when it is not who the dock said. */
    session(account: string | null) {
        post({ type: "session", account });
    },
};
