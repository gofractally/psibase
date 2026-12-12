// ALL THE PAGING OF THIS VIEW. Every list the plugin answers is a
// connection, read a page at a time with the cursors the plugin handed out:
//
//   - "more"    : `first: n, after: <the window's end cursor>`
//   - "earlier" : `last: n, before: <the window's start cursor>`
//   - read again (an event said the list changed): the same requests that
//     built the window, with fresh cursors between them.
//
// A cursor is never made, parsed or compared here, a whole list is never
// asked for, and nothing is counted beyond the rows on the screen.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { type Connection, type Edge, type Page, why } from "@/plugin";

/** The most rows the plugin gives in one page, whatever is asked. */
const MAX_PAGE = 100;

export const first = (n: number, after: string | null = null): Page => ({
    first: n,
    after,
    last: null,
    before: null,
});
export const last = (n: number, before: string | null = null): Page => ({
    first: null,
    after: null,
    last: n,
    before,
});

export type Reader<T> = (page: Page) => Promise<Connection<T>>;

/** Where a window starts when it does not start at the first row. */
export type Seek<T> = (read: Reader<T>) => Promise<{ base: Page; page: Connection<T> }>;

type Window<T> = {
    edges: Edge<T>[];
    hasNext: boolean;
    hasPrevious: boolean;
    /** The plugin's cursors of the first and the last row shown. */
    start: string;
    end: string;
    /** The request the window began with. */
    base: Page;
    /** Rows that came with the base and with "more"; rows that came with "earlier". */
    forward: number;
    backward: number;
};

const windowOf = <T>(base: Page, page: Connection<T>): Window<T> => ({
    edges: page.edges,
    // A page asked for AFTER a row has that row before it, whatever the
    // answer says of a direction it was not asked in; and the other way.
    hasNext: page.pageInfo.hasNextPage || base.before !== null,
    hasPrevious: page.pageInfo.hasPreviousPage || base.after !== null,
    start: page.pageInfo.startCursor || page.edges[0]?.cursor || "",
    end: page.pageInfo.endCursor || page.edges.at(-1)?.cursor || "",
    base,
    forward: page.edges.length,
    backward: 0,
});

/**
 * The window a first answer gives. The LAST rows of a list (`last: n` with
 * no cursor) are kept as what they also are, rows after a row: a list grows
 * at its end, and read again as "the last n" the window would slide. So it
 * is held as the rows after its first row (which is the one row "earlier"),
 * or, when nothing is before it, as the list from its start.
 */
const opened = <T>(base: Page, page: Connection<T>): Window<T> => {
    const w = windowOf(base, page);
    if (base.last === null || base.before !== null) return w;
    if (!w.hasPrevious) return { ...w, base: first(page.edges.length) };
    if (page.edges.length < 2 || !w.start) return w;
    return { ...w, base: first(page.edges.length - 1, w.start), forward: page.edges.length - 1, backward: 1 };
};

const appended = <T>(w: Window<T>, page: Connection<T>): Window<T> => ({
    ...w,
    edges: [...w.edges, ...page.edges],
    hasNext: page.pageInfo.hasNextPage,
    end: page.pageInfo.endCursor || page.edges.at(-1)?.cursor || w.end,
    forward: w.forward + page.edges.length,
});

const prepended = <T>(w: Window<T>, page: Connection<T>): Window<T> => ({
    ...w,
    edges: [...page.edges, ...w.edges],
    hasPrevious: page.pageInfo.hasPreviousPage,
    start: page.pageInfo.startCursor || page.edges[0]?.cursor || w.start,
    backward: w.backward + page.edges.length,
});

const sized = (base: Page, n: number): Page =>
    base.first !== null ? { ...base, first: n } : { ...base, last: n };

/** The window as it is now: its requests made again, a page at a time. */
const readAgain = async <T>(read: Reader<T>, before: Window<T>, size: number): Promise<Window<T>> => {
    // Shown to its end: what was added since belongs on the screen too.
    const want = Math.max(size, before.forward + (before.hasNext ? 0 : size));
    let w = windowOf(before.base, await read(sized(before.base, Math.min(MAX_PAGE, want))));
    while (before.base.first !== null && w.forward < want && w.hasNext && w.end) {
        const page = await read(first(Math.min(MAX_PAGE, want - w.forward), w.end));
        if (!page.edges.length) break;
        w = appended(w, page);
    }
    while (w.backward < before.backward && w.hasPrevious && w.start) {
        const page = await read(last(Math.min(MAX_PAGE, before.backward - w.backward), w.start));
        if (!page.edges.length) break;
        w = prepended(w, page);
    }
    return w;
};

/**
 * A window near row `target` of a list whose rows are numbered (a topic's
 * posts): the first page, the last page, or, for a row in the middle, pages
 * walked from the nearer end until the row is in one. Only that page is
 * kept; the rest is a press of "earlier" or "more" away.
 *
 * (The plugin has no call that answers "the page around post N", so the
 * middle of a very long topic costs a request for each hundred posts on the
 * way, and the walk stops after `WALK` pages.)
 */
