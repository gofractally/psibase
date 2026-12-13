// WHERE THE PAGE IS, as its address says it (so the dock's Back, a link and a reload all land in the same place):
//
//   /                      the inbox
//   /f/<folder>            another folder (`starred`, `sent`, …, `label:<name>`)
//   /t/<thread>            a thread
//   /compose               a new message; ?draft=<id>: that draft; ?reply=<id>&how=reply|all|forward: an answer
//   /settings
//
// `?q=<words>` on a list: what is searched for. `?f=<folder>` on a thread or a message being written: the list it
// was opened from, which is where "back" goes.
import { useCallback, useEffect, useState } from "react";

export type Route =
    | { at: "list"; folder: string; query: string }
    | { at: "thread"; thread: string; folder: string; query: string }
    | { at: "compose"; draft: string; reply: string; how: "reply" | "all" | "forward"; folder: string; to: string }
    | { at: "settings" };

export const parse = (path: string, search: string): Route => {
    const params = new URLSearchParams(search);
    const folder = params.get("f") || "inbox";
    const query = params.get("q") ?? "";
    const parts = path.split("/").filter(Boolean).map(decodeURIComponent);
    if (parts[0] === "t" && /^[0-9a-f]{32}$/.test(parts[1] ?? "")) return { at: "thread", thread: parts[1], folder, query };
    if (parts[0] === "compose") {
        const how = params.get("how");
        return { at: "compose", draft: params.get("draft") ?? "", reply: params.get("reply") ?? "", how: how === "all" || how === "forward" ? how : "reply", folder, to: params.get("to") ?? "" };
    }
    if (parts[0] === "settings") return { at: "settings" };
    if (parts[0] === "f" && parts[1]) return { at: "list", folder: parts[1], query };
    return { at: "list", folder: "inbox", query };
};

const withParams = (path: string, params: Record<string, string>) => {
    const search = new URLSearchParams(Object.entries(params).filter(([, value]) => value)).toString();
    return search ? `${path}?${search}` : path;
};

export const write = (route: Route): string => {
    switch (route.at) {
        case "list":
            return withParams(route.folder === "inbox" ? "/" : `/f/${encodeURIComponent(route.folder)}`, { q: route.query });
        case "thread":
            return withParams(`/t/${route.thread}`, { f: route.folder === "inbox" ? "" : route.folder, q: route.query });
        case "compose":
            return withParams("/compose", { draft: route.draft, reply: route.reply, how: route.reply ? route.how : "", f: route.folder === "inbox" ? "" : route.folder, to: route.to });
        case "settings":
            return "/settings";
    }
};

/** The route, and how to go to another (`replace`: in place of this one, as a search being typed does). */
export const useRoute = (): [Route, (to: Route, replace?: boolean) => void] => {
    const read = () => parse(window.location.pathname, window.location.search);
    const [route, setRoute] = useState<Route>(read);
    useEffect(() => {
        const moved = () => setRoute(read());
        window.addEventListener("popstate", moved);
        return () => window.removeEventListener("popstate", moved);
    }, []);
    const go = useCallback((to: Route, replace = false) => {
        const address = write(to);
        if (address !== window.location.pathname + window.location.search) window.history[replace ? "replaceState" : "pushState"](null, "", address);
        setRoute(to);
    }, []);
    return [route, go];
};
