// HOW MUCH HISTORY THIS DEVICE KEEPS, THE QUESTION BEFORE A LIMIT IS LOWERED (signed-keep-core.ts): Home's own words
// and figures, and which question is up and when a press on it is taken. The supervisor's side is a hand here: its
// answer comes when the test gives it, or not at all.
//
// Every test here is held against planted faults (signed-keep.faults.mjs): one that no fault turns red is not kept.
import { describe, expect, it } from "vitest";

import type { SignedKeep, SignedKeepAsked, SignedKeepHooks, SignedKeepOver, SignedRemoves, SignedSaid } from "./hooks";
import { SIGNED_HOLD_MS, SIGNED_WORDS } from "./signed-core";
import { KEEP_WORDS, changesOf, daysOf, keepQuestions, lineOf, sizeOf, spaceOf, todayOf } from "./signed-keep-core";

const MB = 1024 * 1024;
const NONE: SignedKeep = { keepDays: 0, quota: 0 };
const LESS: SignedKeep = { keepDays: 90, quota: 50 * MB };
const GOES: SignedRemoves = { toPruned: 12, toRemembered: 3, bytes: 4_404_019 };
const question = (ask: number, app: string, more: Partial<SignedKeepAsked> = {}): SignedKeepAsked => ({ kind: "dock-signed-keep", session: 1, ask, app, account: "alice1", was: NONE, asked: LESS, removes: GOES, ...more });
const settled = async () => {
    for (let i = 0; i < 6; ++i) await Promise.resolve();
};

describe("a size, as a person writes one", () => {
    it.each([
        [1, "1 byte"],
        [900, "900 bytes"],
        [1023, "1,023 bytes"],
        [1536, "1.5 KB"],
        [4_404_019, "4.2 MB"],
        [50 * MB, "50 MB"],
        [256 * MB, "256 MB"],
        [129_394_278, "123 MB"],
        [1_073_741_823, "1 GB"],
        [1536 * MB, "1.5 GB"],
        [1500 * 1024 ** 4, "1,500 TB"],
    ])("%i bytes is %s", (bytes, said) => {
        expect(sizeOf(bytes)).toBe(said);
    });
});

describe("the two settings, as they are said", () => {
    it("no days set is no limit, never 0 days", () => {
        expect(daysOf(0)).toBe("no limit");
    });
    it("one day is a day", () => {
        expect(daysOf(1)).toBe("1 day");
    });
    it("days have their thousands apart", () => {
        expect([daysOf(90), daysOf(3650)]).toEqual(["90 days", "3,650 days"]);
    });
    it("no space set is no limit, never 0 bytes", () => {
        expect(spaceOf(0)).toBe("no limit");
    });
    it("a space is a size", () => {
        expect(spaceOf(50 * MB)).toBe("50 MB");
    });
});

describe("what changes", () => {
    it("both settings change: a line for each, the days first, the new value first and the present one after it", () => {
        expect(changesOf(NONE, LESS).map(lineOf)).toEqual(["Keep for 90 days (now: no limit)", "Use at most 50 MB (now: no limit)"]);
    });
    it("the new value and the present one are two parts of a line, each named for its setting", () => {
        expect(changesOf({ keepDays: 365, quota: 256 * MB }, { keepDays: 30, quota: 100 * MB })).toEqual([
            { id: "days", to: "Keep for 30 days", now: "now: 365 days" },
            { id: "space", to: "Use at most 100 MB", now: "now: 256 MB" },
        ]);
    });
    it("only the days change: the space is not said", () => {
        expect(changesOf({ keepDays: 0, quota: 256 * MB }, { keepDays: 30, quota: 256 * MB }).map(lineOf)).toEqual(["Keep for 30 days (now: no limit)"]);
    });
    it("only the space changes: the days are not said", () => {
        expect(changesOf({ keepDays: 30, quota: 256 * MB }, { keepDays: 30, quota: 100 * MB }).map(lineOf)).toEqual(["Use at most 100 MB (now: 256 MB)"]);
    });
    it("a limit of days that is taken away, while the space is lowered, is said as no time limit", () => {
        expect(changesOf({ keepDays: 30, quota: 0 }, { keepDays: 0, quota: 50 * MB }).map(lineOf)).toEqual(["No time limit (now: 30 days)", "Use at most 50 MB (now: no limit)"]);
    });
    it("a limit of space that is taken away, while the days are lowered, is said as no space limit", () => {
        expect(changesOf({ keepDays: 0, quota: 50 * MB }, { keepDays: 1, quota: 0 }).map(lineOf)).toEqual(["Keep for 1 day (now: no limit)", "No space limit (now: 50 MB)"]);
    });
});

