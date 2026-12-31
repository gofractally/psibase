// THE ONE HAND-OFF BETWEEN A PLUGIN'S TABLE CALL AND THE TABLE STORE. A plugin's `table_get`, `table_range` and
// `table_apply` still reach the host as JSON (the broker turns the packed call into it), and in that JSON a key, a
// row and a cursor are HEX TEXT. The store (tables.ts) takes and gives bytes and nothing else. Here, and nowhere
// else, the text becomes bytes on the way in and the bytes become text on the way out. host.ts imports this file
// for its three `table_*` cases; nothing else does.
//
// ON THE WAY IN the text is read by psio's `fromHex`: hex of EITHER CASE (the broker writes a byte value in upper
// case; a plugin writes its own cursors in lower case), and an odd count or a character that is no hex digit is
// refused BEFORE the store is called. A cursor that is null or the empty text is no cursor (page.rs: an empty
// cursor is none). A write's `value` of null removes the row and its `expect` of null means "no row there": both
// stay null, never zero bytes.
//
// ON THE WAY OUT the bytes are written by psio's `toHex`: lower case, as a plugin writes its own cursors. No row is
// null. A page with no edges has the empty text for both of its cursors. The names of the answer's members are the
// ones a plugin's `Connection` has.
import { fromHex, toHex } from "../../../../../../external/psio/js/src/index";

import type { Connection, Page, TableStore, Write } from "./tables";

/** A page as a plugin is answered it: the store's `Connection` with each of its byte values as hex text. */
export type ConnectionJson = {
    edges: { node: string; cursor: string }[];
    pageInfo: { hasNextPage: boolean; hasPreviousPage: boolean; startCursor: string; endCursor: string };
    block: number;
};

const bytesOf = (text: unknown, refusal: string): Uint8Array => {
    if (typeof text !== "string") throw new Error(refusal);
    try {
        return fromHex(text);
    } catch {
        throw new Error(refusal);
    }
};
/** A row's bytes or an expected row's: null stays null. */
const optional = (text: unknown, refusal: string) => (text === null ? null : bytesOf(text, refusal));
/** A page's `after` or `before`: none where it is null, absent or the empty text. */
const cursorOf = (text: unknown) => (text === null || text === undefined || text === "" ? null : bytesOf(text, "not a cursor"));

const connectionJson = ({ edges, pageInfo, block }: Connection): ConnectionJson => ({
    edges: edges.map(({ node, cursor }) => ({ node: toHex(node), cursor: toHex(cursor) })),
    pageInfo: {
        hasNextPage: pageInfo.hasNextPage,
        hasPreviousPage: pageInfo.hasPreviousPage,
        startCursor: toHex(pageInfo.startCursor),
        endCursor: toHex(pageInfo.endCursor),
    },
    block,
});

/** `table_get`: the row at a key as hex text, or null. `args` is the call's JSON, read. */
export const tableGet = async (tables: TableStore, app: string, args: any): Promise<string | null> => {
    const refusal = "table_get: unreadable arguments";
    if (typeof args?.table !== "string") throw new Error(refusal);
    const row = await tables.get(app, args.table, bytesOf(args.key, refusal));
    return row === null ? null : toHex(row);
};

/** `table_range`: one page of a table. */
export const tableRange = async (tables: TableStore, app: string, args: any): Promise<ConnectionJson> => {
    const asked = args?.page;
    if (typeof args?.table !== "string" || typeof asked !== "object" || asked === null) throw new Error("table_range: unreadable arguments");
    const page: Page = { first: asked.first ?? null, after: cursorOf(asked.after), last: asked.last ?? null, before: cursorOf(asked.before) };
    return connectionJson(await tables.range(app, args.table, page));
};

/** `table_apply`: a group of writes, whole or not at all; whether it was applied. */
export const tableApply = async (tables: TableStore, app: string, args: any): Promise<boolean> => {
    const refusal = "table_apply: unreadable arguments";
    if (!Array.isArray(args?.writes)) throw new Error(refusal);
    const writes = (args.writes as any[]).map((w): Write => {
        if (typeof w?.table !== "string" || typeof w.check !== "boolean") throw new Error(refusal);
        return { table: w.table, key: bytesOf(w.key, refusal), value: optional(w.value, refusal), check: w.check, expect: optional(w.expect, refusal) };
    });
    return tables.apply(app, writes);
};
