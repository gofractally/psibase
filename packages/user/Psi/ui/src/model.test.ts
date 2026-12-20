// The page's own rules: when it asks about a later time, and what the clock
// allows of a payment.
import { describe, expect, it } from "vitest";

import type { PublicData } from "./generated/public.pql";
import { WAITING } from "./live";
import { DUE_EVERY, type Maturing, type Model, type PastPool, askAgain, bidState, FULL_MOON, MOON, closingsShown, cover, daysShown, dueAgain, dueSpan, moonPhase, priceLine, start, termShown, testCalendar } from "./model";

const pub = (lines = 1): PublicData =>
    ({
        config: { period: 1000 },
        totals: {},
        open: { closing: 3, closesAt: 13000n, pools: [], day: 123, today: { day: 123, endsAt: 12400n } },
        lines: Array.from({ length: lines }, (_, id) => ({ id })),
    }) as unknown as PublicData;
const at = (now: number, askedAt: number, more: Partial<Model> = {}): Model => ({ ...start(now), askedAt, dueAt: askedAt, pub: { ...WAITING, data: pub(), followed: true }, due: { ...WAITING, followed: true }, ...more });

describe("asking about a later time", () => {
    it("asks the first time, and not again while what is open stands", () => {
        expect(askAgain(start(12350))).toBe(12350);
        expect(askAgain(at(12350, 12350))).toBeUndefined();
        expect(askAgain(at(12399, 12350))).toBeUndefined();
        // Before any answer there is nothing to be over.
        expect(askAgain({ ...start(99999), askedAt: 12350 })).toBeUndefined();
    });

    // THE FAULTS THIS CATCHES: a day or a closing taken as over a second early or late; the question asked at
    // every tick while its answer is on its way.
    it("asks once when the day is over, and once when the closing is", () => {
        expect(askAgain(at(12400, 12350))).toBe(12400);
        expect(askAgain(at(12401, 12400))).toBeUndefined();
        // A payment at the closing's own second is still for it.
        expect(askAgain(at(13000, 12400, { pub: { ...WAITING, data: { ...pub(), open: { ...pub().open!, today: null } } } }))).toBeUndefined();
        expect(askAgain(at(13001, 12400, { pub: { ...WAITING, data: { ...pub(), open: { ...pub().open!, today: null } } } }))).toBe(13001);
        expect(askAgain(at(13005, 13001))).toBeUndefined();
    });

    // THE FAULT THIS CATCHES: the lines' dues asked about as time passes while the node sends no events, which
    // would be a read of the node because time passed.
    it("asks what the lines are due every few seconds, only while the chain's events arrive", () => {
        expect(dueAgain(start(12350))).toBe(12350);
        expect(dueAgain(at(12350 + DUE_EVERY - 1, 12350))).toBeUndefined();
        expect(dueAgain(at(12350 + DUE_EVERY, 12350))).toBe(12350 + DUE_EVERY);
        expect(dueAgain(at(12350 + 500, 12350, { due: { ...WAITING, followed: false } }))).toBeUndefined();
        expect(dueAgain(at(12350 + 500, 12350, { pub: { ...WAITING, data: pub(0), followed: true } }))).toBeUndefined();
    });
});

describe("what the clock allows", () => {
    it("says what a payment can be taken as", () => {
        const bid = { closesAt: 13000n, maturesAt: 14000n };
        expect(bidState(bid, 12999)).toBe("open");
        expect(bidState(bid, 13000)).toBe("open");
        expect(bidState(bid, 13001)).toBe("closed");
        expect(bidState(bid, 13999)).toBe("closed");
        expect(bidState(bid, 14000)).toBe("matured");
    });

    it("names the past it shows from what is open", () => {
        const open = pub().open!;
        expect(daysShown(open)).toEqual({ from: 94, to: 123 });
        expect(daysShown({ ...open, day: 7 })).toEqual({ from: 0, to: 7 });
        expect(closingsShown(open)).toEqual({ from: 0, to: 2 });
        expect(closingsShown({ ...open, closing: 40 })).toEqual({ from: 28, to: 39 });
        expect(closingsShown({ ...open, closing: 0 })).toBeUndefined();
    });

    it("says how far the reserves cover what is owed", () => {
        const totals = (reserves: bigint, owed: bigint) => ({ reserves, owed }) as PublicData["totals"];
        expect(cover(totals(900n, 4900n))).toBe(183);
        expect(cover(totals(5900n, 4900n))).toBe(1204);
        expect(cover(totals(5n, 0n))).toBeUndefined();
    });

    // THE FAULTS THIS CATCHES: the moon drawn from the network's own period (on a test network it would run
    // through every phase in minutes, and differ at every opening of the page); a phase that is not the sky's.
    it("says the moon's phase as it is in the sky, of the clock alone", () => {
        // Full on 2026-12-24 01:28 UTC and a month of the moon's later; new halfway between.
        expect(moonPhase(FULL_MOON)).toBe(0);
        expect(moonPhase(FULL_MOON + MOON)).toBe(0);
        expect(moonPhase(FULL_MOON + MOON / 2)).toBeCloseTo(0.5, 9);
        // Before the first of them too: a quarter of a month before a full moon the moon is waxing.
        expect(moonPhase(FULL_MOON - MOON / 4)).toBeCloseTo(0.75, 9);
        // 2026-12-19 12:00 UTC, four and a half days before that full moon: waxing gibbous.
        expect(moonPhase(Date.UTC(2026, 11, 19, 12) / 1000)).toBeCloseTo(0.846, 3);
        // A minute later it has all but not moved.
        expect(moonPhase(Date.UTC(2026, 11, 19, 12, 1) / 1000) - moonPhase(Date.UTC(2026, 11, 19, 12) / 1000)).toBeLessThan(0.0001);
    });
});

