// THE PAGE'S LIVE QUERIES (gofractally/psibase#2583), as its views open them.
//
// A view says what it shows as a query, prepared when the page is built
// (src/queries/*.graphql, by the build step `psibase_page_queries`: the
// query's bytes and the types of its variables and of its answer). At run
// time it is constant bytes handed to this app's own client plugin
// (`plugin.live`), which answers at once and again whenever the answer
// changes. Each answer comes as bytes and is read here, typed, at the last
// step. NOTHING HERE ASKS TWICE, LISTENS FOR AN EVENT OF THE PLUGIN'S,
// KEEPS A TIMER THAT READS, OR DECIDES WHEN TO READ AGAIN.
//
// ONE OPEN QUERY FOR ALL WHO SHOW IT: two components that show the same
// query with the same variables for the same account share one. When the
// last of them is gone it stays open for a while (`linger`), still answered
// by the plugin's events: the one timer here CLOSES an idle query; it reads
// nothing.
//
// AN ACCOUNT'S ANSWER ONLY: every query of a view that shows one account
// selects `user`, and an answer that names another account is shown to
// nobody.
//
// WHEN IT CANNOT BE HAD: the plugin could not be started, the query ended,
// the answer cannot be read, or the field failed. The view is told why in
// words and can `retry` (the query is opened anew, which is what makes the
// plugin read again what failed); it is never left with nothing to show and
// nothing to press.
import type { PqlTypedQuery } from "psio/pql-runtime";

import type { ResourcesPlugin } from "./plugin";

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

/** How long a query nobody watches any more stays open before it is let go of (a timed CLOSE: nothing is read by it). */
export const LINGER_MS = 5 * 60 * 1000;

const UPDATED = "The Resources app was updated. Reload this page.";
const ENDED = "The Resources app stopped answering.";

/** The open queries of one plugin, and those nobody watches with the timer that lets go of each. */
type Open = { entries: Map<string, Entry>; lingering: Map<string, ReturnType<typeof setTimeout>> };
const opened = new WeakMap<ResourcesPlugin, Open>();
const of = (plugin: ResourcesPlugin): Open => {
    let open = opened.get(plugin);
    if (!open) opened.set(plugin, (open = { entries: new Map(), lingering: new Map() }));
    return open;
};

/** What the answer names as its account, where the query selects it. */
const userOf = (data: unknown): string | undefined => {
    const user = (data as { user?: unknown } | null)?.user;
    return typeof user === "string" ? user : undefined;
};

const make = <V extends object, D>(plugin: ResourcesPlugin, query: PqlTypedQuery<V, D>, variables: V, user: string | null): Entry => {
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

/**
 * Keeps one prepared query open for `user` (null: a query of what is
 * anybody's to see) for as long as somebody watches it. `tell` is called
 * whenever what `read` returns changed. `linger`: how long it stays open
 * once nobody watches (0: it is let go of at once).
 */
export const watchLive = <V extends object, D>(
    plugin: ResourcesPlugin,
    name: string,
    query: PqlTypedQuery<V, D>,
    variables: V,
    user: string | null,
    tell: () => void,
    linger: number = LINGER_MS,
): { read: () => Live<D>; retry: () => void; stop: () => void } => {
    const { entries, lingering } = of(plugin);
    const key = JSON.stringify([name, user, variables], (_, v: unknown) => (typeof v === "bigint" ? `${v}n` : v));
    // (Watched again: it is not let go of.)
    const leaving = lingering.get(key);
    if (leaving !== undefined) {
        clearTimeout(leaving);
        lingering.delete(key);
    }
    let entry = entries.get(key);
    if (!entry) {
        entry = make(plugin, query, variables, user);
        entries.set(key, entry);
        entry.open();
    }
    const held = entry;
    held.listeners.add(tell);
    const letGo = () => {
        lingering.delete(key);
        if (held.listeners.size === 0 && entries.get(key) === held) {
            entries.delete(key);
            held.close();
        }
    };
    return {
        read: () => held.state as Live<D>,
        retry: () => held.open(),
        stop: () => {
            held.listeners.delete(tell);
            if (held.listeners.size !== 0 || entries.get(key) !== held || lingering.has(key)) return;
            if (linger <= 0) return letGo();
            lingering.set(key, setTimeout(letGo, linger));
        },
    };
};

/** Lets go of every query nobody watches, now (a test's own tidying). */
export const letGoOfIdle = (plugin: ResourcesPlugin) => {
    const { entries, lingering } = of(plugin);
    for (const [key, timer] of [...lingering]) {
        clearTimeout(timer);
        lingering.delete(key);
        const entry = entries.get(key);
        if (entry && entry.listeners.size === 0) {
            entries.delete(key);
            entry.close();
        }
    }
};

/**
 * A record of a live answer AS THE PAGE'S COMPONENTS NAME ITS MEMBERS (in
 * snake case, as the plugin's records are declared; an answer names them in
 * camel case, as GraphQL does), a 64-bit number as a bare number up to
 * 2^53 - 1 and as its decimal digits beyond.
 */
export const written = (value: unknown): unknown => {
    if (typeof value === "bigint") return value <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(value) : value.toString();
    if (Array.isArray(value)) return value.map(written);
    if (value === null || typeof value !== "object") return value;
    if (Object.getPrototypeOf(value) !== Object.prototype) return value;
    return Object.fromEntries(
        Object.entries(value).map(([key, member]) => [key.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`), written(member)]),
    );
};
