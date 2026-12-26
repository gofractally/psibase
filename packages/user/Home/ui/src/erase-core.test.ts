// "ERASE WHAT THIS BROWSER KEPT" IN HOME'S SETTINGS (erase-core.ts, the rules; erase-settings.ts, the rows;
// gofractally/psibase#3342). The supervisor's side is the test's hand: whether its frame takes the word, and what it
// answers and when.
//   - the first press asks and erases nothing; "Cancel" puts the question away; "Erase" sends the word once;
//   - while it runs nothing more is taken, and nothing ends it but the frame's answer;
//   - "Erased" is said only on the frame's answer that all is gone; any other answer is said as a failure in Home's
//     own words;
//   - where the word would not be taken the press is disabled, with the reason;
//   - what was asked or said stays only while its section is in view.
import { describe, expect, it } from "vitest";

import { type EraseShown, erasedOf, erasing } from "./erase-core";
import { ERASE_ASK, ERASE_NO, ERASE_YES, eraseRows } from "./erase-settings";
import type { ErasedSaid, ErasedWhy } from "./hooks";

const WHYS: ErasedWhy[] = ["not-erased", "not-the-dock", "not-taken", "refused", "interrupted"];
const turn = async () => {
    for (let i = 0; i < 4; ++i) await Promise.resolve();
};

/**
 * The rules on a supervisor of the test's own. `taken`: what its frame said of the word before Home asked (undefined:
 * it has not come up). `tell`: it says so now. `sent`: each word that was sent, as the way to answer it. `drawn`: what
 * was shown each time whoever draws was told. `erased`: what was shown each time Home was told that all is gone.
 */
const made = (taken?: boolean) => {
    const sent: { answer(said: ErasedSaid): void; fail(why: Error): void }[] = [];
    const drawn: EraseShown[] = [];
    const erased: EraseShown[] = [];
    const hears: ((taken: boolean) => void)[] = [];
    let stopped = 0;
    const model = erasing(
        {
            eraseTaken: (onSaid) => {
                hears.push(onSaid);
                if (taken !== undefined) onSaid(taken);
                return () => void stopped++;
            },
            eraseKept: () => new Promise<ErasedSaid>((answer, fail) => void sent.push({ answer, fail })),
        },
        () => void drawn.push(model.shown()),
        () => void erased.push(model.shown()),
    );
    return { model, sent, drawn, erased, tell: (now: boolean) => hears.forEach((hear) => hear(now)), stopped: () => stopped };
};
/** As far as the question, in view. */
const asked = () => {
    const m = made(true);
    m.model.seen(true);
    m.model.ask();
    return m;
};
/** As far as the word sent. */
const running = () => {
    const m = asked();
    void m.model.yes();
    return m;
};

describe("where the word would not be taken: the press is disabled, with the reason", () => {
    it("THE FRAME HAS NOT COME UP: disabled, for that reason; no press is taken, nothing is sent and nothing drawn anew", () => {
        const m = made();
        m.model.ask();
        const yes = m.model.yes();
        m.model.cancel();
        expect(m.model.shown()).toEqual({ is: "disabled", why: "not-up" });
        expect([yes, m.sent.length, m.drawn]).toEqual([undefined, 0, []]);
    });
    it("ITS HELLO DOES NOT NAME THE WORD: disabled, for that other reason; no press is taken and nothing is sent", () => {
        const m = made(false);
        m.model.ask();
        const yes = m.model.yes();
        expect(m.model.shown()).toEqual({ is: "disabled", why: "not-taken" });
        expect([yes, m.sent.length]).toEqual([undefined, 0]);
    });
    it("the frame comes up and takes the word: the press is ready, and whoever draws is told", () => {
        const m = made();
        m.tell(true);
        expect([m.model.shown(), m.drawn]).toEqual([{ is: "ready" }, [{ is: "ready" }]]);
    });
    it("the frame comes up and does not: disabled for that reason, and whoever draws is told", () => {
        const m = made();
        m.tell(false);
        expect(m.drawn).toEqual([{ is: "disabled", why: "not-taken" }]);
    });
    it("said by the time Home asks (inside the call that asks): ready at once, and nobody is told to draw for it", () => {
        const m = made(true);
        expect([m.model.shown(), m.drawn]).toEqual([{ is: "ready" }, []]);
    });
    it("said a second time the same: nobody is told to draw", () => {
        const m = made();
        m.tell(true);
        m.tell(true);
        expect(m.drawn).toHaveLength(1);
    });
});

