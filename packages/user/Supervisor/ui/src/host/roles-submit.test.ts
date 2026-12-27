import { describe, expect, it } from "vitest";

import { PROPOSED, callAnswer, ROLES_ASK, ROLES_ASK_REPLY, ROLES_SUBMIT, ROLES_SUBMIT_REPLY, ROLE_ASK_MS, type RoleDoors, handToDock, roleOfAnswer, roleOfPage, roleForCall, ROLE_KNOWN, STILL_CONFIRMING, type RoleOfPage, submitInRole, whyNotHanded } from "./roles-submit";

const doors = () => {
    const posted: any[] = [];
    let heard: ((data: unknown) => void) | undefined;
    const timers: { then: () => void; ms: number; live: boolean }[] = [];
    const d: RoleDoors = {
        post: (m) => void posted.push(m),
        hear: (h) => ((heard = h), () => (heard = undefined)),
        timer: (then, ms) => {
            const t = { then, ms, live: true };
            timers.push(t);
            return () => (t.live = false);
        },
    };
    return { d, posted, say: (m: object) => heard?.(m), timers, listening: () => heard !== undefined };
};
const ACTIONS = [{ service: "tokens", method: "credit", data: new Uint8Array([1, 255]) }];

describe("a client plugin's transaction while a role is in use", () => {
    it("asks the dock with the app, the person and the actions as hex", () => {
        const t = doors();
        void submitInRole(t.d, "wallet", "alice", ACTIONS);
        expect(t.posted).toHaveLength(1);
        expect(t.posted[0]).toMatchObject({ type: ROLES_SUBMIT, app: "wallet", user: "alice", actions: [{ service: "tokens", method: "credit", data: "01ff" }] });
    });
    it("no role: signed as before", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: false });
        expect(await p).toMatchObject({ role: false });
        expect(t.listening()).toBe(false);
    });
    it("no answer from the dock in time: said as NOT ANSWERED, never as 'no role' (under the dock nothing is then sent: `frameSubmit`), and the frame stops listening", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        expect(t.timers[0].ms).toBe(ROLE_ASK_MS);
        t.timers[0].then();
        expect(await p).toEqual({ role: false, answered: false });
        // (A dock that answers after the time is up is not heard: the question is over.)
        expect(t.listening()).toBe(false);
    });
    it("a role: waits for the end, and the dock's later 'no role' does not make this frame sign", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        const id = t.posted[0].id;
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true });
        expect(t.timers[0].live).toBe(false);
        // THE FAULT THIS HOLDS: a "no role" after the dock took the send would have it sent twice, once as the person.
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: false });
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true, done: true, ok: true, result: "proposed", words: "as larimerllc" });
        expect(await p).toMatchObject({ role: true, ok: true, result: "proposed", words: "as larimerllc" });
    });
    it("a role, refused: the words, and never 'no role'", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        const id = t.posted[0].id;
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true });
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true, done: true, ok: false, words: "It was not gone on with" });
        expect(await p).toMatchObject({ role: true, ok: false, words: "It was not gone on with" });
    });
    it("an answer to another asking is not heard", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        t.say({ type: ROLES_SUBMIT_REPLY, id: "other", role: true, done: true, ok: true, result: "sent" });
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: false });
        expect(await p).toMatchObject({ role: false });
    });
    it("a result that is not one of the two is a refusal", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: true, done: true, ok: true, result: "whatever" });
        expect(await p).toMatchObject({ role: true, ok: false });
    });
    it("evidence, joined transactions and the terminal page are not handed over", () => {
        expect(whyNotHanded({})).toBeUndefined();
        expect(whyNotHanded({ evidence: [{}] })).toMatch(/evidence/);
        expect(whyNotHanded({ joined: [{}] })).toMatch(/joined/);
        expect(whyNotHanded({ terminal: true })).toMatch(/terminal/);
    });
});

