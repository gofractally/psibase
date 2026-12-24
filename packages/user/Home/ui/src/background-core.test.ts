// ACTING IN THE BACKGROUND, WHAT HOME KEEPS OF IT (background-core.ts): Home's own sentences; which question is up and
// when a press on it is taken; the switches as the supervisor lists them; and the notices of what apps submitted. The supervisor's side is the dummy's (hooks-dummy.ts), or a
// hand here where its answer has to come late or not at all.
import { describe, expect, it } from "vitest";

import { BACKGROUND_HOLD_MS, BACKGROUND_NAME, BACKGROUND_WORDS, type SwitchesSaid, backgroundNotices, backgroundQuestions, backgroundSwitches, backgroundWay, fuelShare, noticeFacts, switchesWhileShown } from "./background-core";
import { BACKGROUND_AGAIN, backgroundRows } from "./background-settings";
import type { BackgroundActed, BackgroundAnswer, BackgroundAsked, BackgroundHooks, BackgroundOver, BackgroundRow, BackgroundSaid, BackgroundWhy, Live } from "./hooks";
import { hooksDummy } from "./hooks-dummy";

/** The questions over the dummy, with a clock the test moves and a count of the times the view was told to draw. */
const over = (dummy = hooksDummy()) => {
    let at = 1000;
    const questions = backgroundQuestions(dummy.hooks, () => at);
    const drawn = { times: 0 };
    const unsubscribe = questions.subscribe(() => void drawn.times++);
    const stop = questions.start();
    return { dummy, questions, drawn, unsubscribe, stop, pass: (ms: number) => void (at += ms), up: () => questions.snapshot().up?.app };
};
/** A supervisor whose word on an answer comes when the test gives it. */
const late = () => {
    let hear: (event: BackgroundAsked | BackgroundOver) => void = () => undefined;
    const sent: { session: number; ask: number; answer: BackgroundAnswer; shown_ms: number; say: (word: BackgroundSaid) => void; fail: (why: unknown) => void }[] = [];
    const hooks: Pick<BackgroundHooks, "backgroundAsks" | "backgroundAnswer"> = {
        backgroundAsks: (onEvent) => {
            hear = onEvent;
            return () => void (hear = () => undefined);
        },
        backgroundAnswer: (of, answer, shown_ms) => new Promise<BackgroundSaid>((say, fail) => void sent.push({ session: of.session, ask: of.ask, answer, shown_ms, say, fail })),
    };
    let at = 0;
    const questions = backgroundQuestions(hooks, () => at);
    questions.start();
    const ask = (n: number, app: string, session: number, reason: string): BackgroundAsked => ({ kind: "dock-background-ask", session, ask: n, app, reason });
    const drawn = { times: 0 };
    questions.subscribe(() => void drawn.times++);
    return {
        questions,
        sent,
        drawn,
        pass: (ms: number) => void (at += ms),
        asks: (n: number, app: string, session = 1, reason = `${app} asks`) => hear(ask(n, app, session, reason)),
        ends: (n: number, session = 1) => hear({ kind: "dock-background-over", session, ask: n }),
        up: () => questions.snapshot().up?.app,
    };
};
const settled = () => new Promise<void>((done) => setTimeout(done, 0));

describe("the words", () => {
    it("Home's name for it, and what the two buttons and the × say", () => {
        expect([BACKGROUND_NAME, BACKGROUND_WORDS.allow, BACKGROUND_WORDS["not-now"], BACKGROUND_WORDS.close]).toEqual(["Background transactions", "Allow", "Not now", "Close"]);
    });
    it("the question names the app, and says in Home's words what is approved", () => {
        expect(BACKGROUND_WORDS.asks("Mail")).toBe("Mail would like to submit transactions in the background for the following purposes:");
    });
    it("what allowing means: fuel, a notice each time, and the way to the switches as Home's settings name it", () => {
        expect(backgroundWay()).toBe("Settings › Apps");
        expect([BACKGROUND_WORDS.fuel, BACKGROUND_WORDS.told, BACKGROUND_WORDS.change(backgroundWay())]).toEqual(["These may use your fuel.", "You will be notified each time it acts.", "You can change this at any time in Settings › Apps."]);
    });
    it("the line over the switches", () => {
        expect(BACKGROUND_WORDS.group).toBe("These apps may submit transactions in the background. This may use your fuel.");
    });
    it("the notice names the app and counts: one transaction, several; and how fuel and a refusal are said", () => {
        expect([BACKGROUND_WORDS.acted("Mail", 1), BACKGROUND_WORDS.acted("Mail", 3)]).toEqual(["Mail submitted a transaction in the background", "Mail submitted 3 transactions in the background"]);
        expect(BACKGROUND_WORDS.used("0.4%")).toBe("0.4% of your fuel");
        expect([BACKGROUND_WORDS.refused(1, 1), BACKGROUND_WORDS.refused(1, 3), BACKGROUND_WORDS.refused(2, 3)]).toEqual(["was refused", "1 was refused", "2 were refused"]);
        expect(BACKGROUND_WORDS.notices).toBe("Notifications");
    });
});

