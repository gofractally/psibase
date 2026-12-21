import { describe, expect, it } from "vitest";

import { holdAsk } from "./ask-hold-frame";

// (Each of these is held against faults planted in ask-hold-frame.ts: src/ask-hold.faults.mjs. What a browser makes of
// `inert`, of the pointer and of the keys is not shown here: the walk of the dummy-hooks page presses a played page,
// e2e/approvals-mock.mjs.)
const HOLD = 1200;

/** A sheet, a frame and a clock that only say what was done to them, in order (`did`); the clock stands still but for `pass`. */
const made = (more: { pressable?: () => boolean; before?: Record<string, string>; moving?: ("body" | "above" | "for ever")[] } = {}) => {
    const did: string[] = [];
    /** What moves the frame's boxes: each waits to be told that it ended, or was taken back. */
    const waits: { ended: () => void; back: () => void }[] = [];
    const moves = (where: "body" | "above") =>
        (more.moving ?? [])
            .filter((one) => (one === "for ever" ? where === "body" : one === where))
            .map((one) => ({
                finished: { then: (ended: () => void, back: () => void) => void waits.push({ ended, back }) },
                effect: { getComputedTiming: () => ({ endTime: one === "for ever" ? Number.POSITIVE_INFINITY : 200 }) },
            }));
    /** The sheet's body, and the sheet over it (which says nothing of what moves it: nothing does). */
    const boxes = { getAnimations: () => moves("body"), parentElement: { getAnimations: () => moves("above"), parentElement: { parentElement: null } } };
    let now = 1000;
    const due: { at: number; run: () => void }[] = [];
    const body = { is: "body" };
    const close = { is: "close" };
    let keys: unknown;
    const header = {
        focus(options?: { preventScroll?: boolean }): void {
            did.push(`keys to the title bar ${JSON.stringify(options ?? null)}`);
            keys = header;
        },
    };
    keys = header;
    const marks: { waiting?: string } = {};
    const frame = {
        dataset: new Proxy(marks, {
            set: (to, name, value) => (Reflect.get(to, name) !== value && did.push("covered"), Reflect.set(to, name, value)),
            deleteProperty: (to, name) => (name in to && did.push("uncovered"), Reflect.deleteProperty(to, name)),
        }),
        inert: false,
        toggleAttribute(name: string, force?: boolean): boolean {
            if (name !== "inert" || force === undefined) throw new Error(`not expected: ${name}`);
            if (frame.inert !== force) did.push(force ? "inert" : "takes");
            return (frame.inert = force);
        },
        focus(options?: { preventScroll?: boolean }): void {
            did.push(`keys to the frame ${JSON.stringify(options ?? null)}`);
            keys = frame;
        },
        contentWindow: { focus: (): void => void did.push("the page's window has the focus") },
        parentElement: boxes,
    };
    const sheet = {
        vars: { ...more.before },
        hold: false,
        style: {
            setProperty(name: string, value: string): void {
                if (sheet.vars[name] !== value) did.push(`${name}: ${value}`);
                sheet.vars[name] = value;
            },
            removeProperty: (name: string): void => void delete sheet.vars[name],
        },
        classList: {
            toggle(name: string, force?: boolean): boolean {
                if (name !== "hold" || force === undefined) throw new Error(`not expected: ${name}`);
                if (sheet.hold !== force) did.push(force ? "hold" : "no hold");
                return (sheet.hold = force);
            },
        },
    };
    let drawn = 0;
    const hold = holdAsk({
        sheet,
        frame,
        holdMs: HOLD,
        clock: {
            now: () => now,
            later: (run, ms) => {
                const one = { at: now + ms, run };
                due.push(one);
                return one;
            },
            never: (one) => void (due.includes(one as (typeof due)[number]) && due.splice(due.indexOf(one as (typeof due)[number]), 1)),
        },
        pressable: more.pressable ?? (() => true),
        keys: () => keys,
        bar: header,
        nowhere: body,
        drawn: () => void drawn++,
    });
    return {
        hold,
        frame,
        sheet,
        did,
        places: { body, header, close },
        /** What moves the frame's boxes, in the order it was asked for: each is told it ended, or that it was taken back. */
        moving: waits,
        waits: () => due.map((one) => one.at),
        drawn: () => drawn,
        keys: () => keys,
        keysTo: (to: unknown) => void (keys = to),
        /** What was done since this was last asked. */
        since: () => did.splice(0),
        /** The clock goes on by `ms`: what was to be run by then is run, in its order. */
        pass(ms: number) {
            const to = now + ms;
            for (let next = due.filter((one) => one.at <= to).sort((a, b) => a.at - b.at)[0]; next; next = due.filter((one) => one.at <= to).sort((a, b) => a.at - b.at)[0]) {
                due.splice(due.indexOf(next), 1);
                now = Math.max(now, next.at);
                next.run();
            }
            now = to;
        },
        /** The clock goes on by `ms` and NOTHING that was to be run by then is run yet: a look that comes late. */
        late: (ms: number) => void (now += ms),
        /** A press on the sheet's own body, as it is told: how many times it was kept from what a press does by itself (taking the keys). */
        press: () => {
            const press = { kept: 0, preventDefault: () => void press.kept++ };
            return press;
        },
    };
};
/** A sheet whose frame loaded, whose page said hello and that it is 300 tall, all at one moment: drawn, and held from then. */
const up = (more?: Parameters<typeof made>[0]) => {
    const a = made(more);
    a.hold.up();
    a.hold.loaded();
    a.hold.greeted();
    a.hold.said(300);
    return a;
};
/** The same, the hold's time later: the page takes presses and has the keys. */
const free = () => {
    const a = up();
    a.pass(HOLD);
    a.since();
    return a;
};

