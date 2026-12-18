// The generated module against bytes Rust wrote: ../recorded holds a request
// the Rust client (`pql_query!`) made for the same query file and the bytes
// the example's service answered it with (the service's own test keeps them
// true: ../service/tests/recorded.rs).
//
// The faults this catches: the build step preparing another query than the
// file's, or against another schema (the request's bytes differ: the
// signature and the query are in them); a run time resolved to something
// that reads a 64-bit integer through a double or bytes as a list of
// numbers; a query prepared for a schema the service does not have being
// read instead of refused.
import fs from "fs";
import path from "path";
import { describe, expect, it } from "vitest";

import { rowsQuery } from "./generated/rows.pql";
import { rowsRequest, shown } from "./rows";

const recorded = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../../recorded", name)));
const FIRST_ROW = 1n << 60n;

describe("the prepared query", () => {
    it("makes the request the Rust client makes", () => {
        expect(Buffer.from(rowsRequest(3, FIRST_ROW + 1n)).toString("hex")).toBe(
            Buffer.from(recorded("rows.request.bin")).toString("hex"),
        );
    });

    it("reads the service's answer as typed values", () => {
        const read = rowsQuery.read(recorded("rows.answer.bin"));
        if (read.kind !== "data" || read.data === null) throw new Error(`not data: ${JSON.stringify(read.kind)}`);
        expect(read.errors).toEqual([]);
        const { edges, pageInfo } = read.data.rows;
        expect(edges.map((edge) => edge.cursor)).toEqual([FIRST_ROW + 2n, FIRST_ROW + 3n, FIRST_ROW + 4n]);
        // Beyond 2^53, and exact: a bigint.
        expect(typeof edges[0].node.id).toBe("bigint");
        expect(edges[0].node.id).toBe(1152921504606846978n);
        expect(edges[0].node.name).toBe("row 2");
        expect(edges[0].node.payload).toBeInstanceOf(Uint8Array);
        expect(Array.from(edges[0].node.payload)).toEqual([200, 237, 18, 55, 92, 129]);
        expect(pageInfo).toEqual({ hasNextPage: false, endCursor: FIRST_ROW + 4n });
    });

    it("is what the page shows", () => {
        expect(shown(recorded("rows.answer.bin"))).toEqual({
            lines: [
                "1152921504606846978 row 2 6 bytes",
                "1152921504606846979 row 3 9 bytes",
                "1152921504606846980 row 4 12 bytes",
            ],
            next: null,
        });
    });

    it("refuses an answer that is not one", () => {
        const answer = recorded("rows.answer.bin");
        expect(() => rowsQuery.read(answer.subarray(0, answer.length - 3))).toThrow();
    });
});
