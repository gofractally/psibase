// Times are the person's own: shown in the device's zone and written the device's way; a time that is typed is the
// device's time. (What is compared is the NUMBERS a person reads, not a spelling: the words between them are the
// device's.)
import { afterAll, describe, expect, it, vi } from "vitest";

const ZONE = process.env.TZ;
afterAll(() => {
    if (ZONE === undefined) delete process.env.TZ;
    else process.env.TZ = ZONE;
});
/** The page's time functions as a device in `zone` has them. */
const device = async (zone: string) => {
    process.env.TZ = zone;
    vi.resetModules();
    return { ...(await import("./num")), ...(await import("../components/form")) };
};
const numbers = (text: string) => (text.match(/\d+/g) ?? []).map(Number);

// 18 Dec 2026 20:45:07 UTC is 19 Dec 02:15:07 in India (+5:30); 1 Jul 2026 13:05:09 UTC is 09:05:09 in New York's summer (-4).
const WINTER = Date.UTC(2026, 11, 18, 20, 45, 7) / 1000, SUMMER = Date.UTC(2026, 6, 1, 13, 5, 9) / 1000; // prettier-ignore

describe("a time that is shown", () => {
    it("is the device's: its zone's hour, minute and day, and no zone is named", async () => {
        const india = await device("Asia/Kolkata");
        expect(numbers(india.clock(WINTER))).toEqual([2, 15, 7]);
        expect(numbers(india.timeText(WINTER))).toEqual([2, 15]);
        expect(numbers(india.dayText(WINTER))).toEqual([19]);
        expect(numbers(india.shortStamp(WINTER)).sort()).toEqual([2, 15, 19].sort());
        expect(numbers(india.stamp(WINTER)).sort()).toEqual([2, 15, 19, 2026].sort());
        const all = [india.clock, india.timeText, india.dayText, india.shortStamp, india.stamp].map((write) => write(WINTER)).join(" | ");
        expect(all).not.toMatch(/UTC|GMT|Z\b|[+-]\d\d:?\d\d/);
        // A zone with a summer time: the hour is the summer's.
        const newYork = await device("America/New_York");
        expect(numbers(newYork.clock(SUMMER))).toEqual([9, 5, 9]);
        expect(numbers(newYork.shortStamp(SUMMER)).sort()).toEqual([1, 5, 9].sort());
    });
});

describe("a time that is typed", () => {
    it("is the device's time: the field shows a time as the device has it, and what is typed is read as that", async () => {
        const india = await device("Asia/Kolkata");
        expect(india.typedStamp(WINTER)).toBe("2026-12-19 02:15");
        expect(india.typedTime("2026-12-19 02:15")).toBe(WINTER - 7);
        expect(india.dateTyped("202612190215")).toBe("2026-12-19 02:15");
        // (not a whole time yet: nothing is made of it)
        expect([india.typedTime("2026-12-19 02:1"), india.typedTime(""), india.typedTime("2026-12-19T02:15")]).toEqual([null, null, null]);
        const newYork = await device("America/New_York");
        expect(newYork.typedStamp(SUMMER)).toBe("2026-07-01 09:05");
        expect(newYork.typedTime("2026-07-01 09:05")).toBe(SUMMER - 9);
        expect(newYork.typedTime("2026-12-18 15:45")).toBe(WINTER - 7);
    });
    it("is when the order is cancelled: the time typed, at least a minute from now; a day from now while it is not a whole time", async () => {
        const { expiryTime } = await device("Asia/Kolkata");
        const at = WINTER - 7, now = at - 5000; // prettier-ignore
        expect(expiryTime("custom", "2026-12-19 02:15", now)).toBe(at);
        expect(expiryTime("custom", "2026-12-19 02:15", at + 500)).toBe(at + 560);
        expect(expiryTime("custom", "2026-12-19", now)).toBe(now + 86400);
        expect([expiryTime("none", "2026-12-19 02:15", now), expiryTime("3600", "", now)]).toEqual([null, now + 3600]);
    });
});
