// HOW THE DOCK'S WINDOW RUNS, SAID TO EVERY APP; AND AN APP'S CALL FOR THE SHEET "IMPROVE YOUR EXPERIENCE"
// (app-level.ts): who is told the level and when, when the sheet is opened for an app, and that every call is
// answered. What an app's page makes of the words is common-lib's (test/dock-level.test.mjs).
import { describe, expect, it } from "vitest";

import { type ImproveNow, type Improved, PRESS_MS, improveStep, makeImproves, makeLevels } from "./app-level";

describe("the level, told to every page the dock carries", () => {
    it("a page greeted with the level is told nothing while it stays", () => {
        const levels = makeLevels<number>();
        levels.greeted(1, "web");
        expect(levels.changes([1], "web")).toEqual([]);
    });
    it("the level is another: every page that was greeted is told, once, in the order they were greeted", () => {
        const levels = makeLevels<number>();
        levels.greeted(2, "web");
        levels.greeted(1, "web");
        expect([levels.changes([1, 2], "installed"), levels.changes([1, 2], "installed")]).toEqual([[2, 1], []]);
    });
    it("a page greeted after the change, with the level as it is, is not told it a second time", () => {
        const levels = makeLevels<number>();
        levels.greeted(1, "web");
        levels.changes([1], "installed");
        levels.greeted(2, "installed");
        expect(levels.changes([1, 2], "installed")).toEqual([]);
    });
    it("a page that has not said hello is told nothing: its hello will say it", () => {
        const levels = makeLevels<number>();
        levels.greeted(1, "web");
        expect(levels.changes([1, 2], "installed")).toEqual([1]);
    });
    it("a page that is gone is told nothing, and is forgotten: a page that comes later with its number is told by its own hello", () => {
        const levels = makeLevels<number>();
        levels.greeted(1, "web");
        levels.greeted(2, "web");
        expect(levels.changes([2], "installed")).toEqual([2]);
        expect(levels.changes([1, 2], "full")).toEqual([2]);
    });
    it("the level goes back to what a page was first told: that is a change too", () => {
        const levels = makeLevels<number>();
        levels.greeted(1, "web");
        expect([levels.changes([1], "installed"), levels.changes([1], "web")]).toEqual([[1], [1]]);
    });
    it("a page that says hello again is as it was last greeted", () => {
        const levels = makeLevels<number>();
        levels.greeted(1, "web");
        levels.greeted(1, "installed");
        expect([levels.changes([1], "installed"), levels.changes([1], "web")]).toEqual([[], [1]]);
    });
});

/** An app in front, pressed in a moment ago, where the dock offers the sheet. */
const PRESSED: ImproveNow = { inFront: true, pressed: true, sinceOwn: Infinity, offered: true };

describe("when the sheet is opened for an app", () => {
    it("for the app in front, inside a press in it, where the dock offers the sheet", () => {
        expect(improveStep(PRESSED)).toBe("open");
    });
    it("not for an app that is not in front, whatever else holds", () => {
        expect(improveStep({ ...PRESSED, inFront: false })).toBe("not-in-front");
    });
    it("not where the browser does not say that somebody has just pressed", () => {
        expect(improveStep({ ...PRESSED, pressed: false })).toBe("no-press");
    });
    it(`not while the dock's own page was pressed, or the sheet closed, within the ${PRESS_MS / 1000} seconds a browser goes on saying so: that press was not in the app`, () => {
        expect([0, 1, PRESS_MS - 1, Number.NaN].map((sinceOwn) => improveStep({ ...PRESSED, sinceOwn }))).toEqual(["no-press", "no-press", "no-press", "no-press"]);
        expect([PRESS_MS, PRESS_MS + 1, Infinity].map((sinceOwn) => improveStep({ ...PRESSED, sinceOwn }))).toEqual(["open", "open", "open"]);
    });
    it("four seconds after a press in the dock's own page a browser still says that somebody pressed, and a call then is not taken; six seconds after, it is", () => {
        expect([4000, 6000].map((sinceOwn) => improveStep({ ...PRESSED, sinceOwn }))).toEqual(["no-press", "open"]);
    });
    it("not where the dock itself does not offer it (not in a browser tab, or nobody signed in)", () => {
        expect(improveStep({ ...PRESSED, offered: false })).toBe("not-offered");
    });
    it("the reason said is the first that holds: who is in front, then the press, then the offer", () => {
        expect([improveStep({ inFront: false, pressed: false, sinceOwn: 0, offered: false }), improveStep({ inFront: true, pressed: false, sinceOwn: 0, offered: false }), improveStep({ inFront: true, pressed: true, sinceOwn: 0, offered: false })]).toEqual(["not-in-front", "no-press", "no-press"]);
    });
});

