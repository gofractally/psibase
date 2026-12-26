// The app store's client plugin (../../client-plugin/api/src/lib.rs and
// src/live.rs), as this page uses it. The page is a VIEW of it: everything
// shown is the answer of one of its live queries (the records below, as the
// plugin declares them), and each of the page's commands is one of these
// methods. Nothing else is asked of anything.
import type { ClientPluginState } from "@psibase/common-lib";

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
    /** How many reviews it has, and their average to one decimal ("4.6"); 0 and "" for none. */
    reviews: number | string;
    average: string;
};

/** How an app is rated. `bars`: how many reviews gave 5, 4, 3, 2 and 1 stars. */
export type Rating = { reviews: number | string; average: string; bars: number[] };

/** A review: somebody else's words. `text` is PLAIN TEXT: shown as text, never as markup. */
export type Review = { account: string; name: string; stars: number; time: number; text: string };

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
    rating: Rating;
    /** The signed-in account's own review, if it wrote one. */
    my_review: Review | null;
    /** The sentence that says what the app may keep in a person's files once added, or why it cannot be added. */
    storage_says: string;
    /** Whether that can be granted. False: the app is not added, and `storage_says` says why. */
    fits: boolean;
};

/**
 * WHAT THE PAGE ASKS THE PLUGIN TO DO: its intents. Everything the page
 * SHOWS is a live query's answer (lib/live.ts, src/queries); nothing is read
 * by a call.
 */
export type Methods = {
    add: { args: { account: string }; result: string };
    remove: { args: { account: string }; result: string };
    review: { args: { account: string; stars: number; text: string }; result: string };
    remove_review: { args: { account: string }; result: string };
};

/** One answer of a live query, as the page's host hands it on: the answer's bytes are read by the query's own reader. */
export type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };

export interface StorePlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    /** Opens a live query (the bytes of a prepared request); returns what lets go of it. */
    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** The front page shows 24 cards, and 24 more at each "Show more". */
export const PAGE_SIZE = 24;
/** Reviews are shown 20 at a time. */
export const REVIEWS_PAGE = 20;
