import { describe, expect, it } from "vitest";

import { axis, columnAt, columns, place, ticks } from "./scale";
import { barText, bytesOf, changeText, diskText, num, priceText } from "./words";

describe("the page's words", () => {
    it("says disk in MB or GB, never bytes", () => {
        expect(diskText(0)).toBe("0.0 MB");
        expect(diskText(109_800_000)).toBe("109.8 MB");
        expect(diskText(8_800_000_000)).toBe("8.8 GB");
        expect(diskText(19_000_000_000)).toBe("19.0 GB");
        expect(diskText(4_096)).toBe("0.004 MB");
        expect(diskText(100)).toBe("0.000100 MB");
    });
    it("reads a figure the plugin wrote", () => {
        expect(num("1,076.7300 PSI")).toBe(1076.73);
        expect(num("16.8200")).toBe(16.82);
        expect(num("")).toBe(0);
    });
    it("reads megabytes as typed", () => {
        expect(bytesOf("64")).toBe(64_000_000);
        expect(bytesOf(" 0.5 ")).toBe(500_000);
        expect(bytesOf("1,024")).toBe(1_024_000_000);
        expect(bytesOf("0")).toBeNull();
        expect(bytesOf("-4")).toBeNull();
        expect(bytesOf("12 MB")).toBeNull();
        expect(bytesOf("")).toBeNull();
    });
    it("says a change over the range, and a price with the decimals it needs", () => {
        expect(changeText(10, 13, 30, "30 d")).toBe("▲ 30% in 30 d");
        expect(changeText(10, 9.4, 30, "30 d")).toBe("▼ 6% in 30 d");
        expect(changeText(5, 5, 30, "30 d")).toBe("no change in 30 d");
        expect(changeText(0, 5, 30, "30 d")).toBe("up from nothing in 30 d");
        expect(changeText(5, 6, 1, "7 d")).toBe("");
        expect(priceText(16.82)).toBe("16.82");
        expect(priceText(0.0153)).toBe("0.0153");
        expect(priceText(0.000005)).toBe("0.000005");
        expect(priceText(1076.73)).toBe("1,076.73");
        expect(barText(20_791 * 86_400, 86_400)).toBe("4 Dec");
        expect(barText(20_791 * 86_400, 345_600)).toBe("4 Dec");
        expect(barText(20_791 * 86_400 + 14 * 3600, 7_200)).toBe("4 Dec 14:00");
    });
});

describe("a chart's arithmetic", () => {
    it("marks an axis at round values that cover the figures", () => {
        expect(ticks(0, 8.1)).toEqual([0, 2.5, 5, 7.5, 10]);
        expect(ticks(0, 19)).toEqual([0, 5, 10, 15, 20]);
        expect(ticks(12.9, 16.82)).toEqual([12, 13, 14, 15, 16, 17]);
        // Nothing but zeros (no surge in the range) is still an axis.
        expect(ticks(0, 0)).toEqual([0, 0.25, 0.5, 0.75, 1]);
        expect(axis(3, 9, true).low).toBe(0);
    });
    it("places values and columns", () => {
        expect(place(5, 0, 10, 100, 0)).toBe(50);
        expect(place(5, 5, 5, 100, 0)).toBe(100);
        expect(columns(4, 0, 100)).toEqual([12.5, 37.5, 62.5, 87.5]);
        expect(columns(1, 0, 100)).toEqual([50]);
        expect(columnAt(30, 4, 0, 100)).toBe(1);
        expect(columnAt(-5, 4, 0, 100)).toBe(0);
        expect(columnAt(500, 4, 0, 100)).toBe(3);
    });
});
