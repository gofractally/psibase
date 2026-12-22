// THE ANSWER TO HOME'S QUESTION ABOUT THE RECORD, KEPT ACROSS A LOAD OF HOME'S PAGE (signed-kept.ts), played as it
// happens: a tab's session storage that outlives a load, a supervisor's frame for each load whose word on an answer
// comes when the test gives it (or never: the page was loaded anew first), and the questions the sheet draws
// (signed-core.ts), which hear the frame through what is kept.
import { describe, expect, it } from "vitest";

import type { SignedAnswer, SignedAsked, SignedHooks, SignedOver, SignedSaid } from "./hooks";
import { SIGNED_HOLD_MS, signedQuestions } from "./signed-core";
import { type KeptStore, SIGNED_KEPT_MS, keptAnswers, signedKeptKey } from "./signed-kept";

/** The tab's session storage: what a load of the page leaves as it is. */
const tabStore = () => {
    const held = new Map<string, string>();
    const store: KeptStore = { getItem: (key) => held.get(key) ?? null, setItem: (key, value) => void held.set(key, value), removeItem: (key) => void held.delete(key) };
    return { store, held };
};
type Tab = ReturnType<typeof tabStore>;
/** The time of day (read when an answer is kept and when a question comes) and the page's own clock (how long a question was in view), moved together. */
let wall = 1_700_000_000_000;
let ticks = 0;
const pass = (ms: number) => {
    wall += ms;
    ticks += ms;
};
const settled = async () => {
    for (let i = 0; i < 6; ++i) await Promise.resolve();
};

/**
 * ONE LOAD OF HOME'S PAGE in that tab: the supervisor's frame of this load (`asks`: it puts a question; `over`: it
 * ends one; `sent`: every answer it was given, with the way to say its word), and the questions the sheet draws.
 */
const load = (tab: Tab | { store: KeptStore | undefined }, account = "alice") => {
    let hear: (event: SignedAsked | SignedOver) => void = () => undefined;
    const sent: { session: number; ask: number; answer: SignedAnswer; shown_ms: number; keptThen: number; say: (word: SignedSaid) => void; fail: (why: unknown) => void }[] = [];
    const frame: Pick<SignedHooks, "signedAsks" | "signedAnswer"> = {
        signedAsks: (onEvent) => {
            hear = onEvent;
            return () => void (hear = () => undefined);
        },
        signedAnswer: (of, answer, shown_ms) => new Promise<SignedSaid>((say, fail) => void sent.push({ session: of.session, ask: of.ask, answer, shown_ms, keptThen: "held" in tab ? tab.held.size : 0, say, fail })),
    };
    const questions = signedQuestions(keptAnswers(frame, { account, store: tab.store, clock: () => wall }), () => ticks);
    const stop = questions.start();
    return {
        questions,
        sent,
        stop,
        asks: (app: string, ask: number, session = 1) => hear({ kind: "dock-signed-ask", session, ask, app }),
        over: (ask: number, session = 1) => hear({ kind: "dock-signed-over", session, ask }),
        /** The question the sheet shows, by its number; undefined: no sheet. */
        up: () => questions.snapshot().up?.ask,
        told: () => sent.map(({ session, ask, answer, shown_ms }) => ({ session, ask, answer, shown_ms })),
    };
};
/** A question is put, is in view for `ms`, and is answered: the frame has the answer, and has said nothing yet. */
const pressed = (tab: Tab, press: "allow" | "not-now" | "closed", ms = 2000, app = "activity", account = "alice") => {
    const first = load(tab, account);
    first.asks(app, 1);
    pass(ms);
    expect(first.questions.answer(press)).toBe(true);
    return first;
};

