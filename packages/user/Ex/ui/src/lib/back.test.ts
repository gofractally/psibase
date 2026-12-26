// The person comes back to the page (back.ts): the three events, each by a played host and a played window.
import { describe, expect, it } from "vitest";

import type { Live } from "../hooks";
import { onComeBack } from "./back";

/** A played host: it says whether the page is shown as the page asks, and again whenever the test has it say so. */
const host = (first: boolean) => {
    const handlers = new Set<(shown: boolean) => void>();
    const shown: Live<boolean> = (handler) => {
        handlers.add(handler);
        handler(first);
        return () => void handlers.delete(handler);
    };
    return { shown, say: (now: boolean) => { for (const handler of [...handlers]) handler(now); } }; // prettier-ignore
};
/** The browser shows the page: from its cache (`persisted`), or anew. */
const pageshow = (persisted: boolean) => Object.assign(new Event("pageshow"), { persisted });
/** The page as it is drawn, in front or behind: the played host, the played window, and how often the page was told the person is back. */
const drawn = (front: boolean) => {
    const h = host(front), win = new EventTarget(), count = { calls: 0 }; // prettier-ignore
    const stop = onComeBack(h.shown, win, () => void count.calls++);
    return { ...h, win, count, stop };
};

describe("the person comes back to the page", () => {
    it("the host says the page is shown again, after it said it was not: one call", () => {
        const page = drawn(true);
        page.say(false);
        page.say(true);
        expect(page.count.calls).toBe(1);
    });

    it("as the page is drawn, and while the host only says again that it is shown, and when it says the page is not shown: no call", () => {
        const page = drawn(true);
        page.say(true);
        page.say(false);
        expect(page.count.calls).toBe(0);
    });

    it("the window is focused: one call", () => {
        const page = drawn(true);
        page.win.dispatchEvent(new Event("focus"));
        expect(page.count.calls).toBe(1);
    });

    it("the page is shown from the browser's cache: one call; shown anew, which is the page being drawn: none", () => {
        const page = drawn(true);
        page.win.dispatchEvent(pageshow(false));
        const anew = page.count.calls;
        page.win.dispatchEvent(pageshow(true));
        expect([anew, page.count.calls]).toEqual([0, 1]);
    });

    it("while the host says the page is not shown, a focus and a page from the cache call nothing", () => {
        const page = drawn(false);
        page.win.dispatchEvent(new Event("focus"));
        page.win.dispatchEvent(pageshow(true));
        expect(page.count.calls).toBe(0);
    });

    it("ended, nothing calls any more: not the host's word, not a focus, not a page from the cache", () => {
        const page = drawn(true);
        page.stop();
        page.say(false);
        page.say(true);
        page.win.dispatchEvent(new Event("focus"));
        page.win.dispatchEvent(pageshow(true));
        expect(page.count.calls).toBe(0);
    });
});
