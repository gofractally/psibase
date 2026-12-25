// THE PAGE'S LIVE QUERIES ON THE APP'S CLIENT PLUGIN (./reads.ts says what
// each is). A query is a file (./queries/*.graphql), prepared when the page
// is built against the schema the plugin publishes (the build step
// `psibase_page_queries`: the query's bytes and the types of its variables
// and of its answer, ./generated). At run time it is constant bytes handed
// to `clientPlugin().live`; every answer comes as bytes and is read here,
// typed, and handed on as the records the page draws.
//
// A QUERY THE PLUGIN CANNOT GO ON ANSWERING ENDS, with its words (the session
// is over, or the plugin could not complete the answer): that is told on
// as a failure and the query is NOT opened again here. The view shows the
// words; what opens it again is the person (Try again, or going there again).
//
// Nothing here asks twice, hears an event, keeps a timer or keeps an answer.
import type { PqlTypedQuery } from "psio/pql-runtime";

import { type ConversationData, conversationQuery } from "@/generated/conversation.pql";
import { type ConversationsData, conversationsQuery } from "@/generated/conversations.pql";
import { type MessagesData, messagesQuery } from "@/generated/messages.pql";
import { requestsQuery } from "@/generated/requests.pql";
import { standingQuery } from "@/generated/standing.pql";
import { type ConvInfo, type ConvLine, type MessageKind, type MessageLine, type MessageState, fromHex, toHex, why } from "@/plugin";
import type { ChatReads, ListPage, Live, ThreadPage } from "@/reads";

/** One answer as common-lib hands it over (`LiveItem`). */
type Item = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };

/** What this needs of the plugin: common-lib's `clientPlugin().live`, and the one intent that goes with what is shown (`refresh`). */
export type LivePlugin = {
    live(prepared: Uint8Array, onItem: (item: Item) => void, onEnd?: (error?: string) => void): () => void;
    call(method: "refresh", args: Record<string, never>): Promise<unknown>;
};

/** How every field but `status` and `knocks` fails while the account's chat seed is not open on this device (the plugin's `LOCKED`). */
export const LOCKED = "locked";
export const UPDATED = "Chat was updated. Reload this page.";
export const ENDED = "Chat stopped answering.";

const none = (error?: string): Live<never> => ({ data: undefined, error, pending: false, followed: false });

/**
 * One prepared query, open until what is returned is called. `pick` takes what the page shows out of the answer's
 * data; undefined: the answer has it not, and `failed` (why a field of the answer failed, if one did) is the reason.
 */
const watch = <V extends object, D, T>(
    plugin: LivePlugin,
    query: PqlTypedQuery<V, D>,
    variables: V,
    pick: (data: D, failed: string | undefined) => T | undefined,
    tell: (now: Live<T>) => void,
): (() => void) => {
    let over = false;
    const onItem = (item: Item) => {
        if (over) return;
        let data: T | undefined;
        let failed: string | undefined;
        try {
            const answer = query.read(item.answer);
            if (answer.kind === "otherDefinitions") return tell(none(UPDATED));
            if (answer.kind === "refused") return tell(none(answer.reason));
            failed = answer.errors[0]?.message;
            data = answer.data === null ? undefined : pick(answer.data, failed);
        } catch (e) {
            return tell(none(why(e)));
        }
        // (The seed is not open: the plugin says of this nothing yet, and answers when it is. That is no failure.)
        const error = data !== undefined || failed === LOCKED ? undefined : (failed ?? "Chat did not answer this.");
        tell({ data, error, pending: item.pending, followed: item.followed });
    };
    let stop: (() => void) | undefined;
    try {
        stop = plugin.live(query.request(variables), onItem, (error) => {
            if (!over) tell(none(error || ENDED));
        });
    } catch (e) {
        tell(none(why(e)));
    }
    return () => {
        over = true;
        stop?.();
    };
};

type Node = NonNullable<ConversationsData["conversations"]>["edges"][number]["node"];

