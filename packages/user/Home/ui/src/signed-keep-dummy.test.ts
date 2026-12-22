// HOW MUCH HISTORY THIS DEVICE KEEPS, AS THE DUMMY HOOKS ANSWER IT (hooks-dummy.ts): the dummy stands in for the
// supervisor in the mock and in the tests of the views, so what it does with Home's answers is held to what the
// supervisor does (Supervisor SIGNED-LOG.md, "The question before a limit is lowered").
//
// Every test here is held against planted faults (signed-keep.faults.mjs): one that no fault turns red is not kept.
import { describe, expect, it } from "vitest";

import type { SignedKeep, SignedKeepAsked, SignedKeepOver, SignedRemoves } from "./hooks";
import { hooksDummy } from "./hooks-dummy";

const MB = 1024 * 1024;
const LESS: SignedKeep = { keepDays: 90, quota: 50 * MB };
const GOES: SignedRemoves = { toPruned: 12, toRemembered: 3, bytes: 4_404_019 };
const MORE: SignedRemoves = { toPruned: 14, toRemembered: 5, bytes: 7_130_317 };
const settled = async () => {
    for (let i = 0; i < 20; ++i) await Promise.resolve();
};
const listening = (dummy = hooksDummy()) => {
    const events: (SignedKeepAsked | SignedKeepOver)[] = [];
    const stop = dummy.hooks.signedKeepAsks((event) => void events.push(event));
    return { dummy, events, stop };
};

describe("the dummy puts the question as the supervisor does", () => {
    it("an app asks for settings that lower a limit: whoever listens is told, with the settings that hold and what would go", () => {
        const { dummy, events } = listening();
        dummy.data.keep = { keepDays: 0, quota: 256 * MB };
        const ask = dummy.signedKeepAsk("activity", LESS, GOES);
        expect(events).toEqual([{ kind: "dock-signed-keep", session: 1, ask, app: "activity", account: "alice1", was: { keepDays: 0, quota: 256 * MB }, asked: LESS, removes: GOES }]);
    });
    it("each question has a number of its own, and the questions that are up are listed in order", () => {
        const { dummy } = listening();
        const [first, second] = [dummy.signedKeepAsk("activity", LESS, GOES), dummy.signedKeepAsk("mail", LESS, GOES)];
        expect([first !== second, dummy.signedKeepAsking.map((one) => [one.ask, one.app])]).toEqual([true, [[first, "activity"], [second, "mail"]]]);
    });
    it("an app whose question is up asks nobody a second time", () => {
        const { dummy, events } = listening();
        const first = dummy.signedKeepAsk("activity", LESS, GOES);
        expect([dummy.signedKeepAsk("activity", { keepDays: 1, quota: 0 }, MORE), events.length]).toEqual([first, 1]);
    });
    it("a question whose figures are not whole numbers is told to nobody, as Home's reader drops it", () => {
        const { dummy, events } = listening();
        expect([dummy.signedKeepAsk("activity", LESS, { ...GOES, bytes: 1.5 }), events, dummy.signedKeepAsking]).toEqual([undefined, [], []]);
    });
    it("whoever stopped listening is told nothing", () => {
        const { dummy, events, stop } = listening();
        stop();
        dummy.signedKeepAsk("activity", LESS, GOES);
        expect(events).toEqual([]);
    });
    it("nobody answered in the supervisor's time: the question is over, said once, and nothing is changed", () => {
        const { dummy, events } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        dummy.signedKeepOver(ask);
        dummy.signedKeepOver(ask);
        expect([events.slice(1), dummy.signedKeepAsking, dummy.data.keep]).toEqual([[{ kind: "dock-signed-keep-over", session: 1, ask }], [], { keepDays: 0, quota: 0 }]);
    });
    it("started anew, the questions that were up are over", () => {
        const { dummy, events } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        dummy.reset();
        expect([events.slice(1), dummy.signedKeepAsking]).toEqual([[{ kind: "dock-signed-keep-over", session: 1, ask }], []]);
    });
});

