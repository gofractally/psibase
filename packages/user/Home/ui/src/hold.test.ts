// A HOLD (hold.ts): the one rule of whether it is over, the wait for its end, and the dock's own answers turned off
// and on. Held to the rule with a clock and waits of this file's own (the time passes when a test says so), and
// with buttons that are as much of a button as a hold touches.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Answer, HELD, afterHold, heldAs, holdAnswers, holdLeft, held, inAWhile } from "./hold";

const HOLD = 1200;

describe("the one rule: what is left of a hold", () => {
    it("all of it when it begins, less as the time passes, nothing from the moment it is as long as a hold is", () => {
        const at = (now: number) => holdLeft(5_000, now, HOLD);
        expect([at(5_000), at(5_400), at(6_199), at(6_200), at(6_201), at(9_000)]).toEqual([1200, 800, 1, 0, 0, 0]);
    });

    it("a part of a ms is still some of it", () => {
        expect(holdLeft(100.25, 1_300, HOLD)).toBe(0.25);
    });

    it("held for as long as something is left, and no longer", () => {
        expect([held(5_000, 5_000, HOLD), held(5_000, 6_199, HOLD), held(100.25, 1_300, HOLD), held(5_000, 6_200, HOLD), held(5_000, 6_201, HOLD)]).toEqual([true, true, true, false, false]);
    });

    it("one that has not begun is held, and has no end to wait for", () => {
        expect([holdLeft(undefined, 9_000, HOLD), held(undefined, 9_000, HOLD)]).toEqual([Infinity, true]);
    });

    it("a clock that was set back holds no longer than a hold is", () => {
        expect([holdLeft(5_000, 1_000, HOLD), held(5_000, 1_000, HOLD)]).toEqual([1200, true]);
    });

    it("a time that is no number holds", () => {
        expect([holdLeft(NaN, 5_000, HOLD), holdLeft(5_000, NaN, HOLD), held(NaN, 5_000, HOLD)]).toEqual([1200, 1200, true]);
    });

    it("a hold of no length holds nothing", () => {
        expect([holdLeft(5_000, 5_000, 0), held(5_000, 4_000, 0)]).toEqual([0, false]);
    });
});

/** A hold that began at `since` ("not begun": it has not), a clock, and the waits that were asked for (each: how long, whether given up); `up(n)`: the nth is up (where there is one). */
const setup = (since: number | "not begun" = 0) => {
    const page = { since: since === "not begun" ? undefined : since, now: 0, over: 0, waits: [] as { does: () => void; ms: number; givenUp: boolean }[] };
    const stop = afterHold(
        () => holdLeft(page.since, page.now, HOLD),
        (does, ms) => {
            const wait = { does, ms, givenUp: false };
            page.waits.push(wait);
            return () => void (wait.givenUp = true);
        },
        () => void page.over++,
    );
    return { page, stop, up: (n: number) => page.waits[n]?.does() };
};

describe("the wait for a hold's end", () => {
    it("waits what is left of it, and nothing is over meanwhile", () => {
        const { page } = setup();
        expect([page.over, page.waits.map((wait) => wait.ms)]).toEqual([0, [1200]]);
    });

    it("says it is over when the wait is up and the rule says so, once: the same wait up again says nothing, and nothing more is waited for", () => {
        const { page, up } = setup();
        page.now = 1200;
        up(0);
        up(0);
        expect([page.over, page.waits.length]).toEqual([1, 1]);
    });

    it("a wait that is up early ends nothing: the rest is waited, and then it is over", () => {
        const { page, up } = setup();
        page.now = 1199;
        up(0);
        const early = [page.over, page.waits.map((wait) => wait.ms)];
        page.now = 1200;
        up(1);
        expect([early, page.over]).toEqual([[0, [1200, 1]], 1]);
    });

    it("a hold that began anew meanwhile is waited out: over at the end of the last", () => {
        const { page, up } = setup();
        page.since = 700;
        page.now = 1200;
        up(0);
        const first = [page.over, page.waits.map((wait) => wait.ms)];
        page.now = 1900;
        up(1);
        expect([first, page.over]).toEqual([[0, [1200, 700]], 1]);
    });

    it("what is left is a part of a ms: the wait asked for is a whole one, never none", () => {
        const { page, up } = setup(0.5);
        page.now = 1200;
        up(0);
        expect([page.over, page.waits.map((wait) => wait.ms)]).toEqual([0, [1200, 1]]);
    });

    it("over already: said at once, and nothing is waited for", () => {
        const { page } = setup(-5_000);
        expect([page.over, page.waits.length]).toEqual([1, 0]);
    });

    it("one that has not begun is waited for by nobody", () => {
        const { page } = setup("not begun");
        expect([page.over, page.waits.length]).toEqual([0, 0]);
    });

    it("stopped: the wait is given up, and nothing is said when its time is up all the same", () => {
        const { page, stop, up } = setup();
        stop();
        page.now = 5_000;
        up(0);
        expect([page.waits[0]?.givenUp, page.over, page.waits.length]).toEqual([true, 0, 1]);
    });
});

describe("the page's own way to do a thing later", () => {
    afterEach(() => void vi.useRealTimers());

    it("does it when the time is up, not before, and not at all once that was taken back", () => {
        vi.useFakeTimers();
        const done: string[] = [];
        inAWhile(() => void done.push("kept"), 1200);
        const not = inAWhile(() => void done.push("taken back"), 1200);
        vi.advanceTimersByTime(1199);
        const before = [...done];
        not?.();
        vi.advanceTimersByTime(1);
        expect([before, done]).toEqual([[], ["kept"]]);
    });
});

/** A button: `off`, it takes no press for a reason of its own. */
const button = (off = false): Answer & { marks: Set<string> } => {
    const marks = new Set<string>();
    return { disabled: off, marks, hasAttribute: (name) => marks.has(name), toggleAttribute: (name, on) => (on ? marks.add(name) : marks.delete(name)) };
};
const as = (answers: (Answer & { marks: Set<string> })[]) => answers.map((answer) => [answer.disabled, [...answer.marks]]);

describe("the dock's own answers, off for a hold and on again", () => {
    it("an answer a builder draws held is off and marked; one that is not held is given nothing", () => {
        expect([heldAs(true), heldAs(false)]).toEqual([{ disabled: "", [HELD]: "" }, {}]);
    });

    it("held: every answer that took a press is off, and marked as held", () => {
        const answers = [button(), button()];
        holdAnswers(answers, true);
        expect(as(answers)).toEqual([[true, [HELD]], [true, [HELD]]]);
    });

    it("over: they are on again, and the mark is gone", () => {
        const answers = [button(), button()];
        holdAnswers(answers, true);
        holdAnswers(answers, false);
        expect(as(answers)).toEqual([[false, []], [false, []]]);
    });

    it("an answer that was off for a reason of its own is not the hold's: not marked, and still off when the hold is over", () => {
        const answers = [button(true), button()];
        holdAnswers(answers, true);
        const during = as(answers);
        holdAnswers(answers, false);
        expect([during, as(answers)]).toEqual([[[true, []], [true, [HELD]]], [[true, []], [false, []]]]);
    });

    it("turned on with nothing held: nothing is touched", () => {
        const answers = [button(true), button()];
        holdAnswers(answers, false);
        expect(as(answers)).toEqual([[true, []], [false, []]]);
    });
});
