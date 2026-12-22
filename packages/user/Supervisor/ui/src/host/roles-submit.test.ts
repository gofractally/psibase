import { describe, expect, it } from "vitest";

import { PROPOSED, askedFor, callAnswer, ROLES_ASK, ROLES_ASK_REPLY, ROLES_SUBMIT, ROLES_SUBMIT_REPLY, ROLE_ASK_MS, type RoleDoors, handToDock, roleOfAnswer, roleOfPage, roleForCall, ROLE_KNOWN, STILL_CONFIRMING, type RoleOfPage, roleOfCall, sendOrHand, submitInRole, whyNotHanded } from "./roles-submit";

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
    it("no answer from the dock in time: the asker says so, and does not say that the dock answered \"no role\"", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        expect(t.timers[0].ms).toBe(ROLE_ASK_MS);
        t.timers[0].then();
        expect(await p).toEqual({ role: false, answered: false });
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

/** The broker's fuel action, first in what a plugin submits: the person's own send pays for itself, so it is not handed over. */
const FUEL = { service: "vserver", method: "refill", data: new Uint8Array([9]) };
/** What the key store answers a transaction it signed and sent. */
const APPLIED = { block: 7, floor: 7 };
/** The page's call is answered when the frame's reader has ended: a turn of the timers lets every step before that run. */
const turn = () => new Promise<void>((go) => setTimeout(go, 0));
/**
 * A PAGE'S SEND, READ BY THE FRAME'S OWN READER (`sendOrHand`) with the test's dock: how many times the person's key
 * signed, and how the page's call ended (undefined: it has not ended).
 */
const send = (t: ReturnType<typeof doors> | undefined, told?: string | null, more: { evidence?: unknown[] } = {}) => {
    const call: { signed: number; ended?: { block: number; floor: number } | { failed: string } } = { signed: 0 };
    void sendOrHand(t && { app: "wallet", doors: t.d }, told, "alice", { actions: [FUEL, ...ACTIONS], fuel: 1, ...more }, async () => (++call.signed, APPLIED)).then(
        (applied) => (call.ended = applied),
        (e: Error) => (call.ended = { failed: e.message }),
    );
    return call;
};
const reply = (t: ReturnType<typeof doors>, more: object) => t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, ...more });

