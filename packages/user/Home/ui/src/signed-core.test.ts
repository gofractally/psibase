// THE RECORD OF WHAT THIS BROWSER SENT, WHAT HOME KEEPS OF IT (signed-core.ts): Home's own sentences; which question
// is up and when a press on it is taken; the switches as the supervisor lists them; and the notice of a transaction
// that this browser did not send. The supervisor's side is the dummy's (hooks-dummy.ts), or a hand here where its
// answer has to come late or not at all.
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Live, SignedAnswer, SignedAsked, SignedElsewhere, SignedHooks, SignedLine, SignedMissed, SignedOver, SignedRow, SignedSaid, SignedWhy } from "./hooks";
import { hooksDummy } from "./hooks-dummy";
import { SEEN_IDS_MAX, SIGNED_HOLD_MS, SIGNED_NAME, SIGNED_WORDS, raiseOnDevice, readerOf, signedNotices, signedQuestions, signedSwitches, signedSwitchesWhileShown, signedWay } from "./signed-core";

const settled = () => new Promise<void>((done) => setTimeout(done, 0));
const question = (ask: number, app: string, session = 1): SignedAsked => ({ kind: "dock-signed-ask", session, ask, app });

/** The questions over the dummy, with a clock the test moves and a count of the times the view was told to draw. */
const over = (dummy = hooksDummy()) => {
    let at = 1000;
    const questions = signedQuestions(dummy.hooks, () => at);
    const drawn = { times: 0 };
    const unsubscribe = questions.subscribe(() => void drawn.times++);
    const stop = questions.start();
    return {
        dummy,
        questions,
        drawn,
        unsubscribe,
        stop,
        pass: (ms: number) => void (at += ms),
        up: () => questions.snapshot().up?.app,
        /** What the supervisor was told to write, in order. */
        told: () => dummy.done.filter((one) => one.did === "signedAnswer").map((one) => one.with),
    };
};
/** A supervisor whose word on an answer comes when the test gives it. */
const late = () => {
    let hear: (event: SignedAsked | SignedOver) => void = () => undefined;
    const sent: { session: number; ask: number; answer: SignedAnswer; shown_ms: number; say: (word: SignedSaid) => void; fail: (why: unknown) => void }[] = [];
    const hooks: Pick<SignedHooks, "signedAsks" | "signedAnswer"> = {
        signedAsks: (onEvent) => {
            hear = onEvent;
            return () => void (hear = () => undefined);
        },
        signedAnswer: (of, answer, shown_ms) => new Promise<SignedSaid>((say, fail) => void sent.push({ session: of.session, ask: of.ask, answer, shown_ms, say, fail })),
    };
    let at = 0;
    const questions = signedQuestions(hooks, () => at);
    questions.start();
    const drawn = { times: 0 };
    questions.subscribe(() => void drawn.times++);
    return {
        questions,
        sent,
        drawn,
        pass: (ms: number) => void (at += ms),
        asks: (n: number, app: string, session = 1) => hear(question(n, app, session)),
        ends: (n: number, session = 1) => hear({ kind: "dock-signed-over", session, ask: n }),
        told: () => sent.map(({ session, ask, answer, shown_ms }) => ({ session, ask, answer, shown_ms })),
    };
};

describe("the words", () => {
    it("Home's name for it, what the two buttons and the × say, and the switch", () => {
        expect([SIGNED_NAME, SIGNED_WORDS.allow, SIGNED_WORDS["not-now"], SIGNED_WORDS.close, SIGNED_WORDS.switch]).toEqual(["Your activity", "Allow", "Not now", "Close", "Can see your activity"]);
    });
    it("the title asks about the app by its account", () => {
        expect(SIGNED_WORDS.title("mail")).toBe("Let @mail see your activity?");
    });
    it("the question names the app as Home names it, and says what it would read", () => {
        expect(SIGNED_WORDS.asks('@mail ("Mail")')).toBe('@mail ("Mail") would like to read the record of every transaction you sent from this browser: which app you used and what it sent.');
    });
    it("all or none; and the way to the switch: Home, its settings, the section the switch is in", () => {
        expect([SIGNED_WORDS.all, signedWay(), SIGNED_WORDS.change(signedWay())]).toEqual(["It sees all of it or none.", "Home / Settings / Apps", "You can change this at any time in Home / Settings / Apps."]);
    });
    it("the notice names the account and counts: one transaction, several", () => {
        expect([SIGNED_WORDS.elsewhere("alice1", 1), SIGNED_WORDS.elsewhere("alice1", 3)]).toEqual(["A transaction was applied as @alice1 that was not sent from this browser.", "3 transactions were applied as @alice1 that were not sent from this browser."]);
    });
    it("the supervisor lists the most it lists and says there are others: more than that many, whatever the count is", () => {
        expect([SIGNED_WORDS.elsewhere("alice1", 50, true), SIGNED_WORDS.elsewhere("alice1", 1, true), SIGNED_WORDS.elsewhere("alice1", 70, true), SIGNED_WORDS.elsewhere("alice1", 50, false)]).toEqual([
            "More than 50 transactions were applied as @alice1 that were not sent from this browser.",
            "More than 50 transactions were applied as @alice1 that were not sent from this browser.",
            "More than 50 transactions were applied as @alice1 that were not sent from this browser.",
            "50 transactions were applied as @alice1 that were not sent from this browser.",
        ]);
    });
    it("what a press on the notice does", () => {
        expect(SIGNED_WORDS.open('@mail ("Mail")')).toBe('Open @mail ("Mail")');
    });
    it("where nothing changed: for whom, that the list could not be read, and the press that reads it again", () => {
        expect([SIGNED_WORDS.notKept('@mail ("Mail")'), SIGNED_WORDS.notRead, SIGNED_WORDS.again]).toEqual(['Nothing was changed for @mail ("Mail").', "The apps that asked could not be listed.", "Try again"]);
    });
    /** Every word the supervisor or Home refuses in, and Home's sentence for it. */
    const SENTENCES: Record<SignedWhy, string> = {
        "not-the-dock": "This works only where Home is open in a tab or window of its own.",
        "not-signed-in": "You are not signed in on this device. Sign in, then try again.",
        "not-this-app": "Your answer did not match the app that asked. Reload this page, then try again.",
        "not-a-line": "Your answer could not be passed on. Reload this page, then try again.",
        "too-soon": "That press came too soon after the question appeared. Press again.",
        "not-asked": "This app has not asked to see your activity.",
        unavailable: "This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this.",
        "not-a-page": "The page that asked is no longer open.",
        "no-answer": "No answer came. Try again.",
        refused: "No reason was given.",
    };
    it("why a line was not written: a sentence of Home's for every word a refusal comes in", () => {
        expect(SIGNED_WORDS.why).toEqual(SENTENCES);
    });
    it("why a switch was not turned: the same sentences, but that no question appeared there", () => {
        expect(SIGNED_WORDS.whySwitch).toEqual({ ...SENTENCES, "too-soon": "That press came too soon after this switch appeared. Press again." });
    });
});

