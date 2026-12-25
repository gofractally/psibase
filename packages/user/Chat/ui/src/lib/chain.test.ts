// The window on a list that is read by pages (./chain.ts), over pages a test
// answers by hand: what is opened and closed, and what is told to the view,
// at each answer.
import { describe, expect, it } from "vitest";

import type { Live, Paged } from "@/reads";

import { type Asked, Chain, MAX_PAGE, type Shown } from "./chain";

type Page = Paged<number, number>;
type Open = { size: number; from: number | null; tell: (now: Live<Page>) => void; closed: boolean };

/** The numbers `from + 1 ...` of a list of `length` numbers (1, 2, 3, ...): a page of it, the cursor of a row being the row. */
const pageOf = (length: number, size: number, from: number | null): Page => {
    const rows = Array.from({ length: Math.max(0, Math.min(size, length - (from ?? 0))) }, (_, i) => (from ?? 0) + i + 1);
    return { rows, more: (from ?? 0) + rows.length < length, next: rows.at(-1) ?? null };
};
const answer = (data: Page, more: Partial<Live<Page>> = {}): Live<Page> => ({ data, error: undefined, pending: false, followed: true, ...more });

/**
 * Of a thread whose lines are numbered 0 ... `length - 1`, those in `gone` deleted: the `size` NUMBERS below `before`
 * (null: up to the newest), as the plugin pages a thread. The page before it ends before its first number.
 */
const linesOf = (length: number, size: number, before: number | null, gone: number[] = []): Page => {
    const end = Math.min(before ?? length, length);
    const start = Math.max(0, end - size);
    const rows = Array.from({ length: end - start }, (_, i) => start + i).filter((n) => !gone.includes(n));
    return { rows, more: start > 0, next: start < end ? start : null };
};

const made = (atOnce?: (open: Open) => void, backwards = false) => {
    const opened: Open[] = [];
    const told: Shown<number>[] = [];
    /** The window each thing told was said to answer. */
    const of: Asked<number>[] = [];
    const chain = new Chain<number, number>(
        (size, from, tell) => {
            const open: Open = { size, from, tell, closed: false };
            opened.push(open);
            atOnce?.(open);
            return () => void (open.closed = true);
        },
        (shown, window) => {
            told.push(shown);
            of.push(window);
        },
        backwards,
    );
    const open = () => opened.filter((o) => !o.closed).map((o) => [o.size, o.from]);
    return { chain, opened, told, of, open };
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

    it("grows by one more page from the cursor of the last one, keeping the pages it has; and shrinks to a page that holds no more than is asked for", () => {
        const { chain, opened, told, of, open } = made();
        chain.ask(50);
        opened[0].tell(answer(pageOf(1000, 50, null)));
        expect(told.at(-1)!.rows).toHaveLength(50);
        chain.ask(100);
        // (The first fifty are the same page: it is not asked for again.)
        expect(opened[0].closed).toBe(false);
        expect(open()).toEqual([
            [50, null],
            [50, 50],
        ]);
        // Until the new page answered, what is shown is the window of before, and says so.
        expect(told).toHaveLength(1);
        opened[1].tell(answer(pageOf(1000, 50, 50)));
        expect(told.at(-1)!.rows).toEqual(Array.from({ length: 100 }, (_, i) => i + 1));
        chain.ask(350);
        expect(open()).toEqual([
            [50, null],
            [50, 50],
            [100, 100],
        ]);
        opened[2].tell(answer(pageOf(1000, 100, 100)));
        expect(open().at(-1)).toEqual([100, 200]);
        opened[3].tell(answer(pageOf(1000, 100, 200)));
        expect(open().at(-1)).toEqual([50, 300]);
        opened[4].tell(answer(pageOf(1000, 50, 300)));
        expect(told.at(-1)!.rows).toHaveLength(350);
        expect(of).toEqual([
            { want: 50, start: null },
            { want: 100, start: null },
            { want: 350, start: null },
        ]);
        chain.ask(40);
        expect(open()).toEqual([[40, null]]);
    });

    it("starts from another place when it is asked to: every page is opened anew from there, and what was shown stays until they answered", () => {
        const { chain, opened, told, of, open } = made();
        chain.ask(100);
        opened[0].tell(answer(pageOf(1000, 100, null)));
        chain.ask(100, 400);
        expect(open()).toEqual([[100, 400]]);
        expect(told).toHaveLength(1);
        opened[1].tell(answer(pageOf(1000, 100, 400)));
        expect(told.at(-1)!.rows).toEqual(Array.from({ length: 100 }, (_, i) => i + 401));
        expect(of).toEqual([
            { want: 100, start: null },
            { want: 100, start: 400 },
        ]);
        // (A failure is said of the window that is asked for now, beside the rows of before.)
        chain.ask(100, 700);
        opened[2].tell({ data: undefined, error: "Chat stopped answering.", pending: false, followed: false });
        expect(told.at(-1)).toMatchObject({ rows: Array.from({ length: 100 }, (_, i) => i + 401), error: "Chat stopped answering." });
        expect(of.at(-1)).toEqual({ want: 100, start: 700 });
    });

    it("backwards: puts each page before the one that was asked before it, and goes on past a page that holds no line while there are lines before it", () => {
        const { chain, opened, told, open } = made(undefined, true);
        // A thread of 500 lines, of which those numbered 300 ... 459 were deleted: its last 40 are a whole page.
        const gone = Array.from({ length: 160 }, (_, i) => 300 + i);
        const page = (o: Open) => o.tell(answer(linesOf(500, o.size, o.from, gone)));
        chain.ask(40);
        expect(open()).toEqual([[40, null]]);
        page(opened[0]);
        expect(told.at(-1)).toMatchObject({ rows: Array.from({ length: 40 }, (_, i) => 460 + i), more: true });
        // Forty more: the hundred numbers before the first page hold no line, and the sixty before those neither.
        chain.ask(80);
        expect(open().at(-1)).toEqual([40, 460]);
        page(opened[1]);
        expect(told).toHaveLength(1);
        expect(open().at(-1)).toEqual([40, 420]);
        for (let i = 2; i < 6; i++) page(opened[i]);
        expect(open()).toEqual([
            [40, null],
            [40, 460],
            [40, 420],
            [40, 380],
            [40, 340],
            [40, 300],
        ]);
        // The oldest of what is shown first, whichever page it came by.
        expect(told.at(-1)).toMatchObject({ rows: Array.from({ length: 80 }, (_, i) => (i < 40 ? 260 + i : 420 + i)), more: true });
        // A line comes at the end: the first page is another forty, and the pages before it are asked for from where it begins now.
        opened[0].tell(answer(linesOf(501, 40, null, gone)));
        expect(open().slice(0, 2)).toEqual([
            [40, null],
            [40, 461],
        ]);
    });

    it("backwards: ends where the thread begins", () => {
        const { chain, told } = made((o) => o.tell(answer(linesOf(130, o.size, o.from))), true);
        chain.ask(200);
        expect(told.at(-1)).toMatchObject({ rows: Array.from({ length: 130 }, (_, i) => i), more: false });
    });

    it("ends at a page that gives no place to go on from, though it says there is more: the first page is not asked for again", () => {
        const { chain, opened, told, open } = made();
        chain.ask(250);
        opened[0].tell(answer({ rows: [1, 2, 3], more: true, next: null }));
        expect(open()).toEqual([[MAX_PAGE, null]]);
        expect(told.at(-1)).toMatchObject({ rows: [1, 2, 3], more: true });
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