describe("the frame of the page in the sheet, before the page is drawn", () => {
    it("is covered, takes nothing, and the sheet says wait, from the moment it is made", () => {
        const a = made();
        expect(a.frame.dataset.waiting).toBe("1");
        expect(a.frame.inert).toBe(true);
        expect(a.sheet.hold).toBe(true);
        expect(a.sheet.vars).toEqual({});
        expect(a.hold.shown).toBe(false);
    });
    it("starts with the style sheet's own height: nothing is left of the height of the sheet before", () => {
        const a = made({ before: { "--ask-h": "579px", "--ask-w": "520px" } });
        expect(a.sheet.vars).toEqual({ "--ask-w": "520px" });
    });
    it("stays covered at the page's hello while no height was said, however long that lasts", () => {
        const a = made();
        a.hold.loaded();
        a.hold.greeted();
        a.pass(60_000);
        expect(a.frame.dataset.waiting).toBe("1");
        expect(a.frame.inert).toBe(true);
        expect(a.sheet.hold).toBe(true);
        expect(a.hold.shown).toBe(false);
        expect(a.drawn()).toBe(0);
        expect(a.did.filter((what) => what.startsWith("keys to"))).toEqual([]);
    });
    it("stays covered for a height while the hello was not taken, and the sheet has the height meanwhile", () => {
        const a = made();
        a.hold.loaded();
        a.hold.said(300);
        expect(a.frame.dataset.waiting).toBe("1");
        expect(a.sheet.vars).toEqual({ "--ask-h": "300px" });
        expect(a.hold.shown).toBe(false);
    });
    it("is uncovered once both are in, and the sheet has the height BEFORE the frame is uncovered", () => {
        const a = made();
        a.hold.loaded();
        a.hold.greeted();
        a.since();
        a.hold.said(411.2);
        expect(a.since()).toEqual(["--ask-h: 412px", "uncovered"]);
        expect(a.frame.dataset.waiting).toBeUndefined();
        expect(a.hold.shown).toBe(true);
        expect(a.drawn()).toBe(1);
        // (And where the height was said first, the hello uncovers it.)
        const b = made();
        b.hold.loaded();
        b.hold.said(300);
        b.since();
        b.hold.greeted();
        expect(b.since()).toEqual(["uncovered"]);
        expect(b.sheet.vars).toEqual({ "--ask-h": "300px" });
    });
    it("is not uncovered, and the sheet is left as it is, for what is not a height", () => {
        const a = made();
        a.hold.loaded();
        a.hold.greeted();
        for (const said of [undefined, null, "400", Number.NaN, Number.POSITIVE_INFINITY, 0, -40]) a.hold.said(said);
        expect(a.frame.dataset.waiting).toBe("1");
        expect(a.sheet.vars).toEqual({});
    });
});

