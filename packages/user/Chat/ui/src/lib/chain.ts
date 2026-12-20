// A WINDOW ON A LIST THAT IS READ BY PAGES, kept by live queries.
//
// The plugin gives a list a page at a time (at most 100 rows) from a cursor.
// The page draws `want` rows of it from a place on: one open query for each
// page, the second from where the first one's answer ends, and so on. A
// window that GROWS keeps the pages it has and opens one more after them,
// from the last one's cursor. When an answer of a page moves its end (a row
// came before it), the pages after it are opened again from the new end.
// What is shown is always what ONE complete chain of answers says: while a
// page's answer is on its way, what was shown before stays.
//
// The two lists go forwards from their beginning (the newest conversation
// first). A THREAD GOES BACKWARDS from its end, or from a line the window
// was moved up to: each page is the lines before the page that was asked
// before it, and is put in front of it (`backwards`).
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

/** Which window something that is shown answers: what was asked for (`Chain.ask`) when it was said. */
export type Asked<C> = { want: number; start: C | null };

/** Opens one page's live query: `size` rows from `from` (null: where the list begins; of a thread, its end). Returns what closes it. */
export type OpenPage<R, C> = (size: number, from: C | null, tell: (now: Live<Paged<R, C>>) => void) => () => void;

type Link<R, C> = { size: number; from: C | null; stop: () => void; now?: Live<Paged<R, C>> };

export class Chain<R, C> {
    private links: Link<R, C>[] = [];
    private want = 0;
    private start: C | null = null;
    private closed = false;
    private shown: Shown<R> = WAITING;

    /** `backwards`: each page holds the rows BEFORE the page asked before it. */
    constructor(
        private readonly open: OpenPage<R, C>,
        private readonly tell: (shown: Shown<R>, of: Asked<C>) => void,
        private readonly backwards = false,
    ) {}

    /** The window is `want` rows from `start` on (null: from where the list begins) from now on. */
    ask(want: number, start: C | null = null) {
        this.want = want;
        this.start = start;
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
        this.tell(shown, { want: this.want, start: this.start });
    }

    private walk() {
        let rows: R[] = [];
        let from = this.start;
        let pending = false;
        let followed = true;
        for (let i = 0; ; i++) {
            /** How many rows the window still takes. */
            const room = this.want - rows.length;
            let link = this.links[i];
            // (A page that is open from this place and asks for no more than that stays: what is still wanted comes after it.)
            if (!link || link.from !== from || link.size > room) {
                this.cut(i);
                const made: Link<R, C> = { size: Math.min(MAX_PAGE, room), from, stop: () => undefined };
                this.links.push(made);
                // (An answer that still comes for a page that was closed is kept by nobody: the walk does not find the page.)
                made.stop = this.open(made.size, from, (now) => {
                    made.now = now;
                    this.settle();
                });
                link = made;
            }
            const now = link.now;
            if (!now) return;
            if (now.error !== undefined) return this.say({ ...this.shown, error: now.error });
            if (!now.data) return;
            rows = this.backwards ? [...now.data.rows, ...rows] : [...rows, ...now.data.rows];
            pending ||= now.pending;
            followed &&= now.followed;
            from = now.data.next;
            // (A page with no row is no end where the plugin says the list goes on: a page of a thread is a range of numbers.)
            if (!now.data.more || from === null || rows.length >= this.want) {
                this.cut(i + 1);
                return this.say({ rows, more: now.data.more, error: undefined, pending, followed });
            }
        }
    }
}