describe("the dummy answers Home as the supervisor does", () => {
    it("a yes after the moment: taken, the settings are written, and the question is up no longer", async () => {
        const { dummy } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        expect([await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 1200), dummy.data.keep, dummy.signedKeepAsking]).toEqual([{ ok: true }, LESS, []]);
    });
    it("a yes under the moment: too soon, nothing is written, and the question stays up", async () => {
        const { dummy } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        expect([await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 1199), dummy.data.keep, dummy.signedKeepAsking.length]).toEqual([{ ok: false, why: "too-soon" }, { keepDays: 0, quota: 0 }, 1]);
    });
    it("a yes that does not say how long the question was in view is no answer", async () => {
        const { dummy } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        expect(await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, Number.NaN)).toEqual({ ok: false, why: "not-a-line" });
    });
    it("a no is taken at any moment: nothing is written, and the question is up no longer", async () => {
        const { dummy } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        expect([await dummy.hooks.signedKeepAnswer({ session: 1, ask }, false, 0), dummy.data.keep, dummy.signedKeepAsking]).toEqual([{ ok: true }, { keepDays: 0, quota: 0 }, []]);
    });
    it("an answer to a question that is not up, or is another frame's: not asked", async () => {
        const { dummy } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        expect([await dummy.hooks.signedKeepAnswer({ session: 1, ask: ask + 1 }, true, 5000), await dummy.hooks.signedKeepAnswer({ session: 2, ask }, false, 0), dummy.signedKeepAsking.length]).toEqual([{ ok: false, why: "not-asked" }, { ok: false, why: "not-asked" }, 1]);
    });
    it("a yes that came too soon is said so even for a question that is not up, in the supervisor's own order", async () => {
        const { dummy } = listening();
        expect(await dummy.hooks.signedKeepAnswer({ session: 1, ask: 99 }, true, 10)).toEqual({ ok: false, why: "too-soon" });
    });
    it("what Home answered is noted, in order", async () => {
        const { dummy } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 100);
        await dummy.hooks.signedKeepAnswer({ session: 1, ask }, false, 150);
        expect(dummy.done.filter((one) => one.did === "signedKeepAnswer").map((one) => one.with)).toEqual([
            { session: 1, ask, yes: true, shown_ms: 100 },
            { session: 1, ask, yes: false, shown_ms: 150 },
        ]);
    });
    it("a supervisor that refuses: its word, and nothing changes", async () => {
        const { dummy } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        dummy.refuse("signedKeepAnswer", "unavailable");
        expect([await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 5000), dummy.data.keep, dummy.signedKeepAsking.length]).toEqual([{ ok: false, why: "unavailable" }, { keepDays: 0, quota: 0 }, 1]);
    });
});

describe("at a yes the figures are worked out again", () => {
    it("more would go than was shown: the yes is taken, nothing is written, and the question is put again after the answer, marked so, with the new figures", async () => {
        const { dummy, events } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES, { then: MORE })!;
        const said = await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 1200);
        const before = events.length;
        await settled();
        expect([said, before, dummy.data.keep, events[1]]).toEqual([{ ok: true }, 1, { keepDays: 0, quota: 0 }, { kind: "dock-signed-keep", session: 1, ask: ask + 1, app: "activity", account: "alice1", was: { keepDays: 0, quota: 0 }, asked: LESS, removes: MORE, again: true }]);
    });
    it("a yes to the question that came again writes the settings, and it does not come a third time", async () => {
        const { dummy, events } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES, { then: MORE })!;
        await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 1200);
        await settled();
        await dummy.hooks.signedKeepAnswer({ session: 1, ask: ask + 1 }, true, 1200);
        await settled();
        expect([dummy.data.keep, events.filter((event) => event.kind === "dock-signed-keep").length, dummy.signedKeepAsking]).toEqual([LESS, 2, []]);
    });
    it("a yes that writes the settings: the question is said to be over, after the answer", async () => {
        const { dummy, events } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES)!;
        const said = await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 1200);
        const before = events.length;
        await settled();
        expect([said, before, events[1]]).toEqual([{ ok: true }, 1, { kind: "dock-signed-keep-over", session: 1, ask }]);
    });
    it("a yes where more would go is not said to be over: the question comes again in its place", async () => {
        const { dummy, events } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES, { then: MORE })!;
        await dummy.hooks.signedKeepAnswer({ session: 1, ask }, true, 1200);
        await settled();
        expect(events.map((event) => event.kind)).toEqual(["dock-signed-keep", "dock-signed-keep"]);
    });
    it("a no to the first asking: it does not come again", async () => {
        const { dummy, events } = listening();
        const ask = dummy.signedKeepAsk("activity", LESS, GOES, { then: MORE })!;
        await dummy.hooks.signedKeepAnswer({ session: 1, ask }, false, 0);
        await settled();
        expect(events.length).toBe(1);
    });
    it("the mock's hand can put the question as it comes again", () => {
        const { dummy, events } = listening();
        dummy.signedKeepAsk("activity", LESS, MORE, { again: true });
        expect((events[0] as SignedKeepAsked).again).toBe(true);
    });
    it("a question that is asked for the first time is not marked", () => {
        const { dummy, events } = listening();
        dummy.signedKeepAsk("activity", LESS, GOES);
        expect("again" in events[0]).toBe(false);
    });
});
