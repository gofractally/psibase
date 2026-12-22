// THE ADDS UNDER WAY IN THE STORE'S LIST (store-adds.ts): the state, with the store's answers given by the test; the
// row's parts, read from what is handed back with an `el` that makes plain records in place of elements; and where
// the keyboard is put, on a list of such records.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ASK_WAIT_MS, MESSAGE, REQUEST, carrier } from "./carry";
import type { Receipt } from "./hooks";
import { hooksDummy } from "./hooks-dummy";
import { HELD_CONFIRMING, sendHold } from "./roles-core";
import { ADD_BAR_MS, type AddsDeps, NOT_ADDED, PRESS_WORDS, ROLE_IN_USE, ROLE_IS_ANOTHER, STORE_ROW, addParts, addingLabel, barsInStep, focusAt, focusBack, nameLine, notAddedId, rowPress, storeAdds } from "./store-adds";

/** The moments that follow an answer, all of them. */
const settled = async () => {
    for (let n = 0; n < 8; ++n) await Promise.resolve();
};
const APPLIED: Receipt = { state: "applied" };
const REFUSED: Receipt = { state: "refused", refused: "Not enough fuel." };

/** The adds, with a store that answers when the test says: what was sent, in order, and what the page was told. */
const made = (more: Partial<AddsDeps> = {}) => {
    const sent: string[] = [];
    const waits = new Map<string, (receipt: Receipt) => void>();
    const fails = new Map<string, (why: unknown) => void>();
    const log: string[] = [];
    /** Whether the person is looking at the store's list; and who is signed in. */
    const state: { looking: boolean; who: string | undefined; role: string; held: string | null } = { looking: true, who: "alice", role: "", held: null };
    const adds = storeAdds({
        who: () => state.who,
        role: () => state.role,
        held: () => state.held,
        send: (app) => {
            sent.push(app);
            return new Promise<Receipt>((answer, fail) => {
                waits.set(app, answer);
                fails.set(app, fail);
            });
        },
        draw: () => void log.push("draw"),
        refused: (app, words) => void log.push(`refused ${app}: ${words}`),
        alone: (app) => {
            log.push(`alone ${app}`);
            return state.looking;
        },
        ...more,
    });
    /** The store answers the add of `app`. */
    const answer = async (app: string, receipt: Receipt) => {
        const said = waits.get(app);
        if (!said) throw new Error(`the add of ${app} was not sent`);
        waits.delete(app);
        said(receipt);
        await settled();
    };
    const fail = async (app: string, why: unknown) => {
        fails.get(app)?.(why);
        waits.delete(app);
        await settled();
    };
    return { adds, sent, log, state, answer, fail };
};

describe("an add under way does not hold the others", () => {
    it("\"Add\" beside a second app is taken while the first is under way, and beside a third: each row says its own add is under way", () => {
        const { adds } = made();
        expect(adds.add("forum")).toBe(true);
        expect(adds.add("mining")).toBe(true);
        expect(adds.add("notes")).toBe(true);
        expect(adds.underWay()).toEqual(["forum", "mining", "notes"]);
        expect(["forum", "mining", "notes"].map((app) => adds.of(app))).toEqual(["adding", "adding", "adding"]);
    });
    it("a row whose add is not under way says nothing of one: its \"Add\" is a press", () => {
        const { adds } = made();
        adds.add("forum");
        expect(adds.of("mining")).toBeUndefined();
        expect(adds.of("notes")).toBeUndefined();
    });
    it("a second press beside an app whose add is under way does nothing: it is not sent twice, and nothing is drawn for it", async () => {
        const { adds, sent, log, answer } = made();
        adds.add("forum");
        const drawn = log.length;
        expect(adds.add("forum")).toBe(false);
        expect(adds.underWay()).toEqual(["forum"]);
        expect(log.length).toBe(drawn);
        await answer("forum", APPLIED);
        expect(sent).toEqual(["forum"]);
    });
    it("the list is drawn again at each press, so that the row says so at once", () => {
        const { adds, log } = made();
        adds.add("forum");
        expect(log).toEqual(["draw"]);
        adds.add("mining");
        expect(log).toEqual(["draw", "draw"]);
    });
});

describe("the adds are sent one at a time, in the order pressed", () => {
    it("the first is sent at its press; the next when the one before has its answer; a row that waits its turn says \"adding\" from its press", async () => {
        const { adds, sent, answer } = made();
        adds.add("notes");
        adds.add("forum");
        adds.add("mining");
        expect(sent).toEqual(["notes"]);
        expect(adds.of("mining")).toBe("adding");
        await answer("notes", APPLIED);
        expect(sent).toEqual(["notes", "forum"]);
        await answer("forum", REFUSED);
        expect(sent).toEqual(["notes", "forum", "mining"]);
        await answer("mining", APPLIED);
        expect(sent).toEqual(["notes", "forum", "mining"]);
        expect(adds.underWay()).toEqual([]);
    });
    it("each ends by itself: the row of the one that was answered says \"adding\" no longer, the others still do, and the list is drawn again", async () => {
        const { adds, log, answer } = made();
        adds.add("notes");
        adds.add("forum");
        log.length = 0;
        await answer("notes", APPLIED);
        expect(adds.of("notes")).toBeUndefined();
        expect(adds.of("forum")).toBe("adding");
        expect(adds.underWay()).toEqual(["forum"]);
        expect(log).toEqual(["draw"]);
    });
    it("an app pressed after the others were answered is sent at once", async () => {
        const { adds, sent, answer } = made();
        adds.add("notes");
        await answer("notes", APPLIED);
        adds.add("forum");
        expect(sent).toEqual(["notes", "forum"]);
    });
});

