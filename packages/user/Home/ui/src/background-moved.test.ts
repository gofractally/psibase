// ACTING IN THE BACKGROUND, THE QUESTION WHOSE ANSWERS MOVED (background-core.ts `moved`; issue 2945). The sheet keeps
// its own hold, counted from when it came into view. The page says when "Allow" and "Not now" stand elsewhere than
// they stood (answer-hold.ts `answerMoves`), and the hold starts anew there, on the sheet's one figure.
//
// (Each of these is held against faults planted in background-core.ts: src/ask-hold.faults.mjs, part "background".
// What a browser makes of a move is walked on the dummy-hooks page: e2e/approvals-mock.mjs.)
import { describe, expect, it } from "vitest";

import { BACKGROUND_HOLD_MS, backgroundQuestions } from "./background-core";
import type { BackgroundAnswer, BackgroundAsked, BackgroundHooks, BackgroundOver, BackgroundSaid } from "./hooks";

/** The questions over a supervisor that only notes what it was told, with a clock the test moves and a count of the times the view was told to draw. */
const asked = () => {
    let hear: (event: BackgroundAsked | BackgroundOver) => void = () => undefined;
    const sent: { ask: number; answer: BackgroundAnswer; shown_ms: number }[] = [];
    const hooks: Pick<BackgroundHooks, "backgroundAsks" | "backgroundAnswer"> = {
        backgroundAsks: (onEvent) => {
            hear = onEvent;
            return () => void (hear = () => undefined);
        },
        backgroundAnswer: (of, answer, shown_ms) => {
            sent.push({ ask: of.ask, answer, shown_ms });
            return new Promise<BackgroundSaid>(() => undefined);
        },
    };
    let at = 0;
    const questions = backgroundQuestions(hooks, () => at);
    questions.start();
    const drawn = { times: 0 };
    questions.subscribe(() => void drawn.times++);
    return { questions, sent, drawn, pass: (ms: number) => void (at += ms), asks: (ask: number, app: string) => hear({ kind: "dock-background-ask", session: 1, ask, app, reason: `${app} asks` }) };
};

describe("the question: its answers moved", () => {
    it("the hold starts anew, and the view is told to draw it anew: another moment", () => {
        const { questions, drawn, pass, asks } = asked();
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS);
        const before = [questions.snapshot().moment, drawn.times];
        questions.moved();
        expect([questions.snapshot().moment, drawn.times]).toEqual([before[0] + 1, before[1] + 1]);
    });
    it.each(["allow", "not-now"] as const)('"%s" pressed before the hold\'s time from the move is not taken, however long the question was up before; at that time it is, and the supervisor is told the time since the move', (answer) => {
        const { questions, sent, pass, asks } = asked();
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS * 5);
        questions.moved();
        expect([questions.answer(answer), sent.length]).toEqual([false, 0]);
        pass(BACKGROUND_HOLD_MS - 1);
        expect([questions.answer(answer), sent.length]).toEqual([false, 0]);
        pass(1);
        expect(questions.answer(answer)).toBe(true);
        expect(sent).toEqual([{ ask: 1, answer, shown_ms: BACKGROUND_HOLD_MS }]);
    });
    it("every move starts it again, one that comes while the answers are held too: counted from the last", () => {
        const { questions, sent, pass, asks } = asked();
        asks(1, "mail");
        pass(BACKGROUND_HOLD_MS);
        questions.moved();
        pass(BACKGROUND_HOLD_MS - 1);
        questions.moved();
        pass(BACKGROUND_HOLD_MS - 1);
        expect(questions.answer("allow")).toBe(false);
        pass(1);
        expect(questions.answer("allow")).toBe(true);
        expect(sent.map((one) => one.shown_ms)).toEqual([BACKGROUND_HOLD_MS]);
    });
    it("with no word of a move (a sheet that comes in with no motion): back in view, the hold is counted from there, not from when the question came", () => {
        const { questions, sent, pass, asks } = asked();
        asks(1, "mail");
        questions.seen(false);
        pass(BACKGROUND_HOLD_MS * 5);
        questions.seen(true);
        expect([questions.answer("allow"), sent.length]).toEqual([false, 0]);
        pass(BACKGROUND_HOLD_MS - 1);
        expect([questions.answer("allow"), sent.length]).toEqual([false, 0]);
        pass(1);
        expect(questions.answer("allow")).toBe(true);
        expect(sent).toEqual([{ ask: 1, answer: "allow", shown_ms: BACKGROUND_HOLD_MS }]);
    });
    it("with no question up nothing has moved: the view is not told to draw", () => {
        const { questions, drawn } = asked();
        questions.moved();
        expect([questions.snapshot().moment, drawn.times]).toEqual([0, 0]);
    });
});