describe("the fault, played: an answer, and the page loaded anew before the frame's word on it", () => {
    it("\"Allow\", then another load a few milliseconds later: when the frame asks about that app again the person is not asked, and the frame is given the answer they pressed, with how long the question had been in view", () => {
        const tab = tabStore();
        pressed(tab, "allow", 2000);
        pass(4);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told()]).toEqual([undefined, [{ session: 2, ask: 1, answer: "allow", shown_ms: 2000 }]]);
    });
    it("\"Not now\" lost the same way is given the same way: a no, and no second question", () => {
        const tab = tabStore();
        pressed(tab, "not-now", 1500);
        pass(4);
        const again = load(tab);
        again.asks("activity", 7, 2);
        expect([again.up(), again.told()]).toEqual([undefined, [{ session: 2, ask: 7, answer: "deny", shown_ms: 1500 }]]);
    });
    it("and so is a question that was closed with nothing pressed", () => {
        const tab = tabStore();
        pressed(tab, "closed", 300);
        pass(4);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told()]).toEqual([undefined, [{ session: 2, ask: 1, answer: "deny", shown_ms: 300 }]]);
    });
    it("two apps' questions answered one after the other, and the page loaded anew before the frame's word on either: each answer is given to its own app's question, and nobody is asked", () => {
        const tab = tabStore();
        const first = load(tab);
        first.asks("activity", 1);
        first.asks("mail", 2);
        pass(1500);
        // (Closed with nothing pressed: a no whose word the sheet does not wait for, so the next question is up at once.)
        expect(first.questions.answer("closed")).toBe(true);
        pass(2000);
        expect(first.questions.answer("allow")).toBe(true);
        const again = load(tab);
        again.asks("mail", 1, 2);
        again.asks("activity", 2, 2);
        expect([again.up(), again.told()]).toEqual([
            undefined,
            [
                { session: 2, ask: 1, answer: "allow", shown_ms: 2000 },
                { session: 2, ask: 2, answer: "deny", shown_ms: 1500 },
            ],
        ]);
    });
    it("an answer to a question that never came through here goes to the frame as it is, and nothing is kept of it", () => {
        const tab = tabStore();
        const sent: unknown[] = [];
        const kept = keptAnswers({ signedAsks: () => () => undefined, signedAnswer: (of, answer, shown_ms) => (sent.push([of.session, of.ask, answer, shown_ms]), new Promise<SignedSaid>(() => undefined)) }, { account: "alice", store: tab.store, clock: () => wall });
        void kept.signedAnswer({ session: 1, ask: 9 }, "allow", 1500);
        expect([sent, tab.held.size]).toEqual([[[1, 9, "allow", 1500]], 0]);
    });
    it("the answer is kept before anything is sent to the frame: a load that comes while it is being sent finds it", () => {
        const tab = tabStore();
        const first = pressed(tab, "allow");
        expect([first.sent[0].keptThen, tab.held.has(signedKeptKey("alice"))]).toEqual([1, true]);
    });
    it("once the frame has taken the answer that was given again, nothing is kept: a question that comes later is the person's to answer", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.sent[0].say({ ok: true });
        await settled();
        again.asks("activity", 2, 2);
        expect([tab.held.size, again.up(), again.told().length]).toEqual([0, 2, 1]);
    });
    it("and nothing is kept through a third load either", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.sent[0].say({ ok: true });
        await settled();
        const third = load(tab);
        third.asks("activity", 1, 3);
        expect([third.up(), third.told()]).toEqual([1, []]);
    });
});

describe("the frame's word on an answer ends what was kept of it", () => {
    it("the frame wrote the line: nothing is kept, and a later question about that app is drawn", async () => {
        const tab = tabStore();
        const first = pressed(tab, "allow");
        first.sent[0].say({ ok: true });
        await settled();
        expect(tab.held.size).toBe(0);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told()]).toEqual([1, []]);
    });
    it("the frame refused it: the sheet says so (the person was told), nothing is kept, and a later question is drawn", async () => {
        const tab = tabStore();
        const first = pressed(tab, "allow");
        first.sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        expect([tab.held.size, first.questions.snapshot().refused]).toEqual([0, "unavailable"]);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told()]).toEqual([1, []]);
    });
    it("no word came in the door's time: the same, for the sheet has said that the answer was not kept", async () => {
        const tab = tabStore();
        const first = pressed(tab, "allow");
        first.sent[0].fail(new Error("gone"));
        await settled();
        expect([tab.held.size, first.questions.snapshot().refused]).toEqual([0, "no-answer"]);
    });
    it("a closed question's no is not waited for by the sheet, and its word ends what was kept all the same", async () => {
        const tab = tabStore();
        const first = pressed(tab, "closed");
        expect(tab.held.size).toBe(1);
        first.sent[0].say({ ok: true });
        await settled();
        expect(tab.held.size).toBe(0);
    });
    it("the word on an earlier answer does not end a later one's: each press is kept by itself", async () => {
        const tab = tabStore();
        const first = load(tab);
        first.asks("activity", 1);
        first.asks("mail", 2);
        pass(500);
        first.questions.answer("closed");
        pass(2000);
        first.questions.answer("allow");
        expect(first.told()).toEqual([
            { session: 1, ask: 1, answer: "deny", shown_ms: 500 },
            { session: 1, ask: 2, answer: "allow", shown_ms: 2000 },
        ]);
        first.sent[0].say({ ok: true });
        await settled();
        // (The page is loaded anew before the frame's word on the second: that one is still kept, the first is not.)
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.asks("mail", 2, 2);
        expect([again.up(), again.told()]).toEqual([1, [{ session: 2, ask: 2, answer: "allow", shown_ms: 2000 }]]);
    });
});