describe("an add that was refused", () => {
    it("with others under way: its row is \"Add\" again at once and says \"Not added\"; nothing is put in front of the person, and the others go on", async () => {
        const { adds, sent, log, answer } = made();
        adds.add("forum");
        adds.add("mining");
        log.length = 0;
        await answer("forum", REFUSED);
        expect(adds.of("forum")).toBe("not-added");
        expect(adds.underWay()).toEqual(["mining"]);
        expect(adds.of("mining")).toBe("adding");
        expect(sent).toEqual(["forum", "mining"]);
        // (Said where somebody looking can read it; the list drawn again; and nobody asked whether the person is looking: no page is shown.)
        expect(log).toEqual(["refused forum: Not enough fuel.", "draw"]);
    });
    it("the only one under way, and the person is still looking at the store's list: the app's page in the store is shown, and the row says nothing", async () => {
        const { adds, log, answer } = made();
        adds.add("forum");
        log.length = 0;
        await answer("forum", REFUSED);
        expect(log).toEqual(["refused forum: Not enough fuel.", "alone forum", "draw"]);
        expect(adds.of("forum")).toBeUndefined();
    });
    it("the only one under way, and the person is elsewhere: nothing is shown, and the row says \"Not added\"", async () => {
        const { adds, state, answer } = made();
        adds.add("forum");
        state.looking = false;
        await answer("forum", REFUSED);
        expect(adds.of("forum")).toBe("not-added");
    });
    it("the last of several, the others answered already, is the only one under way", async () => {
        const { adds, log, answer } = made();
        adds.add("notes");
        adds.add("forum");
        await answer("notes", APPLIED);
        log.length = 0;
        await answer("forum", REFUSED);
        expect(log).toContain("alone forum");
        expect(adds.of("forum")).toBeUndefined();
    });
    it("an answer that is neither applied nor refused in words (the person is needed) is not applied either", async () => {
        const { adds, log, answer } = made();
        adds.add("forum");
        adds.add("mining");
        log.length = 0;
        await answer("forum", { state: "needs-user" });
        expect(adds.of("forum")).toBe("not-added");
        expect(log).toEqual(["refused forum: undefined", "draw"]);
    });
    it("an add that could not be asked at all is refused in the words it failed with, and the next is sent", async () => {
        const { adds, sent, log, fail } = made();
        adds.add("forum");
        adds.add("mining");
        log.length = 0;
        await fail("forum", new Error("no supervisor yet"));
        expect(log).toEqual(["refused forum: no supervisor yet", "draw"]);
        expect(adds.of("forum")).toBe("not-added");
        expect(sent).toEqual(["forum", "mining"]);
    });
    it("an add that was applied says nothing more: no refusal, and nobody is asked where the person is", async () => {
        const { adds, log, answer } = made();
        adds.add("forum");
        log.length = 0;
        await answer("forum", APPLIED);
        expect(log).toEqual(["draw"]);
        expect(adds.of("forum")).toBeUndefined();
    });
});

describe("\"Not added\" is said until it has been seen", () => {
    /** Forum's add was refused while Mining's was under way; then Mining's was applied. */
    const refusedOne = async () => {
        const all = made();
        all.adds.add("forum");
        all.adds.add("mining");
        await all.answer("forum", REFUSED);
        await all.answer("mining", APPLIED);
        return all;
    };
    it("the person goes elsewhere before they saw it: it is still said when they come back", async () => {
        const { adds } = await refusedOne();
        expect(adds.away()).toBe(false);
        expect(adds.of("forum")).toBe("not-added");
    });
    it("seen, and then the person goes elsewhere: it is said no longer, and the list is told that a row said it", async () => {
        const { adds } = await refusedOne();
        adds.looked();
        expect(adds.of("forum")).toBe("not-added");
        expect(adds.away()).toBe(true);
        expect(adds.of("forum")).toBeUndefined();
        // (And nothing more is dropped at the next asking.)
        expect(adds.away()).toBe(false);
    });
    it("one that was seen and one that was not: only the one seen is said no longer", async () => {
        const { adds, answer } = await refusedOne();
        adds.looked();
        adds.add("notes");
        adds.add("chat");
        await answer("notes", REFUSED);
        expect(adds.away()).toBe(true);
        expect([adds.of("forum"), adds.of("notes")]).toEqual([undefined, "not-added"]);
    });
    it("\"Add\" pressed there again: the row says \"adding\", and the add is sent", async () => {
        const { adds, sent } = await refusedOne();
        expect(adds.add("forum")).toBe(true);
        expect(adds.of("forum")).toBe("adding");
        expect(sent).toEqual(["forum", "mining", "forum"]);
    });
    it("applied the second time, nothing is said of the first", async () => {
        const { adds, answer } = await refusedOne();
        adds.add("forum");
        await answer("forum", APPLIED);
        expect(adds.of("forum")).toBeUndefined();
    });
    it("the account has the app by now (added elsewhere): it is not said, nor again if the app is removed; another app's is", async () => {
        const { adds, answer } = await refusedOne();
        adds.add("notes");
        adds.add("chat");
        await answer("notes", REFUSED);
        adds.has((app) => app === "forum");
        expect(adds.of("forum")).toBeUndefined();
        expect(adds.of("notes")).toBe("not-added");
    });
});