describe("the question: one at a time, the app that was asked about first", () => {
    it("an app's page reads the record and the app has no line: its question is up, and the view is told once", () => {
        const { dummy, questions, drawn } = over();
        const ask = dummy.signedAsk("mail")!;
        expect([questions.snapshot(), drawn.times]).toEqual([{ up: question(ask, "mail"), sending: false, moment: 1 }, 1]);
    });
    it("a second app waits: the first that was asked about stays up, and nothing is drawn for the one that waits", () => {
        const { dummy, drawn, up } = over();
        dummy.signedAsk("mail");
        dummy.signedAsk("chat");
        expect([up(), drawn.times]).toEqual(["mail", 1]);
    });
    it("answered, the app that waited is asked about, and its moment starts then: a press at once is not taken", () => {
        const { dummy, questions, pass, up, told } = over();
        dummy.signedAsk("mail");
        dummy.signedAsk("chat");
        pass(5000);
        questions.answer("allow");
        expect([up(), questions.snapshot().moment, questions.answer("allow"), told().length]).toEqual(["chat", 2, false, 1]);
    });
    it("a question is known by who put it and by its number: the same number from another is not it", () => {
        const { questions, asks, ends } = late();
        asks(1, "mail", 1);
        ends(1, 9);
        expect(questions.snapshot().up).toEqual(question(1, "mail", 1));
    });
    it("stopped, nothing more is heard", () => {
        const { dummy, stop, up } = over();
        stop();
        dummy.signedAsk("mail");
        expect(up()).toBeUndefined();
    });
    it("a view that stopped listening is told nothing more", () => {
        const { dummy, drawn, unsubscribe } = over();
        unsubscribe();
        dummy.signedAsk("mail");
        expect(drawn.times).toBe(0);
    });
});

describe("the question: when a press is taken", () => {
    it('"Allow" is not taken until the question has been in view for 1200 ms; then the supervisor is told to write the line that gives leave, and how long the question was in view', () => {
        const { dummy, questions, pass, told } = over();
        const ask = dummy.signedAsk("mail")!;
        pass(1199);
        const early = [questions.answer("allow"), told().length];
        pass(1);
        const taken = questions.answer("allow");
        expect([SIGNED_HOLD_MS, early, taken, told()]).toEqual([1200, [false, 0], true, [{ session: 1, ask, answer: "allow", shown_ms: 1200 }]]);
    });
    it('"Not now" is held the same, and is a line that says no', () => {
        const { dummy, questions, pass, told } = over();
        const ask = dummy.signedAsk("mail")!;
        pass(1199);
        const early = [questions.answer("not-now"), told().length];
        pass(301);
        const taken = questions.answer("not-now");
        expect([early, taken, told()]).toEqual([[false, 0], true, [{ session: 1, ask, answer: "deny", shown_ms: 1500 }]]);
    });
    it("closed with nothing pressed: taken at once, and the supervisor is told to write a line that says no", () => {
        const { dummy, questions, pass, told } = over();
        const ask = dummy.signedAsk("mail")!;
        pass(300);
        const taken = questions.answer("closed");
        expect([taken, told()]).toEqual([true, [{ session: 1, ask, answer: "deny", shown_ms: 300 }]]);
    });
    it("closed: the sheet is gone before the supervisor has said anything, and the app that waited is asked about", () => {
        const { questions, asks, told } = late();
        asks(1, "mail");
        asks(2, "chat");
        questions.answer("closed");
        expect([questions.snapshot(), told()]).toEqual([{ up: question(2, "chat"), sending: false, moment: 2 }, [{ session: 1, ask: 1, answer: "deny", shown_ms: 0 }]]);
    });
    it('out of view (another tab, or something of Home\'s over the stage) no time counts: "Allow" and "Not now" are not taken however long it lasts', () => {
        const { dummy, questions, pass, told } = over();
        dummy.signedAsk("mail");
        pass(600);
        questions.seen(false);
        pass(60_000);
        expect([questions.answer("allow"), questions.answer("not-now"), told().length]).toEqual([false, false, 0]);
    });
    it("back in view the moment starts anew and is drawn anew: the time told is the time since then", () => {
        const { dummy, questions, drawn, pass, told } = over();
        const ask = dummy.signedAsk("mail")!;
        pass(1000);
        questions.seen(false);
        pass(5000);
        questions.seen(true);
        const anew = [questions.snapshot().moment, drawn.times];
        pass(1199);
        const early = questions.answer("allow");
        pass(1);
        questions.answer("allow");
        expect([anew, early, told()]).toEqual([[2, 2], false, [{ session: 1, ask, answer: "allow", shown_ms: 1200 }]]);
    });
    it("closed while out of view: taken, and the time in view that is told is none", () => {
        const { dummy, questions, pass, told } = over();
        const ask = dummy.signedAsk("mail")!;
        pass(700);
        questions.seen(false);
        pass(700);
        questions.answer("closed");
        expect(told()).toEqual([{ session: 1, ask, answer: "deny", shown_ms: 0 }]);
    });
    it("said to be in view while it is: the moment goes on, and nothing is drawn", () => {
        const { dummy, questions, drawn, pass } = over();
        dummy.signedAsk("mail");
        pass(600);
        questions.seen(true);
        pass(600);
        expect([questions.snapshot().moment, drawn.times, questions.answer("allow")]).toEqual([1, 1, true]);
    });
    it("a question that comes while the sheet is out of view is held from when it comes into view", () => {
        const { dummy, questions, pass } = over();
        questions.seen(false);
        dummy.signedAsk("mail");
        pass(5000);
        const out = questions.answer("allow");
        questions.seen(true);
        pass(1199);
        const early = questions.answer("allow");
        pass(1);
        expect([out, early, questions.answer("allow")]).toEqual([false, false, true]);
    });
    it("coming into view with no question up starts nothing", () => {
        const { questions, drawn } = over();
        questions.seen(false);
        questions.seen(true);
        expect([questions.snapshot(), drawn.times]).toEqual([{ up: undefined, sending: false, moment: 0 }, 0]);
    });
});

describe("the question: what the supervisor says of the line", () => {
    /** A question about Mail, pressed "Allow" once it may be. */
    const allowed = () => {
        const hand = late();
        hand.asks(1, "mail");
        hand.pass(1200);
        hand.questions.answer("allow");
        return hand;
    };
    it("while the line is on its way the view says so, and no press is taken, not even the ×", () => {
        const { questions, told } = allowed();
        const during = [questions.snapshot().sending, questions.answer("allow"), questions.answer("not-now"), questions.answer("closed")];
        expect([during, told().length, questions.snapshot().up?.app]).toEqual([[true, false, false, false], 1, "mail"]);
    });
    it("it wrote the line: the sheet goes", async () => {
        const { questions, sent } = allowed();
        sent[0].say({ ok: true });
        await settled();
        expect(questions.snapshot()).toEqual({ up: undefined, sending: false, moment: 1 });
    });
    it("refused as too soon: the question stays, says nothing, and is pressed again", async () => {
        const { questions, sent, pass, told } = allowed();
        sent[0].say({ ok: false, why: "too-soon" });
        await settled();
        const after = questions.snapshot();
        pass(10);
        const again = questions.answer("allow");
        expect([after, again, told().map((one) => one.shown_ms)]).toEqual([{ up: question(1, "mail"), sending: false, moment: 1 }, true, [1200, 1210]]);
    });
    it("refused for anything else: the sheet stays and says why, and takes neither answer again", async () => {
        const { questions, sent, told } = allowed();
        sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        expect([questions.snapshot(), questions.answer("allow"), questions.answer("not-now"), told().length]).toEqual([{ up: question(1, "mail"), sending: false, moment: 1, refused: "unavailable" }, false, false, 1]);
    });
    it("closing the sheet that says a line was refused takes it down, and tells the supervisor nothing more", async () => {
        const { questions, sent, told } = allowed();
        sent[0].say({ ok: false, why: "not-signed-in" });
        await settled();
        const taken = questions.answer("closed");
        expect([taken, questions.snapshot().up, told().length]).toEqual([true, undefined, 1]);
    });
    it("no word came from the supervisor at all: said as no answer", async () => {
        const { questions, sent } = allowed();
        sent[0].fail(new Error("lost"));
        await settled();
        expect(questions.snapshot().refused).toBe("no-answer");
    });
});

