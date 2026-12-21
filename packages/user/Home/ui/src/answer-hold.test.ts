import { describe, expect, it } from "vitest";

import { STANDING_MS } from "../../../CommonApi/common/packages/common-lib/src/standing";
import { ANSWERS, HELD, answerHold, answerMoves } from "./answer-hold";

// (Each of these is held against faults planted in answer-hold.ts: src/ask-hold.faults.mjs, part "answers". What a
// browser makes of a press, of a key and of `aria-disabled` is not shown here: the walk of the dummy-hooks page presses
// each of the dock's questions, e2e/approvals-mock.mjs.)

type Box = { left: number; top: number; width: number; height: number };
/** Something drawn: where it stands, its marks, and what it says it is inside of. */
type Drawn = {
    name: string;
    box: Box;
    answers: boolean;
    marks: Map<string, string>;
    getBoundingClientRect(): Box;
    setAttribute(name: string, value: string): void;
    removeAttribute(name: string): void;
    closest(selector: string): unknown;
    focus(options?: { preventScroll?: boolean }): void;
};
type Fired = { target: unknown; key?: string; repeat?: boolean; prevented: boolean; stopped: boolean; preventDefault(): void; stopPropagation(): void };

/** A page that only says what was done to it: a window, a clock that stands still but for `pass`, and an element with what is drawn in it. */
const page = () => {
    let now = 5000;
    const due: { at: number; run: () => void }[] = [];
    const heardOfWindow: { type: string; run: () => void }[] = [];
    const size = { innerWidth: 1280, innerHeight: 800, scrollX: 0, scrollY: 0 };
    const parts = {
        now: () => now,
        window: {
            get innerWidth() {
                return size.innerWidth;
            },
            get innerHeight() {
                return size.innerHeight;
            },
            get scrollX() {
                return size.scrollX;
            },
            get scrollY() {
                return size.scrollY;
            },
            addEventListener: (type: "resize" | "scroll", run: () => void): void => void heardOfWindow.push({ type, run }),
            removeEventListener: (type: "resize" | "scroll", run: () => void): void => {
                const at = heardOfWindow.findIndex((one) => one.type === type && one.run === run);
                if (at >= 0) heardOfWindow.splice(at, 1);
            },
        },
        setTimer: (run: () => void, ms: number): unknown => {
            const one = { at: now + ms, run };
            due.push(one);
            return one;
        },
        clearTimer: (timer: unknown): void => {
            const at = due.indexOf(timer as (typeof due)[number]);
            if (at >= 0) due.splice(at, 1);
        },
    };
    /** What has the keys. */
    const keys: { on: unknown; how: unknown[] } = { on: null, how: [] };
    const drawn: Drawn[] = [];
    const make = (name: string, left: number, top: number, answers: boolean): Drawn => {
        const one: Drawn = {
            name,
            box: { left, top, width: 80, height: 36 },
            answers,
            marks: new Map(),
            getBoundingClientRect: () => one.box,
            setAttribute: (mark, value) => void one.marks.set(mark, value),
            removeAttribute: (mark) => void one.marks.delete(mark),
            // (An answer, or a control that is none: each is a button.)
            closest: (selector) => {
                if (selector === `[${ANSWERS}]`) return one.answers ? one : null;
                if (selector.split(", ").includes("button")) return one;
                throw new Error(`not expected: ${selector}`);
            },
            focus: (options) => {
                keys.on = one;
                keys.how.push(options ?? null);
            },
        };
        return one;
    };
    const heard: { type: string; run: (event: Fired) => void; capture: boolean }[] = [];
    const within = {
        querySelectorAll: (selector: string) => {
            if (selector !== `[${ANSWERS}]`) throw new Error(`not expected: ${selector}`);
            return drawn.filter((one) => one.answers);
        },
        addEventListener: (type: string, run: (event: Fired) => void, capture: boolean): void => void heard.push({ type, run, capture }),
        removeEventListener: (type: string, run: (event: Fired) => void, capture: boolean): void => {
            const at = heard.findIndex((one) => one.type === type && one.run === run && one.capture === capture);
            if (at >= 0) heard.splice(at, 1);
        },
    };
    /** The element hears `type` on `target`, before anything in it does (captured): what became of it. */
    const fire = (type: string, target: unknown, more: { key?: string; repeat?: boolean } = {}): Fired => {
        const event: Fired = {
            target,
            ...more,
            prevented: false,
            stopped: false,
            preventDefault: () => void (event.prevented = true),
            stopPropagation: () => void (event.stopped = true),
        };
        for (const one of [...heard]) if (one.type === type && one.capture) one.run(event);
        return event;
    };
    return {
        parts,
        within,
        drawn,
        keys,
        make,
        fire,
        heard,
        due,
        heardOfWindow,
        size,
        /** The clock goes on by `ms`: every timer that is due meanwhile runs, in its turn, at its own time. */
        pass(ms: number) {
            const to = now + ms;
            for (let next = due.filter((one) => one.at <= to).sort((a, b) => a.at - b.at)[0]; next; next = due.filter((one) => one.at <= to).sort((a, b) => a.at - b.at)[0]) {
                now = Math.max(now, next.at);
                due.splice(due.indexOf(next), 1);
                next.run();
            }
            now = to;
        },
        /** What the window's own event `type` is heard by runs (the window was resized, a box was scrolled). */
        window(type: "resize" | "scroll") {
            for (const one of [...heardOfWindow]) if (one.type === type) one.run();
        },
        /** A press, heard as the element hears one: stopped (nobody after hears of it), or let through. */
        press: (target: unknown) => {
            const event = fire("click", target);
            return event.stopped && event.prevented ? "stopped" : !event.stopped && !event.prevented ? "let through" : `half stopped (${JSON.stringify({ stopped: event.stopped, prevented: event.prevented })})`;
        },
        held: (one: Drawn) => one.marks.get(HELD) === "true",
        marked: (one: Drawn) => [...one.marks.keys()],
    };
};
/** A bar with a question: "Allow" and "Don't allow" (the answers), and a close by which nothing is decided. */
const bar = () => {
    const at = page();
    const yes = at.make("yes", 400, 60, true);
    const no = at.make("no", 490, 60, true);
    const close = at.make("close", 580, 60, false);
    at.drawn.push(yes, no, close);
    const hold = answerHold({ within: at.within, keys: () => at.keys.on, nowhere: "the body", parts: at.parts });
    return { ...at, yes, no, close, hold };
};

