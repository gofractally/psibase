// What the generated types refuse, held by the compiler: each line marked
// `@ts-expect-error` must NOT compile, or `tsc` (the first step of this
// page's build and of its test) fails on the mark itself.
//
// The faults this catches: generated types that have become loose (`any`, an
// index signature), so that a page reading a member the query does not
// select, or reading a 64-bit number as a `number`, would still build.
import { type RowsData, type RowsVariables, rowsQuery } from "./generated/rows.pql";

export const refused = (data: RowsData, answer: Uint8Array) => {
    const node = data.rows.edges[0].node;
    // @ts-expect-error: `note` is not selected by the query.
    void node.note;
    // @ts-expect-error: an id is a bigint, not a number.
    const id: number = node.id;
    // @ts-expect-error: a payload is bytes, not a list of numbers.
    const payload: number[] = node.payload;
    // @ts-expect-error: the cursor is the row's key, not text.
    const cursor: string = data.rows.edges[0].cursor;
    // @ts-expect-error: the query has no variable `last`.
    const variables: RowsVariables = { last: 2 };
    // @ts-expect-error: `first` is a number.
    rowsQuery.request({ first: "3" });
    const read = rowsQuery.read(answer);
    // @ts-expect-error: the data is there only when the answer is of the kind `data`.
    void read.data;
    return [id, payload, cursor, variables];
};