/** A line of a list as the page's record (the names a call's record has, ../plugin.ts). */
const lineOf = (node: Node): ConvLine => ({
    conv: node.conv,
    group: node.group,
    peer: node.peer,
    title: node.title,
    last_text: node.lastText,
    last_at_ms: Number(node.lastAtMs),
    last_from: node.lastFrom,
    unread: node.unread,
    request: node.request,
    safety_changed: node.safetyChanged,
    online: node.online,
    waiting: node.waiting,
    picture: node.picture,
});

type Listed = { edges: { node: Node }[]; pageInfo: { hasNextPage: boolean; endCursor: Uint8Array | null } } | null;

const pageOf = (list: Listed): ListPage | undefined =>
    list === null
        ? undefined
        : {
              rows: list.edges.map((edge) => lineOf(edge.node)),
              more: list.pageInfo.hasNextPage,
              next: list.pageInfo.endCursor === null ? null : toHex(list.pageInfo.endCursor),
          };

/** One conversation's facts as the page's record. */
const infoOf = (info: NonNullable<ConversationData["conversation"]>): ConvInfo => ({
    conv: info.conv,
    group: info.group,
    title: info.title,
    admin: info.admin,
    members: info.members,
    request: info.request,
    safety_changed: info.safetyChanged,
    draft: info.draft,
    left: info.left,
    picture: info.picture,
    direct: info.direct,
});

type Lines = NonNullable<MessagesData["messages"]>;

/** A line of a thread as the page's record. */
const messageOf = (node: Lines["edges"][number]["node"]): MessageLine => ({
    id: node.id,
    from: node.from,
    mine: node.mine,
    sent_ms: Number(node.sentMs),
    // (The plugin's words: ../plugin.ts says which there are.)
    kind: node.kind as MessageKind,
    text: node.text,
    reply_to: node.replyTo,
    reply_preview: node.replyPreview,
    reactions: node.reactions,
    attachments: node.attachments,
    state: node.state as MessageState,
    note: node.note,
});

const threadOf = (lines: Lines): ThreadPage => ({
    rows: lines.edges.map((edge) => ({ n: edge.cursor, line: messageOf(edge.node) })),
    more: lines.pageInfo.hasPreviousPage,
    next: lines.pageInfo.startCursor,
});

/** A thread of no lines: what is said of a conversation the plugin has not. */
const NO_LINES: ThreadPage = { rows: [], more: false, next: null };

export const liveReads = (plugin: LivePlugin): ChatReads => ({
    standing: (tell) =>
        watch(
            plugin,
            standingQuery,
            {},
            ({ status, knocks }) => ({
                status: { user: status.user, unlocked: status.unlocked, published: status.published, mismatch: status.mismatch, key_version: status.keyVersion, pending: status.pending },
                knocks,
            }),
            tell,
        ),
    list: (which, first, after, tell) => {
        const variables = { first, after: after === null ? null : fromHex(after) };
        return which === "requests"
            ? watch(plugin, requestsQuery, variables, (data) => pageOf(data.requests), tell)
            : watch(plugin, conversationsQuery, variables, (data) => pageOf(data.conversations), tell);
    },
    // (A field that is null and did not fail: the plugin has no such conversation.)
    conversation: (conv, tell) => watch(plugin, conversationQuery, { conv }, (data, failed) => (data.conversation === null ? (failed === undefined ? null : undefined) : infoOf(data.conversation)), tell),
    messages: (conv, last, before, tell) =>
        watch(plugin, messagesQuery, { conv, last, before }, (data, failed) => (data.messages === null ? (failed === undefined ? NO_LINES : undefined) : threadOf(data.messages)), tell),
    // THE LIST INTENT: the plugin's `refresh`. (A refusal is taken quietly: ./reads.ts says why.)
    refresh: () =>
        void Promise.resolve()
            .then(() => plugin.call("refresh", {}))
            .catch(() => undefined),
});
