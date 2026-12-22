import { describe, expect, it } from "vitest";

// (THE OTHER SIDE, as it is in the tree: the supervisor's frame's own asker, and its own reading of the answer: what
// is signed with the person's key, and how the page's call ends. What Home answers is fed to them, so that what an
// answer leads to is run and not read.)
import { ROLE_ASK_MS, ROLE_DONE_MS, type RoleDoors, type RoleSubmitted, sendOrHand, submitInRole } from "../../../Supervisor/ui/src/host/roles-submit";
import { HELD_CONFIRMING, sendHold } from "./roles-core";
import { NOT_OPENED_HERE, ROLES_SUBMIT, ROLES_SUBMIT_REPLY, type SubmitAt, notAsYourself, submitAsked } from "./submit-asked";

const SUPERVISOR = "https://supervisor.example.test";
const STORE = "appstore";
const SHOWN = "chat";
/** An app that has no frame under the dock, and whose page the dock has put up in its own window (the page of a layer of the stack, or of an approval). */
const PUT_UP = "auth-multi";

/** A window that can be answered: what was posted to it, and at which origin. */
const windowOf = (parent: unknown) => {
    const posted: { message: unknown; origin: string }[] = [];
    return { parent, posted, postMessage: (message: unknown, origin: string) => void posted.push({ message, origin }) };
};

/** The dock: its page, one app that has a frame under it (`SHOWN`), and who asks. */
const dock = (state: { held?: string | null; acting?: string | null } = {}) => {
    const page = { name: "the dock's page" };
    const slot = { name: "the slot of the app that is shown" };
    const up = { name: "the page the dock put up in its own window" };
    const at: SubmitAt = {
        supervisor: () => SUPERVISOR,
        page,
        isApp: (name): name is string => typeof name === "string" && /^[a-z][a-z0-9-]*$/.test(name),
        slotOf: (app) => (app === SHOWN ? slot : undefined),
        putUp: (app) => (app === PUT_UP ? [up] : []),
        held: () => state.held ?? null,
        acting: () => state.acting ?? null,
    };
    return {
        at,
        /** The dock's one supervisor frame: a frame of its page. */
        own: windowOf(page),
        /** The supervisor's frame of the page of the app that is shown: a frame of that app's slot. */
        ofShown: windowOf(slot),
        /** The supervisor's frame of the page the dock put up in its own window: a frame of that page. */
        ofPutUp: windowOf(up),
        /** A window whose parent is neither. */
        stray: windowOf({ name: "another window" }),
    };
};
const asks = (app: unknown, more: object = {}) => ({ type: ROLES_SUBMIT, id: "q1", app, user: "alice", actions: [{ service: STORE, method: "add", data: "01" }], ...more });
const NO_ROLE = { message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: false }, origin: SUPERVISOR };

/** The supervisor's frame's way to the dock, with the dock played by Home's listener: what it posts is heard by `submitAsked` as from `from`, and what Home posts back is heard by it. `timers`: each wait it set, with whether it was stopped. */
const wayTo = (d: ReturnType<typeof dock>, from: ReturnType<typeof windowOf>) => {
    const timers: { then(): void; ms: number; stopped: boolean }[] = [];
    let hears: ((data: unknown) => void) | undefined;
    let passed = 0;
    const doors: RoleDoors = {
        post: (message) => {
            const went = submitAsked({ data: message, origin: SUPERVISOR, source: from }, d.at);
            // (Whatever Home posted while it heard the question is in the frame's hands before `post` returns.)
            for (const one of from.posted.slice(passed)) hears?.(one.message);
            passed = from.posted.length;
            return void went;
        },
        hear: (heard) => {
            hears = heard;
            return () => void (hears = undefined);
        },
        timer: (then, ms) => {
            const timer = { then, ms, stopped: false };
            timers.push(timer);
            return () => void (timer.stopped = true);
        },
    };
    return { doors, timers };
};
/**
 * THE SUPERVISOR'S FRAME'S OWN ASKER (its `submitInRole`), with the dock played by Home's listener. `before`: what it
 * had heard in the turn it asked; `runOut`: every wait still running is then let run out.
 */