describe("the question: one at a time, in the order they came", () => {
    it("nobody asks: nothing is up", () => {
        const { questions, drawn } = over();
        expect([questions.snapshot(), drawn.times]).toEqual([{ up: undefined, sending: false, moment: 0 }, 0]);
    });
    it("an app asks: its question is up, as the supervisor said it, and the view is told once", () => {
        const { dummy, questions, drawn } = over();
        const ask = dummy.backgroundAsk("mail", "Fetch new mail while you are away");
        expect(questions.snapshot()).toEqual({ up: { kind: "dock-background-ask", session: 1, ask, app: "mail", reason: "Fetch new mail while you are away" }, sending: false, moment: 1 });
        expect(drawn.times).toBe(1);
    });
    it("a second app that asks waits: the first stays up and the view is not told; the first done with, the second is up; then the third", async () => {
        const { dummy, questions, drawn, pass, up } = over();
        dummy.backgroundAsk("mail", "Fetch new mail");
        const first = questions.snapshot();
        dummy.backgroundAsk("psitube", "Finish uploads");
        dummy.backgroundAsk("tokens", "Send what you scheduled");
        expect([questions.snapshot() === first, drawn.times]).toEqual([true, 1]);
        pass(BACKGROUND_HOLD_MS);
        questions.answer("not-now");
        await settled();
        expect(up()).toBe("psitube");
        questions.answer("undecided");
        expect(up()).toBe("tokens");
        questions.answer("undecided");
        expect(questions.snapshot()).toEqual({ up: undefined, sending: false, moment: 3 });
    });
    it("a question is one channel's: another channel's question of the same number that is over takes nothing down", () => {
        const { asks, ends, up } = late();
        asks(1, "mail");
        asks(2, "psitube");
        ends(1, 2);
        ends(2, 2);
        expect(up()).toBe("mail");
        ends(1);
        expect(up()).toBe("psitube");
    });
    it("a question that is over before it is answered goes: the one that is up (the next comes up), and one that waits (it never comes up)", () => {
        const { dummy, questions, up } = over();
        const mail = dummy.backgroundAsk("mail", "Fetch new mail")!;
        const tube = dummy.backgroundAsk("psitube", "Finish uploads")!;
        dummy.backgroundAsk("tokens", "Send what you scheduled");
        dummy.backgroundOver(tube);
        expect(up()).toBe("mail");
        dummy.backgroundOver(mail);
        expect(up()).toBe("tokens");
        // (Nothing was answered for the two that were over.)
        expect(dummy.done).toEqual([]);
        questions.answer("undecided");
        expect(up()).toBeUndefined();
    });
    it("events are not heard before the start, nor after it was stopped", () => {
        const dummy = hooksDummy();
        const questions = backgroundQuestions(dummy.hooks, () => 0);
        dummy.backgroundAsk("mail", "Fetch new mail");
        expect(questions.snapshot().up).toBeUndefined();
        const stop = questions.start();
        dummy.backgroundAsk("psitube", "Finish uploads");
        expect(questions.snapshot().up?.app).toBe("psitube");
        stop();
        dummy.backgroundOver(dummy.backgroundAsking[1].ask);
        expect(questions.snapshot().up?.app).toBe("psitube");
    });
    it("a view that no longer listens is not told", () => {
        const { dummy, drawn, unsubscribe } = over();
        unsubscribe();
        dummy.backgroundAsk("mail", "Fetch new mail");
        expect(drawn.times).toBe(0);
    });
});