describe("a client plugin's transaction, as the frame reads the dock's answer: NO ANSWER NEVER MEANS SIGN", () => {
    it("NO ANSWER FROM THE DOCK IN ITS WAIT: NOTHING IS SIGNED, whatever the plugin was told, and the page's call fails with the one sentence under a kind of its own", async () => {
        for (const told of [undefined, "larimerllc"]) {
            const t = doors();
            const call = send(t, told);
            await turn();
            // (It waits: nothing is signed and nothing is answered while the dock may still say.)
            expect([call.signed, call.ended]).toEqual([0, undefined]);
            t.timers[0].then();
            await turn();
            // THE FAULT THIS HOLDS: a dock that says nothing taken for "no role", and the person's key signing.
            expect(call.signed).toBe(0);
            expect(call.ended).toEqual({ failed: "no-answer: Home did not say who you are acting as: nothing was sent" });
        }
    });
    it("ONE QUESTION AND ONE WAIT, for the one send: nothing is asked again, and no second wait is set when the first runs out", async () => {
        const t = doors();
        send(t);
        await turn();
        t.timers[0].then();
        await turn();
        expect(t.posted).toHaveLength(1);
        expect(t.timers.map((timer) => timer.ms)).toEqual([ROLE_ASK_MS]);
        expect(ROLE_ASK_MS).toBe(3000);
    });
    it.each([
        ["no role", { role: false }],
        ["a role, and it takes the send", { role: true }],
        ["a role, and the send went out", { role: true, done: true, ok: true, result: "sent" }],
    ])("A LATE ANSWER, after the wait ran out, CHANGES NOTHING (%s): nothing is signed then either, the page's call stays as it ended, and no new wait begins", async (_what, late) => {
        const t = doors();
        const call = send(t);
        await turn();
        const id = t.posted[0].id;
        t.timers[0].then();
        await turn();
        t.say({ type: ROLES_SUBMIT_REPLY, id, ...late });
        await turn();
        expect(call.signed).toBe(0);
        expect(call.ended).toEqual({ failed: "no-answer: Home did not say who you are acting as: nothing was sent" });
        // (The late word starts nothing: no wait for the end of an unwinding nobody is waiting for.)
        expect(t.timers).toHaveLength(1);
    });
    it("the dock answers \"no role\": signed once with the person's key, as ever, and the page's call is the key store's own answer", async () => {
        const t = doors();
        const call = send(t);
        await turn();
        reply(t, { role: false });
        await turn();
        expect(call.signed).toBe(1);
        expect(call.ended).toEqual(APPLIED);
        // (Its one wait was stopped by the answer.)
        expect(t.timers.map((timer) => timer.live)).toEqual([false]);
    });
    it("NOBODY IS ASKED where no dock stands above the page: signed at once, as ever. That is not \"no answer\"", async () => {
        const call = send(undefined);
        await turn();
        expect(call.signed).toBe(1);
        expect(call.ended).toEqual(APPLIED);
        // (The auth service of an account on the stack acts for the person: nobody is asked, and it is signed.)
        const own = send(undefined, null);
        await turn();
        expect([own.signed, own.ended]).toEqual([1, APPLIED]);
        // (What a plugin made as a role is never signed with the person's key, asked or not.)
        const asRole = send(undefined, "larimerllc");
        await turn();
        expect(asRole.signed).toBe(0);
        expect(asRole.ended).toEqual({ failed: "Nothing was sent: this was made for an account you act as, and the dock did not take it" });
    });
    it("a role in use, and the plugin was told it: the dock is handed the app's own actions as that account, nothing is signed here, and the call ends as the dock's send did", async () => {
        const t = doors();
        const call = send(t, "larimerllc");
        await turn();
        // (Without the fuel action: the dock's own send pays for itself.)
        expect(t.posted[0]).toMatchObject({ type: ROLES_SUBMIT, app: "wallet", user: "alice", as: "larimerllc", actions: [{ service: "tokens", method: "credit", data: "01ff" }] });
        reply(t, { role: true });
        reply(t, { role: true, done: true, ok: true, result: "sent", words: "as Larimer LLC" });
        await turn();
        expect(call.signed).toBe(0);
        // (No block of this frame's: what went out is the dock's own send.)
        expect(call.ended).toEqual({ block: 0, floor: 0 });
        // What became a proposal is not done; what the dock refused is not sent, in the dock's words.
        for (const [said, failed] of [
            [{ ok: true, result: "proposed", words: "Proposed for Larimer LLC" }, "proposed: Proposed for Larimer LLC"],
            [{ ok: false, words: "It was not gone on with" }, "It was not gone on with"],
        ] as const) {
            const again = doors();
            const other = send(again, "larimerllc");
            await turn();
            reply(again, { role: true, done: true, ...said });
            await turn();
            expect([other.signed, other.ended]).toEqual([0, { failed }]);
        }
    });
    it("the plugin and the dock disagree: NOTHING is signed, and nothing of the plugin's is handed over where it was told no role", async () => {
        // (A page from before the role was entered: its plugin named the person; the dock would send it as the role.)
        const t = doors();
        const call = send(t);
        await turn();
        expect(t.posted[0].actions).toEqual([]);
        expect(t.posted[0].as).toBeUndefined();
        reply(t, { role: true, done: true, ok: false, words: "the send could not be read" });
        await turn();
        expect([call.signed, call.ended]).toEqual([0, { failed: "Nothing was sent: you are acting as another account now. Load the page again" }]);
        // (The plugin was told a role, and the dock says none is in use.)
        const left = doors();
        const other = send(left, "larimerllc");
        await turn();
        reply(left, { role: false });
        await turn();
        expect([other.signed, other.ended]).toEqual([0, { failed: "Nothing was sent: this was made for an account you act as, and the dock did not take it" }]);
    });
    it("what cannot be sent in a role (evidence attached) is handed to nobody: in a role nothing is sent, and it says why; with no role it is signed as ever", async () => {
        const t = doors();
        const call = send(t, "larimerllc", { evidence: [{}] });
        await turn();
        expect(t.posted[0].actions).toEqual([]);
        reply(t, { role: true, done: true, ok: false, words: "the send could not be read" });
        await turn();
        expect([call.signed, call.ended]).toEqual([0, { failed: "Nothing was sent: a transaction with evidence attached cannot be sent in a role" }]);
        const none = doors();
        const own = send(none, undefined, { evidence: [{}] });
        await turn();
        reply(none, { role: false });
        await turn();
        expect([own.signed, own.ended]).toEqual([1, APPLIED]);
    });
});