describe("the question: over", () => {
    it("the question that is up is over (its line was written elsewhere, or nobody answered in time): it goes, and the next is up with a moment of its own", () => {
        const { dummy, questions, up } = over();
        const first = dummy.signedAsk("mail")!;
        dummy.signedAsk("chat");
        dummy.signedOver(first);
        expect([up(), questions.snapshot().moment]).toEqual(["chat", 2]);
    });
    it("a question that waits is over: it never comes up, and nothing is drawn for it", () => {
        const { dummy, questions, drawn, up } = over();
        dummy.signedAsk("mail");
        dummy.signedOver(dummy.signedAsk("chat")!);
        const quiet = drawn.times;
        questions.answer("closed");
        expect([quiet, up()]).toEqual([1, undefined]);
    });
    it("over after its line was refused: the sheet that says so stays until it is closed", async () => {
        const { questions, sent, asks, ends, pass } = late();
        asks(1, "mail");
        pass(1200);
        questions.answer("allow");
        sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        ends(1);
        expect(questions.snapshot()).toEqual({ up: question(1, "mail"), sending: false, moment: 1, refused: "unavailable" });
    });
    it("over while its line is on its way, and the next is pressed: the first's late word changes nothing of the next", async () => {
        const { questions, sent, asks, ends, pass, told } = late();
        asks(1, "mail");
        asks(2, "chat");
        pass(1200);
        questions.answer("allow");
        ends(1);
        pass(1200);
        questions.answer("allow");
        sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        expect([questions.snapshot(), questions.answer("allow"), told().length]).toEqual([{ up: question(2, "chat"), sending: true, moment: 2 }, false, 2]);
    });
});

describe("the question: the line is the app's", () => {
    it("a second question about an app whose question is up or waits is that same question: one sheet for an app, and nothing more is drawn", () => {
        const { questions, drawn, asks } = late();
        asks(1, "mail");
        asks(2, "chat");
        asks(3, "mail", 2);
        asks(4, "chat", 2);
        const order = [questions.snapshot().up?.ask];
        questions.answer("closed");
        order.push(questions.snapshot().up?.ask);
        questions.answer("closed");
        order.push(questions.snapshot().up?.ask);
        expect([order, drawn.times]).toEqual([[1, 2, undefined], 3]);
    });
    it("the line is written once, for the first question about that app that is up", () => {
        const { questions, asks, pass, told } = late();
        asks(1, "mail");
        asks(7, "mail", 2);
        pass(1200);
        questions.answer("allow");
        expect(told()).toEqual([{ session: 1, ask: 1, answer: "allow", shown_ms: 1200 }]);
    });
    it("the first about an app is over while another about it is up: the sheet stays, and the answer goes for the one that is left", () => {
        const { questions, asks, ends, pass, told } = late();
        asks(1, "mail");
        asks(7, "mail", 2);
        ends(1);
        const still = questions.snapshot().up?.app;
        pass(1200);
        questions.answer("not-now");
        expect([still, told()]).toEqual(["mail", [{ session: 2, ask: 7, answer: "deny", shown_ms: 1200 }]]);
    });
    it("the app is asked about again while the sheet says its line was refused: another question, up when this one is closed; closing tells the supervisor nothing", async () => {
        const { questions, sent, asks, pass, told } = late();
        asks(1, "mail");
        pass(1200);
        questions.answer("allow");
        sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        asks(2, "mail");
        questions.answer("closed");
        expect([questions.snapshot(), told().length]).toEqual([{ up: question(2, "mail"), sending: false, moment: 2 }, 1]);
    });
    it("the app is asked about again while its line is on its way: another question, up once the first's line is written", async () => {
        const { questions, sent, asks, pass } = late();
        asks(1, "mail");
        pass(1200);
        questions.answer("allow");
        asks(2, "mail");
        sent[0].say({ ok: true });
        await settled();
        expect(questions.snapshot()).toEqual({ up: question(2, "mail"), sending: false, moment: 2 });
    });
});

/** The switches over the dummy, with a clock the test moves and a count of the times the view was told to draw. */
const switched = (lines: SignedLine[] = [], dummy = hooksDummy()) => {
    dummy.data.signed = lines;
    let at = 0;
    const drawn = { times: 0 };
    const switches = signedSwitches(dummy.hooks, () => void drawn.times++, () => at);
    return {
        dummy,
        switches,
        drawn,
        pass: (ms: number) => void (at += ms),
        /** The supervisor's lines are these now, and it says so. */
        lists: (now: SignedLine[]) => {
            dummy.data.signed = now;
            dummy.said("signedList");
        },
        /** What the supervisor was asked to write for a switch, in order. */
        sets: () => dummy.done.filter((one) => one.did === "signedSet").map((one) => one.with),
        shown: () => switches.lines().map((line) => [line.app, line.allowed]),
    };
};
/** A supervisor's list and switches in the test's hand: what it lists, and its word on each switch when the test gives it. */
const handed = () => {
    let item: (now: Live<SignedLine[]>) => void = () => undefined;
    const sets: { app: string; allowed: boolean; shown_ms: number; say: (word: SignedSaid) => void; fail: (why: unknown) => void }[] = [];
    const log: string[] = [];
    const hooks: Pick<SignedHooks, "signedList" | "signedSet"> = {
        signedList: (onItem) => {
            item = onItem;
            log.push("open");
            return () => void log.push("stop");
        },
        signedSet: (app, allowed, shown_ms) => new Promise<SignedSaid>((say, fail) => void sets.push({ app, allowed, shown_ms, say, fail })),
    };
    const drawn = { times: 0 };
    const switches = signedSwitches(hooks, () => void drawn.times++, () => 0);
    return {
        switches,
        sets,
        log,
        drawn,
        lists: (lines: SignedLine[]) => item({ pending: false, followed: true, data: lines }),
        fails: (reason: string, retry: () => void = () => undefined) => item({ pending: false, followed: false, error: { reason, retry } }),
    };
};
const MAIL_ON: SignedLine = { app: "mail", allowed: true, at: 1 };
const CHAT_OFF: SignedLine = { app: "chat", allowed: false, at: 2 };

describe("the switches: the supervisor's list", () => {
    it("the apps that have a line, each as its line says", () => {
        const { shown } = switched([MAIL_ON, CHAT_OFF]);
        expect(shown()).toEqual([
            ["chat", false],
            ["mail", true],
        ]);
    });
    it("the list changes at the supervisor (a question answered, a switch turned elsewhere): the switches are the new list, and the view is told", () => {
        const { drawn, lists, shown } = switched([MAIL_ON]);
        const before = drawn.times;
        lists([{ ...MAIL_ON, allowed: false }, CHAT_OFF]);
        expect([shown(), drawn.times - before]).toEqual([
            [
                ["chat", false],
                ["mail", false],
            ],
            1,
        ]);
    });
    it("a press on a switch that is on asks for the line that says no; on one that is off, for the line that gives leave; and the switches are the supervisor's list after it", async () => {
        const { switches, pass, sets, shown } = switched([MAIL_ON, CHAT_OFF]);
        switches.seen(true);
        pass(1500);
        const said = [await switches.press("mail"), await switches.press("chat")];
        expect([said, sets(), shown()]).toEqual([
            [{ ok: true }, { ok: true }],
            [
                { app: "mail", allowed: false, shown_ms: 1500 },
                { app: "chat", allowed: true, shown_ms: 1500 },
            ],
            [
                ["chat", true],
                ["mail", false],
            ],
        ]);
    });
    it("WHAT IS SHOWN IS THE SUPERVISOR'S LIST, NEVER WHAT WAS PRESSED: a press it takes without its list changing changes no switch", async () => {
        const { switches, sets, lists } = handed();
        lists([CHAT_OFF]);
        const pressed = switches.press("chat");
        sets[0].say({ ok: true });
        await pressed;
        expect(switches.lines()).toEqual([CHAT_OFF]);
    });
    it("a press for an app that has no line asks nothing", () => {
        const { switches, sets } = switched([MAIL_ON]);
        expect([switches.press("forum"), sets()]).toEqual([undefined, []]);
    });
});

