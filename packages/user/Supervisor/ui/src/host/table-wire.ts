// A PLUGIN'S TABLE CALL BETWEEN THE BROKER AND THE TABLE STORE. The broker hands this host a `table_get`, a
// `table_scan` and a `table_apply` as ONE PACKED RECORD each, the very bytes the plugin packed (broker.ts
// `HostCall.packed`), and is answered one packed record (broker.ts `tableReply`). A key, a row and a page's bound are
// BYTES in those records, as they are in the store (tables.ts): nothing of a table call is JSON, and nothing of it is
// hex text. This file is the one reader of such a call and the one writer of its answer; host.ts hands every table
// call here and nothing else does.
//
// THE RECORDS ARE DECLARED IN RUST, ONCE EACH, BY THE PLUGIN LIBRARY: the three calls as a plugin packs them
// (rust/psibase_client_plugin/src/host.rs, page.rs, store.rs) and their answers (a row or none, a page, whether a
// group was applied). The broker declares none of its own: it hands a call on as it came and an answer as this host
// packed it. The codecs below are held to those declarations by bytes: a scan and its page by the library's own cases
// (rust/psibase_client_plugin/tests/data/packed-scan.json), a get, a group of writes and their answers by the broker's
// (rust/psibase_broker/tests/data/packed-tables.json). table-wire.test.ts reads both files.
//
// A KEY IS AT MOST `MAX_KEY` BYTES, AND THAT IS PART OF A RECORD'S FORM wherever a key is a member of one (a scan's
// two bounds, a row's key in a page, a page's two ends, a write's key): a record all of whose members are bounded has
// narrower places. So the figure is stated here because the bytes cannot be read or written without it, and bytes that
// hold a longer key do not read. It is no check of this host's: the broker read and bounded every table call before
// it handed it out (rust/psibase_broker/src/table_bounds.rs).
//
// WHAT A RECORD SAYS. A write's `value` of null removes the row, and its `expect` of null means "no row there":
// neither is a row of no bytes. A row that is not there is answered null, which is not a row of no bytes. A page's
// bound (`after`, `before`) that is null is no bound; ONE OF NO BYTES IS THE EMPTY KEY, a key like any other. A page
// with no rows has no ends: both are null, and an end of no bytes is the empty key's row.
//
// A CALL THAT CANNOT BE READ IS REFUSED BEFORE THE STORE IS CALLED: one that came with no record, and bytes that are
// not the call's record. A whole group of writes is refused for one write of it that cannot be read.
import { bool, boundedBytes, bytes, list, optional, record, u32, utf8 } from "../../../../../../external/psio/js/src/index";

import type { TableStore, Write } from "./tables";

/** The most bytes of a table row's key (the library's `page::MAX_KEY`). */
export const MAX_KEY = 1024;

const key = boundedBytes(MAX_KEY);
const row = optional(bytes);
const page = record("ScanPage", { first: optional(u32), after: optional(key), last: optional(u32), before: optional(key) });
const write = record("Write", { table: utf8, key, value: row, check: bool, expect: row });
const edge = record("ScanEdge", { node: bytes, cursor: key });
const pageInfo = record("ScanPageInfo", { hasNextPage: bool, hasPreviousPage: bool, startCursor: optional(key), endCursor: optional(key) });

/** The packed records of a table call and of its answer. */
export const tableWire = {
    /** `table_get`, as the plugin packed it. (No type bounds this key: the broker does, before it hands the call out.) */
    get: record("table_get", { table: utf8, key: bytes }),
    /** A scan's page, as it is a member of the call: each bound is a key's bytes, or null. */
    page,
    /** `table_scan`, as the plugin packed it. */
    scan: record("table_scan", { table: utf8, page }),
    /** `table_apply`, as the plugin packed it. */
    apply: record("table_apply", { writes: list(write) }),
    /** The answer to `table_get`: the row, or null. */
    row,
    /** The answer to `table_apply`: whether the group was applied. */
    applied: bool,
    /** The answer to `table_scan`: each row with its key, and the keys of the page's two ends (null: no rows). */
    connection: record("ScanConnection", { edges: list(edge), pageInfo, block: u32 }),
    /** The answer of a call that failed: why. */
    words: utf8,
};

export type TableMethod = "table_get" | "table_scan" | "table_apply";
export const isTableMethod = (method: string): method is TableMethod => method === "table_get" || method === "table_scan" || method === "table_apply";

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
        case "table_scan": {
            const { table, page } = read(tableWire.scan);
            return tableWire.connection.encode(await tables.scan(app, table, page));
        }
        case "table_apply": {
            const writes: Write[] = read(tableWire.apply).writes;
            return tableWire.applied.encode(await kept(tables.apply(app, writes)));
        }
    }
};