describe("another account, or nobody", () => {
    it("nothing of the one before is said: no add under way, no \"Not added\"", async () => {
        const { adds, answer } = made();
        adds.add("forum");
        adds.add("mining");
        adds.add("notes");
        await answer("forum", REFUSED);
        adds.clear();
        expect(adds.underWay()).toEqual([]);
        expect(["forum", "mining", "notes"].map((app) => adds.of(app))).toEqual([undefined, undefined, undefined]);
    });
    it("the adds that waited their turn are not sent, and the answer to the one on its way is nobody's: nothing is drawn, said or shown for it", async () => {
        const { adds, sent, log, answer } = made();
        adds.add("forum");
        adds.add("mining");
        adds.clear();
        log.length = 0;
        await answer("forum", REFUSED);
        expect(sent).toEqual(["forum"]);
        expect(log).toEqual([]);
        expect(adds.of("forum")).toBeUndefined();
        expect(adds.underWay()).toEqual([]);
    });
    it("THE ACCOUNT IS ANOTHER, and nothing else was said (no `clear`): nothing of the one before is said, what waited is not sent, the late answer is nobody's", async () => {
        const { adds, sent, log, state, answer } = made();
        adds.add("forum");
        adds.add("mining");
        adds.add("notes");
        await answer("forum", REFUSED);
        expect(adds.of("forum")).toBe("not-added");
        state.who = "bob";
        expect(["forum", "mining", "notes"].map((app) => adds.of(app))).toEqual([undefined, undefined, undefined]);
        expect(adds.underWay()).toEqual([]);
        log.length = 0;
        await answer("mining", REFUSED);
        expect(sent).toEqual(["forum", "mining"]);
        expect(log).toEqual([]);
        expect(adds.of("mining")).toBeUndefined();
    });
    it("the account is another by the time the answer comes, and nothing was asked of the adds in between: the answer is nobody's, and the next is not sent", async () => {
        const { adds, sent, log, state, answer } = made();
        adds.add("forum");
        adds.add("mining");
        log.length = 0;
        state.who = "bob";
        await answer("forum", REFUSED);
        expect(log).toEqual([]);
        expect(sent).toEqual(["forum"]);
        expect(adds.underWay()).toEqual([]);
        expect(adds.of("forum")).toBeUndefined();
    });
    it("the first person back after another: nothing of their adds from before is said", async () => {
        const { adds, state } = made();
        adds.add("forum");
        state.who = "bob";
        expect(adds.of("forum")).toBeUndefined();
        state.who = "alice";
        expect(adds.of("forum")).toBeUndefined();
        expect(adds.underWay()).toEqual([]);
    });
    it("nobody is signed in: a press adds nothing, and nothing is sent or drawn", () => {
        const { adds, sent, log, state } = made();
        state.who = undefined;
        expect(adds.add("forum")).toBe(false);
        expect(sent).toEqual([]);
        expect(log).toEqual([]);
        expect(adds.of("forum")).toBeUndefined();
    });
    it("the next person's add is sent at once, and the answer to the last person's add of the same app does not end it", async () => {
        const answers: ((receipt: Receipt) => void)[] = [];
        const sent: string[] = [];
        const adds = storeAdds({ who: () => "alice", role: () => "", held: () => null, send: (app) => (sent.push(app), new Promise<Receipt>((answer) => answers.push(answer))), draw: () => undefined, refused: () => undefined, alone: () => true });
        adds.add("forum");
        adds.clear();
        adds.add("forum");
        expect(sent).toEqual(["forum", "forum"]);
        answers[0](REFUSED);
        await settled();
        expect(adds.of("forum")).toBe("adding");
        answers[1](APPLIED);
        await settled();
        expect(adds.of("forum")).toBeUndefined();
    });
});