describe("the word on a kept answer that was given again ends that answer, and no newer one about its app", () => {
    it("two questions about the app are given the kept answer; the frame refuses the first, the person answers anew, and then the frame's word on the second comes: the new answer is still kept for the next load", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.asks("activity", 2, 2);
        again.sent[0].say({ ok: false, why: "unavailable" });
        await settled();
        expect(again.up()).toBe(1);
        pass(1500);
        expect(again.questions.answer("not-now")).toBe(true);
        // (The word on the old answer, as it was given to the second question.)
        again.sent[1].say({ ok: true });
        await settled();
        const third = load(tab);
        third.asks("activity", 1, 3);
        expect([third.up(), third.told()]).toEqual([undefined, [{ session: 3, ask: 1, answer: "deny", shown_ms: 1500 }]]);
    });
});

describe("what is kept is one person's answer about one app, for a short while", () => {
    it("a person sent to another address and back within twenty seconds is not asked: the time is long enough for a slow round", () => {
        const tab = tabStore();
        pressed(tab, "allow");
        pass(20_000);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told().length]).toEqual([undefined, 1]);
    });
    it(`after ${SIGNED_KEPT_MS / 1000} seconds it is nothing: the person is asked, and the stale answer is gone from the tab`, () => {
        const tab = tabStore();
        pressed(tab, "allow");
        pass(SIGNED_KEPT_MS + 1);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told(), tab.held.size]).toEqual([1, [], 0]);
    });
    it("to the last millisecond of that time it is given", () => {
        const tab = tabStore();
        pressed(tab, "allow");
        pass(SIGNED_KEPT_MS);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told().length]).toEqual([undefined, 1]);
    });
    it("that time is shorter than the minute the supervisor waits before it asks again after a no", () => {
        expect(SIGNED_KEPT_MS).toBeLessThan(60_000);
    });
    it("an answer kept at a time that has not come yet (the device's clock was set back) is nothing", () => {
        const tab = tabStore();
        pressed(tab, "allow");
        pass(-5000);
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told()]).toEqual([1, []]);
        pass(5000);
    });
    it("it is the account's: somebody else signed in to that tab is asked", () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const other = load(tab, "bob");
        other.asks("activity", 1, 2);
        expect([other.up(), other.told()]).toEqual([1, []]);
    });
    it("it is the app's: another app's question is drawn, and the kept answer still waits for its own app", () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("mail", 1, 2);
        again.asks("activity", 2, 2);
        expect([again.up(), again.told()]).toEqual([1, [{ session: 2, ask: 2, answer: "allow", shown_ms: 2000 }]]);
    });
});

describe("where the frame does not take the kept answer, the person is asked after all", () => {
    it("the question is drawn when the frame's refusal comes, to be answered as any other, and nothing is kept of the old answer", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect(again.up()).toBe(undefined);
        again.sent[0].say({ ok: false, why: "not-this-app" });
        await settled();
        expect([again.up(), tab.held.size]).toEqual([1, 0]);
        pass(SIGNED_HOLD_MS);
        again.questions.answer("allow");
        expect(again.told()[1]).toEqual({ session: 2, ask: 1, answer: "allow", shown_ms: SIGNED_HOLD_MS });
    });
    it("no word on it at all: the same", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.sent[0].fail(new Error("gone"));
        await settled();
        expect([again.up(), tab.held.size]).toEqual([1, 0]);
    });
    it("but not a question the frame ended meanwhile", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.over(1, 2);
        again.sent[0].say({ ok: false, why: "not-asked" });
        await settled();
        expect(again.up()).toBe(undefined);
    });
    it("a second question about that app, come while the kept answer is on its way, is given it too: the line is written once, the frame ends the other, and nothing is drawn", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.asks("activity", 2, 2);
        expect([again.up(), again.told().map((one) => one.ask)]).toEqual([undefined, [1, 2]]);
        again.sent[0].say({ ok: true });
        again.over(2, 2);
        again.sent[1].say({ ok: false, why: "not-asked" });
        await settled();
        expect(again.up()).toBe(undefined);
    });
    it("and where the frame refuses both, both are the person's to answer: one sheet for the app, as for any two questions about it", async () => {
        const tab = tabStore();
        pressed(tab, "allow");
        const again = load(tab);
        again.asks("activity", 1, 2);
        again.asks("activity", 2, 2);
        again.sent[0].say({ ok: false, why: "unavailable" });
        again.sent[1].say({ ok: false, why: "unavailable" });
        await settled();
        expect(again.up()).toBe(1);
        again.over(1, 2);
        expect(again.up()).toBe(1);
        again.over(2, 2);
        expect(again.up()).toBe(undefined);
    });
});

