// THE PROFILES PLUGIN'S LIVE QUERIES, for this app's pages (index, approve, welcome).
//
// Each query was prepared when the page was built (queries/*.graphql, pql-prepared.vite.ts): at run time it is
// constant bytes handed to `clientPlugin().live`, and each answer's bytes are read with the reader made for that
// query (psio's `loadPrepared`). Nothing here is compiled, and nothing is asked twice: a watch is answered now and
// again whenever the plugin says what it selects changed.
//
// A watch follows the session: it is open while somebody is signed in, and opened anew when the account changes or
// the plugin is started again (what was read is void then).
import { type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import { type PqlArtifact, PqlPrepared, loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import type { Asking, Decisions, Live, Mine } from "./hooks";
import decisionsQuery from "./queries/decisions.graphql";
import meQuery from "./queries/me.graphql";
import requestQuery from "./queries/request.graphql";

export type Methods = {
    save: { args: { profile: { display_name: string; bio: string } | null; provider: string | null }; result: string };
    /** `image`: the picture's bytes, as bytes (a call carries a `Uint8Array` beside its other arguments; it is never text or numbers on the way). */
    set_picture: { args: { image: Uint8Array; content_type: string }; result: string };
    remove_picture: { args: Record<string, never>; result: string };
    revoke: { args: { app: string }; result: null };
    grant: { args: { app: string }; result: null };
    ask_again: { args: { app: string }; result: null };
    answer_request: { args: { id: string; allow: boolean }; result: null };
};

/**
 * The pages' plugin, made when it is first asked and not when this file is loaded: a page's entry loads this file
 * before it knows whether it stays (main.ts, welcome.ts: at this app's own address the tab goes to Home and nothing
 * is made). `clientPlugin` hands back the one connection each time.
 */
export const livePlugin = () => clientPlugin<Methods, Record<string, never>>();

// What each query's answer is, as its reader hands it over (the names are the schema's).
type MeData = {
    me: {
        account: string;
        displayName: string;
        bio: string;
        picture: string;
        pictureBlock: number;
        unsavedPicture: { contentType: string; image: number[] } | null;
        provider: string;
    } | null;
};
type GrantedData = { app: string; since: number };
type AskingData = { id: string; app: string; origin: string; account: string; why: string; askedAt: number };
type DecisionsData = { permissions: GrantedData[] | null; declined: GrantedData[] | null; requests: AskingData[] | null };
type RequestData = { request: AskingData | null };

const UPDATED = "Profile was updated. Reload this page.";

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) =>
    message === "not-signed-in" ? "Sign in first." : message === undefined || message === "" ? "It could not be read." : message;


/**
 * Keeps one prepared query open for as long as somebody is signed in. `pick` takes what the page shows out of the
 * answer's data; undefined: the answer does not have it (the first field error is the reason).
 */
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

const watch = <Variables extends object, Data, T>(artifact: PqlArtifact, values: Variables, pick: (data: Data) => T | undefined, onItem: (item: Live<T>) => void): (() => void) => {
    const prepared = loadPrepared<Variables, Data>(artifact);
    let stop: (() => void) | undefined;
    let user: string | undefined;
    const open = () => {
        stop?.();
        stop = livePlugin().live(
            prepared.request(values),
            (item) => {
                let answer;
                try {
                    answer = prepared.read(item.answer);
                } catch (e) {
                    return onItem({ pending: item.pending, followed: item.followed, error: (e as Error)?.message ?? String(e) });
                }
                // (A field that failed is null in the data, and its reason is the answer's first error.)
                const message = answer.errors?.[0]?.message;
                const picked = answer.data ? pick(answer.data) : undefined;
                if (picked !== undefined) return onItem({ pending: item.pending, followed: item.followed, data: picked });
                onItem({ pending: item.pending, followed: item.followed, error: PqlPrepared.otherDefinitions(item.answer) ? UPDATED : said(message) });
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
        livePlugin().onState(follow),
        // The plugin was started again, or the account changed: what was read is void, and it is asked anew.
        livePlugin().onSession((state) => {
            user = undefined;
            follow(state);
        }),
    ];
    return () => {
        for (const end of stops) end();
        stop?.();
    };
};

export const watchMine = (onItem: (item: Live<Mine>) => void) =>
    watch<Record<string, never>, MeData, Mine>(
        meQuery,
        {},
        (data) =>
            data.me
                ? {
                      ...data.me,
                      // (A LIVE ANSWER's picture: the answer itself came as bytes, and psio's typed reader of it
                      // hands a byte list as a list of numbers. Made bytes again here, until that reader gives them.)
                      unsavedPicture: data.me.unsavedPicture && { contentType: data.me.unsavedPicture.contentType, image: Uint8Array.from(data.me.unsavedPicture.image) },
                  }
                : undefined,
        onItem,
    );

export const watchDecisions = (onItem: (item: Live<Decisions>) => void) =>
    watch<Record<string, never>, DecisionsData, Decisions>(
        decisionsQuery,
        {},
        (data) =>
            data.permissions && data.declined && data.requests
                ? { permissions: data.permissions, declined: data.declined, requests: data.requests }
                : undefined,
        onItem,
    );

/** One request, by its id: null once it is not waiting (it was decided). */
export const watchRequest = (id: string, onItem: (item: Live<Asking | null>) => void) =>
    watch<{ id: string }, RequestData, Asking | null>(requestQuery, { id }, (data) => data.request, onItem);
