import { describe, expect, it } from "vitest";

import type { Connection, Page } from "@/plugin";

import { type Reader, seekNear } from "./use-connection";

type Row = { number: number };

/** A list of `total` numbered rows, answered as the plugin answers: at most 100, with cursors only it understands. */
const list = (total: number) => {
    const asked: Page[] = [];
    const cursor = (i: number) => `k${(i * 31 + 7).toString(36)}`;
    const index = (c: string) => (parseInt(c.slice(1), 36) - 7) / 31;
    const read: Reader<Row> = async (page) => {
        asked.push(page);
        let from = 0;
        let to = total;
        if (page.first !== null) {
            if (page.after !== null) from = index(page.after) + 1;
            to = Math.min(total, from + Math.min(page.first, 100));
        } else {
            if (page.before !== null) to = index(page.before);
            from = Math.max(0, to - Math.min(page.last ?? 0, 100));
        }
        const edges = Array.from({ length: Math.max(0, to - from) }, (_, i) => ({ node: { number: from + i + 1 }, cursor: cursor(from + i) }));
        const answer: Connection<Row> = {
            edges,
            pageInfo: { hasNextPage: to < total, hasPreviousPage: from > 0, startCursor: edges[0]?.cursor ?? "", endCursor: edges.at(-1)?.cursor ?? "" },
            block: 1,
        };
        return answer;
    };
    return { read, asked };
};

const near = async (target: number, total: number, size = 20) => {
    const { read, asked } = list(total);
    const { base, page } = await seekNear<Row>(target, total, (row) => row.number, size)(read);
    return { base, numbers: page.edges.map((edge) => edge.node.number), asked };
};

describe("seekNear: the page around a numbered row, with the plugin's cursors only", () => {
    it("is the first page for a row near the start", async () => {
        const { base, numbers, asked } = await near(5, 1000);
        expect(base).toEqual({ first: 20, after: null, last: null, before: null });
        expect(numbers[0]).toBe(1);
        expect(asked).toHaveLength(1);
    });
    it("is the last page for a row near the end", async () => {
        const { base, numbers, asked } = await near(990, 1000);
        expect(base).toEqual({ first: null, after: null, last: 20, before: null });
        expect(numbers).toContain(990);
        expect(asked).toHaveLength(1);
    });
    it("walks from the start to a row in the first half, a hundred at a time", async () => {
        const { base, numbers, asked } = await near(250, 1000);
        expect(numbers).toContain(250);
        expect(numbers).toHaveLength(100);
        expect(asked).toHaveLength(3);
        // Every cursor sent was one an earlier answer gave.
        expect(base.first).toBe(100);
        expect(base.after).toBe(asked[2].after);
    });
    it("walks from the end to a row in the second half", async () => {
        const { base, numbers, asked } = await near(750, 1000);
        expect(numbers).toContain(750);
        expect(asked).toHaveLength(3);
        expect(base.last).toBe(100);
        expect(base.before).not.toBeNull();
    });
    it("stops walking after a bounded number of pages", async () => {
        const { numbers, asked } = await near(5000, 10000);
        expect(asked.length).toBeLessThanOrEqual(12);
        expect(numbers).toHaveLength(100);
    });
    it("shows what there is when the row asked for does not exist", async () => {
        const { numbers } = await near(400, 30);
        expect(numbers.at(-1)).toBe(30);
    });
});
