// The wake-up: one call at the time, however far it is, and none before.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { AFTER, LONGEST, wakeAt } from "./wake";

const DAY = 86_400;
/** The most a timer holds, in milliseconds: one longer fires at once. */
const HELD = 2 ** 31 - 1;
/** A clock in seconds that follows the (faked) device clock from a fixed start. */
const clock = () => {
    const t0 = Date.now();
    return () => 1_797_517_800 + Math.floor((Date.now() - t0) / 1000);
};

describe("the wake-up", () => {
    beforeEach(() => void vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] }));
    afterEach(() => void vi.useRealTimers());

    it("a time 30 days away is not called at once, nor when a piece of the wait ends: once, when it has come", () => {
        const set = vi.spyOn(globalThis, "setTimeout");
        const now = clock(), call = vi.fn(); // prettier-ignore
        wakeAt(now() + 30 * DAY, now, call);
        vi.advanceTimersByTime(1_000);
        expect(call).not.toHaveBeenCalled();
        // the first piece ends six days early: the next is set, and nothing is called
        vi.advanceTimersByTime(LONGEST);
        expect(call).not.toHaveBeenCalled();
        vi.advanceTimersByTime(30 * DAY * 1000 + AFTER - LONGEST - 1_000 - 1);
        expect(call).not.toHaveBeenCalled();
        vi.advanceTimersByTime(1);
        expect(call).toHaveBeenCalledTimes(1);
        // no wait was ever longer than a timer holds, and the far time took two
        const waits = set.mock.calls.map((c) => c[1] as number);
        expect(waits.every((ms) => ms <= HELD)).toBe(true);
        expect(waits).toEqual([LONGEST, 6 * DAY * 1000 + AFTER]);
        vi.advanceTimersByTime(60 * DAY * 1000);
        expect(call).toHaveBeenCalledTimes(1);
    });
    it("a near time is called once, just after it and not before", () => {
        const now = clock(), call = vi.fn(); // prettier-ignore
        wakeAt(now() + 90, now, call);
        vi.advanceTimersByTime(90_000 + AFTER - 1);
        expect(call).not.toHaveBeenCalled();
        vi.advanceTimersByTime(1);
        expect(call).toHaveBeenCalledTimes(1);
    });
    it("a time already past is called a moment later, not inside the call that set it", () => {
        const now = clock(), call = vi.fn(); // prettier-ignore
        wakeAt(now() - 500, now, call);
        expect(call).not.toHaveBeenCalled();
        vi.advanceTimersByTime(AFTER);
        expect(call).toHaveBeenCalledTimes(1);
    });
    it("stopped, it never calls: in its first piece and in a later one", () => {
        const now = clock(), near = vi.fn(), far = vi.fn(); // prettier-ignore
        wakeAt(now() + 90, now, near)();
        const stop = wakeAt(now() + 30 * DAY, now, far);
        vi.advanceTimersByTime(LONGEST + 1_000);
        stop();
        vi.advanceTimersByTime(60 * DAY * 1000);
        expect([near.mock.calls.length, far.mock.calls.length]).toEqual([0, 0]);
    });
});
