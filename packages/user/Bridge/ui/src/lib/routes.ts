// WHICH PAGE AN ADDRESS IS. The bridge is one document; its pages are
// paths of it, under the dock (`/@bridge/send`) and on its own host alike.
// Every address that was given out before keeps working:
//   /?to=&token=&amount=   another app's link: Send, with the form filled
//   /?back=…               the wallet bringing the person back: Send or History
//   /receive?…             a transfer's link
//   /token/<name>/terms    the page about a token (./about.tsx)
//   /account               "your account at this app": History

export type Route =
    | { page: "home" }
    | { page: "send" }
    | { page: "history" }
    | { page: "add"; domain: string }
    | { page: "network"; name: string };

/** Where Send lives, History lives, the way to add a network, and a network's own page. */
export const SEND = "/send";
export const HISTORY = "/history";
export const ADD = "/add";
export const networkPath = (key: string) => `/network/${encodeURIComponent(key)}`;
export const addPath = (domain: string) => (domain ? `${ADD}?network=${encodeURIComponent(domain)}` : ADD);

export const routeOf = (where: { pathname: string; search: string }): Route => {
    const path = where.pathname.replace(/\/+$/, "") || "/";
    const asked = new URLSearchParams(where.search);
    if (path === SEND) return { page: "send" };
    if (path === HISTORY || path === "/account" || path === "/receive") return { page: "history" };
    if (path === ADD) return { page: "add", domain: (asked.get("network") ?? "").trim().slice(0, 260) };
    const network = /^\/network\/([^/]{1,300})$/.exec(path);
    if (network) {
        try {
            return { page: "network", name: decodeURIComponent(network[1]) };
        } catch {
            return { page: "home" };
        }
    }
    if (path === "/") {
        // The addresses given out while `/` was the whole bridge.
        if (asked.get("back")?.startsWith("take")) return { page: "history" };
        if (asked.has("back") || asked.has("to") || asked.has("token") || asked.has("amount")) return { page: "send" };
    }
    return { page: "home" };
};

/**
 * WHERE THE PERSON WAS WHEN ANOTHER APP TOOK THEM AWAY (on the bridge's
 * own host, the wallet's page for a question). The wallet brings a person
 * back to an address the bridge's plugin gave it; where it has none (a
 * read of the balances has no path on record) it links the bridge's site,
 * which is the front page. So the page they left is kept for this tab, and
 * the front page, opened next, goes on to it: once.
 */
const LEFT = "bridge:left";
type Kept = Pick<Storage, "getItem" | "setItem" | "removeItem">;
export const leaving = (path: string, kept: Kept = window.sessionStorage) => {
    try {
        kept.setItem(LEFT, path);
    } catch {
        // (No storage: the person presses Send on the front page.)
    }
};
/** The page to go on to from the front page, taken once; null: none. Only one of the bridge's own two pages. */
export const leftFor = (kept: Kept = window.sessionStorage): string | null => {
    try {
        const path = kept.getItem(LEFT);
        kept.removeItem(LEFT);
        return path === SEND || path === HISTORY ? path : null;
    } catch {
        return null;
    }
};