describe("what waits its turn is sent only as it was pressed: never once a role is entered or left, or while the dock holds what is sent", () => {
    /** The dock's own hold, in its words: a role's confirmation under way. */
    const HELD = sendHold("alice", ["team"], false, null) as string;
    it("A ROLE IS ENTERED while two adds wait: at the dock's next draw those two are not sent, now or ever; their rows say \"Not added\"; the one handed on is still under way", async () => {
        const { adds, sent, log, state, answer } = made();
        adds.add("forum");
        adds.add("mining");
        adds.add("notes");
        log.length = 0;
        state.role = "team";
        adds.check();
        expect(log).toEqual([`refused mining: ${ROLE_IS_ANOTHER}`, `refused notes: ${ROLE_IS_ANOTHER}`, "draw"]);
        expect(["forum", "mining", "notes"].map((app) => adds.of(app))).toEqual(["adding", "not-added", "not-added"]);
        expect(adds.underWay()).toEqual(["forum"]);
        await answer("forum", APPLIED);
        expect(sent).toEqual(["forum"]);
        expect(adds.underWay()).toEqual([]);
    });
    it("a role entered and then LEFT again: what waited when it was entered is still not sent; the add handed on is answered as it would be", async () => {
        const { adds, sent, log, state, answer } = made();
        adds.add("forum");
        adds.add("mining");
        state.role = "team";
        adds.check();
        state.role = "";
        adds.check();
        log.length = 0;
        await answer("forum", REFUSED);
        expect(sent).toEqual(["forum"]);
        expect(adds.of("mining")).toBe("not-added");
        // (Its own answer, said as ever.)
        expect(log).toContain("refused forum: Not enough fuel.");
    });
    it("a role entered, seen only when the turn of what waits comes (nothing was asked in between): not sent then either", async () => {
        const { adds, sent, state, answer } = made();
        adds.add("forum");
        adds.add("mining");
        state.role = "team";
        await answer("forum", APPLIED);
        expect(sent).toEqual(["forum"]);
        expect(adds.of("mining")).toBe("not-added");
        expect(adds.underWay()).toEqual([]);
    });
    it("a role entered, seen when a row is asked for: the row says \"Not added\" at that asking", () => {
        const { adds, state } = made();
        adds.add("forum");
        adds.add("mining");
        state.role = "team";
        expect(adds.of("mining")).toBe("not-added");
        expect(adds.of("forum")).toBe("adding");
    });
    it("THE DOCK HOLDS WHAT IS SENT when the turn of one that waits comes: it is not sent, its row says \"Not added\", in the hold's words; nor is it sent when the hold is over", async () => {
        const { adds, sent, log, state, answer } = made();
        expect(HELD).toBe(HELD_CONFIRMING);
        adds.add("forum");
        adds.add("mining");
        log.length = 0;
        state.held = HELD;
        await answer("forum", APPLIED);
        expect(sent).toEqual(["forum"]);
        expect(log).toEqual([`refused mining: ${HELD}`, "draw"]);
        expect(adds.of("mining")).toBe("not-added");
        state.held = null;
        adds.check();
        await settled();
        expect(sent).toEqual(["forum"]);
    });
    it("the dock holds what is sent at one of its draws: what waits is dropped then, before its turn, and the list is drawn again; the add handed on stays", async () => {
        const { adds, sent, log, state, answer } = made();
        adds.add("forum");
        adds.add("mining");
        log.length = 0;
        state.held = HELD;
        adds.check();
        expect(log).toEqual([`refused mining: ${HELD}`, "draw"]);
        expect([adds.of("forum"), adds.of("mining")]).toEqual(["adding", "not-added"]);
        state.held = null;
        await answer("forum", APPLIED);
        expect(sent).toEqual(["forum"]);
    });
    it("a press while the dock holds what is sent is not sent: its row says \"Not added\" at once, in the hold's words, and the press is said not to be under way", () => {
        const { adds, sent, log, state } = made();
        state.held = HELD;
        expect(adds.add("forum")).toBe(false);
        expect(sent).toEqual([]);
        expect(adds.underWay()).toEqual([]);
        expect(adds.of("forum")).toBe("not-added");
        expect(log).toEqual([`refused forum: ${HELD}`, "draw"]);
    });
    it("the dock's draw with nothing changed draws nothing more; and a drop is told to the list once", () => {
        const { adds, log, state } = made();
        adds.add("forum");
        adds.add("mining");
        log.length = 0;
        adds.check();
        expect(log).toEqual([]);
        state.role = "team";
        adds.check();
        adds.check();
        expect(log.filter((line) => line === "draw")).toEqual(["draw"]);
    });
    it("a role entered while nothing waits (one add on its way, or none): no row says anything else, and nothing is drawn for it", () => {
        const { adds, log, state } = made();
        adds.add("forum");
        log.length = 0;
        state.role = "team";
        adds.check();
        expect(log).toEqual([]);
        expect(adds.of("forum")).toBe("adding");
        const none = made();
        none.state.role = "team";
        none.adds.check();
        expect(none.log).toEqual([]);
    });
});

describe("while a role is in use the list adds nothing itself", () => {
    it("no role in use: the press from the list can add. A role in use: it cannot. Nobody signed in: it cannot", () => {
        const { adds, state } = made();
        expect(adds.can()).toBe(true);
        state.role = "team";
        expect(adds.can()).toBe(false);
        state.role = "team>union";
        expect(adds.can()).toBe(false);
        state.role = "";
        expect(adds.can()).toBe(true);
        state.who = undefined;
        expect(adds.can()).toBe(false);
    });
    it("a press that came all the same is not sent: its row says \"Not added\", and why is said", () => {
        const { adds, sent, log, state } = made();
        state.role = "team";
        expect(adds.add("forum")).toBe(false);
        expect(sent).toEqual([]);
        expect(adds.of("forum")).toBe("not-added");
        expect(log).toEqual([`refused forum: ${ROLE_IN_USE}`, "draw"]);
    });
});

describe("with the dock's sample of the store (the dummy hooks)", () => {
    it("an add that is applied makes the app the account's by the store's own word: the account's apps are handed again, and the row says nothing of an add", async () => {
        const dummy = hooksDummy();
        let mine: string[] = [];
        dummy.hooks.myApps((now) => void (mine = (now.data ?? []).map((card) => card.account)));
        const adds = storeAdds({ who: () => "alice", role: () => "", held: () => null, send: dummy.hooks.addApp, draw: () => undefined, refused: () => undefined, alone: () => true });
        expect(mine).not.toContain("forum");
        adds.add("forum");
        adds.add("exchange");
        expect(adds.underWay()).toEqual(["forum", "exchange"]);
        await settled();
        expect(mine.slice(-2)).toEqual(["forum", "exchange"]);
        expect(adds.underWay()).toEqual([]);
        expect(dummy.done.map((one) => [one.did, one.with])).toEqual([["addApp", "forum"], ["addApp", "exchange"]]);
    });
    it("a refusal of the sample's store: the app is not the account's, and its row says so while another add was under way", async () => {
        const dummy = hooksDummy();
        dummy.answer("addApp", { state: "refused", refused: "Not enough fuel." });
        let mine: string[] = [];
        dummy.hooks.myApps((now) => void (mine = (now.data ?? []).map((card) => card.account)));
        const adds = storeAdds({ who: () => "alice", role: () => "", held: () => null, send: dummy.hooks.addApp, draw: () => undefined, refused: () => undefined, alone: () => true });
        adds.add("forum");
        adds.add("exchange");
        await settled();
        expect(mine).not.toContain("forum");
        expect(adds.of("forum")).toBe("not-added");
    });
});

