import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// The landing page's apps section (gofractally/psibase#2438): the apps of
// this network, for someone signed in, as tiles to open.
//
// A VIEW of the landing page's own client plugin (../client-plugin): which
// tiles there are, their order, their names and their one line are what
// `apps` answers. The page adds one thing, the address, and makes it from
// its own host: nothing the plugin (or anything else) says is used as one.
// Layout: ../APPS-MOCK.md.

export type NetworkApp = { app: string; name: string; about: string };

type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
type Connection<T> = { edges: { node: T }[] };

/** What this section has of the plugin: `clientPlugin()` of common-lib is one; the tests give another. */
export interface AppsPlugin {
    call(method: "apps", args: { page: Page }): Promise<Connection<NetworkApp>>;
    onState(handler: (state: { status: string; user: string; session: number }) => void): () => void;
}

/** Where this page is: `location`, or a test's stand-in. */
export type Where = { protocol: string; host: string };

/** An account's name, and so a label of a host name: nothing else is made into an address. */
const ACCOUNT = appNamePattern;

/**
 * `https://<app>.<network host>/`: the network's host is this page's own
 * host less its first label (`www`), port and all. Undefined for a name
 * that is not an account's.
 */
export const addressOf = (app: string, where: Where): string | undefined => {
    if (!ACCOUNT.test(app) || app.endsWith("-")) return undefined;
    const root = where.host.slice(where.host.indexOf(".") + 1);
    return `${where.protocol}//${app}.${root}/`;
};

/** The same without the scheme and the port: what a tile shows under the name. */
const shownAddress = (app: string, where: Where) =>
    `${app}.${where.host.slice(where.host.indexOf(".") + 1).replace(/:\d+$/, "")}`;

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string>, ...kids: (Node | string)[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};

const tile = (app: NetworkApp, href: string, where: Where) => {
    let hue = 0;
    for (const c of app.app) hue = (hue * 31 + c.charCodeAt(0)) % 360;
    const mark = el("span", { class: "mark", "aria-hidden": "true" }, app.name.charAt(0).toUpperCase());
    mark.style.setProperty("--h", String(hue));
    return el(
        "a",
        { class: "card tile", href, "data-network-app": app.app },
        el(
            "div",
            { class: "card-head" },
            mark,
            el("div", { class: "grow" }, el("h3", {}, app.name), el("p", { class: "sub" }, shownAddress(app.app, where))),
        ),
        el("p", { class: "about" }, app.about),
        el("span", { class: "tile-open", "aria-hidden": "true" }, "Open →"),
    );
};

/**
 * Draws the section: a tile for each app, in the order given; no app, no
 * section. An entry whose `app` is not an account's name is left out.
 */
export const drawApps = (section: HTMLElement, apps: NetworkApp[], where: Where) => {
    const box = section.querySelector<HTMLElement>("[data-network-apps]");
    if (!box) return;
    const tiles: HTMLElement[] = [];
    for (const app of apps) {
        const href = addressOf(app.app, where);
        if (href && app.name) tiles.push(tile(app, href, where));
    }
    box.replaceChildren(...tiles);
    section.hidden = tiles.length === 0;
};

/** How often a read that failed is made again, and how long after the failure, in ms. */
const AGAIN = [2000, 5000, 10000];

/**
 * Keeps the section as the plugin has it: read when the plugin is up, and
 * again when the session it answers for is another (another account, or
 * nobody). Nobody signed in: the plugin answers none, and there is no
 * section. A read that fails (the plugin could not be started just then)
 * is made again a few times, then left: no section.
 */
export const showApps = (plugin: AppsPlugin, section: HTMLElement, where: Where, again: number[] = AGAIN) => {
    let round = 0;
    let readFor: string | undefined;
    const read = (mine: number, tries: number) =>
        plugin
            .call("apps", { page: { first: 50, after: null, last: null, before: null } })
            .then((page) => {
                if (mine === round) drawApps(section, page.edges.map((edge) => edge.node), where);
            })
            .catch((error: unknown) => {
                if (mine !== round) return;
                if (tries < again.length) return void setTimeout(() => mine === round && void read(mine, tries + 1), again[tries]);
                console.warn("www: the network's apps could not be read:", error instanceof Error ? error.message : error);
            });
    return plugin.onState((state) => {
        if (state.status === "starting") return;
        const session = `${state.session} ${state.user}`;
        if (session === readFor) return;
        readFor = session;
        const mine = ++round;
        // What was drawn was the session before's.
        drawApps(section, [], where);
        if (state.user) void read(mine, 0);
    });
};
