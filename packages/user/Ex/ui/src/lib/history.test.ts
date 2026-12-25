// A final page of history is asked for once; one that is not final, each time.
import { describe, expect, it } from "vitest";

import type { Entry } from "../hooks";
import { HistoryPages, first } from "./history";

const row = (seq: bigint, final: boolean): Entry => ({ seq, time: 0, what: "FILL", market: 1, side: "BUY", order: null, token: 1, amount: 1n, incoming: true, base: 1n, quote: 1n, fee: 0n, fee_token: null, avg: { quote: 1n, base: 1n }, memo: "", final, mode: "SPOT", borrowed: null, repaid: null, interest: null, loan_token: null, to: null });

/** Rows 1 .. : those at or under `finalTo` are final. */
const source = (finalTo: bigint) => {
    const asked: string[] = [];
    const ask = async (market: number | null, before: bigint, last: number): Promise<Entry[]> => {
        asked.push(`${market}:${before}:${last}`);
        const rows: Entry[] = [];
        for (let k = before - 1n; k > 0n && rows.length < last; k--) rows.push(row(k, k <= finalTo));
        return rows;
    };
    return { asked, ask };
};

describe("pages of history", () => {
    it("a final page is asked for once, and answered the same ever after", async () => {
        const s = source(100n), pages = new HistoryPages(s.ask); // prettier-ignore
        const one = await pages.page(1, 50n, 10);
        const again = await pages.page(1, 50n, 10);
        expect(s.asked).toEqual(["1:50:10"]);
        expect(again).toBe(one);
        expect(one.final).toBe(true);
        expect(one.rows.map((r) => r.seq)).toEqual([49n, 48n, 47n, 46n, 45n, 44n, 43n, 42n, 41n, 40n]);
    });
    it("says where the next page starts, and that there is none after a short page", async () => {
        const pages = new HistoryPages(source(100n).ask);
        expect((await pages.page(1, 50n, 10)).older).toBe(40n);
        expect((await pages.page(1, 5n, 10)).older).toBeNull();
    });
    it("a page with a row that is not final yet (the live tail) is asked for again", async () => {
        const s = source(115n), pages = new HistoryPages(s.ask); // prettier-ignore
        expect((await pages.page(1, 120n, 10)).final).toBe(false);
        await pages.page(1, 120n, 10);
        expect(s.asked).toEqual(["1:120:10", "1:120:10"]);
    });
    it("two that ask at once share one question", async () => {
        const s = source(100n), pages = new HistoryPages(s.ask); // prettier-ignore
        const [a, b] = await Promise.all([pages.page(1, 50n, 10), pages.page(1, 50n, 10)]);
        expect(s.asked.length).toBe(1);
        expect(a).toBe(b);
    });
    it("another market, another key or another size is another page", async () => {
        const s = source(100n), pages = new HistoryPages(s.ask); // prettier-ignore
        await pages.page(1, 50n, 10);
        await pages.page(2, 50n, 10);
        await pages.page(null, 50n, 10);
        await pages.page(1, 40n, 10);
        await pages.page(1, 50n, 5);
        expect(s.asked).toEqual(["1:50:10", "2:50:10", "null:50:10", "1:40:10", "1:50:5"]);
    });
    it("a failed question is not kept: the next one asks again", async () => {
        let fail = true;
        const pages = new HistoryPages(async () => {
            if (fail) throw new Error("no answer");
            return [];
        });
        await expect(pages.page(1, 5n, 10)).rejects.toThrow("no answer");
        fail = false;
        expect((await pages.page(1, 5n, 10)).final).toBe(true);
    });
    it("forgetting erases what was kept", async () => {
        const s = source(100n), pages = new HistoryPages(s.ask); // prettier-ignore
        await pages.page(1, 50n, 10);
        pages.forget();
        await pages.page(1, 50n, 10);
        expect(s.asked.length).toBe(2);
    });
    it("a page is the first answer of the live query, which is then closed", async () => {
        let open = 0, answers = 0; // prettier-ignore
        const live = (handler: (v: number) => void) => {
            open++;
            handler(++answers);
            return () => void open--;
        };
        expect(await first(live)).toBe(1);
        expect(open).toBe(0);
    });
});