describe("a legacy page's call while a role is in use: the decision", () => {
    it("the dock's answer is read strictly: role with the account told, none, and anything else unknown", () => {
        expect(roleOfAnswer({ role: "role", as: "larimerllc" })).toEqual({ role: "role", as: "larimerllc" });
        expect(roleOfAnswer({ role: "none" })).toEqual({ role: "none" });
        // THE FAULT THIS HOLDS: an answer that is not one of the words taken as "no role", and the call signed as the person.
        expect(roleOfAnswer({ role: true })).toEqual({ role: "unknown" });
        expect(roleOfAnswer({})).toEqual({ role: "unknown" });
        expect(roleOfAnswer({ role: "role", as: "Not A Name" })).toEqual({ role: "role", as: undefined });
    });
    it("asks the dock for the page's app and takes its answer", async () => {
        const t = doors();
        const p = roleOfPage("union-vote", t.d);
        expect(t.posted[0]).toMatchObject({ type: ROLES_ASK, app: "union-vote" });
        t.say({ type: ROLES_ASK_REPLY, id: t.posted[0].id, role: "role", as: "larimerllc" });
        expect(await p).toEqual({ role: "role", as: "larimerllc" });
    });
    it("no answer from the dock in time: said as SILENT, never as 'none' (the call's transaction is then neither signed nor pushed: supervisor.ts `entry`), and the frame stops listening", async () => {
        // THE FAULT THIS HOLDS (#2935): a dock that says nothing taken for "no role", and the call signed as the person.
        const t = doors();
        const p = roleOfPage("union-vote", t.d);
        expect(t.timers[0].ms).toBe(ROLE_ASK_MS);
        t.timers[0].then();
        expect(await p).toEqual({ role: "silent" });
        expect(t.listening()).toBe(false);
    });
    it("what the plugins added goes to the dock as the account told, and nothing added is no send", async () => {
        const t = doors();
        const p = handToDock("union-vote", [{ service: "union-vote", method: "vote", data: "0a01" }], "larimerllc", t.d);
        expect(t.posted[0]).toMatchObject({ type: ROLES_SUBMIT, app: "union-vote", as: "larimerllc", actions: [{ service: "union-vote", method: "vote", data: "0a01" }] });
        expect(t.posted[0].user).toBeUndefined();
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: true });
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: true, done: true, ok: true, result: "proposed", words: "Proposed for Larimer LLC - waiting for approval" });
        // WHAT BECAME A PROPOSAL IS NOT DONE: the page's call fails with the kind "proposed".
        expect(await p).toEqual({ sent: false, message: "proposed: Proposed for Larimer LLC - waiting for approval" });
        expect(await handToDock("union-vote", [], "larimerllc", t.d)).toMatchObject({ sent: false });
    });
    it("a dock that then says there is no role: nothing was sent, in words", async () => {
        const t = doors();
        const p = handToDock("union-vote", [{ service: "union-vote", method: "vote", data: "0a01" }], "larimerllc", t.d);
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: false });
        expect(await p).toMatchObject({ sent: false });
    });
    it("a send that became a proposal is never answered to the page as done", () => {
        // THE FAULT THIS HOLDS: "Saved" / "You voted yes" on a page whose send only became a proposal.
        const proposed = callAnswer({ role: true, answered: true, ok: true, result: "proposed", words: "Proposed for Larimer LLC - waiting for approval" });
        expect(proposed).toEqual({ sent: false, message: `${PROPOSED}: Proposed for Larimer LLC - waiting for approval` });
        expect(PROPOSED).toBe("proposed");
        // Really sent (the account's own keys signed what was asked): the call's own answer.
        expect(callAnswer({ role: true, answered: true, ok: true, result: "sent", words: "" })).toEqual({ sent: true });
        // Refused, or no role after all: not sent, in the dock's words, and not of the kind "proposed".
        expect(callAnswer({ role: true, answered: true, ok: false, words: "It was not sent as Larimer LLC" })).toEqual({ sent: false, message: "It was not sent as Larimer LLC" });
        expect(callAnswer({ role: false, answered: true })).toMatchObject({ sent: false });
        expect(callAnswer(undefined)).toMatchObject({ sent: false });
    });
});

