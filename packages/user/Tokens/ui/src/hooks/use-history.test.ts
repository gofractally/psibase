import { describe, expect, it, vi } from "vitest";

import cases from "../../../client-plugin/tests/view-cases.json";
import { zPluginToken } from "../lib/groups";
import { tokenHistoryOf } from "./use-history";

// (The host's library is not there in a unit test; nothing here calls it.)
vi.mock("@psibase/common-lib", () => ({}));

const FIGURES = cases.figures as unknown as { row: { token: object } }[];

// What the plugin answers of every transfer of a token, for its issuer
// (`token_history`): `kept` and a page of rows.
const NONE = {
    edges: [],
    pageInfo: {
        hasNextPage: false,
        hasPreviousPage: false,
        startCursor: "",
        endCursor: "",
    },
    block: 0,
};
const ROW = {
    kind: "transferred",
    token_id: 7,
    from_holder: "alice",
    from_owner: "alice",
    from_kind: 0,
    to_holder: "bob",
    to_owner: "bob",
    to_kind: 0,
    effect: "neither",
    amount: "5.00",
    memo: "",
    waiting_tag: "0",
    sent_memo: "",
    by: "alice",
    time: "2026-12-18T00:00:00Z",
};

describe("the record of every transfer of a token, for its issuer", () => {
    it("is no record, and no failure, where the token keeps none", () => {
        const said = tokenHistoryOf({ kept: false, rows: NONE });
        expect(said.kept).toBe(false);
        expect(said.items).toEqual([]);
        expect(said.next).toBe("");
    });

    it("is the page of transfers where the token keeps one", () => {
        const said = tokenHistoryOf({
            kept: true,
            rows: {
                ...NONE,
                edges: [{ node: ROW, cursor: "9" }],
                pageInfo: { ...NONE.pageInfo, hasNextPage: true, endCursor: "9" },
                block: 40,
            },
        });
        expect(said.kept).toBe(true);
        expect(said.items.map((item) => [item.cursor, item.toHolder, item.amount])).toEqual([["9", "bob", "5.00"]]);
        expect(said.next).toBe("9");
        expect(said.block).toBe(40);
    });

    it("is refused where the plugin does not say whether a record is kept", () => {
        expect(() => tokenHistoryOf(NONE)).toThrow();
    });

    it("a token says whether it keeps one, as the plugin wrote it", () => {
        const token = { ...FIGURES[0].row.token, icon: "" };
        expect(zPluginToken.parse({ ...token, keeps_history: true }).keepsHistory).toBe(true);
        expect(zPluginToken.parse({ ...token, keeps_history: false }).keepsHistory).toBe(false);
        const without: Record<string, unknown> = { ...token };
        delete without.keeps_history;
        expect(() => zPluginToken.parse(without)).toThrow();
    });
});