describe("THE FIRST PRESS ASKS, AND ERASES NOTHING", () => {
    it("the question is up, whoever draws is told, and nothing is sent", () => {
        const m = made(true);
        m.model.ask();
        expect([m.model.shown(), m.drawn, m.sent.length]).toEqual([{ is: "asked" }, [{ is: "asked" }], 0]);
    });
    it('"Cancel": the question is put away, whoever draws is told, and nothing is sent', () => {
        const m = asked();
        m.model.cancel();
        expect([m.model.shown(), m.drawn, m.sent.length]).toEqual([{ is: "ready" }, [{ is: "asked" }, { is: "ready" }], 0]);
    });
    it('"Erase" WITH NO QUESTION UP sends nothing: it is done on the second press only', () => {
        const m = made(true);
        const yes = m.model.yes();
        expect([yes, m.model.shown(), m.sent.length]).toEqual([undefined, { is: "ready" }, 0]);
    });
    it('"Cancel" with no question up changes nothing', () => {
        const m = made(true);
        m.model.cancel();
        expect(m.drawn).toEqual([]);
    });
});

describe('"Erase": the word is sent, and it runs until the frame answers', () => {
    it("sent ONCE; it is running, and whoever draws is told", () => {
        const m = running();
        expect([m.sent.length, m.model.shown(), m.drawn.at(-1)]).toEqual([1, { is: "running" }, { is: "running" }]);
    });
    it('WHILE IT RUNS NOTHING IS TAKEN: not "Erase" again, not "Cancel", not the first press; an erasing under way is not taken back', async () => {
        const m = running();
        const before = m.drawn.length;
        const again = m.model.yes();
        m.model.cancel();
        m.model.ask();
        await turn();
        expect([again, m.sent.length, m.model.shown(), m.drawn.length - before]).toEqual([undefined, 1, { is: "running" }, 0]);
    });
    it("NOTHING IS SAID BEFORE THE FRAME'S ANSWER: it is running for as long as the frame says nothing, and Home is not told that anything is gone", async () => {
        const m = running();
        await turn();
        expect([m.model.shown(), m.erased]).toEqual([{ is: "running" }, []]);
    });
    it("it is running also where the frame is since said not to take the word: what is under way is under way", () => {
        const m = running();
        m.tell(false);
        expect(m.model.shown()).toEqual({ is: "running" });
    });
});

describe('"ERASED" IS SAID ONLY ON THE FRAME\'S ANSWER THAT ALL OF IT IS GONE', () => {
    it("the answer: erased; whoever draws is told, and Home is told ONCE that all is gone, when that is what is shown", async () => {
        const m = running();
        m.sent[0].answer({ ok: true });
        await turn();
        expect([m.model.shown(), m.drawn.at(-1), m.erased]).toEqual([{ is: "erased" }, { is: "erased" }, [{ is: "erased" }]]);
    });
    it.each(WHYS)("any other answer (%s) is a failure with its reason: not erased, and Home is NOT told that anything is gone", async (why) => {
        const m = running();
        m.sent[0].answer({ ok: false, why });
        await turn();
        expect([m.model.shown(), m.drawn.at(-1), m.erased]).toEqual([{ is: "failed", why }, { is: "failed", why }, []]);
    });
    it("no answer at all (the asking failed): a failure, not erased", async () => {
        const m = running();
        m.sent[0].fail(new Error("gone"));
        await turn();
        expect([m.model.shown(), m.erased]).toEqual([{ is: "failed", why: "refused" }, []]);
    });
    it.each([{ ok: true } as ErasedSaid, { ok: false, why: "not-erased" } as ErasedSaid])("after an answer (%o) the first press asks again, and a second erasing is sent on its second press", async (said) => {
        const m = running();
        m.sent[0].answer(said);
        await turn();
        m.model.ask();
        const before = m.sent.length;
        void m.model.yes();
        expect([before, m.sent.length, m.model.shown()]).toEqual([1, 2, { is: "running" }]);
    });
});