describe("the role a page's call runs in, once the dock knows it (roleForCall)", () => {
    /** A dock that answers what is listed, one after another (the last again after that), and timers that run at once and are counted. */
    const dock = (answers: RoleOfPage[]) => {
        const waits: number[] = [];
        let asked = 0;
        const doors = { post: () => undefined, hear: () => () => undefined, timer: (then: () => void, ms: number) => (waits.push(ms), queueMicrotask(then), () => undefined) } as RoleDoors;
        const ask = async () => answers[Math.min(asked++, answers.length - 1)];
        return { doors, ask, waits, asked: () => asked };
    };
    it("A DOCK THAT IS CONFIRMING IS ASKED AGAIN, and the call then runs in what it says: a page that reads at the moment of the event is not refused", async () => {
        const d = dock([{ role: "unknown" }, { role: "unknown" }, { role: "role", as: "larimerllc" }]);
        const refused: string[] = [];
        expect(await roleForCall("union-vote", (w) => refused.push(w), d.doors, d.ask)).toEqual({ role: "role", as: "larimerllc" });
        expect(d.asked()).toBe(3);
        expect(d.waits).toEqual([ROLE_KNOWN.ms, ROLE_KNOWN.ms]);
        expect(refused).toEqual([]);
    });
    it("one that knows at once is asked once, with no wait", async () => {
        const d = dock([{ role: "none" }]);
        expect(await roleForCall("union-vote", () => undefined, d.doors, d.ask)).toEqual({ role: "none" });
        expect([d.asked(), d.waits.length]).toEqual([1, 0]);
    });
    it("a dock that did not answer is not asked again: the call runs as 'silent' at once, and is not refused", async () => {
        const d = dock([{ role: "silent" }]);
        const refused: string[] = [];
        expect(await roleForCall("union-vote", (w) => refused.push(w), d.doors, d.ask)).toEqual({ role: "silent" });
        expect([d.asked(), d.waits.length, refused.length]).toEqual([1, 0, 0]);
    });
    it("BOUNDED, AND THE REFUSAL IS SAID TO THE CALLER: a dock that never knows is asked a set number of times, then the call is refused in words, once, and nothing runs", async () => {
        const d = dock([{ role: "unknown" }]);
        const refused: string[] = [];
        expect(await roleForCall("union-vote", (w) => refused.push(w), d.doors, d.ask)).toBeUndefined();
        expect(d.asked()).toBe(1 + ROLE_KNOWN.tries);
        expect(refused).toEqual([STILL_CONFIRMING]);
    });
});

// NAMES, BY THE TREE'S SHARED RULE (gofractally/psibase#2845): the account a page acts as is an account, and its name
// may begin with a digit. One name that reads back from its number, one that is hashed, one of the longest.
describe("the account a legacy page acts as, by the tree's shared rule (#2845)", () => {
    const names = ["4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx"];
    it("a page used as an account whose name begins with a digit was told nobody (its plugins: \"who you act as is not known to this page\"): the dock's answer names the account", async () => {
        for (const as of names) {
            expect(roleOfAnswer({ role: "role", as }), as).toEqual({ role: "role", as });
            const t = doors();
            const p = roleOfPage("union-vote", t.d);
            t.say({ type: ROLES_ASK_REPLY, id: t.posted[0].id, role: "role", as });
            expect(await p, as).toEqual({ role: "role", as });
        }
    });
    it("what is no account's name was taken for the account acted as: a hyphen at its end, two together; more than 24 characters, none, or what is not text is nobody", () => {
        for (const as of ["larimer-", "larimer--llc", "a".repeat(25), "", 7, null]) expect(roleOfAnswer({ role: "role", as }), String(as)).toEqual({ role: "role", as: undefined });
    });
});
