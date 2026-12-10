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
