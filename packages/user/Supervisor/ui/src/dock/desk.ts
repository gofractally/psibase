// The dock's own records and addresses (gofractally/psibase#2444): nothing
// here touches the page, so that it is tested without a browser.
//
// THE ADDRESS: `<dock>.<network>/@<app>/<the app's part of the address>`.
// The app's part is its path, query and fragment as the app has them on its
// own host; `/` alone is the desktop.
//
// WHAT IS KEPT, in this origin's local storage, PER ACCOUNT: which apps are
// open, in the order they were opened, where each was (its last route), and
// where the dock is. An account never sees another's.

/** An account's name, and so a label of a host name: nothing else is made into an address. */
const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;
export const isApp = (name: unknown): name is string => typeof name === "string" && ACCOUNT.test(name) && !name.endsWith("-");

/** The most a route may be: what a frame reports is its own words. */
export const MAX_ROUTE = 2000;
/** The most of a title that is shown. */
export const MAX_TITLE = 60;

/**
 * A route as an app may report it and as an address may carry it: its own
 * path, query and fragment. Not another host's (`//host`), nothing with a
 * scheme, no control characters.
 */
export const isRoute = (path: unknown): path is string =>
    // eslint-disable-next-line no-control-regex
    typeof path === "string" && path.length <= MAX_ROUTE && path.startsWith("/") && !path.startsWith("//") && !path.includes("\\") && !/[\u0000-\u001f]/.test(path);

export type Place = { app: string; path: string };

/** `/@app/rest?query#fragment` → the app and its part; undefined for the desktop and for anything else. */
export const parse = (pathname: string, search = "", hash = ""): Place | undefined => {
    const m = /^\/@([^/]+)(\/.*)?$/.exec(pathname);
    if (!m || !isApp(m[1])) return undefined;
    const path = `${m[2] ?? "/"}${search}${hash}`;
    return isRoute(path) ? { app: m[1], path } : undefined;
};

/** The dock's address for an app's route. */
export const address = (app: string, path = "/") => `/@${app}${isRoute(path) ? path : "/"}`;

/** `https://<app>.<network host>`: the network's host is this page's own host less its first label, port and all. */
export const originOf = (app: string, where: { protocol: string; host: string }) =>
    `${where.protocol}//${app}.${where.host.slice(where.host.indexOf(".") + 1)}`;

export type Side = "left" | "right" | "top" | "bottom";
export const SIDES: readonly Side[] = ["left", "right", "top", "bottom"];

export interface Desk {
    /** The apps that are open, in the order they were opened. */
    open: string[];
    /** Where each was: its last route. */
    routes: Record<string, string>;
    /** Where the dock is. */
    side: Side;
}

export const STORE_KEY = "home.desk.v1";
type Stored = { v: 1; desks: Record<string, Desk> };

const fresh = (): Desk => ({ open: [], routes: {}, side: "left" });

/** What is kept, as read: anything that is not what this file writes is left out. */
export const read = (text: string | null): Stored => {
    const stored: Stored = { v: 1, desks: {} };
    try {
        const raw = JSON.parse(text ?? "null") as { v?: unknown; desks?: unknown } | null;
        if (!raw || raw.v !== 1 || typeof raw.desks !== "object" || raw.desks === null) return stored;
        for (const [account, kept] of Object.entries(raw.desks as Record<string, Partial<Desk> | null>)) {
            if (!isApp(account) || !kept) continue;
            const desk = fresh();
            if (Array.isArray(kept.open)) desk.open = [...new Set(kept.open.filter(isApp))];
            if (kept.routes && typeof kept.routes === "object")
                for (const [app, path] of Object.entries(kept.routes)) if (isApp(app) && isRoute(path)) desk.routes[app] = path;
            if (SIDES.includes(kept.side as Side)) desk.side = kept.side as Side;
            stored.desks[account] = desk;
        }
    } catch {
        // Nothing kept.
    }
    return stored;
};

/** The desk of `account`, made if there was none. */
export const deskOf = (stored: Stored, account: string): Desk => (stored.desks[account] ??= fresh());

export const opened = (desk: Desk, app: string, path?: string) => {
    if (!desk.open.includes(app)) desk.open.push(app);
    if (path !== undefined && isRoute(path)) desk.routes[app] = path;
};

export const closed = (desk: Desk, app: string) => {
    desk.open = desk.open.filter((a) => a !== app);
    delete desk.routes[app];
};

/** What an app says of itself, as the dock shows it: its words, cut short, one line. */
export const said = (title: unknown): string =>
    typeof title === "string"
        ? title
              // eslint-disable-next-line no-control-regex
              .replace(/[\u0000-\u001f\u007f]+/g, " ")
              .trim()
              .slice(0, MAX_TITLE)
        : "";

