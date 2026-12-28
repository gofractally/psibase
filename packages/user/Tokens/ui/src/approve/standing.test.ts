// `standing` (standing.ts) against a played window, clock and timer: two
// buttons, one above the other, as a question shows them. Nothing here is
// the wallet's: the helper knows no words and no request.
import { describe, expect, it } from "vitest";

import { type StandingParts, standing } from "./standing";

const MS = 1000;

const play = () => {
    let now = 0;
    const heard: Record<"resize" | "scroll", Set<() => void>> = { resize: new Set(), scroll: new Set() };
    const shown = {
        innerWidth: 520,
        innerHeight: 508,
        scrollX: 0,
        scrollY: 0,
        addEventListener: (type: "resize" | "scroll", run: () => void) => void heard[type].add(run),
        removeEventListener: (type: "resize" | "scroll", run: () => void) => void heard[type].delete(run),
    };
    let timers: { id: number; at: number; run: () => void }[] = [];
    let made = 0;
    let most = 0;
    let sized: (() => void) | undefined;
    const parts: StandingParts = {
        now: () => now,
        window: shown,
        setTimer: (run, ms) => {
            timers.push({ id: ++made, at: now + ms, run });
            most = Math.max(most, timers.length);
            return made;
        },
        clearTimer: (id) => void (timers = timers.filter((timer) => timer.id !== id)),
        sized: (run) => {
            sized = run;
            return () => void (sized = undefined);
        },
    };
    const button = (top: number) => {
        const one = {
            top,
            on: true,
            getBoundingClientRect: () => (one.on ? { left: 20, top: one.top, width: 410, height: 48 } : { left: 0, top: 0, width: 0, height: 0 }),
        };
        return one;
    };
    const approve = button(385);
    const decline = button(443);
    const told: string[] = [];
    const watch = standing(() => [approve, decline], MS, (edge) => void told.push(edge), parts);
    return {
        shown,
        approve,
        decline,
        told,
        watch,
        /** Time passes: every timer due in it runs, at its own time. */
        pass: (ms: number) => {
            const end = now + ms;
            for (;;) {
                const next = timers.filter((timer) => timer.at <= end).sort((a, b) => a.at - b.at)[0];
                if (!next) break;
                timers = timers.filter((timer) => timer !== next);
                now = next.at;
                next.run();
            }
            now = end;
        },
        /** The window tells what it tells: a `resize`, a `scroll`, a change of the root's size. */
        fire: (type: "resize" | "scroll") => heard[type].forEach((run) => run()),
        resized: () => sized?.(),
        /** The sheet is made taller under a page that stood scrolled: everything goes down by `by`. */
        down: (by: number) => {
            approve.top += by;
            decline.top += by;
            shown.innerHeight += by;
        },
        timers: () => timers.length,
        mostTimers: () => most,
        /** The timer that is armed, run before its time. */
        early: () => {
            const [first] = timers;
            timers = timers.slice(1);
            first.run();
        },
        listeners: () => heard.resize.size + heard.scroll.size + (sized ? 1 : 0),
    };
};

