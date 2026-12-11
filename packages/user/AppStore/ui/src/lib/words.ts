// The page's words and addresses.

/** "games" as "Games". */
export const categoryName = (category: string) => (category ? category[0].toUpperCase() + category.slice(1) : "");

/** A date as a person reads it: "12 Mar 2026". (UTC: the same for everybody.) */
export const dateOf = (seconds: number) => {
    const date = new Date(seconds * 1000);
    const month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][date.getUTCMonth()];
    return `${date.getUTCDate()} ${month} ${date.getUTCFullYear()}`;
};

/** How many accounts added an app, in words. */
export const addedSays = (added: number | string, preAdded: boolean) => {
    if (preAdded) return "On every dock";
    const n = Number(added);
    return n === 1 ? "Added by 1" : `Added by ${n.toLocaleString("en-US")}`;
};

/** The label of the small mark that says how an app's account is controlled; "" for none. */
export const controlLabel = (control: string) =>
    control === "robot" ? "No key" : control === "lock" ? "More than one key" : control === "other" ? "Controlled another way" : "";

/** What the address says is open: the front page, or an app's page. */
export type Route = { app: string | null; terms?: boolean };
export const routeOf = (pathname: string): Route => {
    const match = /^\/app\/([a-z0-9-]{1,18})(\/terms)?\/?$/.exec(pathname);
    return match ? { app: match[1], terms: !!match[2] } : { app: null };
};
export const pathOf = (route: Route) => (route.app ? `/app/${route.app}${route.terms ? "/terms" : ""}` : "/");

/** Where an app opens: its own host, beside this one. */
export const appAddress = (account: string, location: { protocol: string; host: string }) => {
    const root = location.host.split(".").slice(1).join(".");
    return `${location.protocol}//${account}.${root}/`;
};

/** The host of an https address, for showing beside a link; "" if it is not one. */
export const hostOf = (href: string) => {
    const match = /^https:\/\/([a-z0-9.-]+)(?:[:/?#]|$)/i.exec(href);
    return match ? match[1].toLowerCase() : "";
};

/** A failure as a sentence. */
export const why = (error: unknown) => {
    const text = error instanceof Error ? error.message : typeof error === "object" && error && "message" in error ? String((error as { message: unknown }).message) : String(error);
    return text || "That did not work.";
};