describe("why the dock sends them one at a time: its way to a plugin gives each call its time from the moment it is asked (carry.ts)", () => {
    afterEach(() => vi.useRealTimers());
    /** The dock's carrier, with what it posted to the supervisor; `answer(n)` is the supervisor's reply to the nth call. */
    const way = () => {
        const posted: Record<string, unknown>[] = [];
        const carry = carrier({ parted: () => false, unpublished: () => undefined, post: (m) => void posted.push(m as Record<string, unknown>), tell: () => undefined, who: () => "alice", present: () => undefined, dismiss: () => undefined, serves: () => true, asks: () => true, device: () => undefined });
        const calls = () => posted.filter((m) => m.action === "call");
        const answer = (n: number) => carry.back({ type: MESSAGE, channel: "dock/appstore", payload: { kind: "reply", id: calls()[n].id, ok: true, json: '"Added to your dock"' } });
        const send = (app: string): Promise<Receipt> => carry.intent("appstore", "add", { account: app }).then((): Receipt => ({ state: "applied" }), (why: Error): Receipt => ({ state: "refused", refused: why.message }));
        return { carry, calls, answer, send, posted };
    };
    it("two adds asked at once are both posted at once, and neither is refused for the other (the carrier holds no call back)", () => {
        vi.useFakeTimers();
        const { carry, calls, send } = way();
        void send("forum");
        void send("mining");
        expect(calls().map((m) => [m.type, m.channel, m.method, m.args, m.intent])).toEqual([
            [REQUEST, "dock/appstore", "add", '{"account":"forum"}', true],
            [REQUEST, "dock/appstore", "add", '{"account":"mining"}', true],
        ]);
        carry.forgetOwn();
    });
    it("ASKED AT ONCE, the second is said to have had no answer while it waits behind the first: the first is answered after 15 s, the second 10 s after that", async () => {
        vi.useFakeTimers();
        const { carry, answer, send } = way();
        const ends: string[] = [];
        void send("forum").then((receipt) => ends.push(`forum ${receipt.state}`));
        void send("mining").then((receipt) => ends.push(`mining ${receipt.state} ${receipt.refused ?? ""}`));
        await vi.advanceTimersByTimeAsync(15_000);
        answer(0);
        await vi.advanceTimersByTimeAsync(10_000);
        expect(ASK_WAIT_MS).toBe(20_000);
        expect(ends).toEqual(["forum applied", "mining refused no answer"]);
        carry.forgetOwn();
    });
    it("ONE AT A TIME, the same two adds with the same answers are both applied: the second is asked when the first has its answer", async () => {
        vi.useFakeTimers();
        const { carry, calls, answer, send } = way();
        const refused: string[] = [];
        const adds = storeAdds({ who: () => "alice", role: () => "", held: () => null, send, draw: () => undefined, refused: (app, words) => void refused.push(`${app}: ${words}`), alone: () => true });
        adds.add("forum");
        adds.add("mining");
        expect(calls().map((m) => m.args)).toEqual(['{"account":"forum"}']);
        await vi.advanceTimersByTimeAsync(15_000);
        answer(0);
        await vi.advanceTimersByTimeAsync(0);
        expect(calls().map((m) => m.args)).toEqual(['{"account":"forum"}', '{"account":"mining"}']);
        expect(adds.underWay()).toEqual(["mining"]);
        await vi.advanceTimersByTimeAsync(10_000);
        answer(1);
        await vi.advanceTimersByTimeAsync(0);
        expect(refused).toEqual([]);
        expect(adds.underWay()).toEqual([]);
        expect([adds.of("forum"), adds.of("mining")]).toEqual([undefined, undefined]);
        carry.forgetOwn();
    });
});

// ---------------------------------------------------------------------------------------------------------
// THE ROW'S PARTS.
type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof addParts>[0];
type Parts = { row: Record<string, string>; said: Made[]; parts: Made[] };
const parts = (state: Parameters<typeof addParts>[3]) => addParts(el, "forum-hub2", "Meeting Hall", state) as unknown as Parts;
const text = (node: Made | string): string => (typeof node === "string" ? node : node.kids.map(text).join(""));
const BAR_SAYS_AN_AMOUNT = ["aria-valuenow", "aria-valuemin", "aria-valuemax", "aria-valuetext", "value", "max"];
/** The words every press of a row holds unseen, whatever it shows: those a press rests on, a line each. */
const HELD = { tag: "span", attrs: { class: "press-words", "aria-hidden": "true", "data-words": "Add\nOpen\nView" }, kids: [] };
/** A node and all that is in it. */
const within = (node: Made): Made[] => [node, ...node.kids.flatMap((kid) => (typeof kid === "string" ? [] : within(kid)))];
/** By what a screen reader would call a node, or know it for: its name, its role, what names or describes it. */
const SAYS = ["aria-label", "aria-labelledby", "title", "role", "alt"];

