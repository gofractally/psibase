// A HOLD (hold.ts): the one rule of whether it is over, the wait for its end, the dock's own answers turned off and
// on, and a page's frame held. Held to the rule with a clock and waits of this file's own (the time passes when a
// test says so), with buttons and frames that are as much of a button and of a frame as a hold touches, and with a
// keyboard that stands where a test puts it.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Answer, type Frame, type FrameAt, HELD, afterHold, heldAs, holdAnswers, holdFrame, holdLeft, held, inAWhile, inertIs } from "./hold";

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

/**
 * A page with a keyboard: what it stands on (`on`; nothing: on nothing), who hears of the dock's document losing it
 * (`heard`), and the waits that were asked for. `frame(inert)`: a frame (`inert`: for a reason of its own), which
 * has the keyboard once it is given it (`given`: how often its element was, `toWindow`: how often its window);
 * `place()`: a place of the dock's own, which has it once it is put there (`put`: how often). `taken(frame)`: the
 * frame's page takes the keyboard, and the dock's document hears that it lost it. `up(n)`: the nth wait is up.
 */
const keyboard = () => {
    const page = { on: undefined as unknown, heard: [] as (() => void)[], waits: [] as { does: () => void; ms: number; givenUp: boolean }[] };
    const at: FrameAt = {
        on: () => page.on,
        lost: (heard) => {
            page.heard.push(heard);
            return () => void page.heard.splice(page.heard.indexOf(heard), 1);
        },
        later: (does, ms) => {
            const wait = { does, ms, givenUp: false };
            page.waits.push(wait);
            return () => void (wait.givenUp = true);
        },
    };
    const frame = (inert = false) => {
        const marks = new Set<string>(inert ? ["inert"] : []);
        const one: Frame & { marks: Set<string>; given: number; toWindow: number } = {
            marks,
            given: 0,
            toWindow: 0,
            hasAttribute: (name) => marks.has(name),
            toggleAttribute: (name, on) => (on ? marks.add(name) : marks.delete(name)),
            focus: () => {
                one.given++;
                page.on = one;
            },
            contentWindow: { focus: () => void one.toWindow++ },
        };
        return one;
    };
    const place = () => {
        const one = {
            put: 0,
            focus: () => {
                one.put++;
                page.on = one;
            },
        };
        return one;
    };
    const taken = (by: Frame) => {
        page.on = by;
        for (const heard of [...page.heard]) heard();
    };
    return { page, at, frame, place, taken, up: (n: number) => page.waits[n]?.does() };
};
const marksOf = (frame: { marks: Set<string> }) => [...frame.marks].sort();

describe("a page's frame, held: no pointer and no Tab reaches it, and it is seen to be held", () => {
    it("held: the frame is inert, and marked as held", () => {
        const k = keyboard();
        const frame = k.frame();
        holdFrame(frame, k.place(), k.at);
        expect(marksOf(frame)).toEqual([HELD, "inert"]);
    });

    it("over: it is neither", () => {
        const k = keyboard();
        const frame = k.frame();
        holdFrame(frame, k.place(), k.at)();
        expect(marksOf(frame)).toEqual([]);
    });

    it("a frame that was inert for a reason of its own is inert still when the hold is over, and no longer marked", () => {
        const k = keyboard();
        const frame = k.frame(true);
        holdFrame(frame, k.place(), k.at)();
        expect(marksOf(frame)).toEqual(["inert"]);
    });

    it("the reason of its own goes during the hold: inert until the hold is over, and not after", () => {
        const k = keyboard();
        const frame = k.frame(true);
        const over = holdFrame(frame, k.place(), k.at);
        inertIs(frame, false);
        const during = marksOf(frame);
        over();
        expect([during, marksOf(frame)]).toEqual([[HELD, "inert"], []]);
    });

    it("a reason of its own comes during the hold: inert still when the hold is over", () => {
        const k = keyboard();
        const frame = k.frame();
        const over = holdFrame(frame, k.place(), k.at);
        inertIs(frame, true);
        over();
        expect(marksOf(frame)).toEqual(["inert"]);
    });

    it("a frame no hold keeps is inert, and not, as soon as it is said", () => {
        const k = keyboard();
        const frame = k.frame();
        inertIs(frame, true);
        const put = marksOf(frame);
        inertIs(frame, false);
        expect([put, marksOf(frame)]).toEqual([["inert"], []]);
    });

    it("let go and held again: held as the first time, and what is said of its own reasons meanwhile holds at once", () => {
        const k = keyboard();
        const frame = k.frame();
        holdFrame(frame, k.place(), k.at)();
        inertIs(frame, true);
        const between = marksOf(frame);
        holdFrame(frame, k.place(), k.at);
        expect([between, marksOf(frame)]).toEqual([["inert"], [HELD, "inert"]]);
    });
});

