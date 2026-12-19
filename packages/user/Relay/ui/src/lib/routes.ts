import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
// WHICH PAGE AN ADDRESS IS. The relay app's page is one document:
//   /                         the networks
//   /network/<name or id>     one network
//   /add?address=…            adding one, the address filled in
//   /approve.html?request=<id>&user=<account>
//                             adding one that another app of this network
//                             asked for: what it asked and where the person
//                             returns to are in the plugin's record, by id;
//                             `user`: the account it was asked as, a hint
//                             for which account to open this app as
export type Route = { page: "list" } | { page: "network"; key: string } | { page: "add"; address: string; request: string; user: string };

export const ADD = "/add";
export const APPROVE = "/approve.html";
export const networkPath = (key: string) => `/network/${encodeURIComponent(key)}`;

export const routeOf = (where: { pathname: string; search: string }): Route => {
    const path = where.pathname.replace(/\/+$/, "") || "/";
    const asked = new URLSearchParams(where.search);
    // (`/approve.html?request=<id>&user=<account>`: where the host sends a person for another app's request.)
    if (path === ADD || path === APPROVE) {
        const user = asked.get("user") ?? "";
        return { page: "add", address: (asked.get("address") ?? "").trim().slice(0, 260), request: (asked.get("request") ?? "").slice(0, 100), user: accountNamePattern.test(user) ? user : "" };
    }
    const network = /^\/network\/([^/]{1,300})$/.exec(path);
    if (network) {
        try {
            return { page: "network", key: decodeURIComponent(network[1]) };
        } catch {
            return { page: "list" };
        }
    }
    return { page: "list" };
};

/** This network's address as the person reached it: this page's host without the app's own name. */
export const thisNetwork = (host: string) => host.split(".").slice(1).join(".");

/** An address as a person types one: a host's name, with a port where it has one. Null: not that. */
export const addressOf = (text: string): string | null => {
    const host = text.trim().toLowerCase().replace(/^https?:\/\//, "").replace(/\/+$/, "");
    return /^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?(:[0-9]{1,5})?$/.test(host) && !host.includes("..") ? host : null;
};