describe("the switches: how long a row has been in view", () => {
    it("rows that are not in view have been in view for no time", async () => {
        const { switches, pass, sets } = switched([CHAT_OFF]);
        pass(5000);
        await switches.press("chat");
        expect(sets()).toEqual([{ app: "chat", allowed: true, shown_ms: 0 }]);
    });
    it("out of view and back: counted from when they came back", async () => {
        const { switches, pass, sets } = switched([CHAT_OFF]);
        switches.seen(true);
        pass(3000);
        switches.seen(false);
        pass(3000);
        switches.seen(true);
        pass(1300);
        await switches.press("chat");
        expect(sets()).toEqual([{ app: "chat", allowed: true, shown_ms: 1300 }]);
    });
    it("said to be in view while they are: the time goes on", async () => {
        const { switches, pass, sets } = switched([CHAT_OFF]);
        switches.seen(true);
        pass(700);
        switches.seen(true);
        pass(700);
        await switches.press("chat");
        expect(sets()).toEqual([{ app: "chat", allowed: true, shown_ms: 1400 }]);
    });
    it("an app whose line came while the rows were in view: counted from when its row came", async () => {
        const { switches, pass, sets, lists } = switched([MAIL_ON]);
        switches.seen(true);
        pass(5000);
        lists([MAIL_ON, CHAT_OFF]);
        pass(1250);
        await switches.press("chat");
        expect(sets()).toEqual([{ app: "chat", allowed: true, shown_ms: 1250 }]);
    });
    it("a row that went and came back: counted from when it came back", async () => {
        const { switches, pass, sets, lists } = switched([CHAT_OFF]);
        switches.seen(true);
        pass(4000);
        lists([]);
        pass(1000);
        lists([CHAT_OFF]);
        pass(200);
        await switches.press("chat");
        expect(sets()).toEqual([{ app: "chat", allowed: true, shown_ms: 200 }]);
    });
    it("turned off and at once on again: the row was in view all the while", async () => {
        const { switches, pass, sets } = switched([MAIL_ON]);
        switches.seen(true);
        pass(1500);
        await switches.press("mail");
        await switches.press("mail");
        expect(sets()).toEqual([
            { app: "mail", allowed: false, shown_ms: 1500 },
            { app: "mail", allowed: true, shown_ms: 1500 },
        ]);
    });
});

describe("the switches: nothing changed", () => {
    it("refused: the switch is as the list has it, why is said for that app, and the view is told once", async () => {
        const { dummy, switches, drawn, shown } = switched([MAIL_ON]);
        dummy.refuse("signedSet", "unavailable");
        const before = drawn.times;
        const said = await switches.press("mail");
        expect([said, shown(), switches.said(), drawn.times - before]).toEqual([{ ok: false, why: "unavailable" }, [["mail", true]], { refused: { app: "mail", why: "unavailable" } }, 1]);
    });
    it("no word came from the supervisor at all: said as no answer", async () => {
        const { switches, sets, lists } = handed();
        lists([MAIL_ON]);
        const pressed = switches.press("mail");
        sets[0].fail(new Error("lost"));
        await pressed;
        expect(switches.said()).toEqual({ refused: { app: "mail", why: "no-answer" } });
    });
    it("what was refused is said no longer once the list comes again", async () => {
        const { dummy, switches, lists } = switched([MAIL_ON]);
        dummy.refuse("signedSet", "unavailable");
        await switches.press("mail");
        lists([MAIL_ON]);
        expect(switches.said()).toEqual({});
    });
    it("nor once a switch is turned: the view is told", async () => {
        const { switches, sets, lists, drawn } = handed();
        lists([MAIL_ON, CHAT_OFF]);
        const refused = switches.press("mail");
        sets[0].say({ ok: false, why: "unavailable" });
        await refused;
        const before = drawn.times;
        const turned = switches.press("chat");
        sets[1].say({ ok: true });
        await turned;
        expect([switches.said(), drawn.times - before]).toEqual([{}, 1]);
    });
    it("the list could be read and then cannot: the switches it had go", () => {
        const { switches, lists, fails } = handed();
        lists([MAIL_ON]);
        fails("unavailable");
        expect(switches.lines()).toEqual([]);
    });
    it('the list could not be read: no switch, why is said in the word Home knows, and "Try again" reads it again', () => {
        const dummy = hooksDummy();
        dummy.put("signedList", { error: "unavailable" });
        const { switches, shown } = switched([MAIL_ON], dummy);
        const failed = [shown(), switches.said().failed?.why, switches.said().refused];
        switches.again();
        expect([failed, dummy.retried]).toEqual([[[], "unavailable", undefined], ["signedList"]]);
    });
    it("it could not be read for a reason Home has no sentence for: that is said with no why", () => {
        const { switches, fails } = handed();
        fails("the supervisor's own words");
        expect([Boolean(switches.said().failed), switches.said().failed?.why]).toEqual([true, undefined]);
    });
    it("the list fails while a switch's line is on its way: that it could not be read stays said when the word comes", async () => {
        const { switches, sets, lists, fails } = handed();
        lists([MAIL_ON]);
        const pressed = switches.press("mail");
        fails("unavailable");
        sets[0].say({ ok: false, why: "no-answer" });
        await pressed;
        expect([switches.said().failed?.why, switches.said().refused]).toEqual(["unavailable", { app: "mail", why: "no-answer" }]);
    });
    it("let go of: the supervisor's list is watched no longer, and a word that comes late tells the view nothing", async () => {
        const { switches, sets, lists, log, drawn } = handed();
        lists([MAIL_ON]);
        const pressed = switches.press("mail");
        switches.stop();
        const before = drawn.times;
        sets[0].say({ ok: false, why: "unavailable" });
        await pressed;
        expect([log, drawn.times - before, switches.said()]).toEqual([["open", "stop"], 0, {}]);
    });
});

describe("the switches are watched while Settings shows them, and no longer", () => {
    /** The supervisor's list as a hand: how many times it was opened and let go of, and who is handed it. */
    const listed = () => {
        const log: string[] = [];
        const hands: ((now: Live<SignedLine[]>) => void)[] = [];
        const hooks: Pick<SignedHooks, "signedList" | "signedSet"> = {
            signedList: (onItem) => {
                const n = hands.push(onItem);
                log.push(`open ${n}`);
                return () => void log.push(`stop ${n}`);
            },
            signedSet: () => Promise.resolve({ ok: true }),
        };
        const changed = { times: 0 };
        const shown = signedSwitchesWhileShown(hooks, () => void changed.times++, () => 0);
        const says = (n: number, apps: string[]) => hands[n - 1]({ pending: false, followed: true, data: apps.map((app) => ({ app, allowed: true, at: 0 })) });
        return { log, changed, shown, says };
    };
    it("nothing is watched until Settings shows them", () => {
        const { log, shown } = listed();
        expect([log, shown.now()]).toEqual([[], undefined]);
    });
    it("shown for an account: the list is opened once, however often that is said; what it says later draws", () => {
        const { log, changed, shown, says } = listed();
        const first = shown.show("alice1");
        const again = [shown.show("alice1") === first, shown.now() === first, [...log]];
        says(1, ["mail"]);
        expect([again, first?.lines().map((line) => line.app), changed.times]).toEqual([[true, true, ["open 1"]], ["mail"], 1]);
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
        says(1, ["mail"]);
        const stale = changed.times;
        says(2, ["tokens"]);
        expect([bob === alice, log, stale, changed.times, shown.now()?.lines().map((line) => line.app)]).toEqual([false, ["open 1", "stop 1", "open 2"], 0, 1, ["tokens"]]);
    });
    it("a list that answers inside the call that opens it: the switches handed back have it, and nothing is drawn for it", () => {
        const dummy = hooksDummy();
        dummy.data.signed = [MAIL_ON];
        const changed = { times: 0 };
        const shown = signedSwitchesWhileShown(dummy.hooks, () => void changed.times++, () => 0);
        expect([shown.show("alice1")?.lines().map((line) => line.app), changed.times]).toEqual([["mail"], 0]);
    });
    it("the clock given is the one a row's time in view is read from", async () => {
        const dummy = hooksDummy();
        dummy.data.signed = [CHAT_OFF];
        let at = 0;
        const switches = signedSwitchesWhileShown(dummy.hooks, () => undefined, () => at).show("alice1")!;
        switches.seen(true);
        at = 2000;
        await switches.press("chat");
        expect(dummy.done.at(-1)?.with).toEqual({ app: "chat", allowed: true, shown_ms: 2000 });
    });
});

