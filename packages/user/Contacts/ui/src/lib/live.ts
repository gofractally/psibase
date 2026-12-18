// THE CONTACTS PLUGIN, for this app's pages (index, approve, welcome): `ContactsPlugin` (./plugin.ts) over the
// node's library.
//
// Each query was prepared when the page was built (../queries/*.graphql, pql-prepared.vite.ts): at run time it is
// constant bytes with its parameters' values, handed to `clientPlugin().live`, and each answer's bytes are read with
// the reader made for that query (psio's `loadPrepared`). Nothing here is compiled, and nothing is asked twice: a
// watch is answered now and again whenever the plugin says what it selects changed.
//
// A watch follows the session: it is open while somebody is signed in, and opened anew when the account changes or
// the plugin is started again (what was said is void then).
import { type ClientPlugin, type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import { type PqlArtifact, PqlPrepared, loadPrepared } from "../../../../../../external/psio/js/src/pql-prepared";
import contactQuery from "../queries/contact.graphql";
import listQuery from "../queries/list.graphql";
import permissionsQuery from "../queries/permissions.graphql";
import requestQuery from "../queries/request.graphql";
import type { Asking, Contact, ContactsPlugin, Granted, Listed, Live, Methods, Stop, Window } from "./plugin";

// What each query's answer is, as its reader hands it over (the names are the schema's; a 64-bit number is a
// number where it fits one).
type Seconds = number | bigint | string;
type ContactData = { account: string; nickname: string; note: string; addedAt: Seconds; displayName: string; bio: string; picture: string; pictureBlock: number };
type ListData = {
    status: { contacts: number; profilesOn: boolean; profilesRefused: boolean; waiting: number } | null;
    contacts: { rows: ContactData[]; total: number } | null;
};
type OneData = { contact: ContactData | null };
type PermissionsData = { permissions: { app: string; what: string; since: Seconds }[] | null };
type RequestData = { request: { id: string; app: string; origin: string; what: string; text: string; askedAt: Seconds } | null };

const UPDATED = "Contacts was updated. Reload this page.";

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) =>
    message === "not-signed-in" ? "Sign in first." : message === undefined || message === "" ? "It could not be read." : message;

/**
 * A contact as the pages draw it. THE PICTURE'S ADDRESS IS ANOTHER WHEN THE PICTURE IS: its path stays the same
 * when the account changes its picture, so the block it was last seen to change in is part of what is asked for.
 */
const contactOf = (row: ContactData): Contact => ({
    account: row.account,
    nickname: row.nickname,
    note: row.note,
    added_at: Number(row.addedAt),
    display_name: row.displayName,
    avatar: row.picture && row.pictureBlock ? `${row.picture}?v=${row.pictureBlock}` : row.picture,
    bio: row.bio,
});

export const livePlugin = (made: ClientPlugin<Methods, Record<string, never>> = clientPlugin<Methods, Record<string, never>>()): ContactsPlugin => {
    /**
     * Keeps one prepared query open for as long as somebody is signed in. `pick` takes what the page shows out of
     * the answer's data; undefined: the answer does not have it (the first field error is the reason).
     */
    const watch = <Variables extends object, Data, T>(artifact: PqlArtifact, values: Variables, pick: (data: Data) => T | undefined, onItem: (item: Live<T>) => void): Stop => {
        const prepared = loadPrepared<Variables, Data>(artifact);
        let stop: (() => void) | undefined;
        let user: string | undefined;
        const open = () => {
            stop?.();
            stop = made.live(
                prepared.request(values),
                (item) => {
                    let answer;
                    try {
                        answer = prepared.read(item.answer);
                    } catch (e) {
                        return onItem({ pending: item.pending, followed: item.followed, error: (e as Error)?.message ?? String(e) });
                    }
                    // (A field that failed is null in the data, and its reason is the answer's first error.)
                    const picked = answer.data ? pick(answer.data) : undefined;
                    // (Null with an error is a field that failed, not "there is none".)
                    if (picked !== undefined && (picked !== null || !answer.errors?.length)) return onItem({ pending: item.pending, followed: item.followed, data: picked });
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
            made.onState(follow),
            // The plugin was started again, or the account changed: what was said is void, and it is asked anew.
            made.onSession((state) => {
                user = undefined;
                follow(state);
            }),
        ];
        return () => {
            for (const end of stops) end();
            stop?.();
        };
    };

    return {
        call: (method, args) => made.call(method, args),
        state: () => made.state(),
        onState: (handler) => made.onState(handler),
        onSession: (handler) => made.onSession(handler),
        watchList: (window: Window, onItem) =>
            watch<Window, ListData, Listed>(
                listQuery,
                window,
                (data) =>
                    data.status && data.contacts
                        ? {
                              status: { contacts: data.status.contacts, profiles_on: data.status.profilesOn, profiles_refused: data.status.profilesRefused, waiting: data.status.waiting },
                              contacts: data.contacts.rows.map(contactOf),
                              total: data.contacts.total,
                          }
                        : undefined,
                onItem,
            ),
        watchContact: (account, onItem) =>
            watch<{ account: string }, OneData, Contact | null>(contactQuery, { account }, (data) => (data.contact === undefined ? undefined : data.contact && contactOf(data.contact)), onItem),
        watchPermissions: (onItem) =>
            watch<Record<string, never>, PermissionsData, Granted[]>(permissionsQuery, {}, (data) => data.permissions?.map((row) => ({ ...row, since: Number(row.since) })), onItem),
        watchRequest: (id, onItem) =>
            watch<{ id: string }, RequestData, Asking | null>(
                requestQuery,
                { id },
                (data) => (data.request === undefined ? undefined : data.request && { id: data.request.id, app: data.request.app, origin: data.request.origin, what: data.request.what, text: data.request.text, asked_at: Number(data.request.askedAt) }),
                onItem,
            ),
    };
};
