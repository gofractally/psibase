// The window on a list that is read by pages (./chain.ts), over pages a test
// answers by hand: what is opened and closed, and what is told to the view,
// at each answer.
import { describe, expect, it } from "vitest";

import type { Live, Paged } from "@/reads";

import { Chain, MAX_PAGE, type Shown } from "./chain";

type Page = Paged<number, number>;
type Open = { size: number; from: number | null; tell: (now: Live<Page>) => void; closed: boolean };

/** The numbers `from + 1 ...` of a list of `length` numbers (1, 2, 3, ...): a page of it, the cursor of a row being the row. */
const pageOf = (length: number, size: number, from: number | null): Page => {
    const rows = Array.from({ length: Math.max(0, Math.min(size, length - (from ?? 0))) }, (_, i) => (from ?? 0) + i + 1);
    return { rows, more: (from ?? 0) + rows.length < length, next: rows.at(-1) ?? null };
};
const answer = (data: Page, more: Partial<Live<Page>> = {}): Live<Page> => ({ data, error: undefined, pending: false, followed: true, ...more });

const made = (atOnce?: (open: Open) => void) => {
    const opened: Open[] = [];
    const told: Shown<number>[] = [];
    const chain = new Chain<number, number>(
        (size, from, tell) => {
            const open: Open = { size, from, tell, closed: false };
            opened.push(open);
            atOnce?.(open);
            return () => void (open.closed = true);
        },
        (shown) => told.push(shown),
    );
    const open = () => opened.filter((o) => !o.closed).map((o) => [o.size, o.from]);
    return { chain, opened, told, open };
};

describe("a window on a list read by pages", () => {
    it("asks for no more than a page's most at a time, the next page from where the one before ended, and tells nothing until every page answered", () => {
        const { chain, opened, told, open } = made();
        chain.ask(250);
        expect(open()).toEqual([[MAX_PAGE, null]]);
        opened[0].tell(answer(pageOf(1000, 100, null)));
        expect(open()).toEqual([
            [100, null],
            [100, 100],
        ]);
        opened[1].tell(answer(pageOf(1000, 100, 100)));
        expect(open()).toEqual([
            [100, null],
            [100, 100],
            [50, 200],
        ]);
        expect(told).toEqual([]);
        opened[2].tell(answer(pageOf(1000, 50, 200)));
        expect(told).toHaveLength(1);
        expect(told[0].rows).toEqual(Array.from({ length: 250 }, (_, i) => i + 1));
        expect(told[0]).toMatchObject({ more: true, error: undefined, pending: false, followed: true });
    });

    it("stops where the list ends, and says that it does not go on", () => {
        const { chain, opened, told, open } = made();
        chain.ask(250);
        opened[0].tell(answer(pageOf(120, 100, null)));
        opened[1].tell(answer(pageOf(120, 100, 100)));
        expect(open()).toEqual([
            [100, null],
            [100, 100],
        ]);
        expect(told.at(-1)).toMatchObject({ rows: Array.from({ length: 120 }, (_, i) => i + 1), more: false });
        // The list is shorter now than its first page: the page after it is closed.
        opened[0].tell(answer(pageOf(80, 100, null)));
        expect(open()).toEqual([[100, null]]);
        expect(told.at(-1)).toMatchObject({ rows: Array.from({ length: 80 }, (_, i) => i + 1), more: false });
    });

    it("opens the later pages again when an answer moves where a page ends, closes the ones it leaves, and shows what it had until the new ones answered", () => {
        const { chain, opened, told, open } = made();
        chain.ask(150);
        opened[0].tell(answer(pageOf(1000, 100, null)));
        opened[1].tell(answer(pageOf(1000, 50, 100)));
        expect(told).toHaveLength(1);
        // A row came before the first page's rows: that page is 0..99 now and ends at 99.
        const moved: Page = { rows: [0, ...pageOf(1000, 99, null).rows], more: true, next: 99 };
        opened[0].tell(answer(moved));
        expect(opened[1].closed).toBe(true);
        expect(open()).toEqual([
            [100, null],
            [50, 99],
        ]);
        expect(told).toHaveLength(1);
        // (An answer that still comes for the page that was closed is nobody's.)
        opened[1].tell(answer(pageOf(1000, 50, 100)));
        expect(told).toHaveLength(1);
        opened[2].tell(answer(pageOf(1000, 50, 99)));
        expect(told).toHaveLength(2);
        expect(told[1].rows).toEqual(Array.from({ length: 150 }, (_, i) => i));
    });

    it("grows and shrinks with what is asked for, keeping the pages that still fit", () => {
        const { chain, opened, told, open } = made();
        chain.ask(100);
        opened[0].tell(answer(pageOf(1000, 100, null)));
        expect(told.at(-1)!.rows).toHaveLength(100);
        chain.ask(150);
        // (The first hundred are the same page: it is not asked for again.)
        expect(opened[0].closed).toBe(false);
        expect(open()).toEqual([
            [100, null],
            [50, 100],
        ]);
        opened[1].tell(answer(pageOf(1000, 50, 100)));
        expect(told.at(-1)!.rows).toHaveLength(150);
        chain.ask(40);
        expect(open()).toEqual([[40, null]]);
    });

    it("says of the whole window that something is on its way if a page says so, and that it is followed only if every page says so", () => {
        const { chain, opened, told } = made();
        chain.ask(150);
        opened[0].tell(answer(pageOf(1000, 100, null)));
        opened[1].tell(answer(pageOf(1000, 50, 100), { pending: true, followed: false }));
        expect(told.at(-1)).toMatchObject({ pending: true, followed: false });
        opened[1].tell(answer(pageOf(1000, 50, 100)));
        expect(told.at(-1)).toMatchObject({ pending: false, followed: true });
        opened[0].tell(answer(pageOf(1000, 100, null), { followed: false }));
        expect(told.at(-1)).toMatchObject({ pending: false, followed: false });
    });

    it("says why a page has no answer beside what it showed, waits for one that has none yet, and shows the list again when it answers", () => {
        const { chain, opened, told } = made();
        chain.ask(50);
        // (No answer and no failure: the plugin has nothing to say yet.)
        opened[0].tell({ data: undefined, error: undefined, pending: false, followed: true });
        expect(told).toEqual([]);
        opened[0].tell(answer(pageOf(3, 50, null)));
        opened[0].tell({ data: undefined, error: "Chat stopped answering.", pending: false, followed: false });
        expect(told.at(-1)).toMatchObject({ rows: [1, 2, 3], error: "Chat stopped answering." });
        opened[0].tell(answer(pageOf(4, 50, null)));
        expect(told.at(-1)).toMatchObject({ rows: [1, 2, 3, 4], error: undefined });
    });

    it("takes an answer that comes while the page is being opened", () => {
        const { chain, told, open } = made((o) => o.tell(answer(pageOf(130, o.size, o.from))));
        chain.ask(150);
        expect(open()).toEqual([
            [100, null],
            [50, 100],
        ]);
        expect(told.at(-1)).toMatchObject({ rows: Array.from({ length: 130 }, (_, i) => i + 1), more: false });
    });

    it("closes every page when it is closed, and tells nothing after", () => {
        const { chain, opened, told } = made();
        chain.ask(150);
        opened[0].tell(answer(pageOf(1000, 100, null)));
        chain.close();
        expect(opened.every((o) => o.closed)).toBe(true);
        opened[1].tell(answer(pageOf(1000, 50, 100)));
        opened[0].tell(answer(pageOf(1000, 100, null)));
        expect(told).toEqual([]);
    });
});