describe("a page's frame, held: the keyboard is kept out of it", () => {
    it("the keyboard stands in the frame as the hold begins: the dock puts it on its own place", () => {
        const k = keyboard();
        const [frame, place] = [k.frame(), k.place()];
        k.page.on = frame;
        holdFrame(frame, place, k.at);
        expect([k.page.on === place, place.put]).toEqual([true, 1]);
    });

    it("it stands on something else, or on nothing: it is left where it is", () => {
        const k = keyboard();
        const [frame, other, place] = [k.frame(), k.frame(), k.place()];
        k.page.on = other;
        holdFrame(frame, place, k.at);
        const elsewhere = k.page.on === other;
        k.page.on = undefined;
        holdFrame(k.frame(), place, k.at);
        expect([elsewhere, k.page.on, place.put]).toEqual([true, undefined, 0]);
    });

    it("the page takes the keyboard during the hold: the dock takes it out again when one task has passed, not at once", () => {
        const k = keyboard();
        const [frame, place] = [k.frame(), k.place()];
        holdFrame(frame, place, k.at);
        k.taken(frame);
        const atOnce = [k.page.on === frame, k.page.waits.map((wait) => wait.ms)];
        k.up(0);
        expect([atOnce, k.page.on === place, place.put]).toEqual([[true, [0]], true, 1]);
    });

    it("and again, each time the page takes it", () => {
        const k = keyboard();
        const [frame, place] = [k.frame(), k.place()];
        holdFrame(frame, place, k.at);
        k.taken(frame);
        k.up(0);
        k.taken(frame);
        k.up(1);
        expect([k.page.on === place, place.put]).toEqual([true, 2]);
    });

    it("the dock's document lost the keyboard to something that is not the frame: nothing is moved", () => {
        const k = keyboard();
        const [frame, other, place] = [k.frame(), k.frame(), k.place()];
        holdFrame(frame, place, k.at);
        k.taken(other);
        k.up(0);
        expect([k.page.on === other, place.put]).toEqual([true, 0]);
    });

    it("heard twice before a task has passed: the first wait is given up, one is waited", () => {
        const k = keyboard();
        const frame = k.frame();
        holdFrame(frame, k.place(), k.at);
        k.taken(frame);
        k.taken(frame);
        expect(k.page.waits.map((wait) => wait.givenUp)).toEqual([true, false]);
    });

    it("the hold over: nobody hears any more, and a wait that was asked for is given up", () => {
        const k = keyboard();
        const frame = k.frame();
        const over = holdFrame(frame, k.place(), k.at);
        k.taken(frame);
        over(false);
        expect([k.page.heard.length, k.page.waits.map((wait) => wait.givenUp)]).toEqual([0, [true]]);
    });

    it("a wait that is up after the hold is over takes the keyboard from nobody", () => {
        const k = keyboard();
        const [frame, place] = [k.frame(), k.place()];
        const over = holdFrame(frame, place, k.at);
        k.taken(frame);
        over(false);
        k.up(0);
        expect([k.page.on === frame, place.put]).toEqual([true, 0]);
    });
});