/** The sheet as pwa.ts has it (open or not, and whether it may be up), and what each app was told. */
const dock = (may = true) => {
    const sheet = { open: false, may, opened: 0 };
    const told: [string, Improved][] = [];
    const improves = makeImproves<string>({
        open: () => {
            if (sheet.open || !sheet.may) return false;
            sheet.open = true;
            sheet.opened++;
            return true;
        },
        tell: (app, said) => void told.push([app, said]),
    });
    return {
        sheet,
        told,
        improves,
        /** The person closes the sheet. */
        close: () => {
            sheet.open = false;
            return improves.closed();
        },
    };
};

describe("an app's call, and its answer", () => {
    it("the sheet is opened, and the app is answered when the person has closed it, not before", () => {
        const d = dock();
        d.improves.asked("activity", 4, PRESSED);
        expect([d.sheet.opened, d.sheet.open, d.told]).toEqual([1, true, []]);
        expect(d.close()).toBe("activity");
        expect(d.told).toEqual([["activity", { type: "improved", id: 4, shown: true }]]);
    });
    it("a call that is not taken opens nothing and is answered at once, with the reason", () => {
        const d = dock();
        d.improves.asked("activity", 1, { ...PRESSED, inFront: false });
        d.improves.asked("activity", 2, { ...PRESSED, pressed: false });
        d.improves.asked("activity", 3, { ...PRESSED, sinceOwn: 200 });
        d.improves.asked("activity", 4, { ...PRESSED, offered: false });
        expect([d.sheet.opened, d.told]).toEqual([
            0,
            [
                ["activity", { type: "improved", id: 1, shown: false, why: "not-in-front" }],
                ["activity", { type: "improved", id: 2, shown: false, why: "no-press" }],
                ["activity", { type: "improved", id: 3, shown: false, why: "no-press" }],
                ["activity", { type: "improved", id: 4, shown: false, why: "not-offered" }],
            ],
        ]);
    });
    it("where the sheet may not be up (an approval is over the page) the call is answered at once: busy", () => {
        const d = dock(false);
        d.improves.asked("activity", 1, PRESSED);
        expect([d.sheet.opened, d.told]).toEqual([0, [["activity", { type: "improved", id: 1, shown: false, why: "busy" }]]]);
    });
    it("a second call while the sheet is open for the first is answered busy, and the first is still answered at the close", () => {
        const d = dock();
        d.improves.asked("activity", 1, PRESSED);
        d.improves.asked("activity", 2, PRESSED);
        expect([d.sheet.opened, d.told]).toEqual([1, [["activity", { type: "improved", id: 2, shown: false, why: "busy" }]]]);
        d.close();
        expect(d.told[1]).toEqual(["activity", { type: "improved", id: 1, shown: true }]);
    });
    it("the sheet the person opened from the dock's own bar: a call that comes then is answered busy, and its close answers no app", () => {
        const d = dock();
        d.sheet.open = true;
        d.improves.asked("activity", 1, PRESSED);
        expect(d.told).toEqual([["activity", { type: "improved", id: 1, shown: false, why: "busy" }]]);
        expect([d.close(), d.told.length]).toEqual([undefined, 1]);
    });
    it("a close answers once: the next close, of a sheet no app asked for, answers nobody", () => {
        const d = dock();
        d.improves.asked("activity", 1, PRESSED);
        d.close();
        expect([d.close(), d.told.length]).toEqual([undefined, 1]);
    });
    it("after a close the sheet is opened again for a new press, and that call has its own answer", () => {
        const d = dock();
        d.improves.asked("activity", 1, PRESSED);
        d.close();
        d.improves.asked("mail", 2, PRESSED);
        expect(d.sheet.opened).toBe(2);
        expect(d.close()).toBe("mail");
        expect(d.told[1]).toEqual(["mail", { type: "improved", id: 2, shown: true }]);
    });
    it("a call with no number of its own is nobody's to answer: nothing is opened and nothing is said", () => {
        const d = dock();
        for (const id of [undefined, null, "1", 1.5, Number.NaN, Infinity, {}]) d.improves.asked("activity", id, PRESSED);
        expect([d.sheet.opened, d.told]).toEqual([0, []]);
    });
});
