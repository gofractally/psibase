import { describe, expect, it } from "vitest";

// (THE OTHER SIDE, as it is in the tree: the supervisor's frame's own asker, and its rule for where a transaction
// goes. What Home answers is fed to them, so that what an answer leads to is run and not read.)
import { whereItGoes } from "../../../Supervisor/ui/src/host/acting";
import { ROLE_ASK_MS, type RoleDoors, type RoleSubmitted, submitInRole } from "../../../Supervisor/ui/src/host/roles-submit";
import { HELD_CONFIRMING, sendHold } from "./roles-core";
import { ROLES_SUBMIT, ROLES_SUBMIT_REPLY, type SubmitAt, submitAsked } from "./submit-asked";

const SUPERVISOR = "https://supervisor.example.test";
const STORE = "appstore";
const SHOWN = "chat";

/** A window that can be answered: what was posted to it, and at which origin. */
const windowOf = (parent: unknown) => {
    const posted: { message: unknown; origin: string }[] = [];
    return { parent, posted, postMessage: (message: unknown, origin: string) => void posted.push({ message, origin }) };
};

/** The dock: its page, one app that has a frame under it (`SHOWN`), and who asks. */
const dock = (state: { held?: string | null; inRole?: boolean } = {}) => {
    const page = { name: "the dock's page" };
    const slot = { name: "the slot of the app that is shown" };
    const at: SubmitAt = {
        supervisor: () => SUPERVISOR,
        page,
        isApp: (name): name is string => typeof name === "string" && /^[a-z][a-z0-9-]*$/.test(name),
        slotOf: (app) => (app === SHOWN ? slot : undefined),
        held: () => state.held ?? null,
        inRole: () => state.inRole ?? false,
    };
    return {
        at,
        /** The dock's one supervisor frame: a frame of its page. */
        own: windowOf(page),
        /** The supervisor's frame of the page of the app that is shown: a frame of that app's slot. */
        ofShown: windowOf(slot),
        /** A window whose parent is neither. */
        stray: windowOf({ name: "another window" }),
    };
};
const asks = (app: unknown, more: object = {}) => ({ type: ROLES_SUBMIT, id: "q1", app, user: "alice", actions: [{ service: STORE, method: "add", data: "01" }], ...more });
const NO_ROLE = { message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: false }, origin: SUPERVISOR };

/**
 * THE SUPERVISOR'S FRAME'S OWN ASKER (its `submitInRole`), with the dock played by Home's listener: what it posts is
 * heard by `submitAsked` as from `from`, and what Home posts back is heard by it. `timers`: each wait it set, with
 * whether it was stopped; `run` lets one run out.
 */
const supervisorAsks = async (d: ReturnType<typeof dock>, from: ReturnType<typeof windowOf>, app: string, runOut: boolean) => {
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
    let said: RoleSubmitted | undefined;
    void submitInRole(doors, app, "alice", [{ service: app, method: "add", data: Uint8Array.of(1) }]).then((answer) => (said = answer));
    await Promise.resolve();
    const before = said;
    if (runOut) for (const timer of timers) if (!timer.stopped) timer.then();
    await Promise.resolve();
    return { before, said, timers };
};
/** What the frame makes of the dock's word (Supervisor ui/src/host-entry.ts, `submit`: `answered ? role : undefined`). */
const dockSays = (said: RoleSubmitted | undefined) => (said?.answered ? said.role : undefined);