const supervisorAsks = async (d: ReturnType<typeof dock>, from: ReturnType<typeof windowOf>, app: string, runOut: boolean) => {
    const { doors, timers } = wayTo(d, from);
    let said: RoleSubmitted | undefined;
    void submitInRole(doors, app, "alice", [{ service: app, method: "add", data: Uint8Array.of(1) }]).then((answer) => (said = answer));
    await Promise.resolve();
    const before = said;
    if (runOut) for (const timer of timers) if (!timer.stopped) timer.then();
    await Promise.resolve();
    return { before, said, timers };
};
/** What the key store answers a transaction it signed and sent. */
const APPLIED = { block: 7, floor: 7 };
/**
 * A PAGE'S SEND, AS THE SUPERVISOR'S FRAME READS THE DOCK'S ANSWER (its `sendOrHand`), with the dock played by Home's
 * listener. `told`: the account the plugin that made the send was told; none: the person. `signed`: how many times
 * the person's key signed; `ended`: how the page's call ended. Every wait the dock left running is let run out first.
 */
const supervisorSends = async (d: ReturnType<typeof dock>, from: ReturnType<typeof windowOf>, app: string, told?: string) => {
    const { doors, timers } = wayTo(d, from);
    const call: { signed: number; ended?: { block: number; floor: number } | { failed: string } } = { signed: 0 };
    void sendOrHand({ app, doors }, told, "alice", { actions: [{ service: app, method: "add", data: Uint8Array.of(1) }], fuel: 0 }, async () => (++call.signed, APPLIED)).then(
        (applied) => (call.ended = applied),
        (e: Error) => (call.ended = { failed: e.message }),
    );
    await new Promise<void>((go) => setTimeout(go, 0));
    const waited = timers.filter((timer) => !timer.stopped).map((timer) => timer.ms);
    for (const timer of timers) if (!timer.stopped) timer.then();
    await new Promise<void>((go) => setTimeout(go, 0));
    return { ...call, waited };
};
/** What the supervisor's frame answers a page's call when the dock did not answer its question (its kind, then its one sentence). */
const NO_ANSWER = "no-answer: Home did not say who you are acting as: nothing was sent";