describe("the page that was just drawn", () => {
    it("takes no press and no key, and is given no keys, until the sheet has stood still for the hold's whole time", () => {
        const a = up();
        expect([a.frame.inert, a.sheet.hold]).toEqual([true, true]);
        expect(a.since().filter((what) => what.startsWith("keys to") || what.startsWith("the page's window"))).toEqual([]);
        expect(a.keys()).toBe(a.places.header);
        a.pass(HOLD - 1);
        // (Looked at again in between, for a hello said twice: the time is still the sheet's, not the look's.)
        a.hold.greeted();
        expect(a.since()).toEqual([]);
        expect([a.frame.inert, a.sheet.hold]).toEqual([true, true]);
        a.pass(1);
        expect([a.frame.inert, a.sheet.hold]).toEqual([false, false]);
    });
    it("is given the keys when the hold ends: the frame without anything being scrolled for it, then the page's own window", () => {
        const a = up();
        a.since();
        a.pass(HOLD);
        expect(a.since()).toEqual(["takes", "no hold", 'keys to the frame {"preventScroll":true}', "the page's window has the focus"]);
        expect(a.keys()).toBe(a.frame);
    });
    it("is given the keys from wherever the person left them to nobody: the page's body, the sheet's title bar, nowhere", () => {
        for (const place of ["body", "header", "nowhere"] as const) {
            const a = up();
            a.keysTo(place === "nowhere" ? null : a.places[place]);
            a.pass(HOLD);
            expect(a.keys()).toBe(a.frame);
        }
    });
    it("does not take the keys from where the person put them meanwhile", () => {
        const a = up();
        a.keysTo(a.places.close);
        a.since();
        a.pass(HOLD);
        expect(a.since()).toEqual(["takes", "no hold"]);
        expect(a.keys()).toBe(a.places.close);
    });
    it("is said to be drawn once", () => {
        const a = up();
        a.pass(HOLD);
        a.hold.said(352);
        a.pass(HOLD);
        a.hold.greeted();
        expect(a.drawn()).toBe(1);
    });
    it("stays without press and key after the hold where the page may not be pressed at all, and is given no keys", () => {
        const a = up({ pressable: () => false });
        a.since();
        a.pass(HOLD);
        expect(a.since()).toEqual(["no hold"]);
        expect(a.frame.inert).toBe(true);
    });
});

