// THE DOCK'S SMALL BAR HAS ROOM OF ITS OWN OVER THE WINDOW OF AN APPROVAL (bar-room.ts): held to the rule with a
// window and a page of this file's own. The page says how high the bar is drawn when the test says so (as a
// browser does, whenever the bar's box changes), has a clock the test moves, and keeps what it was asked to do later
// until the test lets that time be up.
import { describe, expect, it } from "vitest";

import { BAR_ROOM, MOVED, barRoom } from "./bar-room";

/** How long a moved window is held, as handed in here. */
const HOLD = 1200;

/** A window (`up`: it is on the stage), a bar, and the page between them. */
const setup = (up = true) => {
    const written: [string, string][] = [];
    const marks = new Set<string>();
    const ask = {
        hidden: !up,
        style: { setProperty: (name: string, value: string) => void written.push([name, value]) },
        toggleAttribute: (name: string, on: boolean) => (on ? marks.add(name) : marks.delete(name)),
    };
    const bar = { id: "bar" };
    const heard: ((high: number) => void)[] = [];
    const waits: { does: () => void; ms: number }[] = [];
    const clock = { now: 50_000 };
    const off: unknown[] = [];
    barRoom(bar, ask, HOLD, {
        watch: (of, fn) => void (of === bar && heard.push(fn)),
        later: (does, ms) => void waits.push({ does, ms }),
        now: () => clock.now,
        answersOff: (of) => void off.push(of),
    });
    return {
        ask,
        /** The page's clock: `clock.now += ms`, and so much time has passed. */
        clock,
        /** Whose own buttons the page was asked to keep off while it is held. */
        off,
        /** Everything written to the window's style, in order. */
        written,
        /** The bar is drawn so high now (nothing: it is not drawn). */
        drawn: (high: number) => heard.forEach((fn) => fn(high)),
        /** Whether the window takes no press now. */
        held: () => marks.has(MOVED),
        /** What was asked to be done later, in order; `pass(n)`: the nth is done now (whatever the clock says). */
        waits,
        pass: (n: number) => waits[n]?.does(),
    };
};

describe("the window starts under the bar", () => {
    it("leaves as much room at its top as the bar is high, to the part of a pixel", () => {
        const page = setup();
        page.drawn(65.171875);
        expect(page.written).toEqual([[BAR_ROOM, "65.171875px"]]);
    });

    it("leaves none once the bar is gone", () => {
        const page = setup();
        page.drawn(65);
        page.drawn(0);
        expect(page.written.at(-1)).toEqual([BAR_ROOM, "0px"]);
    });

    it("a bar that is only wider or narrower moves nothing: nothing is written again", () => {
        const page = setup();
        page.drawn(65);
        page.drawn(65);
        expect(page.written).toHaveLength(1);
    });

    it("a window that is not up leaves the room all the same: it comes up under the bar", () => {
        const page = setup(false);
        page.drawn(48);
        expect(page.written).toEqual([[BAR_ROOM, "48px"]]);
    });
});

describe("a window that is up and is moved takes no press for a moment", () => {
    it("the bar comes while it is up: held, for the time handed in, and no longer", () => {
        const page = setup();
        page.drawn(65);
        const came = [page.held(), page.waits.map((wait) => wait.ms)];
        page.clock.now += HOLD;
        page.pass(0);
        expect([came, page.held()]).toEqual([[true, [HOLD]], false]);
    });

    it("a wait that is up before the time is does not end the hold: the rest is waited, and then it is over", () => {
        const page = setup();
        page.drawn(65);
        page.clock.now += HOLD - 1;
        page.pass(0);
        const early = [page.held(), page.waits.map((wait) => wait.ms)];
        page.clock.now += 1;
        page.pass(1);
        expect([early, page.held()]).toEqual([[true, [HOLD, 1]], false]);
    });

    it("the bar goes: held again, for the whole time, and no longer", () => {
        const page = setup();
        page.drawn(65);
        page.clock.now += HOLD;
        page.pass(0);
        page.drawn(0);
        const gone = [page.held(), page.waits.map((wait) => wait.ms)];
        page.clock.now += HOLD;
        page.pass(1);
        expect([gone, page.held()]).toEqual([[true, [HOLD, HOLD]], false]);
    });

    it("moved again before the time is up: held until the LAST move's time is up, and no longer", () => {
        const page = setup();
        page.drawn(65);
        page.clock.now += 500;
        page.drawn(0);
        page.clock.now += HOLD - 500;
        page.pass(0);
        const first = [page.held(), page.waits.map((wait) => wait.ms)];
        page.clock.now += 500;
        page.pass(1);
        expect([first, page.held()]).toEqual([[true, [HOLD, 500]], false]);
    });

    it("a bar that is only wider or narrower holds nothing", () => {
        const page = setup();
        page.drawn(65);
        page.clock.now += HOLD;
        page.pass(0);
        page.drawn(65);
        expect(page.held()).toBe(false);
    });

    it("the page is asked, once and from the start, to keep the window's own buttons off while it is held", () => {
        const page = setup();
        const before = [...page.off];
        page.drawn(65);
        page.drawn(0);
        expect([before, page.off]).toEqual([[page.ask], [page.ask]]);
    });

    it("a window that is not up is not held: nothing under anybody's hand moved", () => {
        const page = setup(false);
        page.drawn(65);
        expect(page.held()).toBe(false);
    });

    it("whether the window is up is read when the bar changes, not when this began", () => {
        const page = setup(false);
        page.ask.hidden = false;
        page.drawn(65);
        expect(page.held()).toBe(true);
    });
});