const WALK = 12;
export const seekNear =
    <T>(target: number, total: number, numberOf: (node: T) => number, size: number): Seek<T> =>
    async (read) => {
        if (target <= size) {
            const base = first(size);
            return { base, page: await read(base) };
        }
        if (total - target < size) {
            const base = last(size);
            return { base, page: await read(base) };
        }
        const fromStart = target <= total - target;
        let base = fromStart ? first(MAX_PAGE) : last(MAX_PAGE);
        let page = await read(base);
        for (let walked = 1; walked < WALK; walked++) {
            const numbers = page.edges.map((edge) => numberOf(edge.node));
            const reached = fromStart ? numbers.some((n) => n >= target) : numbers.some((n) => n <= target);
            const cursor = fromStart
                ? page.pageInfo.endCursor || page.edges.at(-1)?.cursor
                : page.pageInfo.startCursor || page.edges[0]?.cursor;
            const further = fromStart ? page.pageInfo.hasNextPage : page.pageInfo.hasPreviousPage;
            if (reached || !further || !cursor) break;
            base = fromStart ? first(MAX_PAGE, cursor) : last(MAX_PAGE, cursor);
            page = await read(base);
        }
        return { base, page };
    };

export type Listing<T> = {
    nodes: T[];
    /** Nothing has been answered yet. */
    loading: boolean;
    /** The plugin's words when a read was refused. */
    error: string | null;
    hasMore: boolean;
    hasEarlier: boolean;
    /** Which of the two is being read. */
    busy: "more" | "earlier" | null;
    more: () => void;
    earlier: () => void;
};

/**
 * A window on one connection.
 *
 * `read`: one page of it from the plugin; null: not to be read (yet).
 * `key`: which list this is; another key is another window, from its start.
 * `version`: counts the plugin's events about the list; a new number reads
 * the window again where it is.
 */
export const useConnection = <T>(
    read: Reader<T> | null,
    { key, size = 30, version = 0, seek }: { key: string; size?: number; version?: number; seek?: Seek<T> },
): Listing<T> => {
    const [shown, setShown] = useState<{ key: string; window: Window<T> } | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState<"more" | "earlier" | null>(null);
    /** The latest reading: an answer to an earlier one is dropped. */
    const reading = useRef(0);
    const latest = useRef({ read, seek, shown });
    latest.current = { read, seek, shown };
    const enabled = read !== null;
    /** A reading again that a press of "more" overtook is made once more after it. */
    const overtaken = useRef(false);
    const [again, setAgain] = useState(0);

    useEffect(() => {
        const { read, seek, shown } = latest.current;
        if (!read) return;
        const mine = ++reading.current;
        const before = shown?.key === key ? shown.window : null;
        void (async () => {
            try {
                let window: Window<T>;
                if (before) window = await readAgain(read, before, size);
                else if (seek) {
                    const { base, page } = await seek(read);
                    window = opened(base, page);
                } else window = windowOf(first(size), await read(first(size)));
                if (mine !== reading.current) return;
                setShown({ key, window });
                setError(null);
            } catch (failure) {
                if (mine === reading.current) setError(why(failure));
            } finally {
                if (mine === reading.current) setBusy(null);
            }
        })();
    }, [key, version, size, enabled, again]);

    const step = useCallback(
        (direction: "more" | "earlier") => {
            const { read, shown } = latest.current;
            const w = shown?.key === key ? shown.window : null;
            if (!read || !w) return;
            const cursor = direction === "more" ? w.end : w.start;
            if (!cursor || !(direction === "more" ? w.hasNext : w.hasPrevious)) return;
            const mine = ++reading.current;
            setBusy(direction);
            void (async () => {
                try {
                    const page = await read(direction === "more" ? first(size, cursor) : last(size, cursor));
                    if (mine !== reading.current) return;
                    setShown({ key, window: direction === "more" ? appended(w, page) : prepended(w, page) });
                    setError(null);
                } catch (failure) {
                    if (mine === reading.current) setError(why(failure));
                } finally {
                    if (mine === reading.current) setBusy(null);
                    if (overtaken.current) {
                        overtaken.current = false;
                        setAgain((n) => n + 1);
                    }
                }
            })();
        },
        [key, size],
    );
    const more = useCallback(() => step("more"), [step]);
    const earlier = useCallback(() => step("earlier"), [step]);

    const window = shown?.key === key ? shown.window : null;
    const nodes = useMemo(() => (window ? window.edges.map((edge) => edge.node) : EMPTY), [window]);
    return {
        nodes,
        loading: enabled && !window && !error,
        error,
        hasMore: !!window?.hasNext,
        hasEarlier: !!window?.hasPrevious,
        busy,
        more,
        earlier,
    };
};

const EMPTY: never[] = [];
