import { describe, expect, it } from "vitest";

import { STANDING_MS } from "../../../CommonApi/common/packages/common-lib/src/standing";
import { ASK_HOLD_MS, sheetCameIn, sheetGone, sheetGreeted, sheetKeyed, sheetLoaded, sheetOpened, sheetSaid, sheetStands } from "./ask-hold";
import { ASK_SHEET } from "./ask-sheet";

// (Each of these is held against faults planted in ask-hold.ts: src/ask-hold.faults.mjs.)
const HOLD = 1200;
/** What is not a height (ask-sheet.ts). */
const NOT_A_HEIGHT = [undefined, null, "400", Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY, 0, -40, { height: 400 }];
/** A sheet that has come in (nothing moves it), of whose page nothing is known yet. */
const opened = () => sheetCameIn(sheetOpened(HOLD));
/** A sheet whose frame loaded at 100, whose page said hello at 150 and that it is 300 tall at 200: it has stood still since 200. */
const up = () => sheetSaid(sheetGreeted(sheetLoaded(opened(), 100), 150), 300, 200);

describe("when the page of another app's question is drawn in the sheet", () => {
    it("is not drawn at its hello while it has said no height, however long that lasts", () => {
        const greeted = sheetGreeted(sheetLoaded(opened(), 100), 150);
        for (const now of [150, 151, 150 + HOLD, 1e9]) expect(sheetStands(greeted, now)).toEqual({ shown: false, held: true, height: undefined, again: undefined });
    });
    it("is not drawn for a height while its hello has not been taken; the sheet has the height meanwhile", () => {
        const said = sheetSaid(sheetLoaded(opened(), 100), 300, 120);
        for (const now of [120, 120 + HOLD, 1e9]) expect(sheetStands(said, now)).toEqual({ shown: false, held: true, height: 300, again: undefined });
    });
    it("is drawn once its hello and a height are both in, whichever came first", () => {
        const helloFirst = sheetSaid(sheetGreeted(sheetLoaded(opened(), 100), 150), 300, 200);
        const heightFirst = sheetGreeted(sheetSaid(sheetLoaded(opened(), 100), 300, 150), 200);
        for (const sheet of [helloFirst, heightFirst]) expect(sheetStands(sheet, 200)).toMatchObject({ shown: true, height: 300 });
    });
    it("is drawn before its frame's load is heard, and takes nothing until it is", () => {
        const early = sheetSaid(sheetGreeted(opened(), 150), 300, 200);
        for (const now of [200, 200 + HOLD, 1e9]) expect(sheetStands(early, now)).toEqual({ shown: true, held: true, height: 300, again: undefined });
        expect(sheetStands(sheetLoaded(early, 5000), 5000 + HOLD)).toMatchObject({ shown: true, held: false });
    });
    it("is given the height the page said, to the whole pixel above and within the sheet's bounds", () => {
        const said = (height: unknown) => sheetStands(sheetSaid(opened(), height, 10), 10).height;
        expect(said(411.2)).toBe(412);
        expect(said(1)).toBe(ASK_SHEET.least);
        expect(said(1e12)).toBe(ASK_SHEET.most);
    });
    it("is not drawn for what is not a height: nothing is taken of it", () => {
        const greeted = sheetGreeted(sheetLoaded(opened(), 100), 150);
        for (const said of NOT_A_HEIGHT) {
            const after = sheetSaid(greeted, said, 200);
            expect(after).toBe(greeted);
            expect(sheetStands(after, 1e9)).toEqual({ shown: false, held: true, height: undefined, again: undefined });
        }
    });
});