describe('the question: "Allow", "Not now", and closed with nothing pressed', () => {
    it.each(["allow", "not-now"] as const)('"%s" pressed before the question has been up for its moment is not taken: nothing is said to the supervisor and it stays', (answer) => {
        const { dummy, questions, pass, up } = over();
        dummy.backgroundAsk("mail", "Fetch new mail");
        expect(questions.answer(answer)).toBe(false);
        pass(BACKGROUND_HOLD_MS - 1);
        expect(questions.answer(answer)).toBe(false);
        expect([up(), dummy.done, questions.snapshot().sending]).toEqual(["mail", [], false]);
    });
    it("what is left of the hold, which the sheet draws the two answers off by, is what a press goes by: all of it when the question comes into view, something until the moment a press is taken, nothing from then", () => {
        const { dummy, questions, pass } = over();
        dummy.backgroundAsk("mail", "Fetch new mail");
        const start = questions.left();
        pass(BACKGROUND_HOLD_MS - 1);
        const before = [questions.left(), questions.answer("allow")];
        pass(1);
        expect([start, before, questions.left(), questions.answer("allow")]).toEqual([BACKGROUND_HOLD_MS, [1, false], 0, true]);
    });
    it("a part of a ms before the hold is over is before it: not taken; and none that is taken is told as sooner than the hold", () => {
        const { dummy, questions, pass } = over();
        dummy.backgroundAsk("mail", "Fetch new mail");
        pass(BACKGROUND_HOLD_MS - 0.4);
        const before = [questions.left() > 0, questions.answer("allow"), dummy.done.length];
        pass(0.4);
        const taken = questions.answer("allow");
        expect([before, taken, dummy.done.map((one) => (one.with as { shown_ms: number }).shown_ms)]).toEqual([[true, false, 0], true, [BACKGROUND_HOLD_MS]]);
    });
    it("out of view the hold has not begun: nothing of it is waited for, and no end of it comes; back in view all of it is left", () => {
        const { dummy, questions, pass } = over();
        dummy.backgroundAsk("mail", "Fetch new mail");
        pass(5000);
        questions.seen(false);
        const out = questions.left();
        pass(5000);
        const still = questions.left();
        questions.seen(true);
        expect([out, still, questions.left()]).toEqual([Infinity, Infinity, BACKGROUND_HOLD_MS]);
    });
    it('"Allow" at its moment: the supervisor is told which question, the answer and how long it was up; taken, the sheet goes and the switch is on', async () => {
        const { dummy, questions, pass, up } = over();
        const ask = dummy.backgroundAsk("mail", "Fetch new mail");
        pass(BACKGROUND_HOLD_MS);
        expect(questions.answer("allow")).toBe(true);
        expect(dummy.done).toEqual([{ did: "backgroundAnswer", with: { session: 1, ask, answer: "allow", shown_ms: BACKGROUND_HOLD_MS } }]);
        await settled();
        expect([up(), dummy.data.background.map((row) => [row.app, row.on])]).toEqual([undefined, [["mail", true]]]);
    });
    it('"Not now", later: told so, with the time it was really up; the switch is there, and off', async () => {
        const { dummy, questions, pass, up } = over();
        const ask = dummy.backgroundAsk("mail", "Fetch new mail");
        pass(4321.4);
        expect(questions.answer("not-now")).toBe(true);
        expect(dummy.done).toEqual([{ did: "backgroundAnswer", with: { session: 1, ask, answer: "not-now", shown_ms: 4321 } }]);
        await settled();
        expect([up(), dummy.data.background.map((row) => [row.app, row.on])]).toEqual([undefined, [["mail", false]]]);
    });
    it("closed with nothing pressed, at any moment: the sheet goes at once, the supervisor is told nothing was decided, and nothing is kept", () => {
        const { dummy, questions, pass, up } = over();
        const ask = dummy.backgroundAsk("mail", "Fetch new mail");
        pass(40);
        expect(questions.answer("undecided")).toBe(true);
        expect([up(), dummy.done, dummy.data.background]).toEqual([undefined, [{ did: "backgroundAnswer", with: { session: 1, ask, answer: "undecided", shown_ms: 40 } }], []]);
    });
    it("no question is up: no press is taken, and nothing is said", () => {
        const { dummy, questions } = over();
        expect([questions.answer("allow"), questions.answer("not-now"), questions.answer("undecided"), dummy.done]).toEqual([false, false, false, []]);
    });
    it("the moment is each question's own: the second's starts when it comes up, not when it was asked", async () => {
        const { dummy, questions, pass, up } = over();
        dummy.backgroundAsk("mail", "Fetch new mail");
        const tube = dummy.backgroundAsk("psitube", "Finish uploads");
        pass(BACKGROUND_HOLD_MS * 3);
        questions.answer("not-now");
        await settled();
        expect([up(), questions.answer("allow")]).toEqual(["psitube", false]);
        pass(BACKGROUND_HOLD_MS);
        expect(questions.answer("allow")).toBe(true);
        expect(dummy.done[1]).toEqual({ did: "backgroundAnswer", with: { session: 1, ask: tube, answer: "allow", shown_ms: BACKGROUND_HOLD_MS } });
    });
    it("while an answer is on its way the view says so, the question stays up, and no other press is taken", () => {
        const { questions, sent, pass, asks, up } = late();
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS);
        expect(questions.answer("allow")).toBe(true);
        expect([up(), questions.snapshot().sending]).toEqual(["mail", true]);
        expect([questions.answer("allow"), questions.answer("not-now"), questions.answer("undecided")]).toEqual([false, false, false]);
        expect(sent.map((one) => [one.ask, one.answer, one.shown_ms])).toEqual([[1, "allow", BACKGROUND_HOLD_MS]]);
    });
    it("refused as too soon: the question stays, no longer on its way, and is pressed again", async () => {
        const { questions, sent, pass, asks, up } = late();
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS);
        questions.answer("allow");
        sent[0].say({ ok: false, why: "too-soon" });
        await settled();
        expect([up(), questions.snapshot().sending]).toEqual(["mail", false]);
        pass(300);
        expect(questions.answer("allow")).toBe(true);
        expect(sent.map((one) => [one.ask, one.answer, one.shown_ms])).toEqual([
            [1, "allow", BACKGROUND_HOLD_MS],
            [1, "allow", BACKGROUND_HOLD_MS + 300],
        ]);
        sent[1].say({ ok: true });
        await settled();
        expect(up()).toBeUndefined();
    });
    it.each([
        ["refused for another reason", (one: { say: (word: BackgroundSaid) => void }) => one.say({ ok: false, why: "not-a-page" }), "not-a-page"],
        ["not answered at all (the way to the supervisor failed)", (one: { fail: (why: unknown) => void }) => one.fail(new Error("gone")), "no-answer"],
    ] as const)("%s: nothing can be answered here any more; the sheet says why until it is closed, nothing more is sent for it, and then the next comes up", async (_name, answer, why) => {
        const { questions, sent, pass, asks, ends, up } = late();
        asks(1, "mail");
        asks(2, "psitube");
        pass(BACKGROUND_HOLD_MS);
        questions.answer("allow");
        answer(sent[0]);
        await settled();
        expect([up(), questions.snapshot().sending, questions.snapshot().refused]).toEqual(["mail", false, why]);
        // (Neither answer is taken again, however long it stays; and the supervisor saying that question is over does not take the words away.)
        pass(BACKGROUND_HOLD_MS * 5);
        expect([questions.answer("allow"), questions.answer("not-now")]).toEqual([false, false]);
        ends(1);
        expect([up(), questions.snapshot().refused]).toEqual(["mail", why]);
        // (Closed: it goes, nothing is said to the supervisor for it, and the next is up with no refusal of its own.)
        expect(questions.answer("undecided")).toBe(true);
        expect([up(), questions.snapshot().refused, sent.length]).toEqual(["psitube", undefined, 1]);
    });
    it("over while its answer was on its way: the next is up, with its own moment, and the late word takes nothing down", async () => {
        const { questions, sent, pass, asks, ends, up } = late();
        asks(1, "mail");
        asks(2, "psitube");
        pass(BACKGROUND_HOLD_MS);
        questions.answer("allow");
        ends(1);
        expect([up(), questions.snapshot().sending, questions.answer("not-now")]).toEqual(["psitube", false, false]);
        // (The first one's word, late and a refusal: the second's answer, on its way by then, is still on its way.)
        pass(BACKGROUND_HOLD_MS);
        expect(questions.answer("not-now")).toBe(true);
        sent[0].say({ ok: false, why: "too-soon" });
        await settled();
        expect([up(), questions.snapshot().sending, questions.answer("not-now"), sent.length]).toEqual(["psitube", true, false, 2]);
    });
});

describe("the question: the moment is counted while the sheet is in view", () => {
    it('out of view, "Allow" and "Not now" are not taken however long the question has been up, and nothing is said to the supervisor', () => {
        const { questions, sent, pass, asks, up } = late();
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS);
        questions.seen(false);
        pass(BACKGROUND_HOLD_MS * 10);
        expect([questions.answer("allow"), questions.answer("not-now"), up(), sent.length]).toEqual([false, false, "mail", 0]);
    });
    it("back in view: the hold starts anew and the view is told so; the time the supervisor is told is the time since it came into view", () => {
        const { questions, sent, drawn, pass, asks } = late();
        asks(1, "mail");
        pass(5000);
        questions.seen(false);
        pass(5000);
        const before = [questions.snapshot().moment, drawn.times];
        questions.seen(true);
        expect([questions.snapshot().moment, drawn.times]).toEqual([before[0] + 1, before[1] + 1]);
        pass(BACKGROUND_HOLD_MS - 1);
        expect(questions.answer("allow")).toBe(false);
        pass(1);
        expect(questions.answer("allow")).toBe(true);
        expect(sent.map((one) => [one.ask, one.answer, one.shown_ms])).toEqual([[1, "allow", BACKGROUND_HOLD_MS]]);
    });
    it("said in view while it is, or out of view while it is not: nothing starts anew, and the view is not told", () => {
        const { questions, drawn, pass, asks } = late();
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS);
        questions.seen(true);
        expect([questions.snapshot().moment, drawn.times, questions.answer("not-now")]).toEqual([1, 1, true]);
    });
    it("closed while out of view: taken, and the supervisor is told it was in view for no time", () => {
        const { questions, sent, pass, asks, up } = late();
        asks(1, "mail");
        pass(700);
        questions.seen(false);
        pass(700);
        expect(questions.answer("undecided")).toBe(true);
        expect([up(), sent.map((one) => [one.ask, one.answer, one.shown_ms])]).toEqual([undefined, [[1, "undecided", 0]]]);
    });
    it("a question that comes up while nothing is in view has its moment from when it is", () => {
        const { questions, sent, pass, asks } = late();
        questions.seen(false);
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS * 3);
        questions.seen(true);
        expect(questions.answer("allow")).toBe(false);
        pass(BACKGROUND_HOLD_MS + 40);
        expect(questions.answer("allow")).toBe(true);
        expect(sent[0].shown_ms).toBe(BACKGROUND_HOLD_MS + 40);
    });
    it("no question is up: coming into view starts nothing, and the view is not told", () => {
        const { questions, drawn } = late();
        questions.seen(false);
        questions.seen(true);
        expect([questions.snapshot(), drawn.times]).toEqual([{ up: undefined, sending: false, moment: 0 }, 0]);
    });
});

