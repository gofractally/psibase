// A REDRAW NEVER TAKES THE THING UNDER A PRESS AWAY (press-hold.ts): held to the rule with a pane of this file's own,
// whose draw replaces its one button as the dock's panes replace theirs, and a browser's way of making a click (only
// where the down and the up met the same element that is still in the pane).
import { describe, expect, it } from "vitest";

import { type PressEvent, pressHold } from "./press-hold";

type Listener = (event: PressEvent) => void;
const heard = () => {
    const of = new Map<string, Listener[]>();
    return {
        addEventListener: (type: string, fn: Listener, capture = false) => void of.set(`${type}/${capture}`, [...(of.get(`${type}/${capture}`) ?? []), fn]),
        removeEventListener: (type: string, fn: Listener, capture = false) => void of.set(`${type}/${capture}`, (of.get(`${type}/${capture}`) ?? []).filter((f) => f !== fn)),
        say: (type: string, event: PressEvent = {}) => [true, false].forEach((capture) => (of.get(`${type}/${capture}`) ?? []).forEach((fn) => fn(event))),
        count: () => [...of.values()].reduce((n, list) => n + list.length, 0),
    };
};

/** A pane with one button, which a draw replaces by a new one (as `replaceChildren` does); and the page around it. */
const setup = () => {
    const pane = heard();
    const win = heard();
    let button = { n: 1 };
    let draws = 0;
    const clicked: number[] = [];
    const hold = pressHold(
        { ...pane, contains: (node: never) => node === button },
        win,
        () => {
            draws += 1;
            button = { n: button.n + 1 };
        },
    );
    /** What is under the pointer when it went down. */
    let wentDownOn: unknown;
    const page = {
        /** The pointer goes down on the pane's button: heard in the pane (and nowhere else that matters here). */
        down: (pointerId = 1, isPrimary = true) => {
            wentDownOn = button;
            pane.say("pointerdown", { pointerId, isPrimary, target: button });
        },
        /**
         * It goes up where it is. The page hears `pointerup` first; then the browser looks what is under the pointer
         * NOW (its `mouseup`), and makes a click only if that is the element it went down on.
         */
        up: (pointerId = 1) => {
            win.say("pointerup", { pointerId, target: button });
            const on = button;
            if (on !== wentDownOn) return;
            // (The page's own handler has the click first; then the window.)
            clicked.push(on.n);
            win.say("click", { target: on });
        },
        /** It goes up outside the pane. */
        upOutside: (pointerId = 1) => win.say("pointerup", { pointerId, target: { outside: true } }),
        cancel: (pointerId = 1) => win.say("pointercancel", { pointerId }),
        say: win.say,
        /** Enter or Space on the focused button: a click with no pointer. */
        key: () => {
            clicked.push(button.n);
            win.say("click", { target: button });
        },
    };
    return { hold, page, pane, win, draws: () => draws, clicked, button: () => button.n, el: () => button };
};

describe("a draw asked for while a press is on its way inside the pane", () => {
    it("leaves the pressed button in place, and the click reaches it", () => {
        const s = setup();
        s.page.down();
        s.hold.draw();
        expect([s.draws(), s.button(), s.hold.waiting]).toEqual([0, 1, true]);
        s.page.up();
        expect(s.clicked).toEqual([1]);
    });

    it("is made once the press is over: after its click, once however often it was asked", () => {
        const s = setup();
        s.page.down();
        s.hold.draw();
        s.hold.draw();
        // (Between the up and the click nothing is drawn either: the click's own handler may ask too.)
        s.win.say("pointerup", { pointerId: 1, target: s.el() });
        expect(s.draws()).toBe(0);
        const s2 = setup();
        s2.page.down();
        s2.hold.draw();
        s2.hold.draw();
        s2.page.up();
        expect([s2.draws(), s2.button(), s2.hold.waiting]).toEqual([1, 2, false]);
    });

    it("is made at once when the press is cancelled (it became a scroll): no click follows", () => {
        const s = setup();
        s.page.down();
        s.hold.draw();
        s.page.cancel();
        expect([s.draws(), s.hold.waiting]).toEqual([1, false]);
        // (And the next press is a press like any other.)
        s.page.down();
        s.page.up();
        expect(s.clicked).toEqual([2]);
    });

    it("is made at once when the pointer goes up outside the pane, at the menu of a long press, and when the window loses the person", () => {
        for (const end of [(s: ReturnType<typeof setup>) => s.page.upOutside(), (s: ReturnType<typeof setup>) => s.page.say("contextmenu"), (s: ReturnType<typeof setup>) => s.page.say("blur")]) {
            const s = setup();
            s.page.down();
            s.hold.draw();
            end(s);
            expect(s.draws()).toBe(1);
        }
    });

    it("waits for the last of two fingers", () => {
        const s = setup();
        s.page.down(1, true);
        s.page.down(2, false);
        s.hold.draw();
        s.page.cancel(2);
        expect(s.draws()).toBe(0);
        s.page.cancel(1);
        expect(s.draws()).toBe(1);
        // (The second lifted, not cancelled: the first is still down.)
        s.page.down(1, true);
        s.page.down(2, false);
        s.hold.draw();
        s.win.say("pointerup", { pointerId: 2, target: { outside: true } });
        expect(s.draws()).toBe(1);
    });

    it("does not wait for a press whose click never came, once another press is made", () => {
        const s = setup();
        s.page.down();
        // (Up inside the pane, and the browser makes no click.)
        s.win.say("pointerup", { pointerId: 1, target: s.el() });
        s.hold.draw();
        expect(s.draws()).toBe(0);
        s.page.down();
        s.page.up();
        expect([s.draws(), s.clicked]).toEqual([1, [1]]);
    });
});

describe("with no press on its way", () => {
    it("a draw is made at once, each time", () => {
        const s = setup();
        s.hold.draw();
        s.hold.draw();
        expect([s.draws(), s.hold.waiting]).toEqual([2, false]);
    });

    it("a press of the keyboard (a click with no pointer) is drawn for at once", () => {
        const s = setup();
        s.page.key();
        s.hold.draw();
        expect([s.clicked, s.draws()]).toEqual([[1], 1]);
        // (A pointer that is down somewhere else than in the pane holds nothing here.)
        s.win.say("pointerdown", { pointerId: 5, isPrimary: true, target: { outside: true } });
        s.hold.draw();
        expect(s.draws()).toBe(2);
    });

    it("after a whole press, too", () => {
        const s = setup();
        s.page.down();
        s.page.up();
        s.hold.draw();
        expect(s.draws()).toBe(1);
    });
});

describe("a pane taken down", () => {
    it("hears nothing any more, and a draw that waited is not made", () => {
        const s = setup();
        s.page.down();
        s.hold.draw();
        s.hold.stop();
        s.page.up();
        expect([s.draws(), s.pane.count() + s.win.count()]).toEqual([0, 0]);
    });
});