/** The id of a transaction, as the supervisor says one: 64 hex digits. And its row in the record, as the supervisor names one. */
const ID = (n: number) => n.toString(16).padStart(64, "0");
const ROW = (n: number, at = n): SignedRow => ({ id: ID(n), block: 1, at, name: ID(n).slice(0, 24) });
/** Whatever was promised has come. */
const turn = async () => {
    for (let i = 0; i < 8; ++i) await Promise.resolve();
};
/**
 * The notice for who the dummy is signed in as, with what was raised on the device and how often the view was told to
 * draw. `found`: what was applied while Home was closed, each with when (the supervisor has its row before the notice
 * starts). `told`: each call that said what the person has seen; `asked`: how often what was missed was asked.
 */
const noticed = (lines: SignedLine[] = [], dummy = hooksDummy(), found: [n: number, at: number][] = []) => {
    dummy.data.signed = lines;
    for (const [n, at] of found) dummy.signedFound(ID(n), { at });
    const raised: string[] = [];
    const log: string[] = [];
    const told: string[][] = [];
    const asked = { times: 0 };
    const hooks: Pick<SignedHooks, "signedElsewhere" | "signedList" | "signedMissed" | "signedTold"> = {
        signedElsewhere: dummy.hooks.signedElsewhere,
        signedList: (onItem) => {
            log.push("open");
            const stop = dummy.hooks.signedList(onItem);
            return () => {
                log.push("stop");
                stop();
            };
        },
        signedMissed: () => {
            asked.times++;
            return dummy.hooks.signedMissed();
        },
        signedTold: (ids) => {
            told.push([...ids]);
            return dummy.hooks.signedTold(ids);
        },
    };
    const me = dummy.data.account;
    const notices = signedNotices(hooks, me, (sentence) => void raised.push(sentence));
    const drawn = { times: 0 };
    const unsubscribe = notices.subscribe(() => void drawn.times++);
    const stop = notices.start();
    return {
        dummy,
        me,
        notices,
        raised,
        log,
        told,
        asked,
        drawn,
        unsubscribe,
        stop,
        /** The supervisor says transaction `n` was applied, heard of at `at`. */
        seen: (n: number, at = n, account?: string) => dummy.signedSeen(ID(n), { at, ...(account ? { account } : {}) }),
        lists: (now: SignedLine[]) => {
            dummy.data.signed = now;
            dummy.said("signedList");
        },
    };
};

describe("the notice: a transaction applied as the account that this browser did not send", () => {
    it("nothing was told: no line, and the supervisor's list is not watched", () => {
        const { notices, log } = noticed();
        expect([notices.snapshot(), log]).toEqual([undefined, []]);
    });
    it("one applied as who is signed in: the line at once, with when it was heard of, and the view is told once", () => {
        const { me, notices, drawn, seen } = noticed();
        seen(1, 5000);
        expect([notices.snapshot(), drawn.times]).toEqual([{ account: me, count: 1, at: 5000 }, 1]);
    });
    it("one applied as another account is not told: no line, nothing raised, no list watched", () => {
        const { notices, raised, log, seen } = noticed();
        seen(1, 1, "bob22");
        expect([notices.snapshot(), raised, log]).toEqual([undefined, [], []]);
    });
    it("several fold into one line with their count, and the time of the last", () => {
        const { me, notices, seen } = noticed();
        seen(1, 100);
        seen(2, 200);
        seen(3, 300);
        expect(notices.snapshot()).toEqual({ account: me, count: 3, at: 300 });
    });
    it("an id is counted once however often it is told", () => {
        const { notices, drawn, seen } = noticed();
        seen(1);
        seen(1);
        seen(2);
        seen(1);
        expect([notices.snapshot()?.count, drawn.times]).toEqual([2, 2]);
    });
    it("the ids told are remembered up to a number, the oldest forgotten first", () => {
        const { notices, seen } = noticed();
        for (let n = 1; n <= 513; ++n) seen(n);
        const all = notices.snapshot()?.count;
        seen(1);
        const oldest = notices.snapshot()?.count;
        seen(513);
        expect([SEEN_IDS_MAX, all, oldest, notices.snapshot()?.count]).toEqual([512, 513, 514, 514]);
    });
    it("each new count is raised on the device in Home's sentence for it; a repeat and another account's raise nothing", () => {
        const { me, raised, seen } = noticed();
        seen(1);
        seen(1);
        seen(9, 9, "bob22");
        seen(2);
        expect(raised).toEqual([`A transaction was applied as @${me} that was not sent from this browser.`, `2 transactions were applied as @${me} that were not sent from this browser.`]);
    });
    it("closed: the line goes; one told after starts a line anew, counted from one", () => {
        const { me, notices, seen } = noticed();
        seen(1);
        seen(2);
        notices.close();
        const gone = notices.snapshot();
        seen(3, 700);
        expect([gone, notices.snapshot()]).toEqual([undefined, { account: me, count: 1, at: 700 }]);
    });
    it("an id told before the line was closed is not told again after it", () => {
        const { notices, seen } = noticed();
        seen(1);
        notices.close();
        seen(1);
        expect(notices.snapshot()).toBeUndefined();
    });
    it("stopped: nothing more is heard, the line is gone and the list is let go of", () => {
        const { notices, log, stop, seen } = noticed();
        seen(1);
        stop();
        seen(2);
        expect([notices.snapshot(), log]).toEqual([undefined, ["open", "stop"]]);
    });
    it("a view that stopped listening is told nothing more", () => {
        const { drawn, unsubscribe, seen } = noticed();
        unsubscribe();
        seen(1);
        expect(drawn.times).toBe(0);
    });
});