describe("a tab whose storage cannot be used, or holds something else, changes nothing", () => {
    const answers = (store: KeptStore | undefined) => {
        const first = load({ store });
        first.asks("activity", 1);
        pass(2000);
        return [first.questions.answer("allow"), first.told()];
    };
    it("no storage: the answer goes to the frame as before, and a later question is drawn", () => {
        expect(answers(undefined)).toEqual([true, [{ session: 1, ask: 1, answer: "allow", shown_ms: 2000 }]]);
        const again = load({ store: undefined });
        again.asks("activity", 1, 2);
        expect(again.up()).toBe(1);
    });
    it("a storage that throws when it is written or read: the same", () => {
        const throwing: KeptStore = {
            getItem: () => {
                throw new Error("blocked");
            },
            setItem: () => {
                throw new Error("blocked");
            },
            removeItem: () => {
                throw new Error("blocked");
            },
        };
        expect(answers(throwing)).toEqual([true, [{ session: 1, ask: 1, answer: "allow", shown_ms: 2000 }]]);
        const again = load({ store: throwing });
        again.asks("activity", 1, 2);
        expect(again.up()).toBe(1);
    });
    /** Each kept a moment ago (`at`), so that only its shape is what is wrong with it. */
    const SHAPES: [string, (at: number) => string][] = [
        ["words that are no list", () => "{"],
        ["an app that is no name", (at) => JSON.stringify([{ app: 5, answer: "allow", shown_ms: 2000, at }])],
        ["an answer that is neither yes nor no", (at) => JSON.stringify([{ app: "activity", answer: "maybe", shown_ms: 2000, at }])],
        ["a time in view that is no number", (at) => JSON.stringify([{ app: "activity", answer: "allow", shown_ms: "2000", at }])],
        ["a time in view under nothing", (at) => JSON.stringify([{ app: "activity", answer: "allow", shown_ms: -1, at }])],
        ["no time it was kept at", () => JSON.stringify([{ app: "activity", answer: "allow", shown_ms: 2000 }])],
        ["a time it was kept at that is words", (at) => JSON.stringify([{ app: "activity", answer: "allow", shown_ms: 2000, at: String(at) }])],
        ["nothing where an answer is", () => JSON.stringify([null])],
        ["a well made answer beside one that is not", (at) => JSON.stringify([{ app: "activity", answer: "allow", shown_ms: 2000, at }, { app: "mail" }])],
        ["one thing where a list is kept", (at) => JSON.stringify({ app: "activity", answer: "allow", shown_ms: 2000, at })],
    ];
    for (const [what, kept] of SHAPES)
        it(`${what}: the person is asked, and it is taken out of the tab`, () => {
            const tab = tabStore();
            tab.held.set(signedKeptKey("alice"), kept(wall - 10));
            const again = load(tab);
            again.asks("activity", 1, 2);
            expect([again.up(), again.told(), tab.held.size]).toEqual([1, [], 0]);
        });
    it("the same list, well made, is taken: what is wrong above is the shape and nothing else", () => {
        const tab = tabStore();
        tab.held.set(signedKeptKey("alice"), JSON.stringify([{ app: "activity", answer: "allow", shown_ms: 2000, at: wall - 10 }]));
        const again = load(tab);
        again.asks("activity", 1, 2);
        expect([again.up(), again.told()]).toEqual([undefined, [{ session: 2, ask: 1, answer: "allow", shown_ms: 2000 }]]);
    });
});