describe("the supervisor's frame asks whether a role is in use: an app that has no frame under the dock", () => {
    it("is answered at once, by the dock's own frame's asking: no role", () => {
        const d = dock();
        const went = submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: d.own }, d.at);
        // (Answered inside the call that heard it, to the window that asked, at the supervisor's origin; and there is nothing left for the stack to answer.)
        expect(d.own.posted).toEqual([NO_ROLE]);
        expect(went).toBeUndefined();
    });
    it("the supervisor's own asker hears it before its wait is over, and the transaction goes where it goes when nobody answers", async () => {
        const d = dock();
        const { before, said, timers } = await supervisorAsks(d, d.own, STORE, false);
        expect(before).toEqual({ role: false, answered: true });
        expect(said).toEqual(before);
        // (Its one wait, three seconds, was stopped and never ran out.)
        expect(timers).toEqual([expect.objectContaining({ ms: ROLE_ASK_MS, stopped: true })]);
        expect(ROLE_ASK_MS).toBe(3000);
        // WHERE IT GOES: for a plugin that was told no role, signed as the person; for one that was told a role,
        // nowhere. Both as with no answer at all.
        expect(whereItGoes(false, dockSays(said))).toBe("sign");
        expect(whereItGoes(true, dockSays(said))).toBe("nothing");
        for (const told of [false, true]) expect(whereItGoes(told, dockSays(said))).toBe(whereItGoes(told, undefined));
    });
    it("while a role is in use it is answered nothing, as before: the frame waits its three seconds and concludes by itself", async () => {
        const d = dock({ inRole: true });
        expect(submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
        expect(d.own.posted).toEqual([]);
        const waited = await supervisorAsks(d, d.own, STORE, true);
        expect(waited.before).toBeUndefined();
        expect(waited.said).toEqual({ role: false, answered: false });
    });
    it("while a send is held it is answered nothing, as before; and the frame then signs as the person what a plugin made with no role told", async () => {
        // (Both things that hold a send, by the dock's own rule: a stack the frame has not confirmed, and a role that was left with its notice not acknowledged.)
        for (const held of [sendHold("alice", ["team"], false, null), sendHold("alice", [], true, "Team")]) {
            expect(held).not.toBeNull();
            const d = dock({ held, inRole: held === HELD_CONFIRMING });
            expect(submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
            expect(d.own.posted).toEqual([]);
            const waited = await supervisorAsks(d, d.own, STORE, true);
            expect(waited.before).toBeUndefined();
            expect(waited.said).toEqual({ role: false, answered: false });
            expect(whereItGoes(false, dockSays(waited.said))).toBe("sign");
        }
    });
    it("is answered nothing where the window that asks is not the dock's own frame, or the app named is none", () => {
        const d = dock();
        // (A frame of the supervisor's origin inside an app's page, or anywhere else, has no app without a frame to ask for.)
        for (const from of [d.ofShown, d.stray]) {
            expect(submitAsked({ data: asks(STORE), origin: SUPERVISOR, source: from }, d.at)).toBeUndefined();
            expect(from.posted).toEqual([]);
        }
        for (const app of [undefined, 7, "", "Not An App", { app: STORE }]) expect(submitAsked({ data: asks(app), origin: SUPERVISOR, source: d.own }, d.at)).toBeUndefined();
        expect(d.own.posted).toEqual([]);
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
    it("for an app that has a frame, a window that is neither the dock's own frame nor a frame of that app's slot gets nothing", () => {
        const d = dock({ inRole: true });
        expect(submitAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: d.stray }, d.at)).toBeUndefined();
        expect(d.stray.posted).toEqual([]);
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
        for (const inRole of [false, true]) {
            const d = dock({ held: HELD_CONFIRMING, inRole });
            expect(submitAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: d.ofShown }, d.at)).toBeUndefined();
            expect(d.ofShown.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true, done: true, ok: false, words: HELD_CONFIRMING }, origin: SUPERVISOR }]);
        }
    });
    it("a role in use: nothing is answered yet, and the question is handed on as it came, with the way to answer it", () => {
        const d = dock({ inRole: true });
        const asked = asks(SHOWN, { as: "team" });
        const went = submitAsked({ data: asked, origin: SUPERVISOR, source: d.own }, d.at);
        expect(d.own.posted).toEqual([]);
        expect(went).toMatchObject({ id: "q1", app: SHOWN, user: "alice", as: "team", actions: asked.actions });
        went?.back({ role: true });
        expect(d.own.posted).toEqual([{ message: { type: ROLES_SUBMIT_REPLY, id: "q1", role: true }, origin: SUPERVISOR }]);
    });
});
