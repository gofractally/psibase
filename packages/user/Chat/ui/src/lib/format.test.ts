// The page's words for a time and for a size, where what it is handed is none (issue 2836).
import { describe, expect, it } from "vitest";

import { clock, dayKey, dayName, isMoment, listTime, sizeOf } from "./format";

/** The largest time the plugin's u64 can say (2^64-1): the reader hands it as a bigint, and the page has the number of it. */
const LAST = Number(2n ** 64n - 1n);
/** The last moment JavaScript has a date for. */
const END = 8.64e15;
/** Five past noon of a day, by this machine's own clock: its words are the same wherever the test runs. */
const NOON = new Date(2026, 11, 20, 12, 5).getTime();

describe("a time that is no date", () => {
    it.each([
        ["the largest the plugin can say", LAST],
        ["one past the last date", END + 1],
        ["one before the first date", -END - 1],
        ["no number", NaN],
        ["without end", Infinity],
    ])("is no time, no day and no day's name: %s", (_, ms) => {
        expect([isMoment(ms), clock(ms), dayKey(ms), dayName(ms, NOON), listTime(ms, NOON)]).toEqual([false, "", "", "", ""]);
    });

    it("and a time that is one is said as ever, to the last moment there is a date for", () => {
        expect([isMoment(NOON), clock(NOON), dayKey(NOON), dayName(NOON, NOON), listTime(NOON, NOON)]).toEqual([true, "12:05", "2026-12-20", "Today", "12:05"]);
        expect([isMoment(END), clock(END) !== "", dayKey(END) !== "", dayName(END, NOON) !== "", listTime(END, NOON) !== ""]).toEqual([true, true, true, true, true]);
    });
});

describe("a size", () => {
    it.each([
        ["less than nothing", -5],
        ["no number", NaN],
        ["without end", Infinity],
    ])("that is none is not said: %s", (_, bytes) => {
        expect(sizeOf(bytes)).toBe("");
    });

    it("that is one is said in bytes, KB and MB", () => {
        expect([0, 812, 14 * 1024, 1.2 * 1024 * 1024].map(sizeOf)).toEqual(["0 B", "812 B", "14 KB", "1.2 MB"]);
    });
});
