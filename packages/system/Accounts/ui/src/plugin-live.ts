// THE ACCOUNTS PLUGIN'S LIVE QUERIES, for this page (as packages/user/Profiles/ui/src/plugin-live.ts).
//
// Each query was prepared when the page was built (queries/*.graphql, pql-prepared.vite.ts): at run time it is
// constant bytes handed to `clientPlugin().live`, and each answer's bytes are read with the reader made for that
// query (psio's `loadPrepared`). Nothing here is compiled, and nothing is asked twice: a watch is answered now and
// again whenever the plugin says what it selects changed.
//
// A watch follows the session: it is open while somebody is signed in, and opened anew when the account changes or
// the plugin is started again (what was said is void then).
//
// The method names and the records are the plugin's (accounts_client_api, and its `live` schema).
import { type ClientPlugin, type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import { type PqlArtifact, PqlPrepared, loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import type { Asking, AskingPages, Live, TrustedApp, TrustedPages } from "./hooks";
import pageRequestsQuery from "./queries/page-requests.graphql";
import requestsQuery from "./queries/requests.graphql";
import trustedPagesQuery from "./queries/trusted-pages.graphql";
import trustedQuery from "./queries/trusted.graphql";

/** WHAT THE PERSON DOES, and nothing else: the plugin has no call that reads. */
export type Methods = {
    answer_request: { args: { id: string; allow: boolean; always: boolean }; result: null };
    distrust: { args: { account: string; app: string }; result: null };
    distrust_entry: { args: { account: string; app: string; kind: number }; result: null };
};

// (Made when first asked for: at its own address the page leaves for Home and asks nothing, `home.leaving`.)
let made: ClientPlugin<Methods, Record<string, never>> | undefined;
export const plugin = () => (made ??= clientPlugin<Methods, Record<string, never>>());

// What each query's answer is, as its reader hands it over (the names are the schema's; a 64-bit number is a
// number where it fits one).
type Seconds = number | bigint | string;
type RequestsData = { requests: { id: string; app: string; account: string; codeHash: string; size: number; question: string; always: string; askedAt: Seconds }[] | null };
type TrustedData = { trusted: { account: string; app: string; since: Seconds }[] | null };
type PageRequestsData = { pageRequests: { id: string; app: string; account: string; question: string; note: string; always: string; folderId: string; askedAt: Seconds }[] | null };
type TrustedPagesData = { trustedPages: { account: string; app: string; kind: number; since: Seconds }[] | null };

const UPDATED = "Accounts was updated. Reload this page.";

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) =>
    message === "not-signed-in" ? "Sign in first." : message === undefined || message === "" ? "It could not be read." : message;

/**
 * Keeps one prepared query open for as long as somebody is signed in. `pick` takes what the page shows out of the
 * answer's data; undefined: the answer does not have it (the first field error is the reason).
 */
const watch = <Data, T>(artifact: PqlArtifact, pick: (data: Data) => T | undefined, onItem: (item: Live<T>) => void): (() => void) => {
    const prepared = loadPrepared<Record<string, never>, Data>(artifact);
    let stop: (() => void) | undefined;
    let user: string | undefined;
    const open = () => {
        stop?.();
        stop = plugin().live(
            prepared.request({}),
            (item) => {
                let answer;
                try {
                    answer = prepared.read(item.answer);
                } catch (e) {
                    return onItem({ pending: item.pending, followed: item.followed, error: (e as Error)?.message ?? String(e) });
                }
                // (A field that failed is null in the data, and its reason is the answer's first error.)
                const picked = answer.data ? pick(answer.data) : undefined;
                if (picked !== undefined) return onItem({ pending: item.pending, followed: item.followed, data: picked });
                onItem({ pending: item.pending, followed: item.followed, error: PqlPrepared.otherDefinitions(item.answer) ? UPDATED : said(answer.errors?.[0]?.message) });
            },
            // (It is over: nothing arrives by itself any more.)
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
    const stops = [
        plugin().onState(follow),
        // The plugin was started again, or the account changed: what was said is void, and it is asked anew.
        plugin().onSession((state) => {
            user = undefined;
            follow(state);
        }),
    ];
    return () => {
        for (const end of stops) end();
        stop?.();
    };
};

/** The requests of other apps that wait for the person's decision, oldest first: now, and whenever one comes or is decided. */
export const watchRequests = (onItem: (item: Live<Asking[]>) => void) =>
    watch<RequestsData, Asking[]>(requestsQuery, (data) => data.requests?.map((row) => ({ ...row, askedAt: Number(row.askedAt) })), onItem);

/** The apps the person always trusts: now, and whenever one is trusted or its trust taken back. */
export const watchTrusted = (onItem: (item: Live<TrustedApp[]>) => void) =>
    watch<TrustedData, TrustedApp[]>(trustedQuery, (data) => data.trusted?.map((row) => ({ ...row, since: Number(row.since) })), onItem);

/** The requests about an account's pages that wait for the person's decision, oldest first: now, and whenever one comes or is decided. */
export const watchPageRequests = (onItem: (item: Live<AskingPages[]>) => void) =>
    watch<PageRequestsData, AskingPages[]>(pageRequestsQuery, (data) => data.pageRequests?.map((row) => ({ ...row, askedAt: Number(row.askedAt) })), onItem);

/** The apps the person always trusts to publish an account's pages: now, and whenever one is trusted or its trust taken back. */
export const watchTrustedPages = (onItem: (item: Live<TrustedPages[]>) => void) =>
    watch<TrustedPagesData, TrustedPages[]>(trustedPagesQuery, (data) => data.trustedPages?.map((row) => ({ ...row, kind: Number(row.kind), since: Number(row.since) })), onItem);
