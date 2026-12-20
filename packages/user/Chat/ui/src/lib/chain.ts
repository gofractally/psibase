// A WINDOW ON A LIST THAT IS READ BY PAGES, kept by live queries.
//
// The plugin gives a list a page at a time (at most 100 rows) from a cursor.
// The page draws the first `want` rows of it: one open query for each page,
// the second from where the first one's answer ends, and so on. When an
// answer of a page moves its end (a row came before it), the pages after it
// are opened again from the new end. What is shown is always what ONE
// complete chain of answers says: while a page's answer is on its way, what
// was shown before stays.
//
// Nothing here knows what a row is, asks twice or keeps a timer.
import type { Live, Paged } from "@/reads";

/** The most rows the plugin gives in one page. */
export const MAX_PAGE = 100;

/** What a view holds of the window. */
export type Shown<R> = {
    /** null: no complete answer yet. */
    rows: R[] | null;
    /** The list goes on beyond the window. */
    more: boolean;
    error: string | undefined;
    pending: boolean;
    /** Every page of it says so (./reads.ts `Live.followed`). */
    followed: boolean;
};

export const WAITING: Shown<never> = { rows: null, more: false, error: undefined, pending: false, followed: false };

/** Opens one page's live query: `size` rows from `from` (null: the list's beginning). Returns what closes it. */
export type OpenPage<R, C> = (size: number, from: C | null, tell: (now: Live<Paged<R, C>>) => void) => () => void;

type Link<R, C> = { size: number; from: C | null; stop: () => void; now?: Live<Paged<R, C>> };

export class Chain<R, C> {
    private links: Link<R, C>[] = [];
    private want = 0;
    private closed = false;
    private shown: Shown<R> = WAITING;

    constructor(
        private readonly open: OpenPage<R, C>,
        private readonly tell: (shown: Shown<R>) => void,
    ) {}

    /** The window is the list's first `want` rows from now on. */
    ask(want: number) {
        this.want = want;
        this.settle();
    }

    close() {
        this.closed = true;
        this.cut(0);
    }

    /** Closes the pages from the `at`-th on. */
    private cut(at: number) {
        for (const link of this.links.splice(at)) link.stop();
    }

    // (A page may be answered while it is being opened: the walk that answer starts finds the page in its place.)
    private settle() {
        if (!this.closed) this.walk();
    }

    private say(shown: Shown<R>) {
        this.shown = shown;
        this.tell(shown);
    }

    private walk() {
        const rows: R[] = [];
        let from: C | null = null;
        let pending = false;
        let followed = true;
        for (let i = 0; ; i++) {
            const size = Math.min(MAX_PAGE, this.want - rows.length);
            let link = this.links[i];
            if (!link || link.size !== size || link.from !== from) {
                this.cut(i);
                const made: Link<R, C> = { size, from, stop: () => undefined };
                this.links.push(made);
                // (An answer that still comes for a page that was closed is kept by nobody: the walk does not find the page.)
                made.stop = this.open(size, from, (now) => {
                    made.now = now;
                    this.settle();
                });
                link = made;
            }
            const now = link.now;
            if (!now) return;
            if (now.error !== undefined) return this.say({ ...this.shown, error: now.error });
            if (!now.data) return;
            rows.push(...now.data.rows);
            pending ||= now.pending;
            followed &&= now.followed;
            from = now.data.next;
            if (!now.data.more || !now.data.rows.length || from === null || rows.length >= this.want) {
                this.cut(i + 1);
                return this.say({ rows, more: now.data.more, error: undefined, pending, followed });
            }
        }
    }
}
