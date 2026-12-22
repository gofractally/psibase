// The margin form's lines give way before the form leaves the window: the rule of how high they are held.
import { describe, expect, it } from "vitest";

import { heldHeight } from "./held";

// (five lines of 18 px, 2 px between them, 6 px over the first: where each ends from the top of their box)
const FIVE = [24, 44, 64, 84, 104];

describe("the height the margin form's lines are held to", () => {
    it("lines that fit in the room are not held: with room to spare, to the pixel, and within the half pixel a browser rounds by", () => {
        expect([heldHeight(FIVE, 400), heldHeight(FIVE, 104), heldHeight([...FIVE.slice(0, 4), 104.4], 104), heldHeight([...FIVE.slice(0, 4), 104.5], 104)]).toEqual([null, null, null, null]);
    });

    it("lines that do not fit are held to as much of the room as ends at the foot of a line: no line is cut, and none that fits whole is left out", () => {
        // (103: four lines and most of the fifth: held to the four. 84: exactly four. 83: a pixel short of four: three.)
        expect([heldHeight(FIVE, 103), heldHeight(FIVE, 84), heldHeight(FIVE, 83), heldHeight(FIVE, 64.5), heldHeight([24, 61.3, 80, 300], 79.4)]).toEqual([84, 84, 64, 64, 61.3]);
        // (a line that ends within the half pixel a browser rounds by is whole)
        expect(heldHeight([24, 44.4, 64, 84], 44)).toBe(44.4);
    });

    it("with room for fewer whole lines than the least nothing is held; the least is one line where none is said", () => {
        expect([heldHeight(FIVE, 23), heldHeight(FIVE, 0), heldHeight(FIVE, -120), heldHeight(FIVE, 24), heldHeight(FIVE, 43)]).toEqual([null, null, null, 24, 24]);
        expect([heldHeight(FIVE, 63, 3), heldHeight(FIVE, 64, 3), heldHeight(FIVE, 43, 2), heldHeight(FIVE, 44, 2)]).toEqual([null, 64, null, 44]);
    });
});