describe("what would go today", () => {
    it("some would be kept in a shorter form and some only as their date: both are said, and what that frees", () => {
        expect(todayOf(GOES)).toBe("Today 12 transactions would be kept in a shorter form and 3 only as the date they were sent. That frees 4.2 MB.");
    });
    it("only a shorter form", () => {
        expect(todayOf({ toPruned: 5, toRemembered: 0, bytes: 40_475_034 })).toBe("Today 5 transactions would be kept in a shorter form. That frees 38.6 MB.");
    });
    it("only the date", () => {
        expect(todayOf({ toPruned: 0, toRemembered: 7, bytes: 1_153_434 })).toBe("Today 7 transactions would be kept only as the date they were sent. That frees 1.1 MB.");
    });
    it("one of each is one transaction, and the date it was sent", () => {
        expect(todayOf({ toPruned: 1, toRemembered: 1, bytes: 2048 })).toBe("Today 1 transaction would be kept in a shorter form and 1 only as the date it was sent. That frees 2 KB.");
    });
    it("one kept only as its date", () => {
        expect(todayOf({ toPruned: 0, toRemembered: 1, bytes: 232 })).toBe("Today 1 transaction would be kept only as the date it was sent. That frees 232 bytes.");
    });
    it("large counts have their thousands apart", () => {
        expect(todayOf({ toPruned: 12_480, toRemembered: 1_204_377, bytes: 1_035_417_190 })).toBe("Today 12,480 transactions would be kept in a shorter form and 1,204,377 only as the date they were sent. That frees 987 MB.");
    });
    it("where no space is freed, none is said", () => {
        expect(todayOf({ toPruned: 2, toRemembered: 0, bytes: 0 })).toBe("Today 2 transactions would be kept in a shorter form.");
    });
    it("no transaction counted and yet space freed (the supervisor says no such thing): the figure is said, not hidden", () => {
        expect(todayOf({ toPruned: 0, toRemembered: 0, bytes: 2048 })).toBe("Today that would free 2 KB.");
    });
    it("nothing would go: said so", () => {
        expect(todayOf({ toPruned: 0, toRemembered: 0, bytes: 0 })).toBe("Nothing would be removed today.");
    });
});

describe("Home's fixed words", () => {
    it("the question and its two answers", () => {
        expect([KEEP_WORDS.asks, KEEP_WORDS.yes, KEEP_WORDS.no, KEEP_WORDS.close]).toEqual(["Keep less history on this device?", "Keep less", "Not now", "Close"]);
    });
    it("what is said when the question comes again", () => {
        expect(KEEP_WORDS.again).toBe("The figures changed. Nothing has been removed.");
    });
    it("what is said where a yes was not taken", () => {
        expect(KEEP_WORDS.notKept).toBe("Your history is kept as it was.");
    });
    it("a question that is open no longer is said as that, not as Home's other question says it", () => {
        expect(KEEP_WORDS.why["not-asked"]).toBe("This question is no longer open.");
    });
    it("where no answer came the sheet does not say \"Try again\", which it has no press for: it says what its one press, and the person, can do", () => {
        expect(KEEP_WORDS.why["no-answer"]).toBe("No answer came. Close this, then choose again in the app.");
    });
    it("every other reason is the sentence Home's other question says", () => {
        const { "not-asked": _mine, "no-answer": _silent, ...others } = KEEP_WORDS.why;
        const { "not-asked": _its, "no-answer": _theirs, ...theirs } = SIGNED_WORDS.why;
        expect(others).toEqual(theirs);
    });
});

/** A supervisor whose word on an answer comes when the test gives it. */
const late = () => {
    let hear: (event: SignedKeepAsked | SignedKeepOver) => void = () => undefined;
    const sent: { session: number; ask: number; yes: boolean; shown_ms: number; say: (word: SignedSaid) => void; fail: (why: unknown) => void }[] = [];
    const hooks: SignedKeepHooks = {
        signedKeepAsks: (onEvent) => {
            hear = onEvent;
            return () => void (hear = () => undefined);
        },
        signedKeepAnswer: (of, yes, shown_ms) => new Promise<SignedSaid>((say, fail) => void sent.push({ session: of.session, ask: of.ask, yes, shown_ms, say, fail })),
    };
    let at = 5000;
    const questions = keepQuestions(hooks, () => at);
    const stop = questions.start();
    const drawn = { times: 0 };
    questions.subscribe(() => void drawn.times++);
    return {
        questions,
        sent,
        drawn,
        stop,
        pass: (ms: number) => void (at += ms),
        asks: (event: SignedKeepAsked) => hear(event),
        ends: (ask: number, session = 1) => hear({ kind: "dock-signed-keep-over", session, ask }),
        told: () => sent.map(({ session, ask, yes, shown_ms }) => ({ session, ask, yes, shown_ms })),
        up: () => questions.snapshot().up,
    };
};