describe("WHAT WAS ASKED OR SAID STAYS ONLY WHILE ITS SECTION IS IN VIEW", () => {
    it("a question that is up is put away when the section goes out of view: back in view, the first press is there, and nothing was sent", () => {
        const m = asked();
        m.model.seen(false);
        m.model.seen(true);
        expect([m.model.shown(), m.model.yes(), m.sent.length]).toEqual([{ is: "ready" }, undefined, 0]);
    });
    it.each([{ ok: true } as ErasedSaid, { ok: false, why: "not-the-dock" } as ErasedSaid])("what was said of the last erasing (%o) is said no longer once the section went out of view", async (said) => {
        const m = running();
        m.sent[0].answer(said);
        await turn();
        m.model.seen(false);
        m.model.seen(true);
        expect(m.model.shown()).toEqual({ is: "ready" });
    });
    it("AN ERASING UNDER WAY GOES ON out of view, and is running when the section is back", () => {
        const m = running();
        m.model.seen(false);
        m.model.seen(true);
        expect(m.model.shown()).toEqual({ is: "running" });
    });
    it("one that ended while its section was out of view is said when the section is next in view, however often that was said meanwhile; and no longer once it went out again", async () => {
        const m = running();
        m.model.seen(false);
        m.sent[0].answer({ ok: true });
        await turn();
        m.model.seen(false);
        m.model.seen(false);
        m.model.seen(true);
        const back = m.model.shown();
        m.model.seen(false);
        expect([back, m.model.shown()]).toEqual([{ is: "erased" }, { is: "ready" }]);
    });
});

describe("let go of", () => {
    it("`stop` lets go of what the frame says of the word", () => {
        const m = made(true);
        m.model.stop();
        expect(m.stopped()).toBe(1);
    });
});

describe("the frame's answer, as Home holds it (`erasedOf`)", () => {
    it("all of it is gone: only the frame's own yes", () => {
        expect(erasedOf({ kind: "reply", id: 4, ok: true })).toEqual({ ok: true });
    });
    it.each(["not-erased", "not-the-dock"] as const)("its word for a failure (%s) is kept; which parts were left is not", (why) => {
        expect(erasedOf({ kind: "reply", id: 4, ok: false, why, left: ["rows"] })).toEqual({ ok: false, why });
    });
    it.each([
        ["a word Home does not know", { ok: false, why: "too-soon" }],
        ["one of Home's own words, which the frame does not say", { ok: false, why: "not-taken" }],
        ["no word", { ok: false }],
        ["a yes that is not the frame's yes", { ok: "true" }],
        ["a yes with a word for a failure beside it", { ok: true, why: "not-erased" }],
        ["nothing", undefined],
        ["text", "ok"],
    ])("%s is a failure, and never a yes", (_name, payload) => {
        expect(erasedOf(payload)).toEqual({ ok: false, why: "refused" });
    });
});