describe("the end of the row of an app the account does not have", () => {
    it("no add under way: \"Add\", a press that names its app and is called by the app's name; the row says nothing", () => {
        const { row, parts: made } = parts(undefined);
        expect(row).toEqual({});
        expect(made).toEqual([{ tag: "button", attrs: { class: "app-open app-add", type: "button", "data-add": "forum-hub2", "aria-label": "Add Meeting Hall to your apps" }, kids: ["Add", HELD] }]);
    });
    it("an add under way: NO WORD stands on the press, a ring does, in the same press; it is off, and still names its app (the keyboard stays on it)", () => {
        const [press] = parts("adding").parts;
        expect([press.tag, press.attrs.class, press.attrs["aria-disabled"], press.attrs["data-add"], press.attrs.type]).toEqual(["button", "app-open app-add", "true", "forum-hub2", "button"]);
        // (The ring is a picture: it is not read out, and nothing is written in it.)
        expect(press.kids).toEqual([{ tag: "span", attrs: { class: "add-ring", "aria-hidden": "true" }, kids: [] }, HELD]);
        expect(text(press)).toBe("");
        // (Not taken out of the Tab order.)
        expect(press.attrs.disabled).toBeUndefined();
    });
    it("an add under way: the press is CALLED \"Adding\" and the app's name: by that it is known where no word says so", () => {
        const [press] = parts("adding").parts;
        expect(press.attrs["aria-label"]).toBe("Adding Meeting Hall");
        expect(addingLabel("Meeting Hall")).toBe("Adding Meeting Hall");
        // (And only then: "Add" is called by what it does.)
        expect(parts(undefined).parts[0].attrs["aria-label"]).toBe("Add Meeting Hall to your apps");
    });
    it("AN ADD UNDER WAY IS SAID ONCE to a screen reader: of all its row holds, one thing is called \"Adding\" and the app's name, the press; nothing else has a name or a role, and nothing is called so twice", () => {
        const { said: after, parts: made } = parts("adding");
        const all = [...after, ...made].flatMap(within);
        const says = all.filter((node) => SAYS.some((name) => node.attrs[name] !== undefined));
        expect(says.map((node) => [node.tag, node.attrs.class, SAYS.filter((name) => node.attrs[name] !== undefined)])).toEqual([["button", "app-open app-add", ["aria-label"]]]);
        expect(all.filter((node) => Object.values(node.attrs).includes("Adding Meeting Hall")).map((node) => node.tag)).toEqual(["button"]);
        // (The press holds the keyboard, so it is the one that stays; it is not kept from a screen reader.)
        expect(made[0].attrs["aria-hidden"]).toBeUndefined();
    });
    it("no word of a row says that an add is under way (it would be wider than every word a press rests on)", () => {
        expect(PRESS_WORDS).toEqual({ add: "Add", open: "Open", view: "View" });
        expect(NOT_ADDED).toBe("Not added");
        for (const state of [undefined, "adding", "not-added"] as const) expect(parts(state).parts.map(text).join("")).not.toMatch(/adding/i);
    });
    it("an add under way: THE ROW HAS ITS LINE after the press, A DRAWING ONLY: kept from a screen reader, with no role, no name and no amount", () => {
        const made = parts("adding").parts;
        expect(made.map((node) => [node.tag, node.attrs.class])).toEqual([["button", "app-open app-add"], ["span", "add-bar"]]);
        const bar = made[1];
        expect(bar.attrs).toEqual({ class: "add-bar", "aria-hidden": "true" });
        for (const name of BAR_SAYS_AN_AMOUNT) expect(bar.attrs[name]).toBeUndefined();
        // (The part of it that moves: one, with nothing written in it.)
        expect(bar.kids).toEqual([{ tag: "i", attrs: {}, kids: [] }]);
    });
    it("an add under way: the row says it is busy", () => {
        expect(parts("adding").row).toEqual({ "aria-busy": "true", "data-adding": "" });
    });
    it("refused: the press is \"Add\" again, a press that is on, described by the words \"Not added\", which are said after the app's name; no line, and the row is not busy", () => {
        const { row, said: after, parts: made } = parts("not-added");
        expect(row).toEqual({});
        expect(after.map((node) => [node.tag, text(node)])).toEqual([["span", "Not added"]]);
        expect(made.map((node) => [node.tag, text(node)])).toEqual([["button", "Add"]]);
        const [said] = after;
        const [press] = made;
        expect(said.attrs).toEqual({ class: "add-not", id: "not-added-forum-hub2" });
        expect(notAddedId("forum-hub2")).toBe(said.attrs.id);
        expect(press.attrs).toEqual({ class: "app-open app-add", type: "button", "data-add": "forum-hub2", "aria-label": "Add Meeting Hall to your apps", "aria-describedby": said.attrs.id });
    });
    const PAGE = { href: "https://appstore.example.test/app/forum-hub2", app: "appstore", path: "/app/forum-hub2" };
    const viewed = (state: Parameters<typeof addParts>[3]) => addParts(el, "forum-hub2", "Meeting Hall", state, PAGE) as unknown as Parts;
    it("WHILE A ROLE IS IN USE (the list cannot add itself): where \"Add\" would stand, \"View\" does, a link to the app's page in the store; NO \"Add\" IS DRAWN", () => {
        const { row, parts: made } = viewed(undefined);
        expect(row).toEqual({});
        expect(made).toEqual([{ tag: "a", attrs: { class: "app-open", href: PAGE.href, "data-open": "appstore", "data-path": "/app/forum-hub2", "aria-label": "View Meeting Hall" }, kids: ["View", HELD] }]);
        expect(made.some((node) => node.tag === "button" || node.attrs["data-add"] !== undefined || text(node) === "Add")).toBe(false);
    });
    it("while a role is in use, an add that is still under way is said as ever: the ring, off, and its line", () => {
        expect(viewed("adding")).toEqual(parts("adding"));
    });
    it("while a role is in use, a row whose add was not sent: \"Not added\" after the app's name, and \"View\", described by those words; no \"Add\"", () => {
        const { said: after, parts: made } = viewed("not-added");
        expect(after.map((node) => [node.tag, text(node)])).toEqual([["span", "Not added"]]);
        expect(made.map((node) => [node.tag, text(node)])).toEqual([["a", "View"]]);
        expect(made[0].attrs["aria-describedby"]).toBe(after[0].attrs.id);
        expect(made[0].attrs["data-path"]).toBe("/app/forum-hub2");
    });
    it("NO ROW CHANGES ITS PLACE FOR AN ADD: whatever is said, the row ends with ONE press (and the line, which lies along its edge); nothing stands beside the press to take the room of the row's words", () => {
        for (const made of [parts, viewed].flatMap((of) => ([undefined, "adding", "not-added"] as const).map((state) => of(state).parts))) {
            expect(made.filter((node) => node.attrs.class !== "add-bar").map((node) => node.tag === "button" || node.tag === "a")).toEqual([true]);
            expect(made.some((node) => text(node) === "Not added")).toBe(false);
        }
    });
    it("nothing is said after the app's name unless its add was refused", () => {
        for (const of of [parts, viewed]) for (const state of [undefined, "adding"] as const) expect(of(state).said).toEqual([]);
    });
    it("only a row whose add is under way has a line, a ring, or a press that is off or called \"Adding …\"", () => {
        const ringed = (node: Made) => node.kids.some((kid) => typeof kid !== "string" && kid.attrs.class === "add-ring");
        for (const state of [undefined, "not-added"] as const) {
            const made = parts(state).parts;
            expect(made.some((node) => node.attrs.class === "add-bar" || ringed(node) || (node.attrs["aria-label"] ?? "").startsWith("Adding") || node.attrs["aria-disabled"] !== undefined)).toBe(false);
        }
    });
});

