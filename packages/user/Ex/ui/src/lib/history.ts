// THE PERSON'S HISTORY, KEPT. A page whose rows are all final never
// changes (exchange-design.md section 6; plugin.schema `Entry.final`): it is
// asked for ONCE and answered from here ever after. A page with a row that
// is not final yet is asked for again each time. The newest rows (the live
// tail) are a live query the view holds open itself; they are never kept
// here.
import type { Entry, Live, MarketId, Seq, Unread } from "../hooks";

/** The rows of one page of the history, and of its live tail. */
export const HISTORY_PAGE = 25;

/** The answer says the history could not be read: by its shape, never by its words. */
export const isUnread = <T,>(answer: T[] | Unread): answer is Unread => !Array.isArray(answer);
/** An answer's rows. One that could not be read is no page: nothing is kept of it, and whoever asked is told. */
export const rowsOf = (answer: Entry[] | Unread): Entry[] => {
    if (isUnread(answer)) throw new Error(answer.unread);
    return answer;
};

/** A page, newest first. `older`: the key to ask the next page before; null: there is none. */
export type HistoryPage = { rows: Entry[]; older: Seq | null; final: boolean };
export type HistorySource = (market: MarketId | null, before: Seq, last: number) => Promise<Entry[]>;

/** The first answer of a live query, as a promise; the query is then closed. */
export const first = <T,>(live: Live<T>): Promise<T> =>
    new Promise((done) => {
        let stop: (() => void) | null = null, answered = false; // prettier-ignore
        stop = live((value) => {
            if (answered) return;
            answered = true;
            stop?.();
            done(value);
        });
        if (answered) stop();
    });

export class HistoryPages {
    private kept = new Map<string, HistoryPage>();
    private asked = new Map<string, Promise<HistoryPage>>();
    constructor(private source: HistorySource) {}

    page(market: MarketId | null, before: Seq, last: number): Promise<HistoryPage> {
        const key = `${market ?? ""}:${before}:${last}`;
        const have = this.kept.get(key);
        if (have) return Promise.resolve(have);
        // (Two views that want the same page at once share one question.)
        const waiting = this.asked.get(key);
        if (waiting) return waiting;
        const answer = this.source(market, before, last).then(
            (rows) => {
                this.asked.delete(key);
                const page: HistoryPage = { rows, older: rows.length >= last ? rows[rows.length - 1].seq : null, final: rows.every((r) => r.final) };
                if (page.final) this.kept.set(key, page);
                return page;
            },
            (e) => {
                this.asked.delete(key);
                throw e;
            },
        );
        this.asked.set(key, answer);
        return answer;
    }
    /** The person asked for the device's copy to be erased. */
    forget(): void {
        this.kept.clear();
    }
}