describe("the question, and when a press on it is taken", () => {
    it("a question that comes is up, and the view is told", () => {
        const t = late();
        t.asks(question(4, "activity"));
        expect([t.up(), t.drawn.times]).toEqual([question(4, "activity"), 1]);
    });
    it("\"Keep less\" before the question has been in view for the moment is not taken, and nothing is told", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(SIGNED_HOLD_MS - 1);
        expect([t.questions.answer("yes"), t.told()]).toEqual([false, []]);
    });
    it("\"Keep less\" at the moment is taken: the supervisor is told yes, for that question, with how long it was in view", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(SIGNED_HOLD_MS);
        expect([t.questions.answer("yes"), t.told()]).toEqual([true, [{ session: 1, ask: 4, yes: true, shown_ms: 1200 }]]);
    });
    it("the time in view is told as it was, in whole milliseconds", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(3456.4);
        t.questions.answer("yes");
        expect(t.told()[0].shown_ms).toBe(3456);
    });
    it("while the yes is on its way the question stays up", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        expect(t.up()?.ask).toBe(4);
    });
    it("while the yes is on its way nothing else is taken: not a second yes, not a no, not closing", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        expect([t.questions.answer("yes"), t.questions.answer("no"), t.questions.answer("closed"), t.told().length]).toEqual([false, false, false, 1]);
    });
    it("\"Not now\" before the moment is not taken", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(SIGNED_HOLD_MS - 1);
        expect([t.questions.answer("no"), t.told(), t.up()?.ask]).toEqual([false, [], 4]);
    });
    it("\"Not now\" at the moment: the sheet goes at once, and the supervisor is told no", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(SIGNED_HOLD_MS);
        expect([t.questions.answer("no"), t.up(), t.told()]).toEqual([true, undefined, [{ session: 1, ask: 4, yes: false, shown_ms: 1200 }]]);
    });
    it("closed with nothing pressed, at any moment: the sheet goes at once, and the supervisor is told no", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(10);
        expect([t.questions.answer("closed"), t.up(), t.told()]).toEqual([true, undefined, [{ session: 1, ask: 4, yes: false, shown_ms: 10 }]]);
    });
    it("a no that the supervisor refuses, or never answers, leaves nothing on the screen", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("no");
        t.sent[0].fail(new Error("lost"));
        await settled();
        expect([t.up(), t.questions.snapshot().refused]).toEqual([undefined, undefined]);
    });
    it("a yes refused as too soon: the question stays, and is pressed again", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(1300);
        t.questions.answer("yes");
        t.sent[0].say({ ok: false, why: "too-soon" });
        await settled();
        t.pass(200);
        expect([t.questions.snapshot().refused, t.up()?.ask, t.questions.answer("yes"), t.told()[1]]).toEqual([undefined, 4, true, { session: 1, ask: 4, yes: true, shown_ms: 1500 }]);
    });
    it("a yes refused for another reason: the sheet says why until it is closed, and takes no other press", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        expect([t.up()?.ask, t.questions.snapshot().refused, t.questions.answer("yes"), t.questions.answer("no")]).toEqual([4, "unavailable", false, false]);
    });
    it("closing the sheet that says a yes was refused tells the supervisor no: the app's page is waiting for an answer", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        expect([t.questions.answer("closed"), t.up(), t.told()[1]]).toEqual([true, undefined, { session: 1, ask: 4, yes: false, shown_ms: 2000 }]);
    });
    it.each(["not-asked", "not-a-page"] as const)("refused as %s, the question is open no longer: closing the sheet tells the supervisor nothing", async (why) => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: false, why });
        await settled();
        expect([t.questions.snapshot().refused, t.questions.answer("closed"), t.up(), t.told().length]).toEqual([why, true, undefined, 1]);
    });
    it("no word came on a yes: said as no answer", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].fail(new Error("lost"));
        await settled();
        expect(t.questions.snapshot().refused).toBe("no-answer");
    });
});

