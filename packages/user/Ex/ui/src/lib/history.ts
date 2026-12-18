// THE PERSON'S HISTORY, KEPT. A page whose rows are all final never
// changes (exchange-design.md section 6): it is asked for ONCE and answered
// from here ever after. A page that is not final yet (the newest rows) is
// asked for again each time; the live tail is a live query of the hooks and
// is never kept here.
import type { HistoryPage, MarketId, U64 } from "../hooks";

export type HistorySource = (market: MarketId | null, before: U64, last: number) => Promise<HistoryPage>;

export class HistoryPages {
    private kept = new Map<string, HistoryPage>();
    private asked = new Map<string, Promise<HistoryPage>>();
    constructor(private source: HistorySource) {}

    page(market: MarketId | null, before: U64, last: number): Promise<HistoryPage> {
        const key = `${market ?? ""}:${before}:${last}`;
        const have = this.kept.get(key);
        if (have) return Promise.resolve(have);
        // (Two views that want the same page at once share one question.)
        const waiting = this.asked.get(key);
        if (waiting) return waiting;
        const answer = this.source(market, before, last).then(
            (page) => {
                this.asked.delete(key);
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