describe("when the page in the sheet takes a press or a key", () => {
    it("takes none until the sheet has stood still for the hold's whole time, and says when that is", () => {
        expect(sheetStands(up(), 200)).toEqual({ shown: true, held: true, height: 300, again: 200 + HOLD });
        expect(sheetStands(up(), 200 + HOLD - 1)).toEqual({ shown: true, held: true, height: 300, again: 200 + HOLD });
        expect(sheetStands(up(), 200 + HOLD)).toEqual({ shown: true, held: false, height: 300, again: undefined });
        expect(sheetStands(up(), 1e9)).toEqual({ shown: true, held: false, height: 300, again: undefined });
    });
    it("counts the time from the last of the load, the hello and the height", () => {
        const loadLast = sheetLoaded(sheetGreeted(sheetSaid(opened(), 300, 120), 150), 900);
        const helloLast = sheetGreeted(sheetLoaded(sheetSaid(opened(), 300, 120), 130), 700);
        for (const [sheet, last] of [[loadLast, 900], [helloLast, 700], [up(), 200]] as const) {
            expect(sheetStands(sheet, last + HOLD - 1)).toMatchObject({ held: true, again: last + HOLD });
            expect(sheetStands(sheet, last + HOLD)).toMatchObject({ held: false, again: undefined });
        }
    });
    it("takes none again for the hold's whole time when the page says another height, long after the first hold ended", () => {
        expect(sheetStands(up(), 5000).held).toBe(false);
        const grown = sheetSaid(up(), 352, 5000);
        expect(sheetStands(grown, 5000)).toEqual({ shown: true, held: true, height: 352, again: 5000 + HOLD });
        expect(sheetStands(grown, 5000 + HOLD - 1)).toEqual({ shown: true, held: true, height: 352, again: 5000 + HOLD });
        expect(sheetStands(grown, 5000 + HOLD)).toEqual({ shown: true, held: false, height: 352, again: undefined });
        // (A sheet that is made lower moved as much as one that is made taller.)
        const lower = sheetSaid(up(), 240, 5000);
        expect(sheetStands(lower, 5000 + HOLD - 1)).toMatchObject({ held: true, height: 240 });
    });
    it("counts from the LAST change where the height changes again while the page is held", () => {
        const twice = sheetSaid(sheetSaid(up(), 352, 5000), 400, 5000 + HOLD - 200);
        // (Where the hold of the first change would have ended, it has not.)
        expect(sheetStands(twice, 5000 + HOLD)).toEqual({ shown: true, held: true, height: 400, again: 5000 + 2 * HOLD - 200 });
        expect(sheetStands(twice, 5000 + 2 * HOLD - 201)).toMatchObject({ held: true });
        expect(sheetStands(twice, 5000 + 2 * HOLD - 200)).toMatchObject({ held: false, again: undefined });
        // (And within the first hold of all: the sheet came up at 200, and moved at 1000.)
        const early = sheetSaid(up(), 352, 1000);
        expect(sheetStands(early, 200 + HOLD)).toMatchObject({ held: true, again: 1000 + HOLD });
        expect(sheetStands(early, 1000 + HOLD)).toMatchObject({ held: false });
    });
    it("is not held again by the height the sheet already has, said again", () => {
        for (const same of [300, 299.2]) {
            const again = sheetSaid(up(), same, 5000);
            expect(again).toEqual(up());
            expect(sheetStands(again, 5000)).toEqual({ shown: true, held: false, height: 300, again: undefined });
        }
        // (Two heights under the least are the one height the sheet has for either.)
        const least = sheetSaid(sheetGreeted(sheetLoaded(opened(), 100), 150), 90, 200);
        expect(sheetStands(sheetSaid(least, 120, 5000), 5000)).toEqual({ shown: true, held: false, height: ASK_SHEET.least, again: undefined });
    });
    it("is not held again, and keeps its height, for what is not a height", () => {
        for (const said of NOT_A_HEIGHT) {
            const after = sheetSaid(up(), said, 5000);
            expect(after).toEqual(up());
            expect(sheetStands(after, 5000)).toEqual({ shown: true, held: false, height: 300, again: undefined });
        }
    });
    it("is not held again by a hello or a load heard a second time", () => {
        expect(sheetStands(sheetGreeted(up(), 5000), 5000)).toEqual({ shown: true, held: false, height: 300, again: undefined });
        expect(sheetStands(sheetLoaded(up(), 5000), 5000)).toEqual({ shown: true, held: false, height: 300, again: undefined });
    });
});