describe("the question: an app that asks again has the same question", () => {
    it("while its sheet is up: no second sheet, what is shown does not change and the view is not told; the person's answer goes to both asks", async () => {
        const { questions, sent, drawn, pass, asks, up } = late();
        asks(1, "mail", 1, "Fetch new mail");
        const first = questions.snapshot();
        pass(BACKGROUND_HOLD_MS);
        asks(7, "mail", 2, "Something else entirely");
        expect([questions.snapshot() === first, questions.snapshot().up?.reason, drawn.times]).toEqual([true, "Fetch new mail", 1]);
        // (The hold did not start anew for it: the press is taken at once.)
        expect(questions.answer("allow")).toBe(true);
        expect(sent.map((one) => [one.session, one.ask, one.answer, one.shown_ms])).toEqual([
            [1, 1, "allow", BACKGROUND_HOLD_MS],
            [2, 7, "allow", BACKGROUND_HOLD_MS],
        ]);
        sent[0].say({ ok: true });
        sent[1].say({ ok: true });
        await settled();
        expect(up()).toBeUndefined();
    });
    it("both asks refused as too soon, one of them over meanwhile: pressed again, only the ask that is still open is answered", async () => {
        const { questions, sent, pass, asks, ends } = late();
        asks(1, "mail");
        asks(7, "mail", 2);
        pass(BACKGROUND_HOLD_MS);
        questions.answer("allow");
        ends(1);
        sent[0].say({ ok: false, why: "too-soon" });
        sent[1].say({ ok: false, why: "too-soon" });
        await settled();
        questions.answer("allow");
        expect(sent.slice(2).map((one) => [one.session, one.ask])).toEqual([[2, 7]]);
    });
    it("while it waits in the line: it comes up once, in its first place, and closing it tells both asks nothing was decided", () => {
        const { questions, sent, asks, up } = late();
        asks(1, "mail");
        asks(2, "psitube");
        asks(3, "tokens");
        asks(9, "psitube", 4);
        questions.answer("undecided");
        expect(up()).toBe("psitube");
        questions.answer("undecided");
        expect(up()).toBe("tokens");
        expect(sent.map((one) => [one.session, one.ask, one.answer])).toEqual([
            [1, 1, "undecided"],
            [1, 2, "undecided"],
            [4, 9, "undecided"],
        ]);
    });
    it("the same ask said twice is one ask: answered once", () => {
        const { questions, sent, asks } = late();
        asks(1, "mail");
        asks(1, "mail");
        questions.answer("undecided");
        expect(sent.map((one) => one.ask)).toEqual([1]);
    });
    it("one of its asks is over: the question stays for the other, and only that one is answered; both over: it goes", () => {
        const { questions, sent, asks, ends, up } = late();
        asks(1, "mail");
        asks(5, "mail", 2);
        ends(1);
        expect(up()).toBe("mail");
        questions.answer("undecided");
        expect(sent.map((one) => [one.session, one.ask])).toEqual([[2, 5]]);
        asks(6, "mail");
        asks(7, "mail", 2);
        ends(6);
        ends(7, 2);
        expect(up()).toBeUndefined();
    });
    it("one ask's answer is taken and the other's refused as too soon: the question stays, and the next press goes to the one that is left", async () => {
        const { questions, sent, pass, asks, up } = late();
        asks(1, "mail");
        asks(5, "mail", 2);
        pass(BACKGROUND_HOLD_MS);
        questions.answer("allow");
        sent[0].say({ ok: true });
        sent[1].say({ ok: false, why: "too-soon" });
        await settled();
        expect([up(), questions.snapshot().sending, questions.snapshot().refused]).toEqual(["mail", false, undefined]);
        questions.answer("allow");
        expect(sent.slice(2).map((one) => [one.session, one.ask])).toEqual([[2, 5]]);
    });
    it("while its answer is on its way, or after that was refused: what the app asks now is a question of its own, in its turn", async () => {
        const { questions, sent, pass, asks, up } = late();
        asks(1, "mail", 1, "the first");
        pass(BACKGROUND_HOLD_MS);
        questions.answer("allow");
        asks(2, "mail", 1, "asked while the answer was on its way");
        sent[0].say({ ok: false, why: "not-a-page" });
        await settled();
        asks(3, "mail", 1, "asked while the refusal was shown");
        expect([questions.snapshot().up?.reason, questions.snapshot().refused]).toEqual(["the first", "not-a-page"]);
        questions.answer("undecided");
        // (The one asked while the answer was on its way is up; the one asked after it is the same question as that.)
        expect([up(), questions.snapshot().up?.reason, questions.snapshot().refused]).toEqual(["mail", "asked while the answer was on its way", undefined]);
        questions.answer("undecided");
        expect([up(), sent.slice(1).map((one) => [one.ask, one.answer])]).toEqual([
            undefined,
            [
                [2, "undecided"],
                [3, "undecided"],
            ],
        ]);
    });
});

