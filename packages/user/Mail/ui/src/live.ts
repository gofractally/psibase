// MAIL'S PLUGIN, for this page: `MailPlugin` (./plugin.ts) over the node's library.
//
// Each query was prepared when the page was built (./queries/*.graphql, pql-prepared.vite.ts): at run time it is
// constant bytes with its parameters' values, handed to `clientPlugin().live`, and each answer's bytes are read with
// the reader made for that query (psio's `loadPrepared`). Nothing here is compiled, and nothing is asked twice: a
// watch is answered now and again whenever the plugin says what it selects changed.
//
// A watch follows the session: it is open while somebody is signed in, and opened anew when the account changes or
// the plugin is started again (what was said is void then).
import { type ClientPlugin, type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import { type PqlArtifact, PqlPrepared, loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import type { Events, Inbox, Letter, Live, MailPlugin, Methods, Row, Sent, Stop } from "./plugin";
import inboxQuery from "./queries/inbox.graphql";
import letterQuery from "./queries/letter.graphql";
import sentQuery from "./queries/sent.graphql";

// What each query's answer is, as its reader hands it over (the names are the schema's; a 64-bit number is a
// number where it fits one).
type Ms = number | bigint | string;
type RowData = { id: string; from: string; to: string; subject: string; firstLine: string; timeMs: Ms; inReplyTo: string; unread: boolean; pending: boolean };
type InboxData = { inbox: { letters: RowData[]; unopened: number; readMs: Ms } | null };
type SentData = { sent: { letters: RowData[]; readMs: Ms } | null };
type LetterData = { letter: { row: RowData; body: string } | null };

const UPDATED = "Mail was updated. Reload this page.";

const rowOf = (row: RowData): Row => ({
    id: row.id,
    from: row.from,
    to: row.to,
    subject: row.subject,
    first_line: row.firstLine,
    time_ms: Number(row.timeMs),
    in_reply_to: row.inReplyTo,
    unread: row.unread,
    pending: row.pending,
});

export const livePlugin = (made: ClientPlugin<Methods, Events> = clientPlugin<Methods, Events>()): MailPlugin => {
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
                    const picked = answer.data ? pick(answer.data) : undefined;
                    // (Null with an error is a field that failed, not "it was not read yet".)
                    if (picked !== undefined && (picked !== null || !answer.errors?.length)) return onItem({ pending: item.pending, followed: item.followed, data: picked });
                    onItem({ pending: item.pending, followed: item.followed, error: PqlPrepared.otherDefinitions(item.answer) ? UPDATED : (answer.errors?.[0]?.message ?? "It could not be read.") });
                },
                // (It is over: nothing more is said.)
                (error) => onItem({ pending: false, followed: false, error: error ?? "It ended." }),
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
        watchInbox: (onItem) =>
            watch<Record<string, never>, InboxData, Inbox | null>(
                inboxQuery,
                {},
                (data) => (data.inbox === undefined ? undefined : data.inbox && { letters: data.inbox.letters.map(rowOf), unopened: data.inbox.unopened, read_ms: Number(data.inbox.readMs) }),
                onItem,
            ),
        watchSent: (onItem) =>
            watch<Record<string, never>, SentData, Sent | null>(sentQuery, {}, (data) => (data.sent === undefined ? undefined : data.sent && { letters: data.sent.letters.map(rowOf), read_ms: Number(data.sent.readMs) }), onItem),
        watchLetter: (id, onItem) =>
            watch<{ id: string }, LetterData, Letter | null>(letterQuery, { id }, (data) => (data.letter === undefined ? undefined : data.letter && { row: rowOf(data.letter.row), body: data.letter.body }), onItem),
    };
};