describe("the page whose sheet changes its height after it could be pressed", () => {
    it("keeps the keys and is not made inert: the sheet says wait and has the new height, at once, and nothing else is done", () => {
        const a = free();
        expect(a.keys()).toBe(a.frame);
        a.hold.said(352);
        expect(a.since()).toEqual(["--ask-h: 352px", "hold"]);
        expect(a.keys()).toBe(a.frame);
        expect([a.frame.inert, a.sheet.hold]).toEqual([false, true]);
        expect(a.frame.dataset.waiting).toBeUndefined();
    });
    it("says wait for the hold's whole time from the change, and nothing is done about the keys when that ends", () => {
        const a = free();
        a.hold.said(352);
        a.since();
        a.pass(HOLD - 1);
        expect(a.since()).toEqual([]);
        a.pass(1);
        expect(a.since()).toEqual(["no hold"]);
        expect(a.keys()).toBe(a.frame);
    });
    it("says wait from the LAST change where the height changes again meanwhile: three heights within 20 ms are held from the third", () => {
        const a = free();
        a.hold.said(561);
        a.pass(2);
        a.hold.said(578);
        a.pass(16);
        a.hold.said(579);
        a.since();
        // (Where the hold of the first of them would have ended.)
        a.pass(HOLD - 18);
        expect(a.since()).toEqual([]);
        expect([a.frame.inert, a.sheet.hold]).toEqual([false, true]);
        a.pass(17);
        expect([a.frame.inert, a.sheet.hold]).toEqual([false, true]);
        a.pass(1);
        expect([a.frame.inert, a.sheet.hold]).toEqual([false, false]);
        expect(a.sheet.vars).toEqual({ "--ask-h": "579px" });
    });
    it("waits with one look at a time, however many heights were said", () => {
        const a = free();
        expect(a.waits()).toEqual([]);
        a.hold.said(561);
        a.pass(2);
        a.hold.said(578);
        a.pass(16);
        a.hold.said(579);
        expect(a.waits()).toEqual([1000 + HOLD + 18 + HOLD]);
    });
    it("leaves the keys where the person had them when the change came, while it says wait and after: on the sheet's close, on its title bar, on the page's body, nowhere", () => {
        for (const place of ["close", "header", "body", "nowhere"] as const) {
            const a = free();
            const on = place === "nowhere" ? null : a.places[place];
            a.keysTo(on);
            a.hold.said(352);
            a.pass(HOLD);
            expect(a.since()).toEqual(["--ask-h: 352px", "hold", "no hold"]);
            expect(a.keys()).toBe(on);
        }
    });
    it("is left as it is by the height the sheet has, said again, and by what is not a height", () => {
        const a = free();
        for (const said of [300, 299.2, Number.NaN, 0, -1, "352"]) a.hold.said(said);
        expect(a.since()).toEqual([]);
        expect(a.waits()).toEqual([]);
    });
    it("is given the keys where the first hold's time was up and nobody had looked yet when the height changed: the first hold is over all the same, and the sheet says wait on", () => {
        const a = up();
        a.since();
        a.late(HOLD + 5);
        a.hold.said(352);
        expect(a.since()).toEqual(["--ask-h: 352px", "takes", 'keys to the frame {"preventScroll":true}', "the page's window has the focus"]);
        expect([a.frame.inert, a.sheet.hold]).toEqual([false, true]);
    });
});

describe("the sheet that is still coming in", () => {
    const FREED = ["takes", "no hold", 'keys to the frame {"preventScroll":true}', "the page's window has the focus"];
    it("holds its page while anything the frame is in still moves, however long ago the hold's time passed; and frees it the moment the last of it ended", () => {
        const a = up({ moving: ["body", "above"] });
        a.pass(HOLD + 60_000);
        expect([a.frame.inert, a.sheet.hold, a.moving.length]).toEqual([true, true, 2]);
        a.since();
        a.moving[1].ended();
        expect(a.since()).toEqual([]);
        a.moving[0].ended();
        expect(a.since()).toEqual(FREED);
    });
    it("holds its page for the hold's whole time all the same where it came in sooner", () => {
        const a = up({ moving: ["body"] });
        a.moving[0].ended();
        a.since();
        a.pass(HOLD - 1);
        expect(a.since()).toEqual([]);
        a.pass(1);
        expect(a.since()).toEqual(FREED);
    });
    it("has come in too where what moved it was taken back", () => {
        const a = up({ moving: ["body"] });
        a.pass(HOLD);
        a.since();
        a.moving[0].back();
        expect(a.since()).toEqual(FREED);
    });
    it("does not wait for what never ends", () => {
        const a = up({ moving: ["for ever"] });
        expect(a.moving.length).toBe(0);
        a.since();
        a.pass(HOLD);
        expect(a.since()).toEqual(FREED);
    });
    it("holds its page until it is said to be up: nothing is taken for come in before that", () => {
        const a = made();
        a.hold.loaded();
        a.hold.greeted();
        a.hold.said(300);
        a.pass(HOLD + 60_000);
        expect([a.frame.inert, a.sheet.hold]).toEqual([true, true]);
        a.since();
        a.hold.up();
        expect(a.since()).toEqual(FREED);
    });
    it("is not watched once the sheet came down", () => {
        const a = made({ moving: ["body"] });
        a.hold.end();
        a.hold.up();
        expect(a.moving.length).toBe(0);
    });
});

