// What the example's page does with its one query: the request for a page
// of the table, and the lines it shows of an answer.
//
// `./generated/rows.pql` is written by the build (psibase_page_queries in
// web-apps.cmake) from ../queries/rows.graphql and the service's schema:
// the query's bytes and the types of its variables and of its data. Nothing
// is parsed or compiled here, and no type is written by hand.
import { type RowsData, rowsQuery } from "./generated/rows.pql";

/** The request for `first` rows after the row whose cursor is `after`. */
export const rowsRequest = (first: number, after?: bigint): Uint8Array => rowsQuery.request({ first, after });

export type Shown = { lines: string[]; next: bigint | null } | { failed: string };

const line = (row: RowsData["rows"]["edges"][number]["node"]): string =>
    // (`id` is a bigint and `payload` a Uint8Array: the types say so.)
    `${row.id.toString()} ${row.name} ${row.payload.length} bytes`;

/** The lines of one answer, and the cursor the next page is asked with. */
export const shown = (answer: Uint8Array): Shown => {
    const read = rowsQuery.read(answer);
    if (read.kind === "otherDefinitions") return { failed: "This page is older than its service. Reload it." };
    if (read.kind === "refused") return { failed: read.reason };
    if (read.data === null) return { failed: read.errors[0]?.message ?? "It could not be read." };
    const { edges, pageInfo } = read.data.rows;
    return { lines: edges.map((edge) => line(edge.node)), next: pageInfo.hasNextPage ? pageInfo.endCursor : null };
};