describe("the switches: the supervisor's list, as it is now", () => {
    const three = (): BackgroundRow[] => [
        { app: "mail", on: true, reason: "Fetch new mail", at: 1 },
        { app: "psitube", on: false, reason: "Finish uploads", at: 2 },
        { app: "tokens", on: true, reason: "Send what you scheduled", at: 3 },
    ];
    it("the apps that asked, in the list's order, and again whenever the list is another", async () => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        const changed = { times: 0 };
        const switches = backgroundSwitches(dummy.hooks, () => void changed.times++);
        expect([switches.rows().map((row) => [row.app, row.on]), changed.times]).toEqual([
            [
                ["mail", true],
                ["psitube", false],
                ["tokens", true],
            ],
            1,
        ]);
        const ask = dummy.backgroundAsk("chat", "Deliver what you wrote")!;
        await dummy.hooks.backgroundAnswer({ session: 1, ask }, "allow", 5000);
        expect([switches.rows().map((row) => row.app), changed.times]).toEqual([["chat", "mail", "psitube", "tokens"], 2]);
    });
    it("a press asks the supervisor for the other of what the switch is, and what is shown is its list after", async () => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        const switches = backgroundSwitches(dummy.hooks, () => undefined);
        expect([await switches.press("psitube"), await switches.press("mail")]).toEqual([{ ok: true }, { ok: true }]);
        expect(dummy.done).toEqual([
            { did: "backgroundSet", with: { app: "psitube", on: true } },
            { did: "backgroundSet", with: { app: "mail", on: false } },
        ]);
        expect(switches.rows().map((row) => [row.app, row.on])).toEqual([
            ["mail", false],
            ["psitube", true],
            ["tokens", true],
        ]);
    });
    it("refused: the switch is as the supervisor's list has it, the view is told, and why is kept for that app until the list is another", async () => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        const changed = { times: 0 };
        const switches = backgroundSwitches(dummy.hooks, () => void changed.times++);
        dummy.refuse("backgroundSet", "unavailable");
        expect(await switches.press("mail")).toEqual({ ok: false, why: "unavailable" });
        expect([switches.rows()[0], changed.times, switches.said()]).toEqual([{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }, 2, { refused: { app: "mail", why: "unavailable" } }]);
        // (The list is another: what it shows is how things are, and the refusal of before is said no longer.)
        dummy.said("backgroundList");
        expect([changed.times, switches.said()]).toEqual([3, {}]);
    });
    it("a press that is taken after one that was refused: the refusal is said no longer", async () => {
        let refuse = true;
        const changed = { times: 0 };
        const switches = backgroundSwitches(
            {
                backgroundList: (onItem) => {
                    onItem({ pending: false, followed: true, data: three() });
                    return () => undefined;
                },
                // (A supervisor that turns nothing in its list here: only its word is looked at.)
                backgroundSet: () => Promise.resolve(refuse ? { ok: false, why: "not-asked" } : { ok: true }),
            },
            () => void changed.times++,
        );
        await switches.press("mail");
        expect(switches.said()).toEqual({ refused: { app: "mail", why: "not-asked" } });
        refuse = false;
        await switches.press("psitube");
        expect([switches.said(), changed.times]).toEqual([{}, 3]);
    });
    it("the way to the supervisor failed: said as no answer", async () => {
        const switches = backgroundSwitches(
            {
                backgroundList: (onItem) => {
                    onItem({ pending: false, followed: true, data: three() });
                    return () => undefined;
                },
                backgroundSet: () => Promise.reject(new Error("gone")),
            },
            () => undefined,
        );
        expect(await switches.press("mail")).toEqual({ ok: false, why: "no-answer" });
        expect(switches.said()).toEqual({ refused: { app: "mail", why: "no-answer" } });
    });
    it("let go of before the supervisor's word on a press came: the view is not told of it", async () => {
        let say: (word: BackgroundSaid) => void = () => undefined;
        const changed = { times: 0 };
        const switches = backgroundSwitches(
            {
                backgroundList: (onItem) => {
                    onItem({ pending: false, followed: true, data: three() });
                    return () => undefined;
                },
                backgroundSet: () => new Promise<BackgroundSaid>((resolve) => void (say = resolve)),
            },
            () => void changed.times++,
        );
        const pressed = switches.press("mail");
        switches.stop();
        say({ ok: false, why: "unavailable" });
        await pressed;
        expect([changed.times, switches.said()]).toEqual([1, {}]);
    });
    it("the list could not be read while the supervisor's word on a press was on its way: that it could not is still said when the word comes", async () => {
        let say: (word: BackgroundSaid) => void = () => undefined;
        let hand: (now: Live<BackgroundRow[]>) => void = () => undefined;
        const switches = backgroundSwitches(
            {
                backgroundList: (onItem) => {
                    hand = onItem;
                    onItem({ pending: false, followed: true, data: three() });
                    return () => undefined;
                },
                backgroundSet: () => new Promise<BackgroundSaid>((resolve) => void (say = resolve)),
            },
            () => undefined,
        );
        const pressed = switches.press("mail");
        hand({ pending: false, followed: false, error: { reason: "unavailable", retry: () => undefined } });
        say({ ok: true });
        await pressed;
        expect(switches.said().failed?.why).toBe("unavailable");
    });
    it("the list could not be read: why, where it is a word Home knows, and the way to read it again; read again, it is the list", () => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        dummy.put("backgroundList", { error: "not-signed-in" });
        const changed = { times: 0 };
        const switches = backgroundSwitches(dummy.hooks, () => void changed.times++);
        expect([switches.rows(), switches.said().failed?.why, dummy.retried]).toEqual([[], "not-signed-in", []]);
        switches.again();
        expect(dummy.retried).toEqual(["backgroundList"]);
        // (In words Home does not know: failed, with no why.)
        dummy.put("backgroundList", { error: "The supervisor did not answer." });
        expect([switches.said().failed !== undefined, switches.said().failed?.why]).toEqual([true, undefined]);
        dummy.put("backgroundList", "answered");
        expect([switches.rows().length, switches.said()]).toEqual([3, {}]);
    });
    it("an app that has no row is not asked about", () => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        const switches = backgroundSwitches(dummy.hooks, () => undefined);
        expect([switches.press("chat"), dummy.done]).toEqual([undefined, []]);
    });
    it.each([
        ["not said yet", "waiting"],
        ["could not be read", { error: "The supervisor did not answer." }],
    ] as const)("the list %s, then said: its switches are shown; failed after it was read, none is", (_name, state) => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        dummy.put("backgroundList", state);
        const switches = backgroundSwitches(dummy.hooks, () => undefined);
        dummy.put("backgroundList", "answered");
        expect(switches.rows().map((row) => row.app)).toEqual(["mail", "psitube", "tokens"]);
        // (Failed after it was read: none, not the ones of before.)
        dummy.put("backgroundList", { error: "The supervisor did not answer." });
        expect(switches.rows()).toEqual([]);
    });
    it("let go of: the list is no longer listened to", () => {
        const dummy = hooksDummy();
        const changed = { times: 0 };
        const switches = backgroundSwitches(dummy.hooks, () => void changed.times++);
        switches.stop();
        dummy.data.background = three();
        dummy.put("backgroundList", "answered");
        expect([changed.times, switches.rows()]).toEqual([1, []]);
    });
    it("the list is opened once, and no hook is called but the two", () => {
        const opened: string[] = [];
        const hooks: Pick<BackgroundHooks, "backgroundList" | "backgroundSet"> = {
            backgroundList: (onItem: (now: Live<BackgroundRow[]>) => void) => {
                opened.push("list");
                onItem({ pending: false, followed: true, data: three() });
                return () => void opened.push("stopped");
            },
            backgroundSet: (app, on) => {
                opened.push(`set ${app} ${on}`);
                return Promise.resolve({ ok: true });
            },
        };
        const switches = backgroundSwitches(hooks, () => undefined);
        void switches.press("tokens");
        switches.stop();
        expect(opened).toEqual(["list", "set tokens false", "stopped"]);
    });
});

