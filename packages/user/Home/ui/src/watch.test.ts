// What the dock's own code does with a watch (watch.ts): one answer of it as a promise, a watch read another way,
// and a watch of what is known already.
import { describe, expect, it } from "vitest";

import type { Live, Watch } from "./hooks";
import { NOT_IN_TIME, NO_LONGER_ASKED, asked, known, mapped } from "./watch";

/** A watch the test hands items to, and how often it was opened and stopped. */
const source = <T>(atOnce?: Live<T>) => {
    const count = { opened: 0, stopped: 0 };
    let hand: ((now: Live<T>) => void) | undefined;
    const watch: Watch<T> = (onItem) => {
        count.opened++;
        hand = onItem;
        if (atOnce) onItem(atOnce);
        return () => void count.stopped++;
    };
    return { watch, count, says: (now: Live<T>) => hand?.(now) };
};
const item = <T>(data: T): Live<T> => ({ pending: false, followed: false, data });
const failed = (reason: string): Live<never> => ({ pending: false, followed: false, error: { reason, retry: () => undefined } });

describe("the first answer of a watch, for a read made at the moment of an action (asked)", () => {
    it("is that answer; the watch is opened once and stopped once, and what it hands after is nobody's", async () => {
        const of = source<string>();
        const first = asked(of.watch);
        expect(of.count).toEqual({ opened: 1, stopped: 0 });
        of.says(item("one"));
        expect(of.count).toEqual({ opened: 1, stopped: 1 });
        of.says(item("two"));
        of.says(failed("late"));
        expect(await first).toBe("one");
        expect(of.count).toEqual({ opened: 1, stopped: 1 });
    });
    it("an answer handed inside the call that opens the watch is taken, and the watch stopped all the same", async () => {
        const of = source(item("at once"));
        expect(await asked(of.watch)).toBe("at once");
        expect(of.count).toEqual({ opened: 1, stopped: 1 });
        const bad = source<string>(failed("at once"));
        await expect(asked(bad.watch)).rejects.toThrow("at once");
        expect(bad.count).toEqual({ opened: 1, stopped: 1 });
    });
    it("where it could not be read the promise fails WITH THE REASON AS IT WAS SAID, and the watch is stopped", async () => {
        const of = source<string>();
        const first = asked(of.watch);
        of.says(failed("the session ended"));
        await expect(first).rejects.toThrow(new Error("the session ended"));
        expect(of.count.stopped).toBe(1);
    });
    it("WHAT WAS ASKED FOR CHANGED BEFORE IT WAS ANSWERED (the watch says it holds no longer: another account): the promise fails, the watch is stopped, and the answer that follows is not taken for it", async () => {
        const of = source<string>();
        const first = asked(of.watch);
        of.says({ pending: false, followed: false });
        expect(of.count.stopped).toBe(1);
        of.says(item("the next account's"));
        await expect(first).rejects.toThrow(new Error(NO_LONGER_ASKED));
    });
    it("an answer of none is an answer", async () => {
        const of = source<string | null>();
        const first = asked(of.watch);
        of.says(item(null));
        expect([await first, of.count.stopped]).toEqual([null, 1]);
    });
});

describe("the first answer of a watch that is given a time (asked, with a signal that runs out; no clock is the test's or the watch's)", () => {
    it("THE TIME RUNS OUT BEFORE IT IS ANSWERED: the watch is stopped, once, and the promise fails in words that say so; what the watch hands after is nobody's", async () => {
        const of = source<string>();
        const time = new AbortController();
        const first = asked(of.watch, time.signal);
        expect(of.count).toEqual({ opened: 1, stopped: 0 });
        time.abort();
        expect(of.count).toEqual({ opened: 1, stopped: 1 });
        of.says(item("late"));
        await expect(first).rejects.toThrow(new Error(NOT_IN_TIME));
        expect(of.count).toEqual({ opened: 1, stopped: 1 });
    });
    it("ANSWERED IN TIME: that answer; the time running out afterwards changes nothing, and the watch is stopped once", async () => {
        const of = source<string>();
        const time = new AbortController();
        const first = asked(of.watch, time.signal);
        of.says(item("one"));
        time.abort();
        expect([await first, of.count]).toEqual(["one", { opened: 1, stopped: 1 }]);
        // (Failed in time, in its own words: the same.)
        const bad = source<string>();
        const later = new AbortController();
        const failure = asked(bad.watch, later.signal);
        bad.says(failed("the session ended"));
        later.abort();
        await expect(failure).rejects.toThrow(new Error("the session ended"));
        expect(bad.count).toEqual({ opened: 1, stopped: 1 });
    });
    it("answered inside the call that opens the watch: taken, and the time running out afterwards changes nothing", async () => {
        const of = source(item("at once"));
        const time = new AbortController();
        const first = asked(of.watch, time.signal);
        time.abort();
        expect([await first, of.count]).toEqual(["at once", { opened: 1, stopped: 1 }]);
    });
    it("A TIME THAT HAS RUN OUT ALREADY: the watch is not opened, and the promise fails the same way", async () => {
        const of = source<string>();
        const time = new AbortController();
        time.abort();
        const first = asked(of.watch, time.signal);
        expect(of.count).toEqual({ opened: 0, stopped: 0 });
        await expect(first).rejects.toThrow(new Error(NOT_IN_TIME));
    });
});

describe("a watch read another way (mapped)", () => {
    it("hands each answer as it is read, with its two marks; a failure and 'on its way' as they came; and its stop is the watch's", () => {
        const of = source<string>();
        const got: Live<number>[] = [];
        const stop = mapped(of.watch, (text) => text.length)((now) => void got.push(now));
        of.says({ pending: true, followed: true, data: "four" });
        of.says({ pending: false, followed: false });
        const failure = failed("no answer");
        of.says(failure);
        of.says(item(""));
        expect(got).toEqual([{ pending: true, followed: true, data: 4 }, { pending: false, followed: false }, { pending: false, followed: false, error: failure.error }, { pending: false, followed: false, data: 0 }]);
        // (The failure's own way to ask again, not a copy of its words.)
        expect(got[2].error).toBe(failure.error);
        stop();
        expect(of.count).toEqual({ opened: 1, stopped: 1 });
    });
});

describe("a watch of what is known without asking (known)", () => {
    it("hands that one answer inside the call, as of now and not followed", () => {
        const got: Live<boolean>[] = [];
        known(false)((now) => void got.push(now))();
        expect(got).toEqual([{ pending: false, followed: false, data: false }]);
    });
});
