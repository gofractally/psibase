// @vitest-environment node
// A subscriber is told of a block once (gofractally/psibase#2419): the
// socket says a block twice where it holds something for the subscription
// (its events at application, the head's notice at publication).
import { describe, expect, it } from "vitest";

import { tellsOf } from "./host";

describe("what a subscriber is told of a block", () => {
    it("the head's notice after the block's events is not sent: the block was announced", () => {
        const sub = { told: 1332 };
        // Block 1333 holds the user's transaction: its events come first.
        expect(tellsOf(sub, 1333, 2)).toBe(true);
        // Then the block is published: nothing new to say of 1333.
        expect(tellsOf(sub, 1333, 0)).toBe(false);
        // A block with nothing for the subscription is announced by its notice, once.
        expect(tellsOf(sub, 1334, 0)).toBe(true);
        expect(tellsOf(sub, 1334, 0)).toBe(false);
        expect(sub.told).toBe(1334);
    });

    it("events are always delivered, also of a block already announced, and never move the block back", () => {
        const sub = { told: 50 };
        expect(tellsOf(sub, 51, 0)).toBe(true);
        expect(tellsOf(sub, 51, 1)).toBe(true);
        expect(tellsOf(sub, 50, 1)).toBe(true);
        expect(sub.told).toBe(51);
        // A notice of an earlier block says nothing.
        expect(tellsOf(sub, 49, 0)).toBe(false);
    });

    it("the block of the query's answer is announced by the answer", () => {
        // (`answer` sets `told` to its block.)
        const sub = { told: 70 };
        expect(tellsOf(sub, 70, 0)).toBe(false);
        expect(tellsOf(sub, 71, 0)).toBe(true);
    });
});
