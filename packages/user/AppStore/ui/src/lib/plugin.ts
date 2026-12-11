// The app store's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. The page is a VIEW of it.
import type { ClientPluginState } from "@psibase/common-lib";

export type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};
export type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo: { hasNextPage: boolean; endCursor?: string | null };
};

/** An app as a card shows it. Every text in it is the developer's: text, never markup. */
export type Card = {
    account: string;
    name: string;
    line: string;
    category: string;
    /** The addresses of its icon and of its banner on this host; "" for one it has not. */
    icon: string;
    banner: string;
    /** "" (nothing is shown), "robot", "lock" or "other". */
    control: string;
    added: number | string;
    pre_added: boolean;
    /** Seconds since 1970. */
    published: number;
    updated: number;
};

export type WorksWith = { account: string; name: string; reason: string };

export type AppPage = {
    card: Card;
    developer_name: string;
    control_says: string;
    /** Markdown, as text. */
    about: string;
    shots: string[];
    works_with: WorksWith[];
    /** An https link, or "". */
    source: string;
    /** The app's terms of service: its own markdown, as text. "" for none. */
    terms: string;
    mine: boolean;
};

export type Methods = {
    categories: { args: Record<string, never>; result: string[] };
    featured: { args: Record<string, never>; result: Card[] };
    apps: { args: { category: string; search: string; page: Page }; result: Connection<Card> };
    app: { args: { account: string }; result: AppPage | null };
    /** The signed-in account's own apps, in a dock's order (the dock asks this; the page does not). */
    my_apps: { args: Record<string, never>; result: Card[] };
    add: { args: { account: string }; result: string };
    remove: { args: { account: string }; result: string };
};

export type Events = {
    changed: { account: string };
};

export interface StorePlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

export const PAGE_SIZE = 24;
export const firstPage = (after: string | null = null): Page => ({ first: PAGE_SIZE, after, last: null, before: null });
