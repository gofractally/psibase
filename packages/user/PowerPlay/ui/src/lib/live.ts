// THE PAGE'S LIVE QUERIES (gofractally/psibase#2583).
//
// The page says what it shows of the chain as queries, prepared when it is built (queries/*.graphql, by
// the build step `psibase_page_queries`: each query's bytes and the types of its variables and of its
// answer, in generated/). At run time a query is constant bytes handed to this app's own client plugin
// (`plugin.live`), which answers at once and again whenever the answer changes. Each answer comes as
// bytes and is read here, typed, at the last step. NOTHING HERE ASKS TWICE, LISTENS FOR AN EVENT, OR
// READS BECAUSE TIME PASSED: a query is opened anew only when the page means another question (other
// variables: the window of now moved on) or when the session it was asked of is over.
import type { PqlTypedQuery } from "psio/pql-runtime";

import type { PowerPlayPlugin } from "./plugin";

/** What the page holds of one live query. */
export type Answer<T> = {
    /** What the query's answer says; undefined: no answer yet, or none that can be shown. */
    data: T | undefined;
    /** Why there is none, or why a field of it is null, in words; undefined: nothing failed. */
    error: string | undefined;
    /** The answer includes what the person did and the chain has not yet said. */
    pending: boolean;
    /** The node sends the plugin its events: changes made elsewhere arrive by themselves. */
    followed: boolean;
};

export const WAITING: Answer<never> = { data: undefined, error: undefined, pending: false, followed: false };

// (The page and the app's plugin are of different versions. The plugin runs once for every open tab of
// the network and is not replaced while one of them stays open, gofractally/psibase#2705: loading this
// page again changes nothing.)
export const UPDATED = "PoWer Play was updated. Close every tab of this network, then open it again. Reloading is not enough.";
const ENDED = "PoWer Play stopped answering.";

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) => (message === undefined || message === "" ? ENDED : message);

/**
 * Keeps one prepared query open, with these variables, until the stop it returns is called. `tell` is
 * handed every answer as the page holds it. When the session it was asked of is over (another account,
 * or the plugin was started again) what was read is void: `tell` is handed WAITING and the query is
 * asked anew.
 */
export const watch = <V extends object, D>(plugin: PowerPlayPlugin, query: PqlTypedQuery<V, D>, variables: V, tell: (answer: Answer<D>) => void): (() => void) => {
    let stop: (() => void) | undefined;
    let over = false;
    const onItem = (item: { pending: boolean; followed: boolean; answer: Uint8Array }) => {
        let read;
        try {
            read = query.read(item.answer);
        } catch (e) {
            return tell({ ...WAITING, error: (e as Error)?.message || String(e) });
        }
        if (read.kind === "otherDefinitions") return tell({ ...WAITING, error: UPDATED });
        if (read.kind === "refused") return tell({ ...WAITING, error: read.reason });
        // (A field that failed is null in the data: its reason is the first error.)
        tell({ data: read.data ?? undefined, error: read.errors[0]?.message, pending: item.pending, followed: item.followed });
    };
    const open = () => {
        stop?.();
        stop = undefined;
        if (over) return;
        try {
            stop = plugin.live(query.request(...([variables] as Parameters<typeof query.request>)), onItem, (error) => {
                stop = undefined;
                tell({ ...WAITING, error: said(error) });
            });
        } catch (e) {
            tell({ ...WAITING, error: (e as Error)?.message || String(e) });
        }
    };
    const endSession = plugin.onSession(() => {
        tell(WAITING);
        open();
    });
    open();
    return () => {
        over = true;
        endSession();
        stop?.();
        stop = undefined;
    };
};
