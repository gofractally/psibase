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

/** How many reviews, in words. */
export const reviewsSay = (reviews: number | string) => {
    const n = Number(reviews);
    return n === 1 ? "1 review" : `${n.toLocaleString("en-US")} reviews`;
};

/** A card's rating: "4.6 (212)" beside a star; "" where nobody reviewed the app (never "0.0"). */
export const ratingSays = (average: string, reviews: number | string) => (Number(reviews) > 0 && average ? `${average} (${Number(reviews).toLocaleString("en-US")})` : "");

/** The most characters of a review (the service's `MAX_REVIEW_CHARS`). */
export const MAX_REVIEW_CHARS = 1000;
/** A review's length as the store counts it: characters of the text as it is sent (one kind of line break, no space at either end). */
export const reviewLength = (text: string) => [...text.replace(/\r\n?/g, "\n").trim()].length;

/** The label of the small mark that says how an app's account is controlled; "" for none. */
export const controlLabel = (control: string) =>
    control === "robot" ? "No key" : control === "lock" ? "More than one key" : control === "other" ? "Controlled another way" : "";

/** What the address says is open: the front page, or an app's page. */
export type Route = { app: string | null; terms?: boolean };
export const routeOf = (pathname: string): Route => {
    const match = /^\/app\/((?=[a-z0-9-]{1,24}(?:\/|$))[a-z0-9]+(?:-[a-z0-9]+)*)(\/terms)?\/?$/.exec(pathname);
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

/**
 * A failure as a sentence. Two kinds of failure are the person's own answer to a question another app's page put
 * to them (adding an app: Files asks), and are said without the kind and the request's id in front: a no
 * (`declined: …`), and a question that still waits (`needs-user: <app> <request>: …`).
 */
export const why = (error: unknown) => {
    const text = error instanceof Error ? error.message : typeof error === "object" && error && "message" in error ? String((error as { message: unknown }).message) : String(error);
    const said = text.replace(/^declined: /, "").replace(/^needs-user: [a-z0-9-]+ [A-Za-z0-9_-]+: /, "");
    return said || "That did not work.";
};