describe("every press of a row holds the words a press rests on, so that it is as wide as the widest whatever it shows", () => {
    const KINDS = Object.keys(PRESS_WORDS) as (keyof typeof PRESS_WORDS)[];
    const press = (shows: Parameters<typeof rowPress>[3], attrs: Record<string, string> = { class: "app-open" }) => rowPress(el, "a", attrs, shows) as unknown as Made;
    /** The words a press holds unseen, and what holds them. */
    const held = (node: Made) => {
        const holders = node.kids.filter((kid): kid is Made => typeof kid !== "string" && kid.attrs.class === "press-words");
        return { holders, words: holders.flatMap((one) => (one.attrs["data-words"] ?? "").split("\n")) };
    };
    /** Every press a row can end with: those of an app the account does not have, in each state, with and without a role in use; and each word's own. */
    const PAGE = { href: "https://appstore.example.test/app/forum-hub2", app: "appstore", path: "/app/forum-hub2" };
    const every = (): Made[] => [
        ...([undefined, PAGE] as const).flatMap((view) => ([undefined, "adding", "not-added"] as const).map((state) => (addParts(el, "forum-hub2", "Meeting Hall", state, view) as unknown as Parts).parts[0])),
        ...KINDS.map((kind) => press(kind)),
        press("ring"),
    ];
    it("a press shows the word asked for, one of those a press rests on (\"Open\" beside an app the account has), or the ring; and is the link or the button asked for, with what it was given", () => {
        expect(KINDS.map((kind) => text(press(kind)))).toEqual(["Add", "Open", "View"]);
        expect(press("open", { class: "app-open", href: "/", "data-open": "forum-hub2", "aria-label": "Open Meeting Hall" })).toEqual({ tag: "a", attrs: { class: "app-open", href: "/", "data-open": "forum-hub2", "aria-label": "Open Meeting Hall" }, kids: ["Open", HELD] });
        expect(press("ring").kids).toEqual([{ tag: "span", attrs: { class: "add-ring", "aria-hidden": "true" }, kids: [] }, HELD]);
        expect((rowPress(el, "button", { type: "button" }, "add") as unknown as Made).tag).toBe("button");
    });
    it("THE WORDS A PRESS HOLDS ARE EXACTLY THOSE A PRESS CAN SHOW, each once: every press a row can end with holds them all, whatever it shows, the ring too", () => {
        // (What the presses can show is read off the presses themselves.)
        const shown = [...new Set(every().map(text).filter((word) => word !== ""))].sort();
        expect(shown).toEqual(["Add", "Open", "View"]);
        for (const one of every()) {
            expect(held(one).holders).toHaveLength(1);
            expect([...held(one).words].sort()).toEqual(shown);
        }
    });
    it("they are held unsaid: kept from a screen reader, and not as words of the press (what a press reads is the word it shows)", () => {
        for (const one of every()) {
            const [holder] = held(one).holders;
            expect(holder.attrs["aria-hidden"]).toBe("true");
            expect(holder.kids).toEqual([]);
            expect(["", "Add", "Open", "View"]).toContain(text(one));
        }
    });
});

describe("the line of the app's name in a row of the store's list", () => {
    const line = (said?: Made[]) => (said ? nameLine(el, "Meeting Hall", said as unknown as Node[]) : nameLine(el, "Meeting Hall")) as unknown as Made;
    const NAME = { tag: "b", attrs: {}, kids: ["Meeting Hall"] };
    it("the name, on a line of its own kind (it is one line whatever stands on it)", () => {
        expect(line()).toEqual({ tag: "span", attrs: { class: "app-named" }, kids: [NAME] });
    });
    it("what is said of an add that was refused stands AFTER the name, on the same line", () => {
        const { said } = parts("not-added");
        expect(line(said)).toEqual({ tag: "span", attrs: { class: "app-named" }, kids: [NAME, ...said] });
        expect(line(said).kids.map(text)).toEqual(["Meeting Hall", "Not added"]);
    });
    it("nothing said: the line is the same line, with the name alone", () => {
        expect(line(parts(undefined).said)).toEqual(line());
        expect(line(parts("adding").said)).toEqual(line());
    });
});