describe("a page's frame, held: the keyboard is the page's again when the hold is over", () => {
    it("the dock took it out as the hold began: given to the frame, to its element and to its window, once", () => {
        const k = keyboard();
        const frame = k.frame();
        k.page.on = frame;
        holdFrame(frame, k.place(), k.at)();
        expect([k.page.on === frame, frame.given, frame.toWindow]).toEqual([true, 1, 1]);
    });

    it("the dock took it out during the hold: given to the frame", () => {
        const k = keyboard();
        const frame = k.frame();
        const over = holdFrame(frame, k.place(), k.at);
        k.taken(frame);
        k.up(0);
        over();
        expect([k.page.on === frame, frame.given]).toEqual([true, 1]);
    });

    it("it never stood in the frame: the frame is given nothing", () => {
        const k = keyboard();
        const [frame, place] = [k.frame(), k.place()];
        k.page.on = place;
        holdFrame(frame, place, k.at)();
        expect([k.page.on === place, frame.given, frame.toWindow]).toEqual([true, 0, 0]);
    });

    it("meant for the page from the start: given though it never stood in the frame, from the dock's place and from nothing", () => {
        const k = keyboard();
        const [first, second, place] = [k.frame(), k.frame(), k.place()];
        k.page.on = place;
        holdFrame(first, place, k.at, true)();
        const fromPlace = k.page.on === first;
        k.page.on = undefined;
        holdFrame(second, place, k.at, true)();
        expect([fromPlace, k.page.on === second]).toEqual([true, true]);
    });

    it("the person took the keyboard somewhere else meanwhile: it stays there", () => {
        const k = keyboard();
        const [frame, other] = [k.frame(), k.frame()];
        k.page.on = frame;
        const over = holdFrame(frame, k.place(), k.at);
        k.page.on = other;
        over();
        expect([k.page.on === other, frame.given, frame.toWindow]).toEqual([true, 0, 0]);
    });

    it("a frame that is inert for a reason of its own when the hold is over is given nothing", () => {
        const k = keyboard();
        const frame = k.frame(true);
        holdFrame(frame, k.place(), k.at, true)();
        expect([frame.given, frame.toWindow]).toEqual([0, 0]);
    });

    it("ended with nothing to be given (the frame goes away): let go, and given nothing", () => {
        const k = keyboard();
        const [frame, place] = [k.frame(), k.place()];
        k.page.on = frame;
        holdFrame(frame, place, k.at)(false);
        expect([marksOf(frame), k.page.on === place, frame.given, frame.toWindow]).toEqual([[], true, 0, 0]);
    });
});

describe("a page's frame, held by more than one hold", () => {
    it("let go when the last of them has ended, not before", () => {
        const k = keyboard();
        const frame = k.frame();
        const [first, second] = [holdFrame(frame, k.place(), k.at), holdFrame(frame, k.place(), k.at)];
        first();
        const one = marksOf(frame);
        second();
        expect([one, marksOf(frame)]).toEqual([[HELD, "inert"], []]);
    });

    it("a hold that is ended twice has ended once", () => {
        const k = keyboard();
        const frame = k.frame();
        const first = holdFrame(frame, k.place(), k.at);
        holdFrame(frame, k.place(), k.at);
        first();
        first();
        expect(marksOf(frame)).toEqual([HELD, "inert"]);
    });

    it("the frame's own reasons are read once, by the first: it is not inert after for having been held", () => {
        const k = keyboard();
        const frame = k.frame();
        const [first, second] = [holdFrame(frame, k.place(), k.at), holdFrame(frame, k.place(), k.at)];
        second();
        first();
        expect(marksOf(frame)).toEqual([]);
    });

    it("the keyboard is given when the last has ended, if any of them was to give it", () => {
        const k = keyboard();
        const [frame, place] = [k.frame(), k.place()];
        k.page.on = place;
        const [first, second] = [holdFrame(frame, place, k.at, true), holdFrame(frame, place, k.at)];
        first();
        const one = frame.given;
        second();
        expect([one, frame.given, k.page.on === frame]).toEqual([0, 1, true]);
    });

    it("the page takes the keyboard: it is taken out once, to the first hold's place", () => {
        const k = keyboard();
        const [frame, first, second] = [k.frame(), k.place(), k.place()];
        holdFrame(frame, first, k.at);
        holdFrame(frame, second, k.at);
        k.taken(frame);
        k.up(0);
        expect([k.page.on === first, first.put, second.put, k.page.waits.length]).toEqual([true, 1, 0, 1]);
    });

    it("the last one ended from the first hold's place: the keyboard is the frame's", () => {
        const k = keyboard();
        const [frame, first, second] = [k.frame(), k.place(), k.place()];
        k.page.on = frame;
        const one = holdFrame(frame, first, k.at);
        const two = holdFrame(frame, second, k.at);
        one();
        two();
        expect([k.page.on === frame, frame.given]).toEqual([true, 1]);
    });
});
