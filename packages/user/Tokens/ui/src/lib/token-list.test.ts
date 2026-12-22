import { describe, expect, it } from "vitest";

import { draggedTo, firstShown, moveOf, type TokenList } from "./token-list";

const row = (id: number) => ({ token: { id } }) as unknown as TokenList["groups"][0]["tokens"][0];
const list = (groups: [string, boolean, number[]][]): TokenList => ({
    groups: groups.map(([issuer, folded, ids]) => ({ issuer, folded, tokens: ids.map(row) })),
    by_issuer: groups.length > 1,
    searchable: false,
    more: false,
    no_match: "",
    searched: false,
});

describe("a row while it is dragged", () => {
    it("is drawn where the row it came over is, the rest keeping their order", () => {
        expect(draggedTo([1, 2, 3, 4], 1, 3)).toEqual([2, 3, 1, 4]);
        expect(draggedTo([1, 2, 3, 4], 4, 1)).toEqual([4, 1, 2, 3]);
        expect(draggedTo([1, 2, 3, 4], 3, 2)).toEqual([1, 3, 2, 4]);
    });

    it("stays where it is over itself, or over a row of another list", () => {
        expect(draggedTo([1, 2, 3], 2, 2)).toEqual([1, 2, 3]);
        expect(draggedTo([1, 2, 3], 2, 9)).toEqual([1, 2, 3]);
        expect(draggedTo([1, 2, 3], 9, 2)).toEqual([1, 2, 3]);
    });

    // FAULT: a drag that asks the plugin for a move at every row it
    // passes. It is let go once, and that is one move.
    it("comes to one move when it is let go: after the row before it, or before the first", () => {
        expect(moveOf([2, 3, 1, 4], 1)).toEqual({ beside: 3, after: true });
        expect(moveOf([4, 1, 2, 3], 4)).toEqual({ beside: 1, after: false });
        expect(moveOf([1, 2], 2)).toEqual({ beside: 1, after: true });
        expect(moveOf([1], 1)).toBeUndefined();
        expect(moveOf([1, 2], 9)).toBeUndefined();
    });
});

describe("the token shown beside the list before one is chosen", () => {
    it("is the first that is drawn", () => {
        expect(firstShown(list([["", false, [7, 1]]]))?.token.id).toBe(7);
        // (The first group is folded away: none of its tokens is drawn.)
        expect(firstShown(list([["bob", true, [7]], ["psi", false, [5, 1]]]))?.token.id).toBe(5);
    });

    it("is the first of the list where every group is folded, and none where there is no token", () => {
        expect(firstShown(list([["bob", true, [7]], ["psi", true, [5]]]))?.token.id).toBe(7);
        expect(firstShown(list([]))).toBeUndefined();
    });
});