describe("the supervisor's frame asks whether a role is in use: an app that has no frame under the dock", () => {
    it("is answered at once, by the dock's own frame's asking: no role", () => {
        const d = dock();
        const went = submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: d.own }, d.at);
        // (Answered inside the call that heard it, to the window that asked, at the supervisor's origin; and there is nothing left for the stack to answer.)
        expect(d.own.posted).toEqual([NO_ROLE]);
        expect(went).toBeUndefined();
    });
    it("the supervisor's own asker hears it before its wait is over: what a plugin made with no role told is signed as the person, with no wait; what one made as a role is not", async () => {
        const d = dock();
        const { before, said, timers } = await supervisorAsks(d, d.own, STORE, false);
        expect(before).toEqual({ role: false, answered: true });
        expect(said).toEqual(before);
        // (Its one wait, three seconds, was stopped and never ran out.)
        expect(timers).toEqual([expect.objectContaining({ ms: ROLE_ASK_MS, stopped: true })]);
        expect(ROLE_ASK_MS).toBe(3000);
        // WHERE IT GOES, by the frame's own reading of the answer: for a plugin that was told no role, signed once
        // with the person's key; for one that was told a role, nowhere. Neither waits.
        const own = dock();
        expect(await supervisorSends(own, own.own, STORE)).toEqual({ signed: 1, ended: APPLIED, waited: [] });
        const role = dock();
        expect(await supervisorSends(role, role.own, STORE, "team")).toEqual({ signed: 0, ended: { failed: "Nothing was sent: this was made for an account you act as, and the dock did not take it" }, waited: [] });
    });
    it("WHILE A SEND IS HELD it is refused at once in the hold's words, exactly as an app that has a frame is: both holds, a role in use or not", () => {
        // (Both things that hold a send, by the dock's own rule: a stack the frame has not confirmed, and a role that was left with its notice not acknowledged.)
        const holds = [sendHold("alice", ["team"], false, null), sendHold("alice", [], true, "Team")];
        expect(holds).toEqual([HELD_CONFIRMING, "You are no longer acting as Team. Nothing was sent: press OK in the notice first"]);
        for (const held of holds) {
            for (const acting of [null, "Team"]) {
                const d = dock({ held, acting });
                expect(submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
                expect(d.own.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: held }, origin: SUPERVISOR }]);
                // (The same answer as for the app that has a frame.)
                submitAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: d.ofShown }, d.at);
                expect(d.own.posted).toEqual(d.ofShown.posted);
            }
        }
    });
    it("while a send is held, the supervisor's own asker is told so before any wait runs out, and NOTHING IS SIGNED, whatever the plugin was told; the hold's words are what the dock said", async () => {
        for (const held of [sendHold("alice", ["team"], false, null), sendHold("alice", [], true, "Team")] as string[]) {
            const d = dock({ held, acting: held === HELD_CONFIRMING ? "Team" : null });
            const { before, said, timers } = await supervisorAsks(d, d.own, STORE, false);
            expect(before).toEqual({ role: true, answered: true, ok: false, words: held });
            expect(said).toEqual(before);
            // (Its three seconds were stopped by the answer; and the wait for the end of an unwinding, set by "a role", was stopped by "done". Neither ran out.)
            expect(timers).toEqual([expect.objectContaining({ ms: ROLE_ASK_MS, stopped: true }), expect.objectContaining({ ms: ROLE_DONE_MS, stopped: true })]);
            // WHERE IT GOES, by the frame's own reading of the answer: never to the person's key, and no wait runs.
            // A plugin told no role: the page's call fails; one told a role: it fails in the dock's words, the hold's.
            const none = dock({ held, acting: held === HELD_CONFIRMING ? "Team" : null });
            const untold = await supervisorSends(none, none.own, STORE);
            expect([untold.signed, "failed" in (untold.ended ?? {}), untold.waited]).toEqual([0, true, []]);
            const role = dock({ held, acting: held === HELD_CONFIRMING ? "Team" : null });
            expect(await supervisorSends(role, role.own, STORE, "team")).toEqual({ signed: 0, ended: { failed: held }, waited: [] });
        }
    });
    it("WHILE A ROLE IS IN USE it is refused at once, in words that name the account acted as", () => {
        const d = dock({ acting: "Larimer LLC" });
        expect(submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
        expect(d.own.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: "Nothing was sent: you are acting as Larimer LLC, and this can only be done as yourself" }, origin: SUPERVISOR }]);
        expect(notAsYourself("Larimer LLC")).toBe("Nothing was sent: you are acting as Larimer LLC, and this can only be done as yourself");
    });
    it("while a role is in use, the supervisor's own asker is told so before any wait runs out, and NOTHING IS SIGNED, whatever the plugin was told; the dock's words are the page's", async () => {
        const d = dock({ acting: "Larimer LLC" });
        const { before, said, timers } = await supervisorAsks(d, d.own, STORE, false);
        expect(before).toEqual({ role: true, answered: true, ok: false, words: notAsYourself("Larimer LLC") });
        expect(said).toEqual(before);
        expect(timers).toEqual([expect.objectContaining({ ms: ROLE_ASK_MS, stopped: true }), expect.objectContaining({ ms: ROLE_DONE_MS, stopped: true })]);
        // (By the frame's own reading of the answer: for a plugin that was told the role, the page's call ends in the dock's words; for one told none it fails too. Nothing is signed, and no wait runs.)
        const role = dock({ acting: "Larimer LLC" });
        expect(await supervisorSends(role, role.own, STORE, "larimerllc")).toEqual({ signed: 0, ended: { failed: notAsYourself("Larimer LLC") }, waited: [] });
        const none = dock({ acting: "Larimer LLC" });
        const untold = await supervisorSends(none, none.own, STORE);
        expect([untold.signed, "failed" in (untold.ended ?? {}), untold.waited]).toEqual([0, true, []]);
    });
    it("IN NO STATE is the dock's own frame left without an answer for an app that has no frame; and the person's key signs only where nothing is held and no role is in use", async () => {
        for (const held of [null, HELD_CONFIRMING, sendHold("alice", [], true, "Team")]) {
            for (const acting of [null, "Team"]) {
                const d = dock({ held, acting });
                const { before, timers } = await supervisorAsks(d, d.own, STORE, false);
                expect(before?.answered).toBe(true);
                expect(timers.every((timer) => timer.stopped)).toBe(true);
                // (By the frame's own reading of the answer, for a plugin that was told no role.)
                const again = dock({ held, acting });
                expect((await supervisorSends(again, again.own, STORE)).signed).toBe(held === null && acting === null ? 1 : 0);
            }
        }
    });
    it("A WINDOW THAT IS NEITHER THE DOCK'S OWN FRAME NOR THE FRAME UNDER THE NAMED APP'S SLOT IS REFUSED IN WORDS, at once, whatever is held or in use: it is not left without an answer", () => {
        for (const state of [{}, { held: HELD_CONFIRMING }, { acting: "Team" }]) {
            const d = dock(state);
            // (A frame of the supervisor's origin inside another app's page, or anywhere else under the dock.)
            for (const from of [d.ofShown, d.stray]) {
                submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: from }, d.at);
                expect(from.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: "Nothing was sent: this page was not opened by Home" }, origin: SUPERVISOR }]);
            }
        }
    });
    it("such a window's send: the supervisor's frame signs NOTHING and waits for nothing, whatever the plugin was told; where it was told a role the page's call ends in the dock's words", async () => {
        for (const state of [{}, { held: HELD_CONFIRMING }, { acting: "Team" }]) {
            const none = dock(state);
            const untold = await supervisorSends(none, none.stray, STORE);
            expect([untold.signed, "failed" in (untold.ended ?? {}), untold.waited]).toEqual([0, true, []]);
            const role = dock(state);
            expect(await supervisorSends(role, role.stray, STORE, "team")).toEqual({ signed: 0, ended: { failed: NOT_OPENED_HERE }, waited: [] });
        }
    });
    it("A QUESTION THAT NAMES NO APP is answered nothing, whatever is held or in use: there is nothing to answer to", () => {
        for (const state of [{}, { held: HELD_CONFIRMING }, { acting: "Team" }]) {
            const d = dock(state);
            for (const app of [undefined, 7, "", "Not An App", { app: STORE }]) expect(submitAsked({ data: asks(app), origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
            expect(d.own.posted).toEqual([]);
        }
    });
    it("NO ANSWER NEVER MEANS SIGN: where the dock answers nothing, the supervisor's frame waits its one wait, signs NOTHING, whatever the plugin was told, and the page's call fails with its one sentence", async () => {
        for (const told of [undefined, "team"]) {
            const d = dock();
            expect(await supervisorSends(d, d.own, "Not An App", told)).toEqual({ signed: 0, ended: { failed: NO_ANSWER }, waited: [ROLE_ASK_MS] });
        }
    });
});

describe("the supervisor's frame asks whether a role is in use: who is heard", () => {
    it("a message that is not from the supervisor's own origin gets nothing, whoever's frame its window is", () => {
        const d = dock();
        for (const origin of ["https://chat.example.test", "https://supervisor.example.test.evil.test", "http://supervisor.example.test", "null", ""]) {
            for (const from of [d.own, d.ofShown]) {
                for (const app of [STORE, SHOWN]) expect(submitAsked({ data: asks(app), origin, source: from }, d.at)).toBeUndefined();
                expect(from.posted).toEqual([]);
            }
        }
    });
    it("a message with no window to answer, another message, or a question without its number gets nothing", () => {
        const d = dock();
        expect(submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: null }, d.at)).toBeUndefined();
        for (const data of [null, undefined, "ROLES_SUBMIT", { type: "ROLES_ASK", id: "q1", app: STORE }, { type: ROLES_SUBMIT_REPLY, id: "q1", app: STORE }, asks(STORE, { id: 1 }), asks(STORE, { id: undefined })]) {
            expect(submitAsked({ data, origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
        }
        expect(d.own.posted).toEqual([]);
    });
    it("for an app that has a frame, a window that is neither the dock's own frame nor a frame of that app's slot is refused in the same words, and its question is not handed on to the stack", () => {
        const d = dock({ acting: "Team" });
        expect(submitAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: d.stray }, d.at)).toBeUndefined();
        expect(d.stray.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: NOT_OPENED_HERE }, origin: SUPERVISOR }]);
    });
});