// THE ROWS OF THE SETTINGS (background-settings.ts), built with the page's own way of making an element: here one that
// keeps what it was asked for.
describe("the switches as rows of Home's settings", () => {
    type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
    const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof backgroundRows>[0];
    const app = (account: string) => ({ name: `App ${account}`, mark: { tag: "mark", attrs: { of: account }, kids: [] } as unknown as Node });
    const made = (rows: BackgroundRow[]) => backgroundRows(el, rows, {}, app) as unknown as Made[];

    it("nobody asked: nothing at all, not even the group's name", () => {
        expect(made([])).toEqual([]);
    });
    it("a rule, the group's name, and a row for each app in the list's order: a switch that says whether it is on, the app as Home names it, its reason, and what a press is of", () => {
        const rows = made([
            { app: "mail", on: true, reason: "Fetch new mail", at: 1 },
            { app: "psitube", on: false, reason: "Finish uploads", at: 2 },
        ]);
        expect(rows.slice(0, 2)).toEqual([
            { tag: "div", attrs: { class: "rule" }, kids: [] },
            { tag: "div", attrs: { class: "head" }, kids: [{ tag: "span", attrs: {}, kids: ["Background transactions"] }] },
        ]);
        // (Home's own line, as a line of plain words of the settings frame; then the rows.)
        expect(rows[2]).toEqual({ tag: "p", attrs: { class: "said", id: "bg-group" }, kids: ["These apps may submit transactions in the background. This may use your fuel."] });
        expect(rows.slice(3)).toEqual([
            {
                tag: "button",
                attrs: { class: "item switch-row", type: "button", role: "switch", "aria-checked": "true", "data-do": "background", "data-app": "mail" },
                kids: [
                    { tag: "mark", attrs: { of: "mail" }, kids: [] },
                    { tag: "div", attrs: {}, kids: ["App mail", { tag: "small", attrs: { class: "app-said" }, kids: ["Fetch new mail"] }] },
                    { tag: "span", attrs: { class: "switch on", "aria-hidden": "true" }, kids: [] },
                ],
            },
            {
                tag: "button",
                attrs: { class: "item switch-row", type: "button", role: "switch", "aria-checked": "false", "data-do": "background", "data-app": "psitube" },
                kids: [
                    { tag: "mark", attrs: { of: "psitube" }, kids: [] },
                    { tag: "div", attrs: {}, kids: ["App psitube", { tag: "small", attrs: { class: "app-said" }, kids: ["Finish uploads"] }] },
                    { tag: "span", attrs: { class: "switch", "aria-hidden": "true" }, kids: [] },
                ],
            },
        ]);
    });
});

describe("the switches as rows of Home's settings: where nothing changed", () => {
    type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
    const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof backgroundRows>[0];
    const app = (account: string) => ({ name: `App ${account}`, mark: { tag: "mark", attrs: { of: account }, kids: [] } as unknown as Node });
    const made = (rows: BackgroundRow[], said: SwitchesSaid = {}) => backgroundRows(el, rows, said, app) as unknown as Made[];
    /** Every piece of text in what was made, in order. */
    const text = (of: Made | string): string => (typeof of === "string" ? of : of.kids.map(text).join(""));
    const WHYS: BackgroundWhy[] = ["not-the-dock", "not-signed-in", "not-an-answer", "too-soon", "not-a-page", "not-an-app", "not-asked", "unavailable", "no-answer", "refused"];
    const two = (): BackgroundRow[] => [
        { app: "mail", on: true, reason: "Fetch new mail", at: 1 },
        { app: "psitube", on: false, reason: "Finish uploads", at: 2 },
    ];

    it.each(WHYS)("a switch that was not turned (%s): Home's own sentence under that app's row and under no other, as a line of plain words that is announced; the supervisor's word is not on the screen", (why) => {
        const rows = made(two(), { refused: { app: "psitube", why } });
        // (rule, name, line, mail's row, psitube's row, the refusal.)
        expect(rows.map((row) => row.attrs.id ?? row.attrs["data-app"] ?? row.attrs.class)).toEqual(["rule", "head", "bg-group", "mail", "psitube", "bg-refused"]);
        expect(rows.map(text).join(" ")).not.toContain(why);
        expect(rows[5]).toEqual({ tag: "p", attrs: { class: "said", id: "bg-refused", role: "alert" }, kids: [`Nothing was changed for App psitube. ${BACKGROUND_WORDS.why[why]}`] });
        // (The switch is as the list has it.)
        expect(rows[4].attrs["aria-checked"]).toBe("false");
    });
    it("a refusal for an app that has no row is not said", () => {
        expect(made(two(), { refused: { app: "tokens", why: "not-asked" } }).some((row) => row.attrs.id === "bg-refused")).toBe(false);
    });
    it.each([...WHYS, undefined])("the list could not be read (%s): the group's name, Home's own sentence in the rows' place, and the one press that reads it again; no switch, and not the supervisor's word", (why) => {
        const rows = made([], { failed: { why, retry: () => undefined } });
        if (why) expect(rows.map(text).join(" ")).not.toContain(why);
        expect(rows).toEqual([
            { tag: "div", attrs: { class: "rule" }, kids: [] },
            { tag: "div", attrs: { class: "head" }, kids: [{ tag: "span", attrs: {}, kids: ["Background transactions"] }] },
            { tag: "p", attrs: { class: "said", id: "bg-failed", role: "alert" }, kids: [why ? `The apps that asked could not be listed. ${BACKGROUND_WORDS.why[why]}` : "The apps that asked could not be listed."] },
            { tag: "button", attrs: { class: "item", type: "button", id: "bg-again", "data-do": BACKGROUND_AGAIN }, kids: [{ tag: "div", attrs: {}, kids: ["Try again"] }] },
        ]);
    });
    it("an app whose reason cannot be shown has its row and switch, with no block of words of its own", () => {
        const rows = made([{ app: "mail", on: true, reason: "", at: 1 }]);
        expect(rows[3].kids[1]).toEqual({ tag: "div", attrs: {}, kids: ["App mail"] });
    });
});

