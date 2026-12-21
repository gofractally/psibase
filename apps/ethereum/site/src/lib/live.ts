// THE PAGE'S LIVE QUERIES (gofractally/psibase#2583), as its views open them.
//
// A view says what it shows as a query, prepared when the page is built
// (../queries/*.graphql, by ../../../build.sh, into ../generated: the
// query's bytes and the types of its variables and of its answer). At run
// time it is constant bytes handed to this app's own client plugin
// (`plugin.live`), which answers at once and again whenever the answer
// changes. Each answer comes as bytes and is read here, typed, at the last
// step. NOTHING HERE ASKS TWICE, LISTENS FOR AN EVENT OF THE PLUGIN'S,
// KEEPS A TIMER, OR DECIDES WHEN TO READ AGAIN.
//
// ONE OPEN QUERY FOR ALL WHO SHOW IT: two components that show the same
// query with the same variables for the same account share one. It is let
// go of when the last of them is gone.
//
// AN ACCOUNT'S ANSWER ONLY: every query of a view that shows one account
// selects `user`, and an answer that names another account is shown to
// nobody.
//
// WHEN IT CANNOT BE HAD: the plugin could not be started, the query ended,
// the answer cannot be read, or the field failed. The view is told why in
// words and can `retry` (the query is opened anew, which is what makes the
// plugin read again what failed, and read again what nobody says a change
// of); it is never left with nothing to show and nothing to press.
import type { PqlTypedQuery } from "psio/pql-runtime";

import type { LivePlugin } from "./plugin";

/** What a view holds of one live query. */
export type Live<T> = {
    /** What the query's answer says; undefined: no answer yet (or none that can be shown). */
    data: T | undefined;
    /** Why there is none, or why a field of it is null, in words; undefined: nothing failed. */
    error: string | undefined;
    /** The block the answer is as of. */
    block: number;
    /** The node sends the plugin its events: changes made elsewhere arrive by themselves. */
    followed: boolean;
};

const WAITING: Live<never> = { data: undefined, error: undefined, block: 0, followed: false };

type Entry = {
    state: Live<unknown>;
    listeners: Set<() => void>;
    open: () => void;
    close: () => void;
};

// (The plugin that answers is the one the network's host started for this person, which every tab of the network
// shares and keeps for as long as one of them is open: reloading this page alone leaves the older plugin running.)
const UPDATED = "Ethereum was updated while it was open. Close every tab of this network, then open it again.";
const ENDED = "The bridge stopped answering.";

/** The open queries of one plugin. */
const opened = new WeakMap<LivePlugin, Map<string, Entry>>();
const of = (plugin: LivePlugin): Map<string, Entry> => {
    let entries = opened.get(plugin);
    if (!entries) opened.set(plugin, (entries = new Map()));
    return entries;
};

/** What the answer names as its account, where the query selects it. */
const userOf = (data: unknown): string | undefined => {
    const user = (data as { user?: unknown } | null)?.user;
    return typeof user === "string" ? user : undefined;
};

const make = <V extends object, D>(plugin: LivePlugin, query: PqlTypedQuery<V, D>, variables: V, user: string | null): Entry => {
    let stop: (() => void) | undefined;
    let stops: (() => void)[] = [];
    const entry: Entry = {
        state: WAITING,
        listeners: new Set(),
        open: () => {
            stop?.();
            stop = undefined;
            set(WAITING);
            try {
                stop = plugin.live(query.request(variables), onItem, (error) => {
                    stop = undefined;
                    set({ ...WAITING, error: error || ENDED });
                });
                if (stops.length === 0) {
                    // The session this was asked of is over (another account, or the plugin was started again):
                    // what was read is void, and it is asked anew.
                    stops = [plugin.onSession(() => entry.open())];
                }
            } catch (e) {
                return set({ ...WAITING, error: (e as Error)?.message || String(e) });
            }
        },
        close: () => {
            stop?.();
            stop = undefined;
            stops.forEach((end) => end());
            stops = [];
        },
    };
    const set = (state: Live<unknown>) => {
        entry.state = state;
        entry.listeners.forEach((tell) => tell());
    };
    const onItem = (item: { block: number; followed: boolean; answer: Uint8Array }) => {
        let answer;
        try {
            answer = query.read(item.answer);
        } catch (e) {
            return set({ ...WAITING, error: (e as Error)?.message || String(e) });
        }
        if (answer.kind === "otherDefinitions") return set({ ...WAITING, error: UPDATED });
        if (answer.kind === "refused") return set({ ...WAITING, error: answer.reason });
        // (An answer for another account than the page shows is nobody's.)
        const named = userOf(answer.data);
        if (user !== null && named !== undefined && named !== user) return set(WAITING);
        set({
            data: answer.data ?? undefined,
            // (A field that failed is null in the data: its reason is here.)
            error: answer.errors[0]?.message,
            block: item.block,
            followed: item.followed,
        });
    };
    return entry;
};

/** What names one open query: the query, the account it is for, and its variables. */
export const keyOf = (name: string, user: string | null, variables: object): string =>
    JSON.stringify([name, user, variables], (_, v: unknown) => (typeof v === "bigint" ? `${v}n` : v));

/**
 * Keeps one prepared query open for `user` (null: a query of what is
 * anybody's to see) for as long as somebody watches it. `tell` is called
 * whenever what `read` returns changed.
 */
export const watchLive = <V extends object, D>(
    plugin: LivePlugin,
    name: string,
    query: PqlTypedQuery<V, D>,
    variables: V,
    user: string | null,
    tell: () => void,
): { read: () => Live<D>; retry: () => void; stop: () => void } => {
    const entries = of(plugin);
    const key = keyOf(name, user, variables);
    let entry = entries.get(key);
    if (!entry) {
        entry = make(plugin, query, variables, user);
        entries.set(key, entry);
        entry.open();
    }
    const held = entry;
    held.listeners.add(tell);
    return {
        read: () => held.state as Live<D>,
        retry: () => held.open(),
        stop: () => {
            held.listeners.delete(tell);
            if (held.listeners.size !== 0 || entries.get(key) !== held) return;
            entries.delete(key);
            held.close();
        },
    };
};
