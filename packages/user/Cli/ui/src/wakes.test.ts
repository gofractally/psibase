// A view's one timer on the page (wakes.ts), on a clock the test moves: nothing here waits.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { startWakes } from "./wakes";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const started = () => {
    const due: [string, number][] = [];
    return { due, wakes: startWakes((app, id) => void due.push([app, id])) };
};

describe("a view's wake on the page", () => {
    it("comes once, when the time it asked for has passed and not before, and never again by itself", () => {
        const { due, wakes } = started();
        wakes.set("psi", 1, 1000);
        vi.advanceTimersByTime(999);
        expect(due).toEqual([]);
        vi.advanceTimersByTime(1);
        expect(due).toEqual([["psi", 1]]);
        // An hour on: the page set nothing again. A view that wants another asks for it.
        vi.advanceTimersByTime(3_600_000);
        expect(due).toEqual([["psi", 1]]);
        expect(vi.getTimerCount()).toBe(0);
    });
    it("is one for a view: the next takes the place of the one before, which never comes", () => {
        const { due, wakes } = started();
        wakes.set("psi", 1, 1000);
        wakes.set("psi", 2, 5000);
        expect(vi.getTimerCount()).toBe(1);
        vi.advanceTimersByTime(4999);
        expect(due).toEqual([]);
        vi.advanceTimersByTime(1);
        expect(due).toEqual([["psi", 2]]);
    });
    it("is taken back when the shell says so, and a view's own is not another's", () => {
        const { due, wakes } = started();
        wakes.set("psi", 1, 1000);
        wakes.set("chat", 2, 1000);
        wakes.stop("psi");
        expect(vi.getTimerCount()).toBe(1);
        vi.advanceTimersByTime(60_000);
        expect(due).toEqual([["chat", 2]]);
        // Taken back with nothing pending: nothing.
        wakes.stop("psi");
        wakes.stop("nobody");
        expect(due).toEqual([["chat", 2]]);
    });
    it("a wake asked for after one came is a new one", () => {
        const { due, wakes } = started();
        wakes.set("psi", 1, 50);
        vi.advanceTimersByTime(50);
        wakes.set("psi", 2, 50);
        vi.advanceTimersByTime(50);
        expect(due).toEqual([["psi", 1], ["psi", 2]]);
    });
});
