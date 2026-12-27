// Match psibase_client_plugin::host and psibase_broker/src/table_wire.rs.
// The broker supplies app identity separately. No table argument can select another app.
import { bool, bytes, list, optional, record, u32, utf8 } from "../../../../../../external/psio/js/src/index";
import type { TableStore } from "./tables";

const page = record("TablePage", { first: optional(u32), after: optional(bytes), last: optional(u32), before: optional(bytes) });
const row = optional(bytes);
const write = record("TableWrite", { table: utf8, key: bytes, value: row, check: bool, expect: row });
const edge = record("TableEdge", { node: bytes, cursor: bytes });
const pageInfo = record("TablePageInfo", { hasNextPage: bool, hasPreviousPage: bool, startCursor: bytes, endCursor: bytes });
export const tableWire = {
    get: record("TableGet", { table: utf8, key: bytes }),
    range: record("TableRange", { table: utf8, page }),
    apply: record("TableApply", { writes: list(write) }),
    changed: record("SharedChanged", { table: utf8, keys: list(bytes) }),
    connection: record("TableConnection", { edges: list(edge), pageInfo, block: u32 }),
    row,
    error: utf8,
};

export function isTableMethod(method: string) {
    return method === "table_get" || method === "table_apply" || method === "table_range";
}

export async function tableRequest(
    tables: TableStore,
    app: string,
    method: string,
    body: Uint8Array | undefined,
    kept: (write: Promise<boolean>) => Promise<boolean>,
): Promise<Uint8Array> {
    if (!body) throw new Error("missing or invalid table request");
    switch (method) {
        case "table_get": {
            const { table, key } = tableWire.get.decode(body);
            return row.encode(await tables.get(app, table, key));
        }
        case "table_apply": {
            const { writes } = tableWire.apply.decode(body);
            return bool.encode(await kept(tables.apply(app, writes)));
        }
        case "table_range": {
            const { table, page } = tableWire.range.decode(body);
            return tableWire.connection.encode(await tables.range(app, table, page));
        }
        default:
            throw new Error("unknown table operation");
    }
}