describe("a question of the dock's own: when its answers take a press", () => {
    it("the figure is the pages' own where a question says none", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(STANDING_MS - 1);
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([true, "stopped"]);
        at.pass(1);
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([false, "let through"]);
    });

    it("a question that keeps a figure of its own is held for that long, and no shorter", () => {
        const at = bar();
        at.hold.drew("host 1", { ms: 1200 });
        at.pass(1199);
        expect([at.held(at.yes), at.held(at.no), at.press(at.yes), at.press(at.no)]).toEqual([true, true, "stopped", "stopped"]);
        at.pass(1);
        expect([at.held(at.yes), at.held(at.no), at.press(at.yes), at.press(at.no)]).toEqual([false, false, "let through", "let through"]);
    });

    it("from its drawing every answer is marked as taking no press, and a press on one is stopped: nobody after hears of it", () => {
        const at = bar();
        at.hold.drew("host 1");
        expect(at.marked(at.yes)).toEqual([HELD]);
        expect(at.marked(at.no)).toEqual([HELD]);
        expect(at.press(at.yes)).toBe("stopped");
        expect(at.press(at.no)).toBe("stopped");
    });

    it("a press made with another button of the pointer (the middle one follows a link) is held as any press is: stopped on a held answer; the browser's on the close, and on an answer that has stood", () => {
        const at = bar();
        at.hold.drew("host 1");
        const other = (target: unknown) => {
            const event = at.fire("auxclick", target);
            return { stopped: event.stopped, prevented: event.prevented };
        };
        expect([other(at.yes), other(at.close)]).toEqual([
            { stopped: true, prevented: true },
            { stopped: false, prevented: false },
        ]);
        at.pass(STANDING_MS);
        expect(other(at.yes)).toEqual({ stopped: false, prevented: false });
    });

    it("the close, by which nothing is decided, is never marked and never held", () => {
        const at = bar();
        at.hold.drew("host 1");
        expect(at.marked(at.close)).toEqual([]);
        expect(at.press(at.close)).toBe("let through");
        at.pass(STANDING_MS);
        expect(at.marked(at.close)).toEqual([]);
        expect(at.press(at.close)).toBe("let through");
    });

    it("an answer that has stood carries no mark at all", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(STANDING_MS);
        expect(at.marked(at.yes)).toEqual([]);
        expect(at.marked(at.no)).toEqual([]);
    });

    it("a press on the words inside an answer is a press on the answer", () => {
        const at = bar();
        at.hold.drew("host 1");
        const words = { closest: (selector: string) => at.yes.closest(selector) };
        expect(at.press(words)).toBe("stopped");
        at.pass(STANDING_MS);
        expect(at.press(words)).toBe("let through");
    });

    it("what is no answer of this element is not this element's to hold: an answer drawn elsewhere, a thing with no place in the page", () => {
        const at = bar();
        at.hold.drew("host 1");
        const elsewhere = at.make("another element's", 10, 10, true);
        expect(at.press(elsewhere)).toBe("let through");
        expect(at.press(null)).toBe("let through");
        expect(at.press({})).toBe("let through");
    });

    it("answers that moved are held again from the move, when the page says it drew", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(STANDING_MS + 400);
        at.yes.box = { ...at.yes.box, top: 112 };
        at.hold.drew("host 1");
        expect([at.held(at.yes), at.held(at.no), at.press(at.no)]).toEqual([true, true, "stopped"]);
        at.pass(STANDING_MS - 1);
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([true, "stopped"]);
        at.pass(1);
        expect([at.held(at.yes), at.held(at.no), at.press(at.yes)]).toEqual([false, false, "let through"]);
    });

    it("and when the page says that something around them changed", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(STANDING_MS);
        at.no.box = { ...at.no.box, left: 300 };
        at.hold.look();
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([true, "stopped"]);
        at.pass(STANDING_MS);
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([false, "let through"]);
    });

    it("and when the window says so by itself: nobody has to ask", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(STANDING_MS);
        at.size.innerWidth = 390;
        at.window("resize");
        expect([at.held(at.yes), at.held(at.no)]).toEqual([true, true]);
        at.pass(STANDING_MS);
        expect([at.held(at.yes), at.held(at.no)]).toEqual([false, false]);
    });

    it("answers that came in moving have moved when that ends, or is taken back: the moment is counted from there", () => {
        for (const type of ["animationend", "animationcancel", "transitionend", "transitioncancel"]) {
            const at = bar();
            // (As the bar drops in: drawn a bar's height higher than it will stand.)
            at.yes.box = { ...at.yes.box, top: 10 };
            at.hold.drew("host 1");
            at.pass(180);
            at.yes.box = { ...at.yes.box, top: 60 };
            expect(at.fire(type, at.within).stopped).toBe(false);
            at.pass(STANDING_MS - 1);
            expect([type, at.held(at.yes), at.press(at.yes)]).toEqual([type, true, "stopped"]);
            at.pass(1);
            expect([type, at.held(at.yes), at.press(at.yes)]).toEqual([type, false, "let through"]);
        }
    });

    it("a move nobody told of holds the very press that meets it, and is drawn from then", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(STANDING_MS);
        at.yes.box = { ...at.yes.box, left: 490 };
        at.no.box = { ...at.no.box, left: 400 };
        expect(at.press(at.yes)).toBe("stopped");
        expect([at.held(at.yes), at.held(at.no)]).toEqual([true, true]);
        at.pass(STANDING_MS - 1);
        expect(at.press(at.yes)).toBe("stopped");
        at.pass(1);
        expect(at.press(at.yes)).toBe("let through");
    });

    it("answers drawn anew where they stood, while held, are marked as the ones before were", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(300);
        const again = at.make("yes, drawn anew", 400, 60, true);
        at.drawn.splice(at.drawn.indexOf(at.yes), 1, again);
        at.hold.drew("host 1");
        expect([at.held(again), at.press(again)]).toEqual([true, "stopped"]);
        // (Nothing moved: the moment is still counted from the question's drawing.)
        at.pass(STANDING_MS - 300);
        expect([at.held(again), at.press(again)]).toEqual([false, "let through"]);
    });

    it("answers drawn anew where they stood, once they have stood, are not held again and carry no mark", () => {
        const at = bar();
        at.hold.drew("host 1");
        at.pass(STANDING_MS);
        const again = at.make("yes, drawn anew", 400, 60, true);
        at.drawn.splice(at.drawn.indexOf(at.yes), 1, again);
        at.hold.drew("host 1");
        expect([at.marked(again), at.press(again)]).toEqual([[], "let through"]);
    });

    it("ANOTHER QUESTION drawn exactly where the last one's answers stood is held from its own drawing", () => {
        const at = bar();
        at.hold.drew("outside 7");
        at.pass(STANDING_MS);
        expect(at.press(at.yes)).toBe("let through");
        at.hold.drew("block chat");
        expect([at.held(at.yes), at.held(at.no), at.press(at.yes)]).toEqual([true, true, "stopped"]);
        at.pass(STANDING_MS - 1);
        expect(at.press(at.yes)).toBe("stopped");
        at.pass(1);
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([false, "let through"]);
    });

    it("the watch of a question that went is ended: its timer and what it heard of the window are gone", () => {
        const at = bar();
        expect([at.due.length, at.heardOfWindow.length]).toEqual([0, 0]);
        at.hold.drew("host 1");
        expect([at.due.length, at.heardOfWindow.length]).toEqual([1, 2]);
        at.hold.drew("host 2");
        expect([at.due.length, at.heardOfWindow.length]).toEqual([1, 2]);
        at.hold.drew();
        expect([at.due.length, at.heardOfWindow.length]).toEqual([0, 0]);
    });

    it("with no question up an answer that is still drawn takes no press, however long it stands", () => {
        const at = bar();
        expect(at.press(at.yes)).toBe("stopped");
        at.hold.drew("host 1");
        at.pass(STANDING_MS);
        at.hold.drew();
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([true, "stopped"]);
        at.pass(10 * STANDING_MS);
        expect([at.held(at.yes), at.press(at.yes)]).toEqual([true, "stopped"]);
        expect(at.press(at.close)).toBe("let through");
    });

    it("a press that begins on a held answer takes the keys from nothing; one on an answer that has stood, or on the close, is the browser's as ever", () => {
        const at = bar();
        at.hold.drew("host 1");
        expect(at.fire("mousedown", at.yes).prevented).toBe(true);
        expect(at.fire("mousedown", at.close).prevented).toBe(false);
        at.pass(STANDING_MS);
        expect(at.fire("mousedown", at.yes).prevented).toBe(false);
        // (And the place is looked at as the press begins: an answer that moved under it is held from there.)
        at.yes.box = { ...at.yes.box, top: 200 };
        expect(at.fire("mousedown", at.yes).prevented).toBe(true);
        expect(at.held(at.yes)).toBe(true);
    });

    it("nor does a press that begins on the element's own ground while its answers are held: it was aimed at one that stood there; once they have stood, it is the browser's", () => {
        const at = bar();
        /** The question's words: no answer, and no control. */
        const words = { closest: () => null };
        at.hold.drew("host 1");
        expect(at.fire("mousedown", words).prevented).toBe(true);
        expect(at.fire("mousedown", null).prevented).toBe(true);
        at.pass(STANDING_MS);
        expect(at.fire("mousedown", words).prevented).toBe(false);
        expect(at.fire("mousedown", null).prevented).toBe(false);
    });

    it("the dock's own place for the keys (what only a script gives them to) is ground too: a press there while the answers are held takes the keys from nothing", () => {
        const at = bar();
        /** A title bar, a card: it has a `tabindex` of -1, and is no button. */
        const parked = { closest: (selector: string): unknown => (selector.split(", ").includes("[tabindex]") ? parked : null) };
        /** What a person's Tab reaches: a `tabindex` of 0. */
        const reached = { closest: (selector: string): unknown => (selector.split(", ").some((one) => one.startsWith("[tabindex]")) ? reached : null) };
        at.hold.drew("left 1");
        expect([at.fire("mousedown", parked).prevented, at.fire("mousedown", reached).prevented]).toEqual([true, false]);
        at.pass(STANDING_MS);
        expect([at.fire("mousedown", parked).prevented, at.fire("mousedown", reached).prevented]).toEqual([false, false]);
    });

    it("with no question up a press that begins on the element's own ground is the browser's: before any question, and after one went", () => {
        const at = bar();
        const words = { closest: () => null };
        expect(at.fire("mousedown", words).prevented).toBe(false);
        at.hold.drew("host 1");
        expect(at.fire("mousedown", words).prevented).toBe(true);
        at.hold.drew();
        expect(at.fire("mousedown", words).prevented).toBe(false);
        expect(at.fire("mousedown", null).prevented).toBe(false);
    });

    it("a press that begins is never stopped on its way: only what it would do to the keys is", () => {
        const at = bar();
        at.hold.drew("host 1");
        expect(at.fire("mousedown", at.yes).stopped).toBe(false);
    });

    it("a key that was down already presses no answer, held or not: Enter and Space", () => {
        const at = bar();
        at.hold.drew("host 1");
        expect(at.fire("keydown", at.yes, { key: "Enter", repeat: true }).prevented).toBe(true);
        expect(at.fire("keydown", at.yes, { key: " ", repeat: true }).prevented).toBe(true);
        at.pass(STANDING_MS);
        expect(at.fire("keydown", at.yes, { key: "Enter", repeat: true }).prevented).toBe(true);
        expect(at.fire("keydown", at.no, { key: " ", repeat: true }).prevented).toBe(true);
    });

    it("a key pressed now is the browser's to make a press of (which is held, or taken, as any press is); so is any other key, and any key on the close", () => {
        const at = bar();
        at.hold.drew("host 1");
        expect(at.fire("keydown", at.yes, { key: "Enter", repeat: false }).prevented).toBe(false);
        expect(at.fire("keydown", at.yes, { key: " " }).prevented).toBe(false);
        expect(at.fire("keydown", at.yes, { key: "Tab", repeat: true }).prevented).toBe(false);
        expect(at.fire("keydown", at.close, { key: "Enter", repeat: true }).prevented).toBe(false);
        expect(at.fire("keydown", at.close, { key: " ", repeat: true }).prevented).toBe(false);
    });

    it("the keys: no answer is given them while a question is first held; when that hold ends they go from the dock's own place to the design's", () => {
        const at = bar();
        const title = { is: "the title bar" };
        at.keys.on = title;
        at.hold.drew("approve 1", { keys: { from: title, to: () => at.yes } });
        at.pass(STANDING_MS - 1);
        expect(at.keys.on).toBe(title);
        at.pass(1);
        expect(at.keys.on).toBe(at.yes);
        expect(at.keys.how).toEqual([{ preventScroll: true }]);
    });

    it("and from nowhere: nothing has them, or the body has", () => {
        for (const nowhere of [null, undefined, "the body"]) {
            const at = bar();
            at.keys.on = nowhere;
            at.hold.drew("approve 1", { keys: { from: { is: "the title bar" }, to: () => at.yes } });
            at.pass(STANDING_MS);
            expect(at.keys.on).toBe(at.yes);
        }
    });

    it("NOT from where the person put them meanwhile: the close, or the other answer", () => {
        for (const put of ["close", "no"] as const) {
            const at = bar();
            const title = { is: "the title bar" };
            at.keys.on = title;
            at.hold.drew("approve 1", { keys: { from: title, to: () => at.yes } });
            at.pass(400);
            at.keys.on = at[put];
            at.pass(STANDING_MS);
            expect(at.keys.on).toBe(at[put]);
            expect(at.keys.how).toEqual([]);
        }
    });

    it("a later hold neither takes the keys nor gives them: they are where they were while it lasts and when it ends", () => {
        const at = bar();
        const title = { is: "the title bar" };
        at.keys.on = title;
        at.hold.drew("approve 1", { keys: { from: title, to: () => at.yes } });
        at.pass(STANDING_MS);
        expect(at.keys.how.length).toBe(1);
        // (The person put the keys back on the title bar, and the answers moved.)
        at.keys.on = title;
        at.yes.box = { ...at.yes.box, top: 300 };
        at.hold.drew("approve 1", { keys: { from: title, to: () => at.yes } });
        expect([at.held(at.yes), at.keys.on]).toEqual([true, title]);
        at.pass(STANDING_MS);
        expect([at.held(at.yes), at.keys.on]).toEqual([false, title]);
        expect(at.keys.how.length).toBe(1);
    });

    it("the keys of a question that went before its first hold ended are given to nothing, and the next question's are its own", () => {
        const at = bar();
        const title = { is: "the title bar" };
        at.keys.on = title;
        at.hold.drew("approve 1", { keys: { from: title, to: () => at.yes } });
        at.pass(500);
        at.hold.drew();
        at.pass(STANDING_MS);
        expect(at.keys.on).toBe(title);
        at.hold.drew("approve 1", { keys: { from: title, to: () => at.yes } });
        at.pass(500);
        at.hold.drew("left", { keys: { from: title, to: () => at.no } });
        at.pass(STANDING_MS - 1);
        expect(at.keys.on).toBe(title);
        at.pass(1);
        expect(at.keys.on).toBe(at.no);
    });

    it("an element that is done with hears nothing, watches nothing and holds nothing from there on", () => {
        const at = bar();
        at.hold.drew("host 1");
        expect(at.heard.map((one) => `${one.type}${one.capture ? ", captured" : ""}`).sort()).toEqual(["animationcancel, captured", "animationend, captured", "auxclick, captured", "click, captured", "keydown, captured", "mousedown, captured", "transitioncancel, captured", "transitionend, captured"]);
        at.hold.end();
        expect([at.heard.length, at.due.length, at.heardOfWindow.length]).toEqual([0, 0, 0]);
        // (And a question that is said to be drawn in it afterwards is nobody's: no watch is made that nothing would stop a press for.)
        at.hold.drew("host 2");
        at.hold.look();
        expect([at.heard.length, at.due.length, at.heardOfWindow.length]).toEqual([0, 0, 0]);
    });
});

