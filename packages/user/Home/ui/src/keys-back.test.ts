// THE KEYBOARD COMES BACK TO THE DOCK WHEN IT STOPS SHOWING AN APP'S FRAME (keys-back.ts), with a little page of the
// tests' own in place of the browser's: what has the keyboard, a ground that takes it when it is given it and lets it
// go when it is told to, and frames that say what is in them; and, for the ground the pages make of their stage,
// something that takes the keyboard only while it can be given it, as an element does. What the rule does in a
// browser, with a page of another origin in the frame, is walked: e2e/keys-back.mjs (the dock's own page) and
// e2e/keys-back-mock.mjs (Home's mock page).
//
// Every test here is turned red by a fault planted in the rule: keys-back.faults.mjs.
import { describe, expect, it } from "vitest";

import { groundOf, keysBack } from "./keys-back";

interface Thing {
    name: string;
}

/**
 * A page: `at` is what has the keyboard. The ground takes it when it is given it (and says how it was given), and
 * lets it go when it is told to, as an element does: only if it has it, and then nothing has it.
 */
const page = () => {
    const given: (boolean | undefined)[] = [];
    const ground: Thing & { focus(options?: { preventScroll?: boolean }): void; blur(): void } = {
        name: "the ground",
        focus(options) {
            given.push(options?.preventScroll);
            state.at = ground;
        },
        blur() {
            if (state.at === ground) state.at = null;
        },
    };
    const state: { at: Thing | null } = { at: null };
    /** A frame, and what is in it. */
    const frame = (name: string, ...inside: Thing[]) => {
        const made: Thing & { contains(node: Thing | null): boolean } = { name, contains: (node) => node === made || (node !== null && inside.includes(node)) };
        return made;
    };
    const back = keysBack<Thing>({ at: () => state.at, ground });
    return { state, ground, given, frame, back };
};

describe("a frame that stops being shown does not keep the keyboard", () => {
    it("the keyboard is in the frame: the ground takes it, and then nothing of the page has it", () => {
        const p = page();
        const app = p.frame("an app's frame");
        p.state.at = app;
        p.back(app);
        expect(p.given).toHaveLength(1);
        expect(p.state.at).toBeNull();
    });

    it("the keyboard is in something inside the frame: the ground takes it too", () => {
        const p = page();
        const field: Thing = { name: "a field in it" };
        const app = p.frame("a stand-in for an app's page", field);
        p.state.at = field;
        p.back(app);
        expect(p.given).toHaveLength(1);
        expect(p.state.at).toBeNull();
    });

    it("the view is not scrolled when the ground takes the keyboard", () => {
        const p = page();
        const app = p.frame("an app's frame");
        p.state.at = app;
        p.back(app);
        expect(p.given).toEqual([true]);
    });
});

describe("the keyboard is moved from nowhere else", () => {
    it("at a control of the dock's own, which the person pressed: it stays there", () => {
        const p = page();
        const control: Thing = { name: "a button of the bar" };
        const app = p.frame("an app's frame");
        p.state.at = control;
        p.back(app);
        expect(p.state.at).toBe(control);
        expect(p.given).toHaveLength(0);
    });

    it("in another frame, the one in front: a frame behind it takes nothing from it", () => {
        const p = page();
        const front = p.frame("the frame in front");
        const behind = p.frame("a frame behind");
        p.state.at = front;
        p.back(behind);
        expect(p.state.at).toBe(front);
        expect(p.given).toHaveLength(0);
    });

    it("nothing has the keyboard: the ground is not given it", () => {
        const p = page();
        const app = p.frame("an app's frame");
        p.back(app);
        expect(p.state.at).toBeNull();
        expect(p.given).toHaveLength(0);
    });
});

/**
 * Something of the page that is no control, as an element is: it takes the keyboard only while it can be given it (it
 * has a `tabindex`), says how it was given it, and lets it go when it is told to.
 */
const plain = () => {
    const marks = new Map<string, string>();
    const given: (boolean | undefined)[] = [];
    const state = { has: false };
    const thing = {
        setAttribute: (name: string, value: string) => void marks.set(name, value),
        removeAttribute: (name: string) => void marks.delete(name),
        focus(options?: { preventScroll?: boolean }) {
            if (!marks.has("tabindex")) return;
            given.push(options?.preventScroll);
            state.has = true;
        },
        blur() {
            state.has = false;
        },
    };
    return { thing, marks, given, state };
};

describe("the ground is made of something that is no control: it can be given the keyboard only while the rule moves it", () => {
    it("it takes the keyboard when the ground is given it, and as the ground was given it", () => {
        const p = plain();
        groundOf(p.thing).focus({ preventScroll: true });
        expect(p.state.has).toBe(true);
        expect(p.given).toEqual([true]);
    });

    it("while it has the keyboard it is no stop of the Tab key", () => {
        const p = plain();
        groundOf(p.thing).focus();
        expect(p.marks.get("tabindex")).toBe("-1");
    });

    it("once the ground has let go nothing has the keyboard, and a press on the thing gives it none", () => {
        const p = plain();
        const ground = groundOf(p.thing);
        ground.focus();
        ground.blur();
        expect(p.state.has).toBe(false);
        // (A press on it: the browser asks it to take the keyboard, as it asks whatever is pressed.)
        p.thing.focus();
        expect(p.state.has).toBe(false);
    });
});
