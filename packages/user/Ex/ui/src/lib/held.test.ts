// The lines of an order give way before the form leaves the window: the rule of how high they are held, and of which
// of them stay in view.
import { describe, expect, it } from "vitest";

import { type Line, hold } from "./held";

// (lines of 18 px, 2 px between them)
const of = (n: number): Line[] => Array.from({ length: n }, () => ({ high: 18, gap: 2 }));
/** What so many such lines take, one under the other. */
const high = (n: number) => 18 * n + 2 * (n - 1);

describe("the height an order's lines are held to", () => {
    it("lines that fit in the room are not held: with room to spare, to the pixel, and within the half pixel a browser rounds by", () => {
        expect([hold(of(5), [], 400), hold(of(5), [], high(5)), hold(of(5), [], high(5) - 0.4), hold(of(5), [], high(5) - 0.5)]).toEqual([null, null, null, null]);
    });

    it("lines that do not fit are held to as much of the room as ends at the foot of a line: no line is cut, and none that fits whole is left out", () => {
        // (a pixel short of five: held to four. Exactly four. A pixel short of four: three. Within the half pixel: whole.)
        expect([hold(of(5), [], high(5) - 1), hold(of(5), [], high(4)), hold(of(5), [], high(4) - 1), hold(of(5), [], high(3) - 0.5)].map((held) => [held?.high, held?.shows])).toEqual([[high(4), 4], [high(4), 4], [high(3), 3], [high(3), 3]]); // prettier-ignore
        // (lines of their own heights and gaps: the box ends at the foot of the last that fits whole)
        expect(hold([{ high: 30, gap: 2 }, { high: 18, gap: 2 }, { high: 18, gap: 5 }, { high: 18, gap: 2 }], [], 75)?.high).toBe(30 + 2 + 18 + 5 + 18);
    });

    it("with room for fewer whole lines than the least nothing is held; the least is one line where none is said", () => {
        expect([hold(of(5), [], 17), hold(of(5), [], 0), hold(of(5), [], -120), hold(of(5), [], 18)?.shows, hold(of(5), [], 37)?.shows]).toEqual([null, null, null, 1, 1]);
        expect([hold(of(5), [], high(3) - 1, 3), hold(of(5), [], high(3), 3)?.shows, hold(of(5), [], high(2) - 1, 2), hold(of(5), [], high(2), 2)?.shows]).toEqual([null, 3, null, 2]);
    });
});

// THE MARGIN FORM'S LIST, a market order: what it borrows, what is owed after, the level after, the liq. price, the
// average price, what is paid, the fee; and, where the exchange charges over the fee, the surcharge right under the fee.
const LIST = ["borrow", "owed", "after", "liq", "avg", "est", "fee"], WITH = [...LIST, "surcharge"]; // prettier-ignore
/** The lines in view, by name, in the list's own order, where the list is held to room for so many lines: the kept ones, and how they are kept. */
const seen = (names: string[], keeps: string[][], rooms: number) => {
    const held = hold(of(names.length), keeps.map((unit) => unit.map((name) => names.indexOf(name)).filter((i) => i >= 0)), high(rooms) + 1); // prettier-ignore
    return held && { shows: held.shows, kept: held.kept.map((i) => names[i]), first: held.first, high: held.high };
};
// (the margin form's: first the liq. price, then the fee with its surcharge, then what is paid)
const MARGIN = [["liq"], ["fee", "surcharge"], ["est"]];

describe("the lines that leave last where the margin form's list is held", () => {
    it("with no surcharge: room for one line keeps the liq. price; for two, the liq. price and the fee; for three, the liq. price, what is paid and the fee, in the list's own order; and the list begins with them", () => {
        expect([1, 2, 3].map((rooms) => seen(LIST, MARGIN, rooms))).toEqual([
            { shows: 1, kept: ["liq"], first: true, high: high(1) },
            { shows: 2, kept: ["liq", "fee"], first: true, high: high(2) },
            { shows: 3, kept: ["liq", "est", "fee"], first: true, high: high(3) },
        ]);
    });

    it("with a surcharge the fee and the surcharge right under it are one unit of two lines, kept or left out together: room for two keeps the liq. price and what is paid; for three, the liq. price, the fee and its surcharge; for four, all four", () => {
        expect([1, 2, 3, 4].map((rooms) => seen(WITH, MARGIN, rooms))).toEqual([
            { shows: 1, kept: ["liq"], first: true, high: high(1) },
            { shows: 2, kept: ["liq", "est"], first: true, high: high(2) },
            { shows: 3, kept: ["liq", "fee", "surcharge"], first: true, high: high(3) },
            { shows: 4, kept: ["liq", "est", "fee", "surcharge"], first: true, high: high(4) },
        ]);
        // (at no room is the fee kept without its surcharge, or the surcharge without its fee)
        for (let rooms = 1; rooms <= WITH.length; rooms++) {
            const kept = seen(WITH, MARGIN, rooms)?.kept ?? WITH;
            expect([rooms, kept.includes("fee")]).toEqual([rooms, kept.includes("surcharge")]);
        }
    });

    it("with room for another line besides the kept ones they stand at the list's foot, and the other lines have the rest of the room in the list's own order", () => {
        expect([seen(LIST, MARGIN, 4), seen(LIST, MARGIN, 6), seen(WITH, MARGIN, 5), seen(WITH, MARGIN, 7)]).toEqual([
            { shows: 4, kept: ["liq", "est", "fee"], first: false, high: high(4) },
            { shows: 6, kept: ["liq", "est", "fee"], first: false, high: high(6) },
            { shows: 5, kept: ["liq", "est", "fee", "surcharge"], first: false, high: high(5) },
            { shows: 7, kept: ["liq", "est", "fee", "surcharge"], first: false, high: high(7) },
        ]);
        // (and a list that fits is not held at all)
        expect([seen(LIST, MARGIN, 7), seen(WITH, MARGIN, 8)]).toEqual([null, null]);
    });

    it("a kept line that is not on the list is left out of its unit, and a list with nothing to keep is held to its first lines", () => {
        expect(seen(["borrow", "owed", "liq", "est"], MARGIN, 2)).toEqual({ shows: 2, kept: ["liq", "est"], first: true, high: high(2) });
        expect(seen(["one", "two", "three"], MARGIN, 2)).toEqual({ shows: 2, kept: [], first: false, high: high(2) });
    });
});

describe("the spot form's list keeps what is paid, then the fee with its surcharge", () => {
    const SPOT = [["est"], ["fee", "surcharge"]];
    it("a market order that pays a surcharge, six lines in the room of five: what is paid, the fee and the surcharge stay at the list's foot and the first two lines have the rest", () => {
        expect(seen(["avail", "avg", "reach", "est", "fee", "surcharge"], SPOT, 5)).toEqual({ shows: 5, kept: ["est", "fee", "surcharge"], first: false, high: high(5) });
    });

    it("a surcharge's line that stands closer under its fee than a line of its own takes that much less: the room of five lines of the list's own gap holds the six but for one", () => {
        // (lines 5 px apart, the surcharge 2 px under the fee: five lines' room is 18 * 5 + 5 * 4 = 110)
        const lines: Line[] = [...Array.from({ length: 5 }, () => ({ high: 18, gap: 5 })), { high: 18, gap: 2 }];
        expect(hold(lines, [[3], [4, 5]], 110)).toEqual({ high: 18 * 5 + 5 * 3 + 2, shows: 5, kept: [3, 4, 5], first: false });
    });
});
