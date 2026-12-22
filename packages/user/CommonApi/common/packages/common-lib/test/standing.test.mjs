// Whether a question's buttons have stood still (src/standing.ts, gofractally/psibase#2945): `standing` against a
// played window, clock and timer: two buttons, one above the other, as a question shows them. Nothing here is any
// one app's: the helper knows no words and no request.
import assert from "node:assert/strict";
import { test } from "node:test";

const { standing, standingParts } = await import("../src/standing.ts");

const MS = 1000;

/** `there` says which of the two buttons the page gives at a look (both, unless a test says otherwise). */
const play = (there = (approve, decline) => [approve, decline]) => {
    let now = 0;
    // (As a browser keeps them: a listener is its type, its function and whether it captures, and only a removal
    // that says the same takes it away.)
    const heard = { resize: new Map(), scroll: new Map() };
    const captures = (options) => options?.capture === true;
    const shown = {
        innerWidth: 520,
        innerHeight: 508,
        scrollX: 0,
        scrollY: 0,
        addEventListener: (type, run, options) => void heard[type].set(run, captures(options)),
        removeEventListener: (type, run, options) => void (heard[type].get(run) === captures(options) && heard[type].delete(run)),
    };
    let timers = [];
    let made = 0;
    let most = 0;
    let sized;
    const parts = {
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
    const button = (top) => {
        const one = {
            top,
            on: true,
            getBoundingClientRect: () => (one.on ? { left: 20, top: one.top, width: 410, height: 48 } : { left: 0, top: 0, width: 0, height: 0 }),
        };
        return one;
    };
    const approve = button(385);
    const decline = button(443);
    const told = [];
    const watch = standing(() => there(approve, decline), MS, (edge) => void told.push(edge), parts);
    return {
        shown,
        approve,
        decline,
        told,
        watch,
        /** Time passes: every timer due in it runs, at its own time. */
        pass: (ms) => {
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
        fire: (type) => heard[type].forEach((_, run) => run()),
        /** A box inside the page was scrolled: that does not rise to the window, a listener there hears it only if it captures. */
        scrolledInside: () => heard.scroll.forEach((captured, run) => captured && run()),
        resized: () => sized?.(),
        /** The sheet is made taller under a page that stood scrolled: everything goes down by `by`. */
        down: (by) => {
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

test("nothing has stood still when it is made: still is told once, after the time", () => {
    const p = play();
    assert.equal(p.watch.still(), false);
    assert.equal(p.watch.left(), MS);
    p.pass(MS - 1);
    assert.equal(p.watch.still(), false);
    assert.deepEqual(p.told, []);
    p.pass(1);
    assert.deepEqual(p.told, ["still"]);
    assert.equal(p.watch.still(), true);
    assert.equal(p.watch.left(), 0);
    p.pass(10 * MS);
    assert.deepEqual(p.told, ["still"]);
});

test("a window made taller holds the buttons, and the time starts again at the last move", () => {
    const p = play();
    p.pass(MS);
    assert.equal(p.watch.still(), true);
    // The sheet is made 52 taller and the page comes back to its top: both buttons are 52 lower.
    p.down(52);
    p.fire("resize");
    assert.deepEqual(p.told, ["still", "moved"]);
    assert.equal(p.watch.still(), false);
    p.pass(600);
    // It grows once more before the time is over: no second "moved", and the whole time again.
    p.down(8);
    p.fire("resize");
    assert.deepEqual(p.told, ["still", "moved"]);
    p.pass(MS - 1);
    assert.equal(p.watch.still(), false);
    p.pass(1);
    assert.deepEqual(p.told, ["still", "moved", "still"]);
    assert.equal(p.watch.still(), true);
});

test("a window of another height holds them though no button moved in it", () => {
    const p = play();
    p.pass(MS);
    p.shown.innerHeight += 53;
    p.fire("resize");
    assert.deepEqual(p.told, ["still", "moved"]);
    assert.equal(p.watch.still(), false);
});

test("a scroll holds them", () => {
    const p = play();
    p.pass(MS);
    p.shown.scrollY = 52;
    p.approve.top -= 52;
    p.decline.top -= 52;
    p.fire("scroll");
    assert.deepEqual(p.told, ["still", "moved"]);
    assert.equal(p.watch.still(), false);
});

test("a change of the document's size is looked at", () => {
    const p = play();
    p.pass(MS);
    // A line came above the buttons: the body is taller, and nothing told the window.
    p.approve.top += 24;
    p.decline.top += 24;
    p.resized();
    assert.deepEqual(p.told, ["still", "moved"]);
});

test("a move that no event told of is seen at the press", () => {
    const p = play();
    p.pass(MS);
    assert.equal(p.watch.still(), true);
    // In the same instant as the press: the buttons are 52 lower and no event has been told yet.
    p.down(52);
    assert.equal(p.watch.still(), false);
    assert.deepEqual(p.told, ["still", "moved"]);
    assert.equal(p.watch.left(), MS);
    p.pass(MS);
    assert.equal(p.watch.still(), true);
});

test("a button that comes on screen has moved", () => {
    const p = play();
    p.approve.on = false;
    p.decline.on = false;
    p.pass(3 * MS);
    assert.equal(p.watch.still(), true);
    // The question is drawn.
    p.approve.on = true;
    p.decline.on = true;
    p.watch.look();
    assert.deepEqual(p.told, ["still", "moved"]);
    assert.equal(p.watch.still(), false);
    p.pass(MS);
    assert.equal(p.watch.still(), true);
});

test("has one timer, armed by a move and not repeating", () => {
    const p = play();
    for (let i = 0; i < 5; i++) {
        p.pass(100);
        p.down(3);
        p.fire("resize");
    }
    assert.equal(p.mostTimers(), 1);
    p.pass(MS);
    assert.deepEqual(p.told, ["still"]);
    // Still: nothing is armed, and nothing runs however long it stands.
    assert.equal(p.timers(), 0);
    p.pass(60 * MS);
    assert.equal(p.timers(), 0);
    assert.deepEqual(p.told, ["still"]);
});

test("a timer that comes before its time does not say still before the time", () => {
    const p = play();
    p.pass(400);
    p.early();
    assert.deepEqual(p.told, []);
    assert.equal(p.watch.still(), false);
    assert.equal(p.timers(), 1);
    p.pass(MS - 400);
    assert.deepEqual(p.told, ["still"]);
});

test("stopped, it listens for nothing, has no timer, and nothing is still", () => {
    const p = play();
    assert.equal(p.listeners(), 3);
    p.pass(MS);
    assert.equal(p.watch.still(), true);
    p.watch.stop();
    assert.equal(p.listeners(), 0);
    assert.equal(p.timers(), 0);
    assert.equal(p.watch.still(), false);
    assert.equal(p.watch.left(), MS);
    p.down(52);
    p.watch.look();
    p.pass(5 * MS);
    assert.deepEqual(p.told, ["still"]);
});

// Each thing that is compared, by itself and by one pixel; what a look is asked of; the timer at a stop; a scroll
// the window is not the place of; the browser's own parts.

test("a window one pixel wider or taller, or a page scrolled by one pixel either way, holds them though no button moved in it", () => {
    for (const part of ["innerWidth", "innerHeight", "scrollX", "scrollY"]) {
        const p = play();
        p.pass(MS);
        p.shown[part] += 1;
        p.fire(part.startsWith("scroll") ? "scroll" : "resize");
        assert.deepEqual(p.told, ["still", "moved"], part);
        assert.equal(p.watch.still(), false, part);
    }
});

test("one button that moves or changes its size by one pixel holds them, whichever of them it is", () => {
    for (const which of ["approve", "decline"])
        for (const part of ["left", "top", "width", "height"]) {
            const p = play();
            p.pass(MS);
            const was = p[which].getBoundingClientRect();
            p[which].getBoundingClientRect = () => ({ ...was, [part]: was[part] + 1 });
            p.watch.look();
            assert.deepEqual(p.told, ["still", "moved"], `${which}: ${part}`);
            assert.equal(p.watch.still(), false, `${which}: ${part}`);
        }
});

test("the buttons are asked for anew at every look: one that was not there has moved when it comes, and when it goes", () => {
    let drawn = false;
    const p = play((approve, decline) => [drawn ? approve : null, decline]);
    p.pass(MS);
    assert.equal(p.watch.still(), true);
    drawn = true;
    p.watch.look();
    assert.deepEqual(p.told, ["still", "moved"]);
    assert.equal(p.watch.still(), false);
    p.pass(MS);
    assert.equal(p.watch.still(), true);
    drawn = false;
    assert.equal(p.watch.still(), false);
    assert.deepEqual(p.told, ["still", "moved", "still", "moved"]);
});

test("a move that no event told of is seen when the time left is asked", () => {
    const p = play();
    p.pass(MS);
    assert.equal(p.watch.left(), 0);
    p.down(52);
    assert.equal(p.watch.left(), MS);
    assert.deepEqual(p.told, ["still", "moved"]);
});

test("stopped while its timer is armed, the timer is gone", () => {
    const p = play();
    p.pass(400);
    assert.equal(p.timers(), 1);
    p.watch.stop();
    assert.equal(p.timers(), 0);
});

test("a scroll of a box inside the page is heard at the window", () => {
    const p = play();
    p.pass(MS);
    // The page's own box was scrolled: the window's scroll is what it was, and the buttons are 30 higher.
    p.approve.top -= 30;
    p.decline.top -= 30;
    p.scrolledInside();
    assert.deepEqual(p.told, ["still", "moved"]);
});

test("the browser's own parts: the window's timer that runs once, the root and the body watched for size, a clock that does not jump", () => {
    const said = [];
    const browser = {
        setTimeout: (run, ms) => (said.push(["setTimeout", run, ms]), 7),
        clearTimeout: (timer) => void said.push(["clearTimeout", timer]),
        setInterval: (run, ms) => (said.push(["setInterval", run, ms]), 8),
    };
    const watchers = [];
    class Sizes {
        watched = [];
        ended = false;
        constructor(run) {
            this.run = run;
            watchers.push(this);
        }
        observe(what) {
            this.watched.push(what);
        }
        disconnect() {
            this.ended = true;
        }
    }
    const page = { documentElement: { is: "root" }, body: { is: "body" } };
    const run = () => undefined;
    try {
        globalThis.window = browser;
        globalThis.document = page;
        // Where a change of size cannot be watched there is no `sized`: the window's events and the looks are all there is.
        assert.equal(standingParts().sized, undefined);
        globalThis.ResizeObserver = Sizes;
        const parts = standingParts(() => 42);
        assert.equal(parts.now(), 42);
        assert.equal(parts.window, browser);
        assert.equal(parts.setTimer(run, 250), 7);
        parts.clearTimer(7);
        assert.deepEqual(said, [["setTimeout", run, 250], ["clearTimeout", 7]]);
        const end = parts.sized(run);
        assert.equal(watchers.length, 1);
        assert.equal(watchers[0].run, run);
        assert.deepEqual(watchers[0].watched, [page.documentElement, page.body]);
        assert.equal(watchers[0].ended, false);
        end();
        assert.equal(watchers[0].ended, true);
        // A document that has no body yet: its root alone.
        page.body = null;
        parts.sized(run);
        assert.deepEqual(watchers[1].watched, [page.documentElement]);
        // With no clock given it is the page's own, which counts from the page's start and is never set.
        const before = performance.now();
        const at = standingParts().now();
        assert.ok(before <= at && at <= performance.now());
    } finally {
        delete globalThis.window;
        delete globalThis.document;
        delete globalThis.ResizeObserver;
    }
});
