// WHAT THE PAGE SHOWS OF THE PLUGIN: each a live query the plugin answers at
// once and again whenever its answer is another (the plugin's
// `../../client-plugin/api/schema.graphql`; ../../DESIGN.md, "Live
// queries"). The page opens one for as long as it shows what it selects,
// and reads nothing a second time: no call, no event and no timer brings
// an answer.
//
// THIS FILE IS THE SEAM between the page and where the answers come from:
// ./reads-live.ts opens the prepared queries (./queries/*.graphql) on the
// app's client plugin and reads its bytes; the tests' plugin
// (./test/fake-plugin.ts) answers from conversations in memory.
import type { ConvLine, Status } from "@/plugin";

/** What a view holds of one live query, at each answer. */
export type Live<T> = {
    /** What the answer says. undefined: there is none (yet): `error` says why, or it is on its way (while the account's chat seed is not open on this device the plugin has nothing to say of its conversations, and answers when it is). */
    data: T | undefined;
    /** Why there is no answer, in words. */
    error: string | undefined;
    /** The answer holds something of the person's own that is on its way to the chain. */
    pending: boolean;
    /** The node sends the plugin the service's events, so what others send arrives by itself. False: it does not now, and the page says so by a mark. */
    followed: boolean;
};

/** The members of the plugin's `Status` the page shows or acts on. */
export type Stand = Pick<Status, "user" | "unlocked" | "published" | "mismatch" | "key_version" | "pending">;

/** How the account's chat identity stands, and who knocked: answered also before the seed is open. */
export type Standing = { status: Stand; knocks: string[] };

/** A place in the order of the two lists: the plugin's cursor, handed back as it came. Nothing of the page reads it. */
export type Place = string;

/** One page of a list that is read by pages, as its live query answered. */
export type Paged<R, C> = {
    rows: R[];
    /** The list goes on beyond this page. */
    more: boolean;
    /** Where the next page starts from (what it is `after`); null: nowhere (the page has no row). */
    next: C | null;
};

/** One page of `conversations` or of `requests`: the newest first. */
export type ListPage = Paged<ConvLine, Place>;

export type ListName = "conversations" | "requests";

/** Each opens one live query, tells every answer, and returns what closes it. */
export interface ChatReads {
    standing(tell: (now: Live<Standing>) => void): () => void;
    /** `first` lines (the plugin gives at most 100 a page) after the place `after` (null: from the beginning). */
    list(which: ListName, first: number, after: Place | null, tell: (now: Live<ListPage>) => void): () => void;
}