/**
 * WHY AN APP'S PAGE IS NOT SHOWING in its frame, when its document loaded and said nothing:
 *
 * - "not-opened": the app's host has no session for this account yet. It answered the frame by sending it to the
 *   sign-in page, which no frame shows. One press opens the app as the account, at the top, and comes back.
 * - "no-referer": the app's host REFUSED the dock, because the browser does not say which page asks for a frame's
 *   document (a setting, an extension, a proxy), and the node lets only the dock ask. Opening the app as the
 *   account does not help; the app opens in a tab of its own.
 *
 * - "refused": the person already went through the round for this app in this tab and its page still does not show
 *   (`entered`), while the browser does say who asks. Why is not known here: the app's own policy may not let the
 *   dock frame it, or its host refused for a reason of its own. The press would lead back to the same thing; the app
 *   opens in a tab of its own. (The browser is not blamed for what may be the app's.)
 *
 * The sign of the second: the browser did not say who asked for the dock's own small frame (`saidWhoAsked` false:
 * opener.ts).
 */
export const whyNotShown = (signs: { saidWhoAsked: boolean | undefined; entered: boolean }): "not-opened" | "no-referer" | "refused" =>
    signs.saidWhoAsked === false ? "no-referer" : signs.entered ? "refused" : "not-opened";

/**
 * AN APP'S OWN ICON, as its page told the dock: taken only if it is an image carried in the address itself (`data:`,
 * an SVG or a PNG) and of modest size. It is shown as an image (`<img>`), which runs nothing an SVG may hold and
 * loads nothing from anywhere. Anything else: undefined, and the app keeps its letter.
 */
export const MAX_ICON = 8192;
export const isIcon = (icon: unknown): icon is string => typeof icon === "string" && icon.length <= MAX_ICON && /^data:image\/(svg\+xml|png)[;,]/.test(icon);

/** Where the icons the apps told are kept, for every account of this browser (an app's icon is the app's, not an account's). */
export const ICONS_KEY = "home.icons.v1";
export const readIcons = (text: string | null): Record<string, string> => {
    const icons: Record<string, string> = {};
    try {
        const raw = JSON.parse(text ?? "null") as Record<string, unknown> | null;
        if (raw && typeof raw === "object") for (const [app, icon] of Object.entries(raw)) if (isApp(app) && isIcon(icon)) icons[app] = icon;
    } catch {
        // None kept.
    }
    return icons;
};

/** The width classes of the dock: narrow (a bottom bar and a drawer), medium (icons), wide (icons with names). */
export const widthClass = (width: number): "narrow" | "medium" | "wide" => (width <= 700 ? "narrow" : width >= 1400 ? "wide" : "medium");

/**
 * WHAT EACH APP IS CALLED, read from the one list every client reads (rust/psibase_client_plugin/apps.txt: an
 * account, the name a person reads and one line on each line, `<account> | <name> | <one line>`; `#` starts a
 * remark). In the list's order, which is the dock's. A line that is not of that form is left out.
 */
export type Named = { app: string; name: string; about: string };
export const appsOf = (text: string): Named[] => {
    const apps: Named[] = [];
    for (const raw of text.split("\n")) {
        const line = raw.trim();
        if (!line || line.startsWith("#")) continue;
        const [app, name, ...rest] = line.split("|").map((part) => part.trim());
        if (!app || !name || !isApp(app) || apps.some((a) => a.app === app)) continue;
        apps.push({ app, name, about: rest.join("|").trim() });
    }
    return apps;
};

/**
 * THE DOCK'S ADDRESSES, on the supervisor's host: ONE page, `/dock/`, and the app in front with its route in the
 * FRAGMENT: `/dock/#/@<app>/<path>?<query>#<fragment>`. The fragment is not sent to the node: which app a person
 * has open is not in any request, and one file with one policy serves every address.
 */
export const DOCK_PATH = "/dock/";
export const dockAddress = (app?: string, path = "/") => (app ? `${DOCK_PATH}#${address(app, path)}` : DOCK_PATH);
/** The app and route a fragment names, or undefined: the desktop, or not one of the dock's addresses. */
export const parseHash = (hash: string): { app: string; path: string } | undefined => {
    if (!hash.startsWith("#/@")) return undefined;
    const rest = hash.slice(1);
    const at = rest.search(/[?#]/);
    const pathname = at < 0 ? rest : rest.slice(0, at);
    const tail = at < 0 ? "" : rest.slice(at);
    const frag = tail.indexOf("#");
    return parse(pathname, frag < 0 ? tail : tail.slice(0, frag), frag < 0 ? "" : tail.slice(frag));
};
