// THE NFT PLUGIN'S LIVE QUERY, for the Nifty page.
//
// The query was prepared when the page was built (queries/mine.graphql, by the build step `psibase_page_queries`:
// the query's bytes and the types of its answer, in generated/). At run time it is constant bytes handed to
// `clientPlugin().live`, and each answer's bytes are read with the reader made for that query. Nothing here is
// compiled, and nothing is asked twice: a watch is answered now and again whenever the plugin says what it selects
// changed.
//
// A watch follows the session: it is open while somebody is signed in, and opened anew when the account changes or
// the plugin is started again (what was read is void then).
import { type ClientPluginState, clientPlugin } from "@psibase/common-lib";
import type { PqlTypedQuery } from "psio/pql-runtime";

import { mineQuery } from "./generated/mine.pql";
import type { Live, Mine } from "./hooks";

/** The plugin's intents (../../client-plugin/api/src/lib.rs). Each answers the id of the transaction it sent. */
export type Methods = {
    mint: { args: Record<string, never>; result: string };
    give: { args: { id: number; to: string; memo: string }; result: string };
    take: { args: { id: number; memo: string }; result: string };
    take_back: { args: { id: number; memo: string }; result: string };
    burn: { args: { id: number }; result: string };
    set_auto_accept: { args: { issuer: string; on: boolean }; result: string };
};

export const plugin = clientPlugin<Methods, Record<string, never>>();

const UPDATED = "Nifty was updated. Reload this page.";

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) =>
    message === "not-signed-in" ? "Sign in first." : message === undefined || message === "" ? "It could not be read." : message;

/** Each open watch's way to ask again (`retry`). */
const asksAgain = new Set<() => void>();

/**
 * EVERY WATCH IS ASKED FOR AGAIN, now: the person pressed for it after an answer that could not be read (the plugin
 * could not be started, or the query ended). A live query asked for is what has the supervisor start the plugin if
 * it is not started; nothing is asked on a timer.
 */
export const retry = () => {
    for (const again of [...asksAgain]) again();
};

/**
 * Keeps one prepared query open for as long as somebody is signed in. `pick` takes what the page shows out of the
 * answer's data; undefined: the answer does not have it (the first field error is the reason).
 */
const watch = <Variables extends object, Data, T>(query: PqlTypedQuery<Variables, Data>, variables: Variables, pick: (data: Data) => T | undefined, onItem: (item: Live<T>) => void): (() => void) => {
    let stop: (() => void) | undefined;
    let user: string | undefined;
    const open = () => {
        stop?.();
        stop = plugin.live(
            query.request(...([variables] as Parameters<typeof query.request>)),
            (item) => {
                const marks = { pending: item.pending, followed: item.followed };
                let read;
                try {
                    read = query.read(item.answer);
                } catch (e) {
                    return onItem({ ...marks, error: (e as Error)?.message || String(e) });
                }
                if (read.kind === "otherDefinitions") return onItem({ ...marks, error: UPDATED });
                if (read.kind === "refused") return onItem({ ...marks, error: said(read.reason) });
                // (A field that failed is null in the data, and its reason is the answer's first error.)
                const picked = read.data ? pick(read.data) : undefined;
                if (picked !== undefined) return onItem({ ...marks, data: picked });
                onItem({ ...marks, error: said(read.errors[0]?.message) });
            },
            (error) => onItem({ pending: false, followed: false, error: said(error ?? "It ended.") }),
        );
    };
    const follow = (state: ClientPluginState) => {
        const now = state.status === "starting" ? undefined : state.user;
        if (now === user) return;
        user = now;
        stop?.();
        stop = undefined;
        if (user) open();
    };
    const again = () => {
        if (user) open();
    };
    asksAgain.add(again);
    const stops = [
        () => void asksAgain.delete(again),
        plugin.onState(follow),
        // The plugin was started again, or the account changed: what was read is void, and it is asked anew.
        plugin.onSession((state) => {
            user = undefined;
            follow(state);
        }),
    ];
    return () => {
        for (const end of stops) end();
        stop?.();
    };
};

/** What the signed-in account has: its NFTs, the offers to it, the issuers it accepts at once. */
export const watchMine = (onItem: (item: Live<Mine>) => void) => watch(mineQuery, {}, (data): Mine | undefined => data.mine ?? undefined, onItem);