describe("who the dock is asked for before a send, by where the frame stands (askedFor)", () => {
    /** A page of the wallet at its own address: it is the top window, and its frame's parent. */
    const own = { from: "wallet", view: undefined, terminal: false, told: undefined, atTop: true, underDock: false };
    /** The dock's one frame, for a channel the dock carries as the wallet's view. */
    const carried = { from: "home", view: "wallet", terminal: false, told: undefined, atTop: true, underDock: false };
    it("A PAGE THAT IS NOT UNDER A DOCK ASKS NOBODY: at its own address, or framed by a page that is not the dock", () => {
        // THE FAULT THIS HOLDS: a page at its own address held to an answer nobody is there to give: nothing could ever be sent from it.
        expect(askedFor(own)).toBeUndefined();
        expect(askedFor({ ...own, atTop: false })).toBeUndefined();
        // (An origin that is no app's of this network is asked for under no dock either.)
        expect(askedFor({ ...own, from: undefined, atTop: false, underDock: true })).toBeUndefined();
    });
    it("the frame of an app's page under the dock asks for the page's app", () => {
        expect(askedFor({ ...own, atTop: false, underDock: true })).toEqual({ app: "wallet", carried: false });
    });
    it("the dock's one frame asks for the app whose view the channel is, whether its plugin was told a role or not", () => {
        expect(askedFor(carried)).toEqual({ app: "wallet", carried: true });
        expect(askedFor({ ...carried, told: "larimerllc" })).toEqual({ app: "wallet", carried: true });
        // (Only where the dock's page is this frame's parent at the top.)
        expect(askedFor({ ...carried, atTop: false })).toBeUndefined();
    });
    it("the dock's own send, the terminal page, and the auth service of an account on the stack ask nobody", () => {
        expect(askedFor({ ...carried, view: undefined })).toBeUndefined();
        expect(askedFor({ ...carried, view: "home" })).toBeUndefined();
        expect(askedFor({ ...carried, terminal: true })).toBeUndefined();
        // (`told` null: it acts for the person; carried by the dock, or in its own page's frame under the dock.)
        expect(askedFor({ ...carried, view: "auth-multi", told: null })).toBeUndefined();
        expect(askedFor({ ...own, from: "auth-multi", told: null, atTop: false, underDock: true })).toBeUndefined();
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
        expect(await p).toEqual({ sent: false, message: "Nothing was sent: the dock did not take it for the account you act as" });
    });
    it("NO ANSWER FROM THE DOCK to what a legacy call's plugins added: the page's call fails with the same sentence, under the same kind, as a client plugin's send", async () => {
        const t = doors();
        const p = handToDock("union-vote", [{ service: "union-vote", method: "vote", data: "0a01" }], "larimerllc", t.d);
        t.timers[0].then();
        expect(await p).toEqual({ sent: false, message: "no-answer: Home did not say who you are acting as: nothing was sent" });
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
    it("BOUNDED, AND THE REFUSAL IS SAID TO THE CALLER: a dock that never knows is asked a set number of times, then the call is refused in words, once, and nothing runs", async () => {
        const d = dock([{ role: "unknown" }]);
        const refused: string[] = [];
        expect(await roleForCall("union-vote", (w) => refused.push(w), d.doors, d.ask)).toBeUndefined();
        expect(d.asked()).toBe(1 + ROLE_KNOWN.tries);
        expect(refused).toEqual([STILL_CONFIRMING]);
    });
});

describe("a legacy page's call, as its frame reads the dock's answer: NO ANSWER NEVER MEANS \"NO ROLE\"", () => {
    /** A page's call (`roleOfCall`), with the test's dock: what it runs in (`ended` and no role: it does not run), and what it was refused with. */
    const call = (t: ReturnType<typeof doors>, at: { app: string | undefined; under: boolean } = { app: "union-vote", under: true }) => {
        const c: { ended: boolean; role?: RoleOfPage; refused: string[] } = { ended: false, refused: [] };
        void roleOfCall(at.app, at.under, (words) => void c.refused.push(words), t.d).then((role) => {
            c.ended = true;
            c.role = role;
        });
        return c;
    };
    const answer = (t: ReturnType<typeof doors>, more: object) => t.say({ type: ROLES_ASK_REPLY, id: t.posted[0].id, ...more });
    const NO_ANSWER = "no-answer: Home did not say who you are acting as: nothing was sent";

    it("NO ANSWER FROM THE DOCK IN ITS WAIT: the page's call DOES NOT RUN, a read no more than a send, and it is refused with the kind and the sentence a send fails with", async () => {
        const t = doors();
        const c = call(t);
        await turn();
        // (It waits: nothing runs and nothing is refused while the dock may still say.)
        expect([c.ended, c.refused]).toEqual([false, []]);
        t.timers[0].then();
        await turn();
        // THE FAULT THIS HOLDS: a dock that says nothing taken for "no role", and the call run, and signed, as the person.
        expect([c.ended, c.role, c.refused]).toEqual([true, undefined, [NO_ANSWER]]);
    });
    it("the asker itself says that the dock did not answer, never that it said \"none\"", async () => {
        const t = doors();
        const p = roleOfPage("union-vote", t.d);
        t.timers[0].then();
        expect(await p).toEqual({ role: "silent" });
        // (And its asking is over: it hears no more.)
        expect(t.listening()).toBe(false);
    });
    it("ONE QUESTION AND ONE WAIT: a dock that does not answer is not asked again", async () => {
        const t = doors();
        call(t);
        await turn();
        t.timers[0].then();
        await turn();
        expect(t.posted).toHaveLength(1);
        expect(t.timers.map((timer) => timer.ms)).toEqual([ROLE_ASK_MS]);
    });
    it.each([
        ["no role", { role: "none" }],
        ["a role", { role: "role", as: "larimerllc" }],
    ])("A LATE ANSWER, after the wait ran out, CHANGES NOTHING (%s): the call does not run then either, and stays refused as it was", async (_what, late) => {
        const t = doors();
        const c = call(t);
        await turn();
        const id = t.posted[0].id;
        t.timers[0].then();
        await turn();
        t.say({ type: ROLES_ASK_REPLY, id, ...late });
        await turn();
        expect([c.role, c.refused]).toEqual([undefined, [NO_ANSWER]]);
    });
    it("the dock answers: the call runs in what it said, with nothing refused, and the wait is stopped", async () => {
        for (const said of [{ role: "none" }, { role: "role", as: "larimerllc" }] as const) {
            const t = doors();
            const c = call(t);
            await turn();
            answer(t, said);
            await turn();
            expect([c.ended, c.role, c.refused]).toEqual([true, said, []]);
            expect(t.timers.map((timer) => timer.live)).toEqual([false]);
        }
    });
    it("THE DOCK REFUSES (the page is not one it opened for the app): the call does not run, and it is refused at once in the dock's words", async () => {
        const t = doors();
        const c = call(t);
        await turn();
        answer(t, { role: "refused", words: "Nothing was done:  this page was\nnot opened by Home" });
        await turn();
        expect([c.ended, c.role, c.refused]).toEqual([true, undefined, ["Nothing was done: this page was not opened by Home"]]);
        // (Read strictly: words that are not text, or none, are the frame's own; long ones are cut.)
        expect(roleOfAnswer({ role: "refused", words: 7 })).toEqual({ role: "refused", words: "Nothing was done" });
        expect(roleOfAnswer({ role: "refused", words: "x".repeat(300) })).toEqual({ role: "refused", words: "x".repeat(200) });
    });
    it("A PAGE THAT IS NOT UNDER A DOCK ASKS NOBODY: its call runs with no role, at once, as ever. That is not \"no answer\"", async () => {
        // THE FAULT THIS HOLDS: a page at its own address held to an answer nobody is there to give: none of its calls would run.
        for (const [app, under] of [
            ["union-vote", false],
            // (The dock's own page, and an origin that is no app's of this network, ask nobody either.)
            ["home", true],
            [undefined, true],
        ] as const) {
            const t = doors();
            const c = call(t, { app, under });
            await turn();
            expect([c.ended, c.role, c.refused]).toEqual([true, { role: "none" }, []]);
            expect([t.posted, t.timers]).toEqual([[], []]);
        }
    });
    it("the frame of an app's page under the dock asks for the page's app", async () => {
        const t = doors();
        call(t);
        await turn();
        expect(t.posted).toMatchObject([{ type: ROLES_ASK, app: "union-vote" }]);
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