describe("the supervisor's frame asks whether a role is in use: the frame of a page the dock put up in its own window (a layer's page, an approval's)", () => {
    it("NO ROLE IN USE: answered no role at once, as the frame of a slot's page is, though its app has no frame under the dock; the person's key signs with no wait", async () => {
        const d = dock();
        expect(submitAsked({ data: asks(PUT_UP), origin: SUPERVISOR, source: d.ofPutUp }, d.at)).toBeUndefined();
        expect(d.ofPutUp.posted).toEqual([NO_ROLE]);
        const sends = dock();
        expect(await supervisorSends(sends, sends.ofPutUp, PUT_UP)).toEqual({ signed: 1, ended: APPLIED, waited: [] });
    });
    it("a send that is held is refused in the hold's words, a role in use or not", () => {
        for (const acting of [null, "Team"]) {
            const d = dock({ held: HELD_CONFIRMING, acting });
            expect(submitAsked({ data: asks(PUT_UP), origin: SUPERVISOR, source: d.ofPutUp }, d.at)).toBeUndefined();
            expect(d.ofPutUp.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: HELD_CONFIRMING }, origin: SUPERVISOR }]);
        }
    });
    it("A ROLE IN USE: the question is handed on to the stack as it came, with the way to answer it, as a slot's page's is: it is not refused as the dock's own page's send for an app without a frame is", () => {
        const d = dock({ acting: "Team" });
        const asked = asks(PUT_UP);
        const went = submitAsked({ data: asked, origin: SUPERVISOR, source: d.ofPutUp }, d.at);
        expect(d.ofPutUp.posted).toEqual([]);
        expect(went).toMatchObject({ id: "q1", app: PUT_UP, user: "alice", actions: asked.actions });
        went?.back({ role: false });
        expect(d.ofPutUp.posted).toEqual([NO_ROLE]);
    });
    it("FOR ITS OWN APP ONLY: asking for another app it is refused, and so is any other window that names the app whose page is up; nothing is handed on", () => {
        for (const state of [{}, { acting: "Team" }]) {
            const d = dock(state);
            for (const [from, app] of [
                [d.ofPutUp, SHOWN],
                [d.ofPutUp, STORE],
                [d.stray, PUT_UP],
                [d.ofShown, PUT_UP],
            ] as const) {
                from.posted.length = 0;
                expect(submitAsked({ data: asks(app), origin: SUPERVISOR, source: from }, d.at)).toBeUndefined();
                expect(from.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: NOT_OPENED_HERE }, origin: SUPERVISOR }]);
            }
        }
    });
    it("the dock's own frame, asking for the app whose page is up and which has no frame, is still refused while a role is in use: that is the dock's own page's send", () => {
        const d = dock({ acting: "Team" });
        expect(submitAsked({ data: asks(PUT_UP), origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
        expect(d.own.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: notAsYourself("Team") }, origin: SUPERVISOR }]);
    });
});

