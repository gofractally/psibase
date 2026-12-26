// A PAGE THE BROWSER KEPT AND SHOWS AGAIN IS LOADED ANEW (kept-page.ts): at `pageshow` with `persisted`, and at
// nothing else. The page here is an event target; the events are made as the browser makes them.
import { describe, expect, it } from "vitest";

import { loadAnewWhenKept } from "./kept-page";

const setup = () => {
    const page = new EventTarget();
    let loads = 0;
    loadAnewWhenKept(page as unknown as Window, () => void (loads += 1));
    const fire = (type: string, more: object) => page.dispatchEvent(Object.assign(new Event(type), more));
    return { fire, loads: () => loads };
};

describe("a page the browser kept and shows again", () => {
    it("is loaded anew: once for each time it is shown so", () => {
        const s = setup();
        s.fire("pageshow", { persisted: true });
        expect(s.loads()).toBe(1);
        s.fire("pageshow", { persisted: true });
        expect(s.loads()).toBe(2);
    });

    it("is NOT loaded anew at an ordinary showing (its first load, a reload): the document is new already", () => {
        const s = setup();
        s.fire("pageshow", { persisted: false });
        s.fire("pageshow", {});
        expect(s.loads()).toBe(0);
    });

    it("is NOT loaded anew while it is being left and kept (`pagehide`, persisted): only when it is shown again", () => {
        const s = setup();
        s.fire("pagehide", { persisted: true });
        expect(s.loads()).toBe(0);
    });
});