// ---------------------------------------------------------------------------------------------------------
// WHERE THE KEYBOARD IS PUT. A list of rows as plain records that answer what the helpers ask of an element.
const SELECTS: Record<string, (kind: string) => boolean> = { "[data-add], .app-open": (kind) => kind === "add" || kind === "open", ".store-about": (kind) => kind === "words" };
type Control = { kind: string; app: string; focus(options?: { preventScroll?: boolean }): void; closest(selector: string): unknown; matches(selector: string): boolean };
const listOf = (rows: [app: string, press: "add" | "open" | "none"][]) => {
    const focused: string[] = [];
    const made = rows.map(([app, press]) => {
        const row = {
            getAttribute: (name: string) => (name === STORE_ROW ? app : null),
            querySelector: (selector: string): Control | null => controls.find((control) => SELECTS[selector]?.(control.kind)) ?? null,
        };
        const control = (kind: string): Control => ({
            kind,
            app,
            focus: (options?: { preventScroll?: boolean }) => void focused.push(`${app} ${kind}${options?.preventScroll ? "" : " (scrolled to)"}`),
            closest: (selector: string) => (selector === `[${STORE_ROW}]` ? row : null),
            matches: (selector: string) => Boolean(SELECTS[selector]?.(kind)),
        });
        const controls = [control("words"), ...(press === "none" ? [] : [control(press)])];
        return { row, controls };
    });
    const list = {
        contains: (node: unknown) => made.some((one) => one.controls.includes(node as (typeof one.controls)[number])),
        querySelectorAll: (selector: string) => (selector === `[${STORE_ROW}]` ? made.map((one) => one.row) : []),
    };
    const on = (app: string, kind: string) => made.flatMap((one) => one.controls).find((control) => control.app === app && control.kind === kind);
    return { list, on, focused };
};

describe("the keyboard stays where it was when the list is put anew", () => {
    it("on a row's press: it is on that row's press afterwards, whatever the press has become (\"Add\", then \"Open\")", () => {
        const before = listOf([["forum", "add"], ["mining", "add"]]);
        const at = focusAt(before.list, before.on("mining", "add"));
        expect(at).toEqual({ app: "mining", press: true });
        const after = listOf([["forum", "add"], ["mining", "open"]]);
        focusBack(after.list, at);
        expect(after.focused).toEqual(["mining open"]);
    });
    it("on a row's words: on that row's words afterwards, not on its press", () => {
        const before = listOf([["forum", "add"], ["mining", "add"]]);
        const at = focusAt(before.list, before.on("forum", "words"));
        expect(at).toEqual({ app: "forum", press: false });
        const after = listOf([["mining", "add"], ["forum", "add"]]);
        focusBack(after.list, at);
        expect(after.focused).toEqual(["forum words"]);
    });
    it("the row has no press any more (no network): on its words", () => {
        const before = listOf([["forum", "add"]]);
        const at = focusAt(before.list, before.on("forum", "add"));
        const after = listOf([["forum", "none"]]);
        focusBack(after.list, at);
        expect(after.focused).toEqual(["forum words"]);
    });
    it("the keyboard was not in the list, or the row is gone: nothing is given the keyboard", () => {
        const before = listOf([["forum", "add"]]);
        const other = listOf([["mining", "add"]]);
        expect(focusAt(before.list, other.on("mining", "add"))).toBeUndefined();
        expect(focusAt(before.list, null)).toBeUndefined();
        const after = listOf([["notes", "add"]]);
        focusBack(after.list, undefined);
        focusBack(after.list, focusAt(before.list, before.on("forum", "add")));
        expect(after.focused).toEqual([]);
    });
});

// ---------------------------------------------------------------------------------------------------------
// THE LINES IN STEP. A list as a plain record that hands its lines (the moving part of each bar) where asked for them.
const linesOf = (count: number) => {
    const lines = Array.from({ length: count }, () => ({ style: { animationDelay: "" } }));
    const asked: string[] = [];
    return { lines, asked, list: { querySelectorAll: (selector: string) => (asked.push(selector), selector === ".add-bar i" ? lines : []) } };
};

describe("the lines of the adds under way move in step, and go on where they were", () => {
    it("every line of a list is told how far into its crossing the clock is, the same for all of them", () => {
        const { list, lines } = linesOf(3);
        barsInStep(list, 5 * ADD_BAR_MS + 250);
        expect(lines.map((line) => line.style.animationDelay)).toEqual(["-250ms", "-250ms", "-250ms"]);
    });
    it("a list put anew a moment later goes on from where the clock is by then, not from the start of a crossing", () => {
        const first = linesOf(2);
        barsInStep(first.list, 9 * ADD_BAR_MS + 300.4);
        const again = linesOf(1);
        barsInStep(again.list, 9 * ADD_BAR_MS + 900);
        expect(first.lines[0].style.animationDelay).toBe("-300ms");
        expect(again.lines[0].style.animationDelay).toBe("-900ms");
    });
    it("a crossing takes as long as the page's line does: at its end the next begins", () => {
        const { list, lines } = linesOf(1);
        barsInStep(list, 3 * ADD_BAR_MS);
        expect(lines[0].style.animationDelay).toBe("-0ms");
        barsInStep(list, 3 * ADD_BAR_MS - 1);
        expect(lines[0].style.animationDelay).toBe(`-${ADD_BAR_MS - 1}ms`);
    });
    it("only the moving part of a bar is asked for, and a list with no add under way is left as it is", () => {
        const { list, asked } = linesOf(0);
        barsInStep(list, 12345);
        expect(asked).toEqual([".add-bar i"]);
    });
});