describe("the supervisor's frame asks whether a role is in use: an app that has a frame is answered as before", () => {
    it("no role in use: no role, to whichever of its two askers asked", () => {
        for (const which of ["own", "ofShown"] as const) {
            const d = dock();
            expect(submitAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: d[which] }, d.at)).toBeUndefined();
            expect(d[which].posted).toEqual([NO_ROLE]);
        }
    });
    it("a send that is held is refused in the hold's words, before the stack is asked", () => {
        for (const acting of [null, "Team"]) {
            const d = dock({ held: HELD_CONFIRMING, acting });
            expect(submitAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: d.ofShown }, d.at)).toBeUndefined();
            expect(d.ofShown.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: HELD_CONFIRMING }, origin: SUPERVISOR }]);
        }
    });
    it("a role in use: nothing is answered yet, and the question is handed on as it came, with the way to answer it", () => {
        const d = dock({ acting: "Team" });
        const asked = asks(SHOWN, { as: "team" });
        const went = submitAsked({ data: asked, origin: SUPERVISOR, source: d.own }, d.at);
        expect(d.own.posted).toEqual([]);
        expect(went).toMatchObject({ id: "q1", app: SHOWN, user: "alice", as: "team", actions: asked.actions });
        went?.back({ role: true });
        expect(d.own.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true }, origin: SUPERVISOR }]);
    });
});