describe("Home's own sentence for each word a refusal comes in", () => {
    it("one for each, in plain words; none of them is the word, and none names a part of the machinery", () => {
        for (const [word, sentence] of Object.entries(BACKGROUND_WORDS.why)) {
            expect(sentence).not.toContain(word);
            expect(sentence).not.toMatch(/supervisor|dock|channel|frame|plugin|host\b|session/i);
        }
        expect(BACKGROUND_WORDS.why).toEqual({
            "not-the-dock": "This works only where Home is open in a tab or window of its own.",
            "not-signed-in": "You are not signed in on this device. Sign in, then try again.",
            "not-an-answer": "Your answer could not be passed on. Reload this page, then try again.",
            "too-soon": "That press came too soon after the question appeared. Press again.",
            "not-a-page": "The page that asked is no longer open.",
            "not-an-app": "That is not an app this can be set for.",
            "not-asked": "This app has not asked to submit transactions in the background.",
            unavailable: "This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this.",
            "no-answer": "No answer came. Try again.",
            refused: "No reason was given.",
        });
        expect([BACKGROUND_WORDS.notKept("Mail"), BACKGROUND_WORDS.notRead, BACKGROUND_WORDS.again]).toEqual(["Nothing was changed for Mail.", "The apps that asked could not be listed.", "Try again"]);
    });
    it("the hold is never shorter than the supervisor's own limit for an Allow (1200 ms)", () => {
        expect(BACKGROUND_HOLD_MS).toBeGreaterThanOrEqual(1200);
    });
});

describe("the switches are watched while Settings shows them, and no longer", () => {
    /** The supervisor's list as a hand: how many times it was opened and let go of, and who is handed it. */
    const listed = () => {
        const log: string[] = [];
        const hands: ((now: Live<BackgroundRow[]>) => void)[] = [];
        const hooks: Pick<BackgroundHooks, "backgroundList" | "backgroundSet"> = {
            backgroundList: (onItem) => {
                const n = hands.push(onItem);
                log.push(`open ${n}`);
                return () => void log.push(`stop ${n}`);
            },
            backgroundSet: () => Promise.resolve({ ok: true }),
        };
        const changed = { times: 0 };
        const shown = switchesWhileShown(hooks, () => void changed.times++);
        const says = (n: number, apps: string[]) => hands[n - 1]({ pending: false, followed: true, data: apps.map((app) => ({ app, on: true, reason: "", at: 0 })) });
        return { log, changed, shown, says };
    };
    it("shown for an account: the list is opened once, however often that is said; what it says later draws", () => {
        const { log, changed, shown, says } = listed();
        const first = shown.show("alice1");
        expect([shown.show("alice1") === first, shown.now() === first, log]).toEqual([true, true, ["open 1"]]);
        says(1, ["mail"]);
        expect([first?.rows().map((row) => row.app), changed.times]).toEqual([["mail"], 1]);
    });
    it("no longer shown: the list is let go of, and there are no switches", () => {
        const { log, shown } = listed();
        shown.show("alice1");
        expect([shown.show(undefined), shown.now(), log]).toEqual([undefined, undefined, ["open 1", "stop 1"]]);
    });
    it("another account: the list of the one before is let go of and this one's opened; what the one before's says after draws nothing", () => {
        const { log, changed, shown, says } = listed();
        const alice = shown.show("alice1");
        const bob = shown.show("bob22");
        expect([bob === alice, log]).toEqual([false, ["open 1", "stop 1", "open 2"]]);
        says(1, ["mail"]);
        expect(changed.times).toBe(0);
        says(2, ["tokens"]);
        expect([changed.times, shown.now()?.rows().map((row) => row.app)]).toEqual([1, ["tokens"]]);
    });
    it("a list that answers inside the call that opens it: the switches handed back have it, and nothing is drawn for it", () => {
        const dummy = hooksDummy();
        dummy.data.background = [{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }];
        const changed = { times: 0 };
        const shown = switchesWhileShown(dummy.hooks, () => void changed.times++);
        expect([shown.show("alice1")?.rows().map((row) => row.app), changed.times]).toEqual([["mail"], 0]);
    });
});

describe("fuel used, as a share of the person's fuel when full", () => {
    it("tenths of a percent under ten, whole percents from there, and less than shows", () => {
        expect([fuelShare("40000", "10000000"), fuelShare("120000", "10000000"), fuelShare("1000000", "10000000"), fuelShare("2540000", "10000000"), fuelShare("300000", "10000000")]).toEqual(["0.4%", "1.2%", "10%", "25%", "3%"]);
        expect(fuelShare("1", "10000000")).toBe("under 0.1%");
    });
    it("nothing used, no capacity, or no number: no share", () => {
        expect([fuelShare("0", "10000000"), fuelShare("40000", "0"), fuelShare("lots", "10000000"), fuelShare("40000", "")]).toEqual([undefined, undefined, undefined, undefined]);
    });
});

