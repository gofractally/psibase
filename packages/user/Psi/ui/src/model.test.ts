// The page's own rules: when it asks about a later time, and what the clock
// allows of a payment.
import { describe, expect, it } from "vitest";

import type { PublicData } from "./generated/public.pql";
import { WAITING } from "./live";
import { DUE_EVERY, type Model, askAgain, bidState, closingsShown, cover, daysShown, dueAgain, phase, start } from "./model";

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

    it("says how far the reserves cover what is owed, and how far the period has run", () => {
        const totals = (reserves: bigint, owed: bigint) => ({ reserves, owed }) as PublicData["totals"];
        expect(cover(totals(900n, 4900n))).toBe(183);
        expect(cover(totals(5900n, 4900n))).toBe(1204);
        expect(cover(totals(5n, 0n))).toBeUndefined();
        const config = pub().config!;
        expect(phase(pub().open!, config, 12000)).toBe(0);
        expect(phase(pub().open!, config, 12500)).toBe(0.5);
        expect(phase(pub().open!, config, 13500)).toBe(1);
    });
});