describe("a sheet that keeps its own hold: told that its answers moved", () => {
    /** The sheet's two answers (none while it is not up), and how many times it was told. */
    const sheet = () => {
        const at = page();
        const told = { times: 0 };
        const heardOfPage: { type: string; run: () => void; capture: boolean }[] = [];
        const row: (Drawn | null)[] = [null, null];
        const moves = answerMoves({
            answers: () => row,
            moved: () => void told.times++,
            page: {
                addEventListener: (type, run, capture) => void heardOfPage.push({ type, run, capture }),
                removeEventListener: (type, run, capture) => {
                    const i = heardOfPage.findIndex((one) => one.type === type && one.run === run && one.capture === capture);
                    if (i >= 0) heardOfPage.splice(i, 1);
                },
            },
            parts: at.parts,
        });
        return { ...at, told, row, moves, heardOfPage };
    };

    it("nothing is told while nothing moved, however long", () => {
        const at = sheet();
        at.pass(5000);
        at.moves.look();
        expect(at.told.times).toBe(0);
    });

    it("the answers came: told at the sheet's next look", () => {
        const at = sheet();
        at.pass(1);
        at.row.splice(0, 2, at.make("allow", 500, 300, true), at.make("not now", 600, 300, true));
        expect(at.told.times).toBe(0);
        at.moves.look();
        expect(at.told.times).toBe(1);
    });

    it("EVERY move is told, each once: `standing` holds for no time of its own here", () => {
        const at = sheet();
        at.pass(1);
        const allow = at.make("allow", 500, 300, true);
        at.row.splice(0, 2, allow, at.make("not now", 600, 300, true));
        at.moves.look();
        at.pass(1);
        allow.box = { ...allow.box, top: 340 };
        at.moves.look();
        at.moves.look();
        expect(at.told.times).toBe(2);
        at.pass(1);
        allow.box = { ...allow.box, top: 380 };
        at.moves.look();
        expect(at.told.times).toBe(3);
        // (They went.)
        at.pass(1);
        at.row.splice(0, 2, null, null);
        at.moves.look();
        expect(at.told.times).toBe(4);
    });

    it("a move is seen at a press in the page before anybody hears of the press, and as a motion in the page ends or is taken back: each heard captured", () => {
        for (const type of ["click", "animationend", "animationcancel", "transitionend", "transitioncancel"]) {
            const at = sheet();
            at.pass(1);
            at.row.splice(0, 2, at.make("allow", 500, 300, true), at.make("not now", 600, 300, true));
            const hears = at.heardOfPage.filter((one) => one.type === type);
            expect([type, hears.map((one) => one.capture)]).toEqual([type, [true]]);
            hears[0].run();
            expect([type, at.told.times]).toEqual([type, 1]);
        }
    });

    it("and the window's own word of a move is heard", () => {
        const at = sheet();
        at.pass(1);
        at.size.innerHeight = 500;
        at.window("resize");
        expect(at.told.times).toBe(1);
    });

    it("ended, it hears no press, keeps no timer and tells nothing", () => {
        const at = sheet();
        at.pass(1);
        at.size.innerHeight = 500;
        at.window("resize");
        expect([at.told.times, at.due.length]).toEqual([1, 1]);
        at.moves.end();
        expect([at.heardOfPage.length, at.due.length, at.heardOfWindow.length]).toEqual([0, 0, 0]);
        at.row.splice(0, 2, at.make("allow", 500, 300, true), null);
        at.moves.look();
        expect(at.told.times).toBe(1);
    });
});