describe("the notice: the app its press opens", () => {
    it("the one app that may read the record", () => {
        const { notices, seen } = noticed([MAIL_ON, { app: "chat", allowed: false, at: 9 }]);
        seen(1);
        expect(notices.snapshot()?.open).toBe("mail");
    });
    it("several may: the one whose line is newest", () => {
        const { notices, seen } = noticed([
            { app: "mail", allowed: true, at: 5 },
            { app: "chat", allowed: true, at: 9 },
            { app: "forum", allowed: true, at: 7 },
        ]);
        seen(1);
        expect(notices.snapshot()?.open).toBe("chat");
    });
    it("two lines as new as each other: the first of them in the supervisor's list; no line that gives leave: nobody", () => {
        const both = [
            { app: "mail", allowed: true, at: 5 },
            { app: "chat", allowed: true, at: 5 },
        ];
        expect([readerOf(both), readerOf([CHAT_OFF]), readerOf([])]).toEqual(["mail", undefined, undefined]);
    });
    it("no app may: the line has nothing to open, a press does nothing, and the line stays", () => {
        const { me, notices, seen } = noticed([CHAT_OFF]);
        seen(1, 40);
        const pressed = notices.press();
        expect([pressed, notices.snapshot()]).toEqual([undefined, { account: me, count: 1, at: 40 }]);
    });
    it("pressed: the app to open is said, the line goes, and the list is let go of", () => {
        const { notices, log, seen } = noticed([MAIL_ON]);
        seen(1);
        const app = notices.press();
        expect([app, notices.snapshot(), log]).toEqual(["mail", undefined, ["open", "stop"]]);
    });
    it("who may read the record changes while the line is up: the press opens who may now, and the view is told", () => {
        const { notices, drawn, seen, lists } = noticed([MAIL_ON]);
        seen(1);
        lists([{ ...MAIL_ON, allowed: false }, { app: "chat", allowed: true, at: 3 }]);
        expect([notices.snapshot()?.open, drawn.times]).toEqual(["chat", 2]);
    });
    it("the list says again what it said: the line is the same one, and nothing is drawn", () => {
        const { notices, drawn, seen, lists } = noticed([MAIL_ON]);
        seen(1);
        const was = notices.snapshot();
        lists([MAIL_ON]);
        expect([notices.snapshot() === was, drawn.times]).toEqual([true, 1]);
    });
    it("THE LIST IS WATCHED ONLY WHILE THE LINE IS UP, and once however many are told", () => {
        const { notices, log, seen } = noticed([MAIL_ON]);
        seen(1);
        seen(2);
        seen(3);
        const up = [...log];
        notices.close();
        expect([up, log]).toEqual([["open"], ["open", "stop"]]);
    });
    it("a line that comes up after one was closed is given who may read the record now", () => {
        const { notices, seen, lists } = noticed([MAIL_ON]);
        seen(1);
        notices.close();
        lists([{ ...MAIL_ON, allowed: false }, { app: "chat", allowed: true, at: 3 }]);
        seen(2);
        expect(notices.snapshot()?.open).toBe("chat");
    });
    it("a line that comes up anew before the supervisor's list has answered again has nothing to open: not who could before", () => {
        let hear: (event: SignedElsewhere) => void = () => undefined;
        let opened = 0;
        const notices = signedNotices(
            {
                signedElsewhere: (onEvent) => {
                    hear = onEvent;
                    return () => undefined;
                },
                // (The first time it is opened it answers inside the call; the second time it has not answered yet.)
                signedList: (onItem) => {
                    if (!opened++) onItem({ pending: false, followed: true, data: [MAIL_ON] });
                    return () => undefined;
                },
                signedMissed: () => Promise.resolve({ ok: true, missed: [], more: false }),
                signedTold: () => Promise.resolve({ ok: true }),
            },
            "alice1",
        );
        notices.start();
        const told = (n: number) => hear({ kind: "dock-signed-elsewhere", session: 1, account: "alice1", ...ROW(n) });
        told(1);
        const first = notices.snapshot()?.open;
        notices.close();
        told(2);
        expect([first, notices.snapshot()]).toEqual(["mail", { account: "alice1", count: 1, at: 2 }]);
    });
});

/**
 * The notice on a supervisor in the test's own hand: what it answers when it is asked what was missed, and when (`missed`:
 * one way to answer for each asking); each call that says what the person has seen, answered when the test says
 * (`told`); and what it tells of as it is applied (`live`).
 */
const byHand = (account = "alice1") => {
    let hear: (event: SignedElsewhere) => void = () => undefined;
    const missed: ((said: SignedMissed) => void)[] = [];
    const told: { ids: string[]; say: (said: SignedSaid) => void; fail: () => void }[] = [];
    const raised: string[] = [];
    const lists = { open: 0 };
    const notices = signedNotices(
        {
            signedElsewhere: (onEvent) => {
                hear = onEvent;
                return () => void (hear = () => undefined);
            },
            signedList: (onItem) => {
                lists.open++;
                onItem({ pending: false, followed: true, data: [MAIL_ON] });
                return () => void lists.open--;
            },
            signedMissed: () => new Promise<SignedMissed>((said) => void missed.push(said)),
            signedTold: (ids) => new Promise<SignedSaid>((say, fail) => void told.push({ ids: [...ids], say, fail: () => fail(new Error("the call was thrown")) })),
        },
        account,
        (sentence) => void raised.push(sentence),
    );
    const drawn = { times: 0 };
    notices.subscribe(() => void drawn.times++);
    return { notices, missed, told, raised, lists, drawn, stop: notices.start(), live: (n: number, at = n, as = account) => hear({ kind: "dock-signed-elsewhere", session: 1, account: as, ...ROW(n, at) }) };
};

