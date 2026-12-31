import type { LimitName } from "./words";

export type ProposeKind = "admit" | "remove" | "set" | "most" | "snapshots" | "limit" | "freeze" | "unfreeze";
const PROPOSE: ProposeKind[] = ["admit", "remove", "set", "most", "snapshots", "limit", "freeze", "unfreeze"];
const LIMIT_NAMES: LimitName[] = ["block", "calls", "services", "events"];

export type Route =
    | { view: "overview" }
    | { view: "decisions" }
    | { view: "decision"; id: number }
    | { view: "propose"; kind?: ProposeKind; what?: string }
    | { view: "producers" }
    | { view: "producer"; account: string }
    | { view: "node"; part?: "key" | "leave" }
    | { view: "releases" }
    | { view: "release"; place: string }
    | { view: "upgrade"; result: number }
    | { view: "service"; account: string }
    | { view: "settings" }
    | { view: "repair" }
    | { view: "past" }
    | { view: "done" }
    | { view: "about"; section?: string };

const numberOf = (text: string | undefined): number | null => {
    if (!text || !/^(0|[1-9][0-9]{0,9})$/.test(text)) return null;
    const n = Number(text);
    return n <= 0xffffffff ? n : null;
};
const ACCOUNT = /^[a-z0-9#+-]{1,40}$/;
const PLACE = /^[0-9A-HJKMNP-TV-Z]{12}$/;
const SECTION = /^[a-z-]{1,24}$/;

export const routeOf = (pathname: string): Route => {
    const [view = "", a, b, ...more] = pathname.replace(/^\/+|\/+$/g, "").split("/");
    const overview: Route = { view: "overview" };
    if (more.length) return overview;
    const none = a === undefined;
    const one = !none && b === undefined;
    switch (view) {
        case "decisions":
        case "producers":
        case "releases":
        case "settings":
        case "repair":
        case "past":
        case "done":
            return none ? { view } : overview;
        case "candidates":
            return none ? { view: "producers" } : overview;
        case "decision":
        case "upgrade": {
            const n = one ? numberOf(a) : null;
            if (n === null) return overview;
            return view === "decision" ? { view, id: n } : { view, result: n };
        }
        case "producer":
        case "candidate":
            return one && ACCOUNT.test(a) ? { view: "producer", account: a } : overview;
        case "service":
            return one && ACCOUNT.test(a) ? { view, account: a } : overview;
        case "release":
            return one && PLACE.test(a) ? { view, place: a } : overview;
        case "node":
            if (none) return { view };
            return one && (a === "key" || a === "leave") ? { view, part: a } : overview;
        case "register":
            return none ? { view: "node" } : overview;
        case "about":
            if (none) return { view };
            return one && SECTION.test(a) ? { view, section: a } : overview;
        case "propose": {
            if (none) return { view };
            const kind = PROPOSE.find((k) => k === a);
            if (!kind) return overview;
            if (b === undefined) return { view, kind };
            if (kind === "limit") return LIMIT_NAMES.some((name) => name === b) ? { view, kind, what: b } : overview;
            if (kind === "admit" || kind === "remove" || kind === "freeze" || kind === "unfreeze") return ACCOUNT.test(b) ? { view, kind, what: b } : overview;
            return overview;
        }
        default:
            return overview;
    }
};

export const pathOf = (route: Route): string => {
    switch (route.view) {
        case "overview":
            return "/";
        case "decision":
            return `/decision/${route.id}`;
        case "upgrade":
            return `/upgrade/${route.result}`;
        case "producer":
        case "service":
            return `/${route.view}/${route.account}`;
        case "release":
            return `/release/${route.place}`;
        case "node":
            return route.part ? `/node/${route.part}` : "/node";
        case "about":
            return route.section ? `/about/${route.section}` : "/about";
        case "propose":
            return `/propose${route.kind ? `/${route.kind}${route.what ? `/${route.what}` : ""}` : ""}`;
        default:
            return `/${route.view}`;
    }
};

export const sectionOf = (route: Route): Route["view"] => {
    switch (route.view) {
        case "decision":
        case "propose":
            return "decisions";
        case "producer":
        case "node":
            return "producers";
        case "release":
        case "upgrade":
        case "service":
            return "releases";
        default:
            return route.view;
    }
};
