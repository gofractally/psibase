// "Erase what this browser kept" (erase-kept.ts): asked first, done on the second press, once.
import { describe, expect, it } from "vitest";

import { ERASED, NOT_ERASED, wireErase } from "./erase-kept";

const control = (erase: () => Promise<void> = async () => {}) => {
    const make = (hidden: boolean) => Object.assign(document.createElement("button"), { hidden });
    const parts = { ask: make(false), confirm: make(true), yes: make(false), no: make(false), said: make(true) };
    let erased = 0;
    wireErase(parts, async () => {
        ++erased;
        await erase();
    });
    const settle = () => new Promise((done) => setTimeout(done, 0));
    return { parts, erased: () => erased, settle };
};

describe("Erase what this browser kept", () => {
    it("THE FIRST PRESS ERASES NOTHING: it shows the question", () => {
        const { parts, erased } = control();
        parts.ask.click();
        expect(erased()).toBe(0);
        expect([parts.confirm.hidden, parts.ask.hidden, parts.said.hidden]).toEqual([false, true, true]);
    });
    it('"Cancel" puts the question away, and nothing was erased; "Erase" while no question is shown does nothing', async () => {
        const { parts, erased, settle } = control();
        parts.yes.click();
        parts.ask.click();
        parts.no.click();
        parts.yes.click();
        await settle();
        expect(erased()).toBe(0);
        expect([parts.confirm.hidden, parts.ask.hidden]).toEqual([true, false]);
    });
    it('"Erase" erases ONCE (a second press while it runs is not a second erasing), and the screen says it is done', async () => {
        let finish = () => {};
        const { parts, erased, settle } = control(() => new Promise<void>((done) => (finish = done)));
        parts.ask.click();
        parts.yes.click();
        parts.yes.click();
        await settle();
        expect(erased()).toBe(1);
        expect(parts.said.hidden).toBe(true);
        finish();
        await settle();
        expect([parts.said.hidden, parts.said.textContent, parts.confirm.hidden, parts.ask.hidden]).toEqual([false, ERASED, true, false]);
    });
    it("an erasing that fails is said, and is not said to be done", async () => {
        const { parts, settle } = control(async () => Promise.reject(new Error("held open")));
        parts.ask.click();
        parts.yes.click();
        await settle();
        expect(parts.said.textContent).toBe(NOT_ERASED);
    });
});
