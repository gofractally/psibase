// ACTING IN THE BACKGROUND, WHAT HOME KEEPS OF IT (background-core.ts): which question is up and when a press on it is
// taken; and the switches as the supervisor lists them. The supervisor's side is the dummy's (hooks-dummy.ts), or a
// hand here where its answer has to come late or not at all.
import { describe, expect, it } from "vitest";

import { BACKGROUND_HOLD_MS, BACKGROUND_NAME, BACKGROUND_WORDS, backgroundQuestions, backgroundSwitches } from "./background-core";
import { backgroundRows } from "./background-settings";
import type { BackgroundAnswer, BackgroundAsked, BackgroundHooks, BackgroundOver, BackgroundRow, BackgroundSaid, Live } from "./hooks";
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
    const sent: { ask: number; answer: BackgroundAnswer; shown_ms: number; say: (word: BackgroundSaid) => void; fail: (why: unknown) => void }[] = [];
    const hooks: Pick<BackgroundHooks, "backgroundAsks" | "backgroundAnswer"> = {
        backgroundAsks: (onEvent) => {
            hear = onEvent;
            return () => void (hear = () => undefined);
        },
        backgroundAnswer: (of, answer, shown_ms) => new Promise<BackgroundSaid>((say, fail) => void sent.push({ ask: of.ask, answer, shown_ms, say, fail })),
    };
    let at = 0;
    const questions = backgroundQuestions(hooks, () => at);
    questions.start();
    const ask = (n: number, app: string): BackgroundAsked => ({ kind: "dock-background-ask", session: 1, ask: n, app, reason: `${app} asks` });
    return { questions, sent, pass: (ms: number) => void (at += ms), asks: (n: number, app: string) => hear(ask(n, app)), ends: (n: number, session = 1) => hear({ kind: "dock-background-over", session, ask: n }), up: () => questions.snapshot().up?.app };
};
const settled = () => new Promise<void>((done) => setTimeout(done, 0));

describe("the words", () => {
    it("Home's name for it, and what the two buttons and the × say", () => {
        expect([BACKGROUND_NAME, BACKGROUND_WORDS.allow, BACKGROUND_WORDS["not-now"], BACKGROUND_WORDS.close]).toEqual(["Background activity", "Allow", "Not now", "Close"]);
    });
});

describe("the question: one at a time, in the order they came", () => {
    it("nobody asks: nothing is up", () => {
        const { questions, drawn } = over();
        expect([questions.snapshot(), drawn.times]).toEqual([{ up: undefined, sending: false }, 0]);
    });
    it("an app asks: its question is up, as the supervisor said it, and the view is told once", () => {
        const { dummy, questions, drawn } = over();
        const ask = dummy.backgroundAsk("mail", "Fetch new mail while you are away");
        expect(questions.snapshot()).toEqual({ up: { kind: "dock-background-ask", session: 1, ask, app: "mail", reason: "Fetch new mail while you are away" }, sending: false });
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
        expect(questions.snapshot()).toEqual({ up: undefined, sending: false });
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
        ["refused for another reason", (one: { say: (word: BackgroundSaid) => void }) => one.say({ ok: false, why: "not-signed-in" })],
        ["not answered at all (the way to the supervisor failed)", (one: { fail: (why: unknown) => void }) => one.fail(new Error("gone"))],
    ])("%s: nothing can be answered here any more, and the question goes; the next comes up", async (_name, answer) => {
        const { questions, sent, pass, asks, up } = late();
        asks(1, "mail");
        asks(2, "psitube");
        pass(BACKGROUND_HOLD_MS);
        questions.answer("allow");
        answer(sent[0]);
        await settled();
        expect([up(), questions.snapshot().sending]).toEqual(["psitube", false]);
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
        expect(await switches.press("psitube")).toEqual({ ok: true });
        expect(await switches.press("mail")).toEqual({ ok: true });
        expect(dummy.done).toEqual([
            { did: "backgroundSet", with: { app: "psitube", on: true } },
            { did: "backgroundSet", with: { app: "mail", on: false } },
        ]);
        expect(switches.rows().map((row) => [row.app, row.on])).toEqual([
            ["mail", false],
            ["psitube", true],
            ["tokens", true],
        ]);
        // (Pressed again: back.)
        await switches.press("mail");
        expect(dummy.done[2]).toEqual({ did: "backgroundSet", with: { app: "mail", on: true } });
    });
    it("refused: the switch is as the supervisor's list has it", async () => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        const changed = { times: 0 };
        const switches = backgroundSwitches(dummy.hooks, () => void changed.times++);
        dummy.refuse("backgroundSet", "unavailable");
        expect(await switches.press("mail")).toEqual({ ok: false, why: "unavailable" });
        expect([switches.rows()[0], changed.times]).toEqual([{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }, 1]);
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
    ] as const)("the list %s: no switch is shown; said, they are", (_name, state) => {
        const dummy = hooksDummy();
        dummy.data.background = three();
        dummy.put("backgroundList", state);
        const switches = backgroundSwitches(dummy.hooks, () => undefined);
        expect(switches.rows()).toEqual([]);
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
    const made = (rows: BackgroundRow[]) => backgroundRows(el, rows, app) as unknown as Made[];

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
            { tag: "div", attrs: { class: "head" }, kids: [{ tag: "span", attrs: {}, kids: ["Background activity"] }] },
        ]);
        expect(rows.slice(2)).toEqual([
            {
                tag: "button",
                attrs: { class: "item switch-row", type: "button", role: "switch", "aria-checked": "true", "data-do": "background", "data-app": "mail" },
                kids: [
                    { tag: "mark", attrs: { of: "mail" }, kids: [] },
                    { tag: "div", attrs: {}, kids: ["App mail", { tag: "small", attrs: {}, kids: ["Fetch new mail"] }] },
                    { tag: "span", attrs: { class: "switch on", "aria-hidden": "true" }, kids: [] },
                ],
            },
            {
                tag: "button",
                attrs: { class: "item switch-row", type: "button", role: "switch", "aria-checked": "false", "data-do": "background", "data-app": "psitube" },
                kids: [
                    { tag: "mark", attrs: { of: "psitube" }, kids: [] },
                    { tag: "div", attrs: {}, kids: ["App psitube", { tag: "small", attrs: {}, kids: ["Finish uploads"] }] },
                    { tag: "span", attrs: { class: "switch", "aria-hidden": "true" }, kids: [] },
                ],
            },
        ]);
    });
});