describe("the page that puts the keys on itself (the frame's being inert does not keep it from that)", () => {
    const BAR = 'keys to the title bar {"preventScroll":true}';
    it("has them taken back to the sheet's title bar while it is held as it was just drawn, and has them again when the hold ends", () => {
        const a = up();
        a.since();
        a.keysTo(a.frame);
        a.hold.keysMoved();
        expect(a.since()).toEqual([BAR]);
        expect(a.keys()).toBe(a.places.header);
        a.pass(HOLD);
        expect(a.keys()).toBe(a.frame);
    });
    it("keeps them while its sheet says wait for a changed height, from wherever it took them: nothing is taken back", () => {
        const a = free();
        a.hold.said(352);
        a.since();
        for (const after of [10, 400, HOLD - 411]) {
            a.pass(after);
            a.keysTo(a.places.header);
            a.keysTo(a.frame);
            a.hold.keysMoved();
            expect(a.since()).toEqual([]);
            expect(a.keys()).toBe(a.frame);
        }
    });
    it("has them taken back before it is drawn, after it went elsewhere, and where it may not be pressed at all", () => {
        const covered = made();
        const gone = free();
        gone.hold.gone();
        const read = up({ pressable: () => false });
        read.pass(HOLD);
        for (const a of [covered, gone, read]) {
            a.since();
            a.keysTo(a.frame);
            a.hold.keysMoved();
            expect(a.since()).toEqual([BAR]);
            expect(a.keys()).toBe(a.places.header);
        }
    });
    it("keeps them once it may be pressed", () => {
        const a = free();
        a.hold.keysMoved();
        expect(a.since()).toEqual([]);
        expect(a.keys()).toBe(a.frame);
    });
    it("is not what the keys are taken from where they moved to something else", () => {
        const a = up();
        a.since();
        for (const to of [a.places.close, a.places.body, null]) {
            a.keysTo(to);
            a.hold.keysMoved();
            expect(a.since()).toEqual([]);
            expect(a.keys()).toBe(to);
        }
    });
    it("has nothing taken from it once the sheet came down", () => {
        const a = up();
        a.hold.end();
        a.since();
        a.keysTo(a.frame);
        a.hold.keysMoved();
        expect(a.since()).toEqual([]);
        expect(a.keys()).toBe(a.frame);
    });
});

describe("a press on the sheet's own body, which lies over the page while the sheet says wait", () => {
    it("is kept from taking the keys from what has them: before the page is drawn, while it is first held, and while it is held again", () => {
        const covered = made();
        const first = up();
        const again = free();
        again.hold.said(352);
        for (const a of [covered, first, again]) {
            const press = a.press();
            a.hold.pressed(press);
            expect(press.kept).toBe(1);
        }
    });
    it("is left to the browser where the sheet does not say wait: the page is free, it went elsewhere, or the sheet came down", () => {
        const gone = up();
        gone.hold.gone();
        const down = up();
        down.hold.end();
        for (const a of [free(), gone, down]) {
            const press = a.press();
            a.hold.pressed(press);
            expect(press.kept).toBe(0);
        }
    });
});

describe("the page that went elsewhere, and the sheet that came down", () => {
    it("is covered again and takes nothing, whatever the page says after, and is given no keys", () => {
        const a = free();
        a.hold.gone();
        expect(a.since()).toEqual(["covered", 'keys to the title bar {"preventScroll":true}', "inert"]);
        expect(a.keys()).toBe(a.places.header);
        a.hold.greeted();
        a.hold.said(500);
        a.pass(60_000);
        expect(a.since()).toEqual([]);
        expect(a.sheet.vars).toEqual({ "--ask-h": "300px" });
        expect(a.hold.shown).toBe(false);
        // (Gone while it was held: nobody waits for it, and the sheet does not say wait.)
        const b = up();
        b.since();
        b.hold.gone();
        b.pass(60_000);
        expect(b.since()).toEqual(["covered", "no hold"]);
    });
    it("has nothing done to it once the sheet came down, and the sheet no longer says wait", () => {
        const a = up();
        a.since();
        a.hold.end();
        expect(a.since()).toEqual(["no hold"]);
        expect(a.waits()).toEqual([]);
        a.hold.said(352);
        a.hold.gone();
        a.pass(60_000);
        expect(a.since()).toEqual([]);
    });
});