describe("a yes the supervisor took: the sheet stays until its next word", () => {
    const MORE: SignedRemoves = { toPruned: 14, toRemembered: 5, bytes: 7_130_317 };
    /** The question numbered 4 is up, the person said yes after its moment, and the supervisor took it. */
    const taken = async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: true });
        await settled();
        return t;
    };
    it("the same question is still up", async () => {
        const t = await taken();
        expect(t.up()).toEqual(question(4, "activity"));
    });
    it("it takes no answer then, however long it has been up: not a yes, not a no", async () => {
        const t = await taken();
        t.pass(5000);
        expect([t.questions.answer("yes"), t.questions.answer("no"), t.told().length]).toEqual([false, false, 1]);
    });
    it("the supervisor says it is over: the sheet goes", async () => {
        const t = await taken();
        t.ends(4);
        expect(t.up()).toBeUndefined();
    });
    it("the same question comes once more: the sheet that is up has the new figures", async () => {
        const t = await taken();
        t.asks(question(6, "activity", { removes: MORE, again: true }));
        expect(t.up()).toEqual(question(6, "activity", { removes: MORE, again: true }));
    });
    it("and it is answered anew: a yes after its moment is told for the new question", async () => {
        const t = await taken();
        t.asks(question(6, "activity", { removes: MORE, again: true }));
        t.pass(SIGNED_HOLD_MS);
        expect([t.questions.answer("yes"), t.told()[1]]).toEqual([true, { session: 1, ask: 6, yes: true, shown_ms: 1200 }]);
    });
    it("closed meanwhile: the sheet goes at that press", async () => {
        const t = await taken();
        expect([t.questions.answer("closed"), t.up()]).toEqual([true, undefined]);
    });
    it("closing it then tells the supervisor nothing: the yes is given, and no no follows it", async () => {
        const t = await taken();
        t.questions.answer("closed");
        expect(t.told()).toEqual([{ session: 1, ask: 4, yes: true, shown_ms: 2000 }]);
    });
    it("another app's question waits behind it, and is up when it is over", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(5, "mail"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: true });
        await settled();
        const while_ = t.up()?.ask;
        t.ends(4);
        expect([while_, t.up()?.ask]).toEqual([4, 5]);
    });
});

describe("a question that is over, and the line of questions", () => {
    it("the supervisor says it is over: the sheet goes, and nothing is told", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.ends(4);
        expect([t.up(), t.told()]).toEqual([undefined, []]);
    });
    it("another question's end, or another frame's of the same number, takes nothing down", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.ends(5);
        t.ends(4, 2);
        expect(t.up()?.ask).toBe(4);
    });
    it("over while the sheet says a yes was refused: it says so until it is closed", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        t.ends(4);
        expect([t.up()?.ask, t.questions.snapshot().refused]).toEqual([4, "unavailable"]);
    });
    it("over while its yes is on its way: the sheet goes, and the next question is up", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(5, "mail"));
        t.pass(2000);
        t.questions.answer("yes");
        t.ends(4);
        expect(t.up()?.ask).toBe(5);
    });
    it("the answer to a yes whose question was over meanwhile changes nothing of the next question: its own yes is still on its way", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(5, "mail"));
        t.pass(2000);
        t.questions.answer("yes");
        t.ends(4);
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: false, why: "not-asked" });
        await settled();
        expect([t.up()?.ask, t.questions.snapshot().refused, t.questions.answer("yes"), t.told().length]).toEqual([5, undefined, false, 2]);
    });
    it("a second app's question waits: one at a time, the first that came first", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(5, "mail"));
        expect([t.up()?.app, t.drawn.times]).toEqual(["activity", 1]);
    });
    it("when the first is done with, the second is up, and its moment starts then", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(5, "mail"));
        t.pass(5000);
        t.questions.answer("closed");
        const first = t.questions.answer("yes");
        t.pass(SIGNED_HOLD_MS);
        expect([t.up()?.app, first, t.questions.answer("yes"), t.told()[1]]).toEqual(["mail", false, true, { session: 1, ask: 5, yes: true, shown_ms: 1200 }]);
    });
    it("each question that comes up has a moment of its own to draw", () => {
        const t = late();
        t.asks(question(4, "activity"));
        const first = t.questions.snapshot().moment;
        t.asks(question(5, "mail"));
        t.questions.answer("closed");
        expect(t.questions.snapshot().moment).toBeGreaterThan(first);
    });
    it("the same app asks about another account's settings: another question, which waits", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(5, "activity", { account: "bakery5" }));
        t.questions.answer("closed");
        expect([t.up()?.ask, t.up()?.account]).toEqual([5, "bakery5"]);
    });
});

