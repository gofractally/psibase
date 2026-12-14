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
    | { page: "history" };

/** Where Send lives and History lives. */
export const SEND = "/send";
export const HISTORY = "/history";

export const routeOf = (where: { pathname: string; search: string }): Route => {
    const path = where.pathname.replace(/\/+$/, "") || "/";
    const asked = new URLSearchParams(where.search);
    if (path === SEND) return { page: "send" };
    if (path === HISTORY || path === "/account" || path === "/receive") return { page: "history" };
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

/**
 * GOING ON to one of the bridge's own pages without a press. On a tab of
 * its own the page puts the other in its place. In a frame (the dock's) it
 * loads nothing itself: the dock is asked to, and a refusal leaves the
 * person on the front page, where Send is one press away.
 */
export type Ways = { replace: (path: string) => void; ask: (path: string) => Promise<unknown> };
export const goOn = (path: string, framed: boolean, ways: Ways): void => {
    if (framed) void ways.ask(path).catch(() => undefined);
    else ways.replace(path);
};