describe("the notice: what was applied while Home was closed", () => {
    it("ASKED ONCE WHEN THE NOTICE STARTS: one was applied, and it is the line, in the sentence for one, with when it was heard of; the device is told once", async () => {
        const { me, notices, raised, asked, drawn } = noticed([], hooksDummy(), [[1, 5000]]);
        const before = notices.snapshot();
        await turn();
        expect([asked.times, before, notices.snapshot(), raised, drawn.times]).toEqual([1, undefined, { account: me, count: 1, at: 5000 }, [`A transaction was applied as @${me} that was not sent from this browser.`], 1]);
    });
    it("several were: one line with their count, when the newest was heard of, and one sentence to the device for all of them", async () => {
        const { me, notices, raised, drawn } = noticed([], hooksDummy(), [[1, 100], [3, 300], [2, 200]]);
        await turn();
        expect([notices.snapshot(), raised, drawn.times]).toEqual([{ account: me, count: 3, at: 300 }, [`3 transactions were applied as @${me} that were not sent from this browser.`], 1]);
    });
    it("THE LINE KEEPS EACH TRANSACTION'S PLACE IN THE RECORD, of those that were missed and of those told of as they are applied; closed, it keeps none", async () => {
        const { notices, missed, live } = byHand();
        missed[0]({ ok: true, missed: [{ ...ROW(2, 200), block: 77 }, ROW(1, 100)], more: false });
        await turn();
        live(3, 300);
        const kept = notices.rows();
        notices.close();
        expect([kept, notices.rows()]).toEqual([[{ ...ROW(2, 200), block: 77 }, ROW(1, 100), ROW(3, 300)], []]);
    });
    it("the supervisor lists the most it lists and has others: the line says so, to the device too", async () => {
        const { notices, missed, raised } = byHand();
        missed[0]({ ok: true, missed: Array.from({ length: 50 }, (_, i) => ROW(50 - i)), more: true });
        await turn();
        expect([notices.snapshot(), raised]).toEqual([{ account: "alice1", count: 50, at: 50, more: true, open: "mail" }, ["More than 50 transactions were applied as @alice1 that were not sent from this browser."]]);
    });
    it("THEY JOIN THE SAME LINE AS WHAT IS TOLD OF NOW, EACH ID COUNTED ONCE: one that was told of before the answer came, and one told of after it, are each the same one", async () => {
        const { notices, missed, live, drawn, lists } = byHand();
        live(2, 900);
        missed[0]({ ok: true, missed: [ROW(3, 300), ROW(2, 200), ROW(1, 100)], more: false });
        await turn();
        const joined = notices.snapshot();
        live(3, 950);
        live(4, 400);
        expect([joined, notices.snapshot(), drawn.times, lists.open]).toEqual([{ account: "alice1", count: 3, at: 900, open: "mail" }, { account: "alice1", count: 4, at: 900, open: "mail" }, 3, 1]);
    });
    it("all that it lists were told of before its answer came: the line is as it was, and nothing is drawn or raised for the answer", async () => {
        const { notices, missed, live, drawn, raised } = byHand();
        live(1);
        const was = notices.snapshot();
        missed[0]({ ok: true, missed: [ROW(1)], more: false });
        await turn();
        expect([notices.snapshot() === was, drawn.times, raised.length]).toEqual([true, 1, 1]);
    });
    it("those were all, but it has others: the line that counts them says more than it lists", async () => {
        const { notices, missed, live, raised } = byHand();
        live(1);
        missed[0]({ ok: true, missed: [ROW(1)], more: true });
        await turn();
        expect([notices.snapshot()?.more, raised.at(-1)]).toEqual([true, "More than 50 transactions were applied as @alice1 that were not sent from this browser."]);
    });
    it.each(["not-the-dock", "not-signed-in", "unavailable", "no-answer", "refused"] as const)("REFUSED (%s): nothing is shown, nothing is raised, and it is not asked again", async (why) => {
        vi.useFakeTimers();
        const { notices, missed, raised, live } = byHand();
        missed[0]({ ok: false, why });
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        const after = [notices.snapshot(), raised.length, missed.length];
        live(1);
        notices.close();
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([after, missed.length]).toEqual([[undefined, 0, 1], 1]);
    });
    it("NOT ASKED AGAIN, whatever comes after: a transaction told of, the line closed, the line pressed, the line seen", async () => {
        vi.useFakeTimers();
        const { notices, asked, seen } = noticed([MAIL_ON], hooksDummy(), [[1, 100]]);
        await turn();
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(5000);
        seen(2);
        notices.press();
        seen(3);
        notices.close();
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect(asked.times).toBe(1);
    });
    it("ANOTHER START ASKS ONCE MORE (another account is entered: another notice), and what the start before was answered late is nobody's", async () => {
        const { notices, missed, stop } = byHand();
        stop();
        notices.start();
        const asked = missed.length;
        missed[0]({ ok: true, missed: [ROW(1)], more: false });
        await turn();
        const stale = notices.snapshot();
        missed[1]({ ok: true, missed: [ROW(2), ROW(3)], more: false });
        await turn();
        expect([asked, stale, notices.snapshot()?.count]).toEqual([2, undefined, 2]);
    });
    it("stopped before the answer came: nothing is shown of it", async () => {
        const { notices, missed, raised, stop } = byHand();
        stop();
        missed[0]({ ok: true, missed: [ROW(1)], more: false });
        await turn();
        expect([notices.snapshot(), raised]).toEqual([undefined, []]);
    });
});

// IN A ROLE the role's account has a notice of its own (`signedNotices`, "role"), beside the person's: a line says one
// account. What was applied while Home was closed is the supervisor's list for who is signed in, never for a role.
describe("the notice of a role the person acts in", () => {
    const ROLE = "acme-treasury";
    /** The role's notice over the dummy, which is signed in as the person; `found`: what was applied as the PERSON while Home was closed. */
    const acting = (found: [n: number, at: number][] = []) => {
        const dummy = hooksDummy();
        for (const [n, at] of found) dummy.signedFound(ID(n), { at });
        const raised: string[] = [];
        const told: string[][] = [];
        const asked = { times: 0 };
        const notices = signedNotices(
            {
                signedElsewhere: dummy.hooks.signedElsewhere,
                signedList: dummy.hooks.signedList,
                signedMissed: () => {
                    asked.times++;
                    return dummy.hooks.signedMissed();
                },
                signedTold: (ids) => {
                    told.push([...ids]);
                    return dummy.hooks.signedTold(ids);
                },
            },
            ROLE,
            (sentence) => void raised.push(sentence),
            "role",
        );
        notices.start();
        return { dummy, notices, raised, told, asked, seen: (n: number, at = n, account = ROLE) => dummy.signedSeen(ID(n), { at, account }) };
    };
    it("one applied as the role's account: its line, which says that account, to the device too", () => {
        const { notices, raised, seen } = acting();
        seen(1, 5000);
        expect([notices.snapshot(), raised]).toEqual([{ account: ROLE, count: 1, at: 5000 }, ["A transaction was applied as @acme-treasury that was not sent from this browser."]]);
    });
    it("one applied as the person is no part of the role's line: theirs is the person's own notice", () => {
        const { dummy, notices, raised, seen } = acting();
        seen(1, 1, dummy.data.account);
        expect([notices.snapshot(), raised]).toEqual([undefined, []]);
    });
    it("WHAT WAS NOT TOLD IS NOT ASKED FOR A ROLE: the supervisor's list is of who is signed in, and none of it is counted under the role's name, whatever is told of after", async () => {
        vi.useFakeTimers();
        const { notices, asked, seen } = acting([
            [1, 100],
            [2, 200],
        ]);
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        const before = [asked.times, notices.snapshot()];
        seen(3, 300);
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([before, asked.times, notices.snapshot()?.count]).toEqual([[0, undefined], 0, 1]);
    });
    it("the × on the role's line says what it counted as seen, at once, as the person's does", () => {
        const { notices, told, seen } = acting();
        seen(1);
        seen(2);
        notices.close();
        expect([told, notices.snapshot()]).toEqual([[[ID(1), ID(2)]], undefined]);
    });
});