describe("the keys of the page in the sheet: while it is first held, and when it is held again", () => {
    it("may not have them before it is drawn, nor while it is first held, however its height changes meanwhile", () => {
        expect(sheetKeyed(sheetGreeted(sheetLoaded(opened(), 100), 150), 1e9)).toBe(false);
        for (const now of [200, 200 + HOLD - 1]) expect(sheetKeyed(up(), now)).toBe(false);
        // (The sheet came up at 200 and moved at 1000, before it was ever free: that is its first hold still.)
        const early = sheetSaid(up(), 352, 1000);
        for (const now of [1000, 200 + HOLD, 1000 + HOLD - 1]) expect(sheetKeyed(early, now)).toBe(false);
    });
    it("may have them from the moment its first hold ends", () => {
        expect(sheetKeyed(up(), 200 + HOLD)).toBe(true);
        expect(sheetKeyed(up(), 1e9)).toBe(true);
        expect(sheetKeyed(sheetSaid(up(), 352, 1000), 1000 + HOLD)).toBe(true);
    });
    it("keeps them when its height changes after that: held again, it takes no press, and a key still goes to what has the keys", () => {
        const grown = sheetSaid(up(), 352, 5000);
        for (const now of [5000, 5000 + HOLD - 1]) expect([sheetStands(grown, now).held, sheetKeyed(grown, now)]).toEqual([true, true]);
        expect([sheetStands(grown, 5000 + HOLD).held, sheetKeyed(grown, 5000 + HOLD)]).toEqual([false, true]);
    });
    it("keeps them where the height changes again while it is held again", () => {
        const twice = sheetSaid(sheetSaid(up(), 352, 5000), 400, 5000 + HOLD - 200);
        for (const now of [5000 + HOLD - 200, 5000 + HOLD, 5000 + 2 * HOLD - 201]) expect([sheetStands(twice, now).held, sheetKeyed(twice, now)]).toEqual([true, true]);
    });
    it("is first held to the millisecond: a height that changes at the moment the first hold ends holds it AGAIN, one a millisecond sooner holds it FIRST still", () => {
        expect(sheetKeyed(sheetSaid(up(), 352, 200 + HOLD), 200 + HOLD)).toBe(true);
        const sooner = sheetSaid(up(), 352, 200 + HOLD - 1);
        expect(sheetKeyed(sooner, 200 + 2 * HOLD - 2)).toBe(false);
        expect(sheetKeyed(sooner, 200 + 2 * HOLD - 1)).toBe(true);
    });
    it("may have none once it went elsewhere, whatever it had", () => {
        expect(sheetKeyed(sheetGone(up()), 1e9)).toBe(false);
        expect(sheetKeyed(sheetGone(sheetSaid(up(), 352, 5000)), 5000)).toBe(false);
    });
});

describe("a page that went elsewhere in the sheet's frame", () => {
    it("is not drawn and takes nothing from then on, whatever it says after", () => {
        const gone = sheetGone(up());
        expect(sheetStands(gone, 1e9)).toEqual({ shown: false, held: true, height: 300, again: undefined });
        const says = sheetSaid(sheetGreeted(sheetLoaded(gone, 6000), 6001), 500, 6002);
        expect(sheetStands(says, 1e9)).toEqual({ shown: false, held: true, height: 300, again: undefined });
        // (Gone before it ever greeted: the same.)
        const never = sheetSaid(sheetGreeted(sheetLoaded(sheetGone(opened()), 100), 150), 300, 200);
        expect(sheetStands(never, 1e9)).toEqual({ shown: false, held: true, height: undefined, again: undefined });
    });
});

describe("Home's hold and the time a page's own buttons must have stood (the library's figure)", () => {
    /** A sheet held for Home's hold, whose frame loaded and whose page said hello and its height, all at 1000. */
    const up = () => sheetSaid(sheetGreeted(sheetLoaded(sheetCameIn(sheetOpened(ASK_HOLD_MS)), 1000), 1000), 300, 1000);
    it("still holds the page when the page's own buttons have stood for their time, and for Home's margin after it: a page that heard of the move late is ready when Home lets go", () => {
        expect(sheetStands(up(), 1000 + STANDING_MS).held).toBe(true);
        expect(sheetStands(up(), 1000 + STANDING_MS + 199).held).toBe(true);
    });
    it("lets go when that margin is over, and no later", () => {
        expect(sheetStands(up(), 1000 + STANDING_MS + 200).held).toBe(false);
    });
});

describe("a sheet that is still coming in", () => {
    /** Its frame loaded at 100, its page said hello at 150 and that it is 300 tall at 200; nothing was said of its coming-in. */
    const coming = () => sheetSaid(sheetGreeted(sheetLoaded(sheetOpened(HOLD), 100), 150), 300, 200);
    it("is drawn and takes no press and no key, however long ago the hold's time passed, and no clock ends that", () => {
        for (const now of [200, 200 + HOLD, 200 + HOLD + 60_000]) expect(sheetStands(coming(), now)).toEqual({ shown: true, held: true, height: 300, again: undefined });
    });
    it("takes a press the moment it has come in, where the hold's time has passed by then", () => {
        expect(sheetStands(sheetCameIn(coming()), 200 + HOLD + 500)).toEqual({ shown: true, held: false, height: 300, again: undefined });
    });
    it("is held for the hold's whole time all the same where it came in sooner: until the later of the two", () => {
        const came = sheetCameIn(sheetCameIn(coming()));
        expect(sheetStands(came, 200 + HOLD - 1)).toEqual({ shown: true, held: true, height: 300, again: 200 + HOLD });
        expect(sheetStands(came, 200 + HOLD).held).toBe(false);
    });
});