// THE ROWS OF THE SETTINGS (erase-settings.ts), built with the page's own way of making an element: here one that
// keeps what it was asked for.
describe("the rows of Home's settings", () => {
    type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
    const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof eraseRows>[0];
    const rows = (shown: EraseShown) => eraseRows(el, shown) as unknown as Made[];
    const RULE: Made = { tag: "div", attrs: { class: "rule" }, kids: [] };
    /** The first press: what is erased and that it cannot be undone, in the press itself. */
    const first = (more: Record<string, string> = {}): Made => ({
        tag: "button",
        attrs: { class: "item", type: "button", id: "erase-kept", "data-do": ERASE_ASK, ...more },
        kids: [{ tag: "div", attrs: {}, kids: ["Erase what this browser kept", { tag: "small", attrs: {}, kids: ["Contacts, approvals and other things apps saved on this device. This cannot be undone."] }] }],
    });
    /** The question with its two presses. */
    const question = (yes: Made, no: Made): Made => ({
        tag: "div",
        attrs: { class: "choice", id: "erase-confirm", role: "group", "aria-labelledby": "erase-ask" },
        kids: [
            { tag: "span", attrs: { id: "erase-ask" }, kids: ["Erase it for every account in this browser?"] },
            { tag: "div", attrs: { class: "row" }, kids: [yes, no] },
        ],
    });

    it("ready: a rule, then the one press, which asks; nothing is said under it", () => {
        expect(rows({ is: "ready" })).toEqual([RULE, first()]);
    });
    it('asked: in the first press\'s place the question, for every account, with "Erase" and "Cancel"; both are taken', () => {
        expect(rows({ is: "asked" })).toEqual([
            RULE,
            question({ tag: "button", attrs: { class: "press", type: "button", id: "erase-yes", "data-do": ERASE_YES }, kids: ["Erase"] }, { tag: "button", attrs: { class: "press quiet", type: "button", id: "erase-no", "data-do": ERASE_NO }, kids: ["Cancel"] }),
        ]);
    });
    it('RUNNING: the progress is on the press itself ("Erase" is busy, with the browser\'s own bar that moves in it) and it is not taken; "Cancel" is not taken either', () => {
        expect(rows({ is: "running" })).toEqual([
            RULE,
            question(
                { tag: "button", attrs: { class: "press", type: "button", id: "erase-yes", "data-do": ERASE_YES, disabled: "", "aria-busy": "true" }, kids: ["Erase", { tag: "progress", attrs: { "aria-label": "Erasing" }, kids: [] }] },
                { tag: "button", attrs: { class: "press quiet", type: "button", id: "erase-no", "data-do": ERASE_NO, disabled: "" }, kids: ["Cancel"] },
            ),
        ]);
    });
    it("erased: the first press again, and under it, as a line of plain words that is announced, that nothing is left", () => {
        expect(rows({ is: "erased" })).toEqual([RULE, first(), { tag: "p", attrs: { class: "said", id: "erase-said", role: "status" }, kids: ["Erased. Nothing the apps saved is left in this browser."] }]);
    });
    it.each([
        ["not-erased", "Not everything could be erased. Close other tabs of this network and try again."],
        ["not-the-dock", "Nothing was erased. This works only where Home is open in a tab or window of its own."],
        ["not-taken", "Nothing was erased."],
        ["refused", "Nothing was erased."],
        // (The frame's document was loaded anew while it erased: nobody knows what is gone, and neither is said.)
        ["interrupted", "The erasing was interrupted. Try again."],
    ] as const)("failed (%s): the first press again, and under it Home's own sentence and nothing else, as an alert (not the frame's word, and not that it is erased)", (why, sentence) => {
        expect(rows({ is: "failed", why })).toEqual([RULE, first(), { tag: "p", attrs: { class: "said", id: "erase-said", role: "alert" }, kids: [sentence] }]);
    });
    it.each([
        ["not-up", "Home has not finished starting."],
        ["not-taken", "This network cannot erase from here yet."],
    ] as const)("DISABLED (%s): the press is not taken, and the reason stands under it and is what describes it", (why, sentence) => {
        expect(rows({ is: "disabled", why })).toEqual([RULE, first({ disabled: "", "aria-describedby": "erase-said" }), { tag: "p", attrs: { class: "said", id: "erase-said" }, kids: [sentence] }]);
    });
    it("what each of the three presses is of has a name of its own", () => {
        expect(new Set([ERASE_ASK, ERASE_YES, ERASE_NO]).size).toBe(3);
    });
});
