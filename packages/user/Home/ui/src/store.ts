// THE APP STORE IS WHAT PUTS AN APP IN A DOCK (gofractally/psibase#2485;
// README, decision 36). The apps an account has are rows of the store's
// table on chain (the apps the network pre-adds for everybody, less the ones
// the account removed, then the ones it added), and the dock's list is that
// answer. This file is what the dock makes of the store's answers; nothing
// in it asks anything. Who asks, and how: main.ts, "the store".
//
// The store's client plugin answers (packages/user/AppStore/client-plugin):
// `my_apps()`, `featured()`, `categories()`, `apps(category, search, page)`,
// `add(account)`, `remove(account)`, on a channel the dock opens as that
// app's view (decision 17: a bundled app, and the dock only reports what
// the app itself says). EVERY TEXT OF A CARD IS ITS DEVELOPER'S: the dock
// shows it as text, cut to a length, never as markup.
import { type Who, isThroughHome, mayAskApps, pathThroughHome, throughHome } from "./asks";
import { type Named, isApp } from "./desk";

/** The store's account. */
export const STORE_APP = "appstore";

/** An app as the store's plugin answers it, held to what the dock shows. */
export type StoreCard = {
    account: string;
    /** "": the app is in the account's dock and has no listing in the store. */
    name: string;
    line: string;
    category: string;
    /** The picture's address on the store's own host (`/listing/<account>/icon?v=<id>`), or "". */
    icon: string;
    preAdded: boolean;
};

const MAX_NAME = 40;
const MAX_LINE = 100;
const MAX_CARDS = 200;
/** Only the store's own picture door, with the version it names: nothing else is ever asked of it for a picture. */
const ICON = /^\/listing\/(?=[a-z0-9-]{1,24}(?:\/|$))[a-z0-9]+(?:-[a-z0-9]+)*\/icon(\?v=[A-Za-z0-9]{1,80})?$/;

const line = (value: unknown, most: number) => (typeof value === "string" ? value.replace(/\p{Cc}/gu, " ").trim().slice(0, most) : "");

/** One card of an answer, or nothing where it names no account. */
export const cardOf = (raw: unknown): StoreCard | undefined => {
    const c = (raw ?? {}) as Record<string, unknown>;
    if (!isApp(c.account)) return undefined;
    return {
        account: c.account,
        name: line(c.name, MAX_NAME),
        line: line(c.line, MAX_LINE),
        category: line(c.category, 20).toLowerCase(),
        icon: typeof c.icon === "string" && ICON.test(c.icon) && c.icon.startsWith(`/listing/${c.account}/`) ? c.icon : "",
        preAdded: c.pre_added === true,
    };
};

/** The cards of an answer that is a list (`my_apps`, `featured`), each account once. */
export const cardsOf = (raw: unknown): StoreCard[] => {
    const cards: StoreCard[] = [];
    if (!Array.isArray(raw)) return cards;
    for (const one of raw.slice(0, MAX_CARDS)) {
        const card = cardOf(one);
        if (card && !cards.some((c) => c.account === card.account)) cards.push(card);
    }
    return cards;
};

/** The cards of a page of the store's list (`apps`: a connection), and the cursor to go on from, if there is more. */
export const pageOf = (raw: unknown): { cards: StoreCard[]; next: string | undefined } => {
    const page = (raw ?? {}) as { edges?: unknown; pageInfo?: { hasNextPage?: unknown; endCursor?: unknown }; page_info?: { has_next_page?: unknown; end_cursor?: unknown } };
    const cards = cardsOf(Array.isArray(page.edges) ? page.edges.map((edge) => (edge as { node?: unknown } | null)?.node) : []);
    const more = page.pageInfo?.hasNextPage ?? page.page_info?.has_next_page;
    const cursor = page.pageInfo?.endCursor ?? page.page_info?.end_cursor;
    return { cards, next: more === true && isApp(cursor) ? cursor : undefined };
};

/** An app of the dock: what it is called, its one line, and where its picture is (the dock's own host). */
export type DockApp = Named & { icon?: string };

/**
 * A listing's picture AS THE DOCK ASKS FOR IT: through the dock's own host (`/proxy/appstore/listing/…`), so that
 * the dock's page asks no other app's host and its content policy (`img-src 'self'`) stays as it is. The store
 * answers a picture to anybody. The dock's worker keeps nothing under `/proxy/` (sw-core.ts).
 */