describe("the notice: the supervisor is told what the person has seen", () => {
    afterEach(() => void vi.useRealTimers());
    it("IN VIEW FOR 1200 ms: the supervisor is told the ids the line counts, in one call, not a moment before; and THE LINE STAYS", async () => {
        vi.useFakeTimers();
        const { notices, told, drawn, seen } = noticed();
        seen(1);
        seen(2);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS - 1);
        const before = [...told];
        const [was, draws] = [notices.snapshot(), drawn.times];
        await vi.advanceTimersByTimeAsync(1);
        expect([SIGNED_HOLD_MS, before, told, notices.snapshot() === was, drawn.times === draws]).toEqual([1200, [], [[ID(1), ID(2)]], true, true]);
    });
    it("what was applied while Home was closed is said the same way, once the line that counts it has been in view", async () => {
        vi.useFakeTimers();
        const { notices, told } = noticed([], hooksDummy(), [[1, 100], [2, 200]]);
        await turn();
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS);
        expect(told.map((ids) => [...ids].sort())).toEqual([[ID(1), ID(2)]]);
    });
    it("NOT IN VIEW, NOTHING IS SAID, however long the line is up: until the page says it is in view the line is not; and RAISED ON THE DEVICE IS NOT SEEN", async () => {
        vi.useFakeTimers();
        const { notices, told, raised, seen } = noticed();
        seen(1);
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        const unsaid = [...told];
        notices.seen(true);
        notices.seen(false);
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([raised.length, unsaid, told]).toEqual([1, [], []]);
    });
    it("out of view before the time is up: the time in view is none, and starts anew when the line is in view again", async () => {
        vi.useFakeTimers();
        const { notices, told, seen } = noticed();
        seen(1);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(1000);
        notices.seen(false);
        await vi.advanceTimersByTimeAsync(5000);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS - 1);
        const before = [...told];
        await vi.advanceTimersByTimeAsync(1);
        expect([before, told]).toEqual([[], [[ID(1)]]]);
    });
    it("in view before the line comes up: the time is counted from when the line counts the transaction", async () => {
        vi.useFakeTimers();
        const { notices, told, seen } = noticed();
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(5000);
        seen(1);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS - 1);
        const before = [...told];
        await vi.advanceTimersByTimeAsync(1);
        expect([before, told]).toEqual([[], [[ID(1)]]]);
    });
    it("ONE THAT JOINS THE LINE WHILE IT IS IN VIEW is not said with those the line counted before it: it is said when the line that counts it has been in view for its own 1200 ms", async () => {
        vi.useFakeTimers();
        const { notices, told, seen } = noticed();
        seen(1);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(600);
        seen(2);
        await vi.advanceTimersByTimeAsync(600);
        const first = told.map((ids) => [...ids]);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS - 1);
        const still = told.length;
        await vi.advanceTimersByTimeAsync(1);
        expect([first, still, told]).toEqual([[[ID(1)]], 1, [[ID(1)], [ID(2)]]]);
    });
    it("EACH ID IS SAID ONCE: seen again after it was said, told of again, the line closed after: no second call", async () => {
        vi.useFakeTimers();
        const { notices, told, seen } = noticed();
        seen(1);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS);
        notices.seen(false);
        notices.seen(true);
        seen(1);
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        notices.close();
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect(told).toEqual([[ID(1)]]);
    });
    it("THE × SAYS IT AT ONCE, before the line has been in view for any time, and the line goes", async () => {
        const { notices, told, seen } = noticed();
        seen(1);
        seen(2);
        notices.close();
        expect([told, notices.snapshot()]).toEqual([[[ID(1), ID(2)]], undefined]);
    });
    it("the × after a part of the line was said: only what was not said before", async () => {
        vi.useFakeTimers();
        const { notices, told, seen } = noticed();
        seen(1);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS);
        seen(2);
        notices.close();
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect(told).toEqual([[ID(1)], [ID(2)]]);
    });
    it("A PRESS ON THE LINE SAYS IT AT ONCE, and the line goes; a press where there is nothing to open says nothing", async () => {
        const opens = noticed([MAIL_ON]);
        opens.seen(1);
        const app = opens.notices.press();
        const none = noticed([CHAT_OFF]);
        none.seen(1);
        none.notices.press();
        expect([app, opens.told, none.told, none.notices.snapshot()?.count]).toEqual(["mail", [[ID(1)]], [], 1]);
    });
    it("64 IDS A CALL, A CALL AFTER THE ANSWER TO THE ONE BEFORE, in the order the line counted them", async () => {
        const { notices, told, live } = byHand();
        for (let n = 1; n <= 150; ++n) live(n);
        notices.close();
        await turn();
        const first = told.map((call) => call.ids.length);
        told[0].say({ ok: true });
        await turn();
        const second = told.map((call) => call.ids.length);
        told[1].say({ ok: true });
        await turn();
        expect([first, second, told.map((call) => call.ids.length), told.flatMap((call) => call.ids)]).toEqual([[64], [64, 64], [64, 64, 22], Array.from({ length: 150 }, (_, i) => ID(i + 1))]);
    });
    it("what is to be said while a call is on its way waits for that call's answer, and is said then", async () => {
        const { notices, told, live } = byHand();
        live(1);
        notices.close();
        live(2);
        notices.close();
        await turn();
        const waiting = told.map((call) => call.ids);
        told[0].say({ ok: true });
        await turn();
        expect([waiting, told.map((call) => call.ids)]).toEqual([[[ID(1)]], [[ID(1)], [ID(2)]]]);
    });
    it.each([
        ["refused", (call: { say: (said: SignedSaid) => void }) => call.say({ ok: false, why: "unavailable" })],
        ["not answered in the supervisor's time", (call: { say: (said: SignedSaid) => void }) => call.say({ ok: false, why: "no-answer" })],
        ["thrown", (call: { fail: () => void }) => call.fail()],
    ])("A CALL THAT WAS %s IS NOT MADE AGAIN, and the next goes on: each id is said once", async (_name, fails) => {
        vi.useFakeTimers();
        const { notices, told, live } = byHand();
        for (let n = 1; n <= 70; ++n) live(n);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS);
        fails(told[0]);
        await vi.advanceTimersByTimeAsync(0);
        told[1].say({ ok: true });
        notices.seen(false);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        notices.close();
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([told.map((call) => call.ids.length), new Set(told.flatMap((call) => call.ids)).size]).toEqual([[64, 6], 70]);
    });
    it("STOPPED (another account is entered, or nobody is): nothing more is said: not what the line still counted, not what waited for a call's answer, and the wait is off", async () => {
        vi.useFakeTimers();
        const { notices, told, live, stop } = byHand();
        for (let n = 1; n <= 70; ++n) live(n);
        notices.close();
        live(71);
        notices.seen(true);
        const waited = vi.getTimerCount();
        stop();
        const waits = vi.getTimerCount();
        told[0].say({ ok: true });
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([waited, waits, told.map((call) => call.ids.length)]).toEqual([1, 0, [64]]);
    });
    it("ONE WAIT AND NO OTHER CLOCK: with nothing in view no timer is set, in view one, and none once it has run", async () => {
        vi.useFakeTimers();
        const { notices, seen } = noticed();
        seen(1);
        const none = vi.getTimerCount();
        notices.seen(true);
        seen(2);
        seen(3);
        const one = vi.getTimerCount();
        await vi.advanceTimersByTimeAsync(2 * SIGNED_HOLD_MS);
        expect([none, one, vi.getTimerCount()]).toEqual([0, 1, 0]);
    });
    it("closed while it waited: the wait is off, and a line that comes up anew has its own", async () => {
        vi.useFakeTimers();
        const { notices, told, seen } = noticed();
        seen(1);
        notices.seen(true);
        await vi.advanceTimersByTimeAsync(1000);
        notices.close();
        const timers = vi.getTimerCount();
        seen(2);
        await vi.advanceTimersByTimeAsync(SIGNED_HOLD_MS - 1);
        const before = told.map((ids) => [...ids]);
        await vi.advanceTimersByTimeAsync(1);
        expect([timers, before, told]).toEqual([0, [[ID(1)]], [[ID(1)], [ID(2)]]]);
    });
});

describe("the device's own notification", () => {
    /** A browser's `Notification`, as far as Home uses it: what was raised, and whether the permission was asked for. */
    const device = (permission: string, throws = false) => {
        const made: { title: string; options: { body: string; tag: string } }[] = [];
        const asked = { times: 0 };
        class Device {
            static permission = permission;
            static requestPermission = () => Promise.resolve(void asked.times++);
            constructor(title: string, options: { body: string; tag: string }) {
                if (throws) throw new Error("raised only through a service worker here");
                made.push({ title, options });
            }
        }
        return { Device, made, asked };
    };
    it("the person has allowed Home's notifications before: one is raised, titled Home, with the sentence, one for an account at a time", () => {
        const { Device, made } = device("granted");
        const raised = raiseOnDevice(Device, "alice1", "A transaction was applied.");
        expect([raised, made]).toEqual([true, [{ title: "Home", options: { body: "A transaction was applied.", tag: "signed-elsewhere alice1" } }]]);
    });
    it.each(["default", "denied"])("the permission is %s: nothing is raised, and THE PERMISSION IS NOT ASKED FOR", (permission) => {
        const { Device, made, asked } = device(permission);
        expect([raiseOnDevice(Device, "alice1", "A transaction was applied."), made, asked.times]).toEqual([false, [], 0]);
    });
    it("a browser with no notifications: nothing is raised", () => {
        expect(raiseOnDevice(undefined, "alice1", "A transaction was applied.")).toBe(false);
    });
    it("a browser that raises them only another way: nothing is raised, and nothing is thrown here", () => {
        const { Device } = device("granted", true);
        expect(raiseOnDevice(Device, "alice1", "A transaction was applied.")).toBe(false);
    });
});