describe("the question comes again, with new figures", () => {
    const MORE: SignedRemoves = { toPruned: 14, toRemembered: 5, bytes: 7_130_317 };
    it("for the app whose question is up: the same sheet, with the new number and the new figures", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(6, "activity", { removes: MORE }));
        expect([t.up()?.ask, t.up()?.removes, t.questions.answer("closed"), t.up()]).toEqual([6, MORE, true, undefined]);
    });
    it("the moment starts anew with the new figures: a press that was ready is not taken", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(5000);
        t.asks(question(6, "activity", { removes: MORE }));
        const early = t.questions.answer("yes");
        t.pass(SIGNED_HOLD_MS);
        expect([early, t.questions.answer("yes"), t.told()]).toEqual([false, true, [{ session: 1, ask: 6, yes: true, shown_ms: 1200 }]]);
    });
    it("the question before it is over without a word to the supervisor", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(6, "activity", { removes: MORE }));
        expect(t.told()).toEqual([]);
    });
    it("for an app whose question waits: it keeps its place in the line, with the new figures", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.asks(question(5, "mail"));
        t.asks(question(7, "chat"));
        t.asks(question(8, "mail", { removes: MORE }));
        t.questions.answer("closed");
        expect([t.up()?.ask, t.up()?.removes]).toEqual([8, MORE]);
    });
    it("while a yes to the one before is on its way: the new one is up, and the answer to the old one does not take it down", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.asks(question(6, "activity", { removes: MORE }));
        t.sent[0].say({ ok: true });
        await settled();
        expect(t.up()?.ask).toBe(6);
    });
    it("the new one takes a yes of its own once it has been in view for the moment, though the one before had a yes on its way", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.asks(question(6, "activity", { removes: MORE }));
        t.pass(SIGNED_HOLD_MS);
        expect([t.questions.answer("yes"), t.told()[1]]).toEqual([true, { session: 1, ask: 6, yes: true, shown_ms: 1200 }]);
    });
    it("the answer to the yes that was on its way, come after the new one, is not the new one's: that one is answered anew", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.asks(question(6, "activity", { removes: MORE }));
        t.sent[0].say({ ok: true });
        await settled();
        t.pass(SIGNED_HOLD_MS);
        expect([t.up()?.ask, t.questions.answer("yes"), t.told()[1]]).toEqual([6, true, { session: 1, ask: 6, yes: true, shown_ms: 1200 }]);
    });
    it("for an app whose refused yes is still said: a question of its own, after that sheet is closed", async () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(2000);
        t.questions.answer("yes");
        t.sent[0].say({ ok: false, why: "not-asked" });
        await settled();
        t.asks(question(6, "activity", { removes: MORE }));
        const said = [t.up()?.ask, t.questions.snapshot().refused];
        t.questions.answer("closed");
        expect([said, t.up()?.ask, t.questions.snapshot().refused]).toEqual([[4, "not-asked"], 6, undefined]);
    });
});

describe("whether the sheet is in view", () => {
    it("out of view, neither answer is taken, however long the question has been up", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.questions.seen(false);
        t.pass(60_000);
        expect([t.questions.answer("yes"), t.questions.answer("no"), t.told()]).toEqual([false, false, []]);
    });
    it("back in view, the moment starts anew, and the view is told to draw it anew", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.questions.seen(false);
        t.pass(60_000);
        const before = t.questions.snapshot().moment;
        t.questions.seen(true);
        const early = t.questions.answer("yes");
        t.pass(SIGNED_HOLD_MS);
        expect([t.questions.snapshot().moment > before, early, t.questions.answer("yes"), t.told()[0]?.shown_ms]).toEqual([true, false, true, 1200]);
    });
    it("said to be in view while it already is: the moment goes on", () => {
        const t = late();
        t.asks(question(4, "activity"));
        t.pass(1000);
        t.questions.seen(true);
        t.pass(200);
        expect(t.questions.answer("yes")).toBe(true);
    });
    it("stopped, nothing more is heard", () => {
        const t = late();
        t.stop();
        t.asks(question(4, "activity"));
        expect(t.up()).toBeUndefined();
    });
});
