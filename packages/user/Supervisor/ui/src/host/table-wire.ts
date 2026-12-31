// A PLUGIN'S TABLE CALL BETWEEN THE BROKER AND THE TABLE STORE. The broker hands this host a `table_get`, a
// `table_range` and a `table_apply` as ONE PACKED RECORD each (broker.ts `HostCall.packed`), and is answered one
// packed record (broker.ts `tableReply`). A key, a row and a cursor are BYTES in those records, as they are in the
// store (tables.ts): nothing of a table call is JSON, and nothing of it is hex text. This file is the one reader of
// such a call and the one writer of its answer; host.ts hands every table call here and nothing else does.
//
// THE RECORDS ARE DECLARED IN RUST, ONCE EACH: a `table_get` and a `table_apply` by the plugin library, as the plugin
// packs them (rust/psibase_client_plugin/src/host.rs, store.rs), and a `table_range` and a page that is answered by
// the broker, which turns a plugin's cursors, text there, into their keys' bytes for this host and back
// (rust/psibase_broker/src/table_wire.rs). The codecs below are held to those declarations by bytes: the broker's
// test writes rust/psibase_broker/tests/data/packed-tables.json from them, and table-wire.test.ts reads it.
//
// WHAT A RECORD SAYS. A write's `value` of null removes the row, and its `expect` of null means "no row there":
// neither is a row of no bytes. A cursor that is null is no cursor, and so is one of no bytes. A row that is not
// there is answered null, which is not a row of no bytes. A page with no rows has no bytes for both of its cursors.
//
// A CALL THAT CANNOT BE READ IS REFUSED BEFORE THE STORE IS CALLED: one that came with no record (the broker hands
// none for a call it could not hand on: a cursor that is not one an answer handed out), and bytes that are not the
// call's record. A whole group of writes is refused for one write of it that cannot be read.
import { bool, bytes, list, optional, record, u32, utf8 } from "../../../../../../external/psio/js/src/index";

import type { Connection, Page, TableStore, Write } from "./tables";

const row = optional(bytes);
const page = record("Page", { first: optional(u32), after: optional(bytes), last: optional(u32), before: optional(bytes) });
const write = record("Write", { table: utf8, key: bytes, value: row, check: bool, expect: row });
const edge = record("Row", { node: bytes, cursor: bytes });
const pageInfo = record("Info", { hasNextPage: bool, hasPreviousPage: bool, startCursor: bytes, endCursor: bytes });

/** The packed records of a table call and of its answer. */
export const tableWire = {
    /** `table_get`, as the plugin packed it. */
    get: record("table_get", { table: utf8, key: bytes }),
    /** `table_range`, as the broker hands it: each cursor is a key's bytes. */
    range: record("Range", { table: utf8, page }),
    /** `table_apply`, as the plugin packed it. */
    apply: record("table_apply", { writes: list(write) }),
    /** The answer to `table_get`: the row, or null. */
    row,
    /** The answer to `table_apply`: whether the group was applied. */
    applied: bool,
    /** The answer to `table_range`: each cursor is a key's bytes. */
    connection: record("Rows", { edges: list(edge), pageInfo, block: u32 }),
    /** The answer of a call that failed: why. */
    words: utf8,
};

export type TableMethod = "table_get" | "table_range" | "table_apply";
export const isTableMethod = (method: string): method is TableMethod => method === "table_get" || method === "table_range" || method === "table_apply";

/** A page's `after` or `before`: none where it is null or has no bytes. */
const cursorOf = (key: Uint8Array | null): Uint8Array | null => (key === null || key.length === 0 ? null : key);

/**
 * THE TABLE CALL `method` OF `app`'S PLUGIN, ANSWERED BY THE STORE: `packed` is the call's one packed record, and
 * what resolves is the answer's. `app` is the broker's stamp on the call: no record names an app, so none reaches
 * another app's tables. A call that cannot be read is refused in words before the store is called; what the store
 * refuses is refused in the store's words. `kept` is told of a group of writes the store was given (host.ts counts
 * them until the store says they are kept).
 */
export const tableRequest = async (
    tables: TableStore,
    app: string,
    method: TableMethod,
    packed: Uint8Array | null | undefined,
    kept: (write: Promise<boolean>) => Promise<boolean>,
): Promise<Uint8Array> => {
    const read = <T>(type: { decode(packed: Uint8Array): T }): T => {
        const refusal = `${method}: unreadable arguments`;
        if (!(packed instanceof Uint8Array)) throw new Error(refusal);
        try {
            return type.decode(packed);
        } catch {
            throw new Error(refusal);
        }
    };
    switch (method) {
        case "table_get": {
            const { table, key } = read(tableWire.get);
            return tableWire.row.encode(await tables.get(app, table, key));
        }
        case "table_range": {
            const asked = read(tableWire.range);
            const page: Page = { first: asked.page.first, after: cursorOf(asked.page.after), last: asked.page.last, before: cursorOf(asked.page.before) };
            const answer: Connection = await tables.range(app, asked.table, page);
            return tableWire.connection.encode(answer);
        }
        case "table_apply": {
            const writes: Write[] = read(tableWire.apply).writes;
            return tableWire.applied.encode(await kept(tables.apply(app, writes)));
        }
    }
};