export const pictureOf = (icon: string, who: Who): string => (icon && ICON.test(icon) ? (throughHome(who, STORE_APP, icon) ?? "") : "");

/**
 * THE DOCK'S LIST, from the store's answer for the account (`my_apps`, in its order). A card with a listing is shown
 * by the listing's own name, line and picture. An app with none (a pre-added app whose site is not kept in Files
 * yet, so it cannot be listed) is shown by the name the network's own list gives it (`candidates`: apps.txt); one
 * that has neither is not shown: the dock has nothing true to call it.
 */
/** A card's picture as the dock asks for it, for `who`: none for a visitor (the app then keeps its letter). */
const withPicture = (card: StoreCard, who: Who): { icon?: string } => {
    const icon = card.icon ? pictureOf(card.icon, who) : "";
    return icon ? { icon } : {};
};

export const dockOf = (cards: readonly StoreCard[], candidates: readonly Named[], who: Who): DockApp[] => {
    const apps: DockApp[] = [];
    for (const card of cards) {
        const known = candidates.find((c) => c.app === card.account);
        if (card.name) apps.push({ app: card.account, name: card.name, about: card.line, ...withPicture(card, who) });
        else if (known) apps.push({ ...known });
    }
    return apps;
};

/** A card of the store as an app the dock can name and open (it need not be in the account's dock). */
export const namedOf = (card: StoreCard, who: Who): DockApp | undefined => (card.name ? { app: card.account, name: card.name, about: card.line, ...withPicture(card, who) } : undefined);

/** A category as a person reads it: the store's word, with a capital. Only the store's own words are shown. */
const CATEGORIES: ReadonlySet<string> = new Set(["games", "productivity", "money", "social", "tools", "media", "developer", "network"]);
export const categoriesOf = (raw: unknown): string[] => (Array.isArray(raw) ? [...new Set(raw.filter((c): c is string => typeof c === "string" && CATEGORIES.has(c)))] : []);
export const categoryLabel = (category: string): string => category.charAt(0).toUpperCase() + category.slice(1);

/** What is typed in the search field, as the store's list is asked for it: the start of a name; "" where it cannot be asked. */
export const searchOf = (typed: string): string => {
    const text = typed.trim();
    return text.length > 40 || /["\\\p{Cc}]/u.test(text) ? "" : text;
};

/** The store's page for one app, as a path of the store's site. */
export const storePage = (account: string): string => `/app/${account}`;

// ---------------------------------------------------------------------
// The copy on the device: the dock's list as the store last answered it for an account, for the first picture of
// the next visit. The store's answer replaces it; it is never the truth.

export const DOCK_KEY = "home.dock.v1";
const MAX_KEPT_ACCOUNTS = 12;
export const keptDock = (text: string | null, account: string): DockApp[] | undefined => {
    try {
        const all = JSON.parse(text ?? "null") as Record<string, unknown> | null;
        const list = all?.[account];
        if (!Array.isArray(list)) return undefined;
        const apps: DockApp[] = [];
        for (const one of list.slice(0, MAX_CARDS)) {
            const a = (one ?? {}) as Record<string, unknown>;
            if (!isApp(a.app) || apps.some((x) => x.app === a.app)) continue;
            const name = line(a.name, MAX_NAME);
            if (!name) continue;
            // (A kept picture is an address of the dock's own asking for THIS account, held to that: asks.ts.)
            const icon = mayAskApps(account) && isThroughHome(a.icon, STORE_APP, `/listing/${a.app}/`) && ICON.test(pathThroughHome(a.icon, STORE_APP)) ? a.icon : undefined;
            apps.push({ app: a.app, name, about: line(a.about, MAX_LINE), ...(icon ? { icon } : {}) });
        }
        return apps;
    } catch {
        return undefined;
    }
};
export const keepDock = (text: string | null, account: string, apps: readonly DockApp[]): string => {
    let all: Record<string, unknown> = {};
    try {
        const had = JSON.parse(text ?? "null") as Record<string, unknown> | null;
        if (had && typeof had === "object" && !Array.isArray(had)) all = had;
    } catch {
        // Nothing kept.
    }
    delete all[account];
    const names = Object.keys(all);
    for (const old of names.slice(0, Math.max(0, names.length - (MAX_KEPT_ACCOUNTS - 1)))) delete all[old];
    all[account] = apps;
    return JSON.stringify(all);
};