describe("whether a question's buttons have stood still", () => {
    it("nothing has stood still when it is made: still is told once, after the time", () => {
        const p = play();
        expect(p.watch.still()).toBe(false);
        expect(p.watch.left()).toBe(MS);
        p.pass(MS - 1);
        expect(p.watch.still()).toBe(false);
        expect(p.told).toEqual([]);
        p.pass(1);
        expect(p.told).toEqual(["still"]);
        expect(p.watch.still()).toBe(true);
        expect(p.watch.left()).toBe(0);
        p.pass(10 * MS);
        expect(p.told).toEqual(["still"]);
    });

    it("a window made taller holds the buttons, and the time starts again at the last move", () => {
        const p = play();
        p.pass(MS);
        expect(p.watch.still()).toBe(true);
        // The sheet is made 52 taller and the page comes back to its top: both buttons are 52 lower.
        p.down(52);
        p.fire("resize");
        expect(p.told).toEqual(["still", "moved"]);
        expect(p.watch.still()).toBe(false);
        p.pass(600);
        // It grows once more before the time is over: no second "moved", and the whole time again.
        p.down(8);
        p.fire("resize");
        expect(p.told).toEqual(["still", "moved"]);
        p.pass(MS - 1);
        expect(p.watch.still()).toBe(false);
        p.pass(1);
        expect(p.told).toEqual(["still", "moved", "still"]);
        expect(p.watch.still()).toBe(true);
    });

    it("a window of another height holds them though no button moved in it", () => {
        const p = play();
        p.pass(MS);
        p.shown.innerHeight += 53;
        p.fire("resize");
        expect(p.told).toEqual(["still", "moved"]);
        expect(p.watch.still()).toBe(false);
    });

    it("a scroll holds them", () => {
        const p = play();
        p.pass(MS);
        p.shown.scrollY = 52;
        p.approve.top -= 52;
        p.decline.top -= 52;
        p.fire("scroll");
        expect(p.told).toEqual(["still", "moved"]);
        expect(p.watch.still()).toBe(false);
    });

    it("a scroll holds them though each button stayed where it was in the window", () => {
        const p = play();
        p.pass(MS);
        // Buttons that stay at the window's foot while the page under them is scrolled.
        p.shown.scrollY = 52;
        p.fire("scroll");
        expect(p.told).toEqual(["still", "moved"]);
        expect(p.watch.still()).toBe(false);
    });

    it("a change of the document's size is looked at", () => {
        const p = play();
        p.pass(MS);
        // A line came above the buttons: the body is taller, and nothing told the window.
        p.approve.top += 24;
        p.decline.top += 24;
        p.resized();
        expect(p.told).toEqual(["still", "moved"]);
    });

    it("a move that no event told of is seen at the press", () => {
        const p = play();
        p.pass(MS);
        expect(p.watch.still()).toBe(true);
        // In the same instant as the press: the buttons are 52 lower and no event has been told yet.
        p.down(52);
        expect(p.watch.still()).toBe(false);
        expect(p.told).toEqual(["still", "moved"]);
        expect(p.watch.left()).toBe(MS);
        p.pass(MS);
        expect(p.watch.still()).toBe(true);
    });

    it("a button that comes on screen has moved", () => {
        const p = play();
        p.approve.on = false;
        p.decline.on = false;
        p.pass(3 * MS);
        expect(p.watch.still()).toBe(true);
        // The question is drawn.
        p.approve.on = true;
        p.decline.on = true;
        p.watch.look();
        expect(p.told).toEqual(["still", "moved"]);
        expect(p.watch.still()).toBe(false);
        p.pass(MS);
        expect(p.watch.still()).toBe(true);
    });

    it("has one timer, armed by a move and not repeating", () => {
        const p = play();
        for (let i = 0; i < 5; i++) {
            p.pass(100);
            p.down(3);
            p.fire("resize");
        }
        expect(p.mostTimers()).toBe(1);
        p.pass(MS);
        expect(p.told).toEqual(["still"]);
        // Still: nothing is armed, and nothing runs however long it stands.
        expect(p.timers()).toBe(0);
        p.pass(60 * MS);
        expect(p.timers()).toBe(0);
        expect(p.told).toEqual(["still"]);
    });

    it("a timer that comes before its time does not say still before the time", () => {
        const p = play();
        p.pass(400);
        p.early();
        expect(p.told).toEqual([]);
        expect(p.watch.still()).toBe(false);
        expect(p.timers()).toBe(1);
        p.pass(MS - 400);
        expect(p.told).toEqual(["still"]);
    });

    it("stopped, it listens for nothing, has no timer, and nothing is still", () => {
        const p = play();
        expect(p.listeners()).toBe(3);
        p.pass(MS);
        expect(p.watch.still()).toBe(true);
        p.watch.stop();
        expect(p.listeners()).toBe(0);
        expect(p.timers()).toBe(0);
        expect(p.watch.still()).toBe(false);
        expect(p.watch.left()).toBe(MS);
        p.down(52);
        p.watch.look();
        p.pass(5 * MS);
        expect(p.told).toEqual(["still"]);
    });

    it("stopped while the time still runs, the armed timer is taken away and still is never told", () => {
        const p = play();
        p.pass(400);
        expect(p.timers()).toBe(1);
        p.watch.stop();
        expect(p.timers()).toBe(0);
        p.pass(5 * MS);
        expect(p.told).toEqual([]);
        expect(p.watch.still()).toBe(false);
    });
});