// THE FAULTS THIS CATCHES (the owner, 2026-12-19, of "in 4m 17s" beside the moon as it is in the sky: "what is going
// on.. test mode?"): a chain started with a calendar of its own not said to be one; a network that closes at each
// full moon said to be a test; a day of its own length not said where the "i" explains.
describe("a calendar that is not the moon's", () => {
    it("is said to be a test calendar, with how often a closing comes and how long a day is", () => {
        expect(testCalendar({ period: MOON, day: 86400 })).toBeUndefined();
        expect(testCalendar({ period: 600, day: 3600 })).toEqual({
            words: "a closing every 10 minutes, not at the full moon",
            more: "A real network closes its bond pools at each full moon. This one was started with a calendar of its own, for testing. A day here is 60 minutes.",
        });
        // (A day of the usual length is not said.)
        expect(testCalendar({ period: 1000, day: 86400 })).toEqual({
            words: "a closing every 16.67 minutes, not at the full moon",
            more: "A real network closes its bond pools at each full moon. This one was started with a calendar of its own, for testing.",
        });
    });
});

describe("History's chart", () => {
    const pool = (closing: number, term: number, price: bigint) => ({ closing, term, price }) as unknown as PastPool;
    const pools = [pool(4, 3, 2500n), pool(5, 3, 10000n), pool(5, 12, 9990n), pool(7, 3, 1n)];

    // THE FAULTS THIS CATCHES: a term's price put at another closing's place, or another term's; a closing
    // where the term sold nothing given a price (nought among them); a place too many or too few.
    it("has a term's price at each closing shown, and none where its pool took no payment", () => {
        expect(priceLine(pools, 3, { from: 3, to: 7 }, 10000)).toEqual([null, 0.25, 1, null, 0.0001]);
        expect(priceLine(pools, 12, { from: 3, to: 7 }, 10000)).toEqual([null, null, 0.999, null, null]);
        expect(priceLine(pools, 1, { from: 3, to: 7 }, 10000)).toEqual([null, null, null, null, null]);
        expect(priceLine(pools, 3, { from: 5, to: 5 }, 10000)).toEqual([1]);
    });

    // THE FAULTS THIS CATCHES: a chart about a term that sold nothing while another did; the person's pick
    // dropped; a pick of a term psi does not sell kept.
    it("is about the term picked, and until one is, the shortest that sold", () => {
        const terms = [1, 3, 6, 12];
        expect(termShown(pools, terms, null)).toBe(3);
        expect(termShown(pools, terms, 12)).toBe(12);
        expect(termShown(pools, terms, 1)).toBe(1);
        expect(termShown(pools, terms, 24)).toBe(3);
        expect(termShown([], terms, null)).toBe(1);
    });
});

describe("what falls due", () => {
    const due = (maturity: number) => ({ maturity, maturesAt: BigInt(10000 + maturity * 1000), name: `b${maturity}`, bonds: BigInt(maturity) });
    const falling = (from: number, closings: number[]): Maturing => ({ from, matured: 0n, coming: 0n, closings: closings.map(due) });

    // THE FAULTS THIS CATCHES: the closings at which nothing matures left out, so that ten years ahead stands
    // beside next moon; a closing's figure put at another closing; a column before the first closing to come.
    it("has a column for every closing from the first to come to the last at which bonds mature", () => {
        expect(dueSpan(falling(3, [3, 5, 8])).map((c) => [c.closing, c.due?.bonds ?? null])).toEqual([
            [3, 3n],
            [4, null],
            [5, 5n],
            [6, null],
            [7, null],
            [8, 8n],
        ]);
        // The first closing to come is the first column, whether bonds mature at it or not.
        expect(dueSpan(falling(2, [4])).map((c) => c.closing)).toEqual([2, 3, 4]);
        expect(dueSpan(falling(4, [4])).map((c) => [c.closing, c.due?.name])).toEqual([[4, "b4"]]);
        expect(dueSpan(falling(3, []))).toEqual([]);
    });
});
