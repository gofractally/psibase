// THE PAGE'S LIVE QUERIES ON THE APP'S CLIENT PLUGIN (./reads.ts says what
// each is). A query is a file (./queries/*.graphql), prepared when the page
// is built against the schema the plugin publishes (the build step
// `psibase_page_queries`: the query's bytes and the types of its variables
// and of its answer, ./generated). At run time it is constant bytes handed
// to `clientPlugin().live`; every answer comes as bytes and is read here,
// typed, and handed on as the records the page draws.
//
// Nothing here asks twice, hears an event, keeps a timer or keeps an answer.
import type { PqlTypedQuery } from "psio/pql-runtime";

import { type ConversationsData, conversationsQuery } from "@/generated/conversations.pql";
import { requestsQuery } from "@/generated/requests.pql";
import { standingQuery } from "@/generated/standing.pql";
import { type ConvLine, fromHex, toHex, why } from "@/plugin";
import type { ChatReads, ListPage, Live } from "@/reads";

/** One answer as common-lib hands it over (`LiveItem`). */
type Item = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };

/** What this needs of the plugin: common-lib's `clientPlugin().live`. */
export type LivePlugin = {
    live(prepared: Uint8Array, onItem: (item: Item) => void, onEnd?: (error?: string) => void): () => void;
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
});