describe("the notices: one line for an app, until the person closes it", () => {
    /** The notices over a hand that says what apps did, and a count of the times the view was told to draw. */
    const told = () => {
        let hear: (event: BackgroundActed) => void = () => undefined;
        let stopped = 0;
        const notices = backgroundNotices({
            backgroundActs: (onEvent) => {
                hear = onEvent;
                return () => {
                    stopped++;
                    hear = () => undefined;
                };
            },
        });
        const drawn = { times: 0 };
        const unsubscribe = notices.subscribe(() => void drawn.times++);
        const acts = (app: string, at: number, how: { fuel?: string; applied?: boolean; words?: string } = {}) => hear({ kind: "dock-background-acted", session: 1, app, at, fuel: how.fuel ?? "40000", applied: how.applied ?? true, words: how.words ?? `${app} did ${at}` });
        return { notices, drawn, unsubscribe, acts, stops: () => stopped, lines: () => notices.snapshot().map((line) => [line.app, line.count, line.refused, line.fuel, line.last.at, line.last.words]) };
    };

    it("nobody acted: no line; and nothing is heard before the start", () => {
        const { notices, acts, lines, drawn } = told();
        acts("mail", 1);
        expect([lines(), drawn.times]).toEqual([[], 0]);
        expect(notices.snapshot()).toBe(notices.snapshot());
    });
    it("an app acted: its line, with the one transaction, its fuel and the app's words; the view is told once", () => {
        const { notices, acts, lines, drawn } = told();
        notices.start();
        acts("mail", 5, { fuel: "40000", words: "Fetched 3 new messages" });
        expect(lines()).toEqual([["mail", 1, 0, "40000", 5, "Fetched 3 new messages"]]);
        expect(drawn.times).toBe(1);
    });
    it("the same app again: still one line, where it was, with the count, the fuel together, the refused counted, and the last one's time and words", () => {
        const { notices, acts, lines, drawn } = told();
        notices.start();
        acts("mail", 5);
        acts("tokens", 6, { fuel: "7" });
        acts("mail", 8, { applied: false, fuel: "2" });
        acts("mail", 9, { fuel: "0", words: "the last" });
        expect(lines()).toEqual([
            ["mail", 3, 1, "40002", 9, "the last"],
            ["tokens", 1, 0, "7", 6, "tokens did 6"],
        ]);
        expect(drawn.times).toBe(4);
    });
    it("a transaction whose fuel the network's answer did not say: the line has no fuel to say, alone or with others that said theirs, before it or after; nothing is estimated", () => {
        const { notices, acts, lines } = told();
        notices.start();
        acts("mail", 1, { fuel: "" });
        acts("tokens", 2, { fuel: "40000" });
        acts("tokens", 3, { fuel: "" });
        acts("chat", 4, { fuel: "" });
        acts("chat", 5, { fuel: "40000" });
        acts("forum", 6, { fuel: "lots" });
        expect(lines().map((line) => [line[0], line[1], line[3]])).toEqual([
            ["mail", 1, ""],
            ["tokens", 2, ""],
            ["chat", 2, ""],
            ["forum", 1, ""],
        ]);
        // (And Home's facts of such a line say nothing of fuel: no share, and no zero.)
        const time = (at: number) => `at ${at}`;
        expect(notices.snapshot().map((line) => noticeFacts(line, "10000000", time))).toEqual([["at 1"], ["at 3"], ["at 5"], ["at 6"]]);
    });
    it("closed: that app's line goes and the others stay; what the app does after starts its line anew, under the others", () => {
        const { notices, acts, lines, drawn } = told();
        notices.start();
        acts("mail", 1);
        acts("mail", 2);
        acts("tokens", 3);
        notices.close("mail");
        expect(lines()).toEqual([["tokens", 1, 0, "40000", 3, "tokens did 3"]]);
        expect(drawn.times).toBe(4);
        acts("mail", 4);
        expect(lines().map((line) => line.slice(0, 2))).toEqual([["tokens", 1], ["mail", 1]]);
    });
    it("closing an app that has no line changes nothing, and the view is not told", () => {
        const { notices, acts, drawn } = told();
        notices.start();
        acts("mail", 1);
        const before = notices.snapshot();
        notices.close("tokens");
        expect(notices.snapshot()).toBe(before);
        expect(drawn.times).toBe(1);
    });
    it("stopped: the events are let go of, and nothing more is heard; a view that no longer listens is not told", () => {
        const { notices, acts, lines, drawn, unsubscribe, stops } = told();
        const stop = notices.start();
        acts("mail", 1);
        unsubscribe();
        acts("mail", 2);
        expect(drawn.times).toBe(1);
        stop();
        expect(stops()).toBe(1);
        acts("mail", 3);
        expect(lines()).toEqual([["mail", 2, 0, "80000", 2, "mail did 2"]]);
    });
    it("over the supervisor's own side: only an app whose switch is on is ever heard of", () => {
        const dummy = hooksDummy();
        dummy.data.background = [
            { app: "mail", on: true, reason: "", at: 1 },
            { app: "psitube", on: false, reason: "", at: 2 },
        ];
        const notices = backgroundNotices(dummy.hooks);
        notices.start();
        dummy.backgroundAct("psitube", "uploaded");
        dummy.backgroundAct("mail", "fetched", { at: 7, fuel: "5" });
        expect(notices.snapshot().map((line) => [line.app, line.count, line.fuel, line.last.at, line.last.words])).toEqual([["mail", 1, "5", 7, "fetched"]]);
    });
    it("Home's facts of a line, in their order: when the last was, the fuel as a share, and what was refused", () => {
        const line = (count: number, refused: number, fuel: string) => ({ app: "mail", count, refused, fuel, last: { kind: "dock-background-acted" as const, session: 1, app: "mail", at: 99, fuel: "1", applied: true, words: "" } });
        const time = (at: number) => `at ${at}`;
        expect(noticeFacts(line(1, 0, "40000"), "10000000", time)).toEqual(["at 99", "0.4% of your fuel"]);
        expect(noticeFacts(line(1, 1, "40000"), "10000000", time)).toEqual(["at 99", "0.4% of your fuel", "was refused"]);
        expect(noticeFacts(line(3, 1, "120000"), "10000000", time)).toEqual(["at 99", "1.2% of your fuel", "1 was refused"]);
        expect(noticeFacts(line(3, 2, "0"), "10000000", time)).toEqual(["at 99", "2 were refused"]);
        // (The network does not bill, or the fuel is not known: no word of fuel.)
        expect(noticeFacts(line(1, 0, "40000"), undefined, time)).toEqual(["at 99"]);
    });
});
