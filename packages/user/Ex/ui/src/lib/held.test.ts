// The margin form's lines give way before the form leaves the window: the rule of how high they are held.
import { describe, expect, it } from "vitest";

import { LEAST_LINES, heldHeight } from "./held";

describe("the height the margin form's lines are held to", () => {
    it("lines that fit in the room are not held: with room to spare, to the pixel, and within the half pixel a browser rounds by", () => {
        expect([heldHeight(135, 400, 56), heldHeight(135, 135, 56), heldHeight(135.4, 135, 56), heldHeight(135.5, 135, 56)]).toEqual([null, null, null, null]);
    });

    it("lines that do not fit are held to the room there is, in whole pixels and never more than the room", () => {
        expect([heldHeight(135, 134, 56), heldHeight(135, 84, 56), heldHeight(135, 84.7, 56), heldHeight(135.6, 135, 56), heldHeight(2000, 300.9, 56)]).toEqual([134, 84, 84, 135, 300]);
    });

    it("with less room than the least nothing is held; with exactly the least the lines are held to it; the least is three lines (56 px) where none is said", () => {
        expect([heldHeight(135, 56, 56), heldHeight(135, 55.9, 56), heldHeight(135, 14, 56), heldHeight(135, 0, 56), heldHeight(135, -120, 56)]).toEqual([56, null, null, null, null]);
        expect([heldHeight(135, 80, 80), heldHeight(135, 79, 80), heldHeight(135, 79, 40)]).toEqual([80, null, 79]);
        expect([LEAST_LINES, heldHeight(135, 56), heldHeight(135, 55.9), heldHeight(135, 57)]).toEqual([56, 56, null, 57]);
    });
});
