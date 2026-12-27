// ONE SHEET OF THE DOCK'S OWN AT A TIME (sheet-turns.ts): whose turn it is, among sheets that each keep a line of
// questions of their own. The keepers here are a hand's: a line whose first is up, as background-core.ts and
// signed-core.ts keep theirs.
import { describe, expect, it } from "vitest";

import { sheetTurns, whichOf } from "./sheet-turns";

type Event = { kind: string; session: number; ask: number };
/** A sheet as a page mounts one: what it hears goes through the turns to its keeper, and the turns follow the keeper. */
const sheetOf = (turns: ReturnType<typeof sheetTurns>, sheet: string) => {
    let line: Event[] = [];
    const subs = new Set<() => void>();
    const say = () => {
        for (const draw of [...subs]) draw();
    };
    const keeper = {
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        snapshot: () => ({ up: line[0] }),
    };
    /** The hooks' side: who listens now. */
    const listeners = new Set<(event: Event) => void>();
    const unheard = turns.hearing<Event>(sheet, (onEvent) => {
        listeners.add(onEvent);
        return () => void listeners.delete(onEvent);
    })((event) => {
        line = event.kind.endsWith("-over") ? line.filter((one) => one.ask !== event.ask || one.session !== event.session) : [...line, event];
        say();
    });
    const unfollow = turns.follow(sheet, keeper);
    const tell = (event: Event) => {
        for (const hear of [...listeners]) hear(event);
    };
    return {
        asks: (ask: number, session = 1) => tell({ kind: `dock-${sheet}-ask`, session, ask }),
        ends: (ask: number, session = 1) => tell({ kind: `dock-${sheet}-over`, session, ask }),
        /** The keeper says again what it shows, with the same question first (as when its answer is on its way). */
        again: say,
        /** Whether it is this sheet's turn for the question it has first. */
        turn: () => turns.mine(sheet, whichOf(keeper.snapshot().up)),
        up: () => keeper.snapshot().up?.ask,
        listeners,
        unheard,
        unfollow,
    };
};
const two = () => {
    const turns = sheetTurns();
    return { turns, a: sheetOf(turns, "a"), b: sheetOf(turns, "b") };
};

describe("a question's name among its sheet's", () => {
    it("is the number of who put it and its own; no question: no name", () => {
        expect([whichOf({ session: 7, ask: 3 }), whichOf(undefined)]).toEqual(["7 3", ""]);
    });
});

describe("one sheet at a time, the question that came first", () => {
    it("a sheet with no other beside it has its turn", () => {
        const { a } = two();
        a.asks(1);
        expect(a.turn()).toBe(true);
    });
    it("only another sheet's question holds one back: a sheet's own first question does not hold its later one", () => {
        const { turns, a } = two();
        a.asks(1);
        a.asks(2);
        expect(turns.mine("a", "1 2")).toBe(true);
    });
    it("two sheets each have a question: the one that came first has its turn, the other waits", () => {
        const { a, b } = two();
        b.asks(1);
        a.asks(1);
        expect([b.turn(), a.turn()]).toEqual([true, false]);
    });
    it("the sheet that waits has its turn when the first is done with, and is told to draw", () => {
        const { turns, a, b } = two();
        a.asks(1);
        b.asks(1);
        let drawn = 0;
        turns.subscribe(() => void drawn++);
        const was = turns.snapshot();
        a.ends(1);
        expect([b.turn(), drawn, turns.snapshot() === was]).toEqual([true, 1, false]);
    });
    it("a sheet's second question does not go before another sheet's that came before it", () => {
        const { a, b } = two();
        a.asks(1);
        b.asks(1);
        a.asks(2);
        a.ends(1);
        expect([a.up(), a.turn(), b.turn()]).toEqual([2, false, true]);
    });
    it("a question that is said again keeps the place it came at", () => {
        const { a, b } = two();
        a.asks(1);
        b.asks(1);
        a.asks(1);
        expect([a.turn(), b.turn()]).toEqual([true, false]);
    });
    it("a keeper that says again what it shows, the same question first, changes nobody's turn and nobody is told to draw", () => {
        const { turns, a, b } = two();
        a.asks(1);
        b.asks(1);
        let drawn = 0;
        turns.subscribe(() => void drawn++);
        b.again();
        expect([a.turn(), b.turn(), drawn]).toEqual([true, false, 0]);
    });
    it("the same number from two sheets is two questions", () => {
        const { a, b } = two();
        a.asks(1);
        b.asks(1);
        b.ends(1);
        b.asks(2);
        expect([a.turn(), b.turn()]).toEqual([true, false]);
    });
});

describe("a sheet that is let go of", () => {
    it("holds no other back any longer, whatever its keeper says after; the other is told to draw, once", () => {
        const { turns, a, b } = two();
        a.asks(1);
        b.asks(1);
        let drawn = 0;
        turns.subscribe(() => void drawn++);
        a.unfollow();
        a.again();
        expect([b.turn(), drawn]).toEqual([true, 1]);
    });
    it("a keeper that has a question when it is first followed: that question is known at once", () => {
        const { turns, a } = two();
        turns.hearing<Event>("c", (onEvent) => {
            onEvent({ kind: "dock-c-ask", session: 1, ask: 1 });
            return () => undefined;
        })(() => undefined);
        a.asks(1);
        turns.follow("c", { subscribe: () => () => undefined, snapshot: () => ({ up: { session: 1, ask: 1 } }) });
        expect(a.turn()).toBe(false);
    });
    it("what stops its hearing is the hooks' own stop: nothing listens after it", () => {
        const { a } = two();
        const before = a.listeners.size;
        a.unheard();
        expect([before, a.listeners.size]).toEqual([1, 0]);
    });
    it("a view that stopped listening is told nothing more", () => {
        const { turns, a, b } = two();
        a.asks(1);
        b.asks(1);
        let drawn = 0;
        turns.subscribe(() => void drawn++)();
        a.ends(1);
        expect(drawn).toBe(0);
    });
});
